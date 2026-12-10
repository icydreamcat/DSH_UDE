//! Frame planning, recording, and readback.

use crate::*;

struct ExecutorGuard<'a>(&'a GpuRenderer);

impl Drop for ExecutorGuard<'_> {
    fn drop(&mut self) {
        self.0.executor.end();
    }
}

impl GpuRenderer {
    pub fn renderer_name(&self) -> String {
        format!("{:?}/{}", self.info.backend, self.info.name)
    }

    /// Render a document at `scale`. `base_dir` is the workspace root for image
    /// `src` paths.
    pub fn render(&self, doc: &Document, scale: f32, base_dir: &Path) -> Result<RenderOutput> {
        self.prepare_assets(base_dir);
        match self.render_inner(doc, scale, base_dir, None, true)? {
            FrameOutput::Image(output) => Ok(output),
            FrameOutput::Texture(_) => Err(UdeError::Gpu("unexpected texture frame".to_string())),
        }
    }

    pub fn render_with_cancel(
        &self,
        doc: &Document,
        scale: f32,
        base_dir: &Path,
        cancel: &AtomicBool,
    ) -> Result<RenderOutput> {
        self.prepare_assets(base_dir);
        match self.render_inner(doc, scale, base_dir, Some(cancel), true)? {
            FrameOutput::Image(output) => Ok(output),
            FrameOutput::Texture(_) => Err(UdeError::Gpu("unexpected texture frame".to_string())),
        }
    }

    pub(crate) fn submit(&self, buffer: wgpu::CommandBuffer) {
        if self.executor.is_deferred() {
            self.executor.push(buffer);
            return;
        }
        self.queue.submit(Some(buffer));
        self.executor.mark_submit();
    }

    pub(crate) fn flush_pending(&self) {
        let buffers = self.executor.take();
        if buffers.is_empty() { return; }
        self.queue.submit(buffers);
        self.executor.mark_submit();
    }

    pub(crate) fn render_inner(
        &self,
        doc: &Document,
        scale: f32,
        base_dir: &Path,
        cancel: Option<&AtomicBool>,
        readback: bool,
    ) -> Result<FrameOutput> {
        doc.validate()?;
        let _executor_guard = if readback {
            self.executor.begin();
            Some(ExecutorGuard(self))
        } else {
            None
        };
        if readback {
            self.effect_textures.borrow_mut().clear();
            *self.upload_keep.borrow_mut() = FrameKeep::default();
            self.texture_count.set(0);
            self.texture_bytes.set(0);
            self.chunk_texture_bytes.set(0);
            self.peak_texture_bytes.set(0);
        }
        if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            return Err(UdeError::Unsupported("cancelled".to_string()));
        }
        if !scale.is_finite() || scale <= 0.0 || scale > 4.0 {
            return Err(UdeError::InvalidDocument(format!(
                "scale must be finite and in (0, 4], got {scale}"
            )));
        }

        let started = Instant::now();
        let width = ((doc.canvas().width as f64 * scale as f64).round() as u32).max(1);
        let height = ((doc.canvas().height as f64 * scale as f64).round() as u32).max(1);
        if width > MAX_CANVAS || height > MAX_CANVAS {
            return Err(UdeError::InvalidDocument(format!(
                "output {width}x{height} exceeds {MAX_CANVAS}x{MAX_CANVAS}"
            )));
        }

        // CPU planning completes before any GPU resource is allocated or cleared.
        let render_plan = ude_core::RenderPlanner::plan(doc);
        let frame_graph = FrameGraph::from_plan(doc, &render_plan, width, height);

        let background = hex_to_srgb_rgba(&doc.canvas().background)?;
        let tex_a = self.attachment_texture("ude-accum-a", width, height);
        let tex_b = self.attachment_texture("ude-accum-b", width, height);
        let view_a = tex_a.create_view(&Default::default());
        let view_b = tex_b.create_view(&Default::default());
        let textures = [tex_a, tex_b];
        let views = [view_a, view_b];
        let mut current = 0usize;

        let mut visible_layer_count = 0usize;
        let texture_budget = self.texture_budget_mb * 1024 * 1024;
        let mut layer_textures: Vec<wgpu::Texture> = Vec::new();
        let mut blend_keep: Vec<(wgpu::Buffer, wgpu::BindGroup)> = Vec::new();
        let mut content_keep = FrameKeep::default();
        let (_shared_msaa, shared_msaa_view) = self.msaa_texture("ude-shared-msaa", width, height);
        let mut frame_encoder: Option<wgpu::CommandEncoder> =
            Some(self.device.create_command_encoder(&Default::default()));
        {
            let encoder = frame_encoder.as_mut().expect("frame encoder");
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-frame-clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &views[current],
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: (background[0] * background[3]) as f64,
                            g: (background[1] * background[3]) as f64,
                            b: (background[2] * background[3]) as f64,
                            a: background[3] as f64,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }

        let mut layer_targets: HashMap<String, LayerTargetState> = HashMap::new();
        let mut fill_effects_done: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut filter_encoder: Option<wgpu::CommandEncoder> = None;
        let mut glass_texture: Option<wgpu::Texture> = None;
        let mut blur_keep: Vec<wgpu::Texture> = Vec::new();
        for pass in &frame_graph.passes {
            if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
                return Err(UdeError::Unsupported("cancelled".to_string()));
            }
            match pass.kind {
                FramePassKind::Layer | FramePassKind::Scene3d => {
                    let Some(layer) = doc.layers().iter().find(|layer| Some(layer.id.as_str()) == pass.layer_id.as_deref()) else {
                        continue;
                    };
                    if !layer.visible {
                        continue;
                    }
                    visible_layer_count += 1;
                    let encoder = frame_encoder.as_mut().expect("frame encoder");
                    let local = local_layer_bounds(layer).filter(|[_, _, bw, bh]| {
                        bw.ceil() <= ude_core::MAX_CANVAS as f32
                            && bh.ceil() <= ude_core::MAX_CANVAS as f32
                    });
                    let mut target_rect = [0.0f32, 0.0, 1.0, 1.0];
                    let (texture, view, target_width, target_height) = if let Some([bx, by, bw, bh]) = local {
                        let doc_w = bw.ceil().max(1.0) as u32;
                        let doc_h = bh.ceil().max(1.0) as u32;
                        let lw = ((doc_w as f32 * scale).round() as u32).max(1);
                        let lh = ((doc_h as f32 * scale).round() as u32).max(1);
                        let local_doc = Document::new(doc_w, doc_h, "#00000000")
                            .map_err(|error| UdeError::InvalidDocument(format!("local layer doc: {error}")))?;
                        let mut local_layer = layer.clone();
                        local_layer.x -= bx;
                        local_layer.y -= by;
                        let (local_msaa, local_msaa_view) = self.msaa_texture("ude-local-layer-msaa", lw, lh);
                        content_keep.textures.push(local_msaa);
                        target_rect = [
                            bx / doc.canvas().width as f32,
                            by / doc.canvas().height as f32,
                            doc_w as f32 / doc.canvas().width as f32,
                            doc_h as f32 / doc.canvas().height as f32,
                        ];
                        let (texture, view) = match layer.kind {
                            LayerKind::Rect | LayerKind::Ellipse => {
                                self.record_solid_layer(&local_doc, &local_layer, lw, lh, &local_msaa_view, encoder, &mut content_keep)?
                            }
                            LayerKind::Path => {
                                self.record_path_layer(&local_doc, &local_layer, lw, lh, &local_msaa_view, encoder, &mut content_keep)?
                            }
                            LayerKind::Image => {
                                self.record_image_layer(&local_doc, &local_layer, scale, base_dir, lw, lh, encoder, &mut content_keep)?
                            }
                            LayerKind::Video => {
                                self.record_video_layer(&local_doc, &local_layer, scale, base_dir, lw, lh, encoder, &mut content_keep)?
                            }
                            LayerKind::Text => {
                                self.record_text_layer(&local_doc, &local_layer, scale, lw, lh, encoder, &mut content_keep)?
                            }
                            LayerKind::Particle => {
                                self.record_particle_layer(&local_doc, &local_layer, scale, lw, lh, encoder, &mut content_keep)?
                            }
                            _ => unreachable!("local layer kind"),
                        };
                        (texture, view, lw, lh)
                    } else {
                        let (texture, view) = match layer.kind {
                            LayerKind::Rect | LayerKind::Ellipse => {
                                self.record_solid_layer(doc, layer, width, height, &shared_msaa_view, encoder, &mut content_keep)?
                            }
                            LayerKind::Image => self.record_image_layer(doc, layer, scale, base_dir, width, height, encoder, &mut content_keep)?,
                            LayerKind::Video => self.record_video_layer(doc, layer, scale, base_dir, width, height, encoder, &mut content_keep)?,
                            LayerKind::Text => self.record_text_layer(doc, layer, scale, width, height, encoder, &mut content_keep)?,
                            LayerKind::Particle => self.record_particle_layer(doc, layer, scale, width, height, encoder, &mut content_keep)?,
                            LayerKind::Path => self.record_path_layer(doc, layer, width, height, &shared_msaa_view, encoder, &mut content_keep)?,
                            LayerKind::Scene3d => self.record_scene3d_layer(doc, layer, scale, base_dir, width, height, encoder, &mut content_keep)?,
                            LayerKind::Group => self.record_group_layer(doc, layer, scale, base_dir, width, height, encoder, &mut content_keep)?,
                            LayerKind::Precomp => self.record_precomp_layer(doc, layer, scale, base_dir, width, height, encoder, &mut content_keep)?,
                        };
                        (texture, view, width, height)
                    };
                    let (mut texture, mut view, tw, th) = (texture, view, target_width, target_height);
                    if layer.effects.is_empty() && layer.fill_opacity < 0.999 {
                        let (next_texture, next_view) = self.apply_fill_opacity_only(
                            layer, texture, view, tw, th, &mut frame_encoder,
                        )?;
                        texture = next_texture;
                        view = next_view;
                    }
                    layer_targets.insert(layer.id.clone(), LayerTargetState { texture, view, width: tw, height: th, rect: target_rect });
                }
                FramePassKind::LayerEffect => {
                    let Some(layer) = doc.layers().iter().find(|layer| Some(layer.id.as_str()) == pass.layer_id.as_deref()) else { continue; };
                    let Some(index) = pass.index else { continue; };
                    if layer.fill_opacity < 0.999 && fill_effects_done.contains(&layer.id) { continue; }
                    let Some(mut target) = layer_targets.remove(&layer.id) else { continue; };
                    let indices = if layer.fill_opacity < 0.999 {
                        (0..layer.effects.len()).collect::<Vec<_>>()
                    } else {
                        vec![index]
                    };
                    let (texture, view) = self.apply_effects_if_needed(
                        layer,
                        target.texture,
                        target.view,
                        target.width,
                        target.height,
                        &indices,
                        scale,
                        &mut frame_encoder,
                    )?;
                    if layer.fill_opacity < 0.999 {
                        fill_effects_done.insert(layer.id.clone());
                    }
                    target.texture = texture;
                    target.view = view;
                    layer_targets.insert(layer.id.clone(), target);
                    if frame_encoder.is_none() {
                        frame_encoder = Some(self.device.create_command_encoder(&Default::default()));
                    }
                }
                FramePassKind::Mask => {
                    let Some(layer) = doc.layers().iter().find(|layer| Some(layer.id.as_str()) == pass.layer_id.as_deref()) else { continue; };
                    if layer.mask.is_none() { continue; }
                    if pass.backend == PassBackend::Cpu {
                        if let Some(encoder) = frame_encoder.take() {
                            self.executor.push(encoder.finish());
                        }
                        self.flush_pending();
                        frame_encoder = Some(self.device.create_command_encoder(&Default::default()));
                    } else if frame_encoder.is_none() {
                        frame_encoder = Some(self.device.create_command_encoder(&Default::default()));
                    }
                    let Some(mut target) = layer_targets.remove(&layer.id) else { continue; };
                    let (texture, view) = self.apply_mask_if_needed(
                        layer, target.texture, target.view, target.width, target.height, scale, &mut frame_encoder,
                    )?;
                    target.texture = texture;
                    target.view = view;
                    layer_targets.insert(layer.id.clone(), target);
                }
                FramePassKind::Blend => {
                    let Some(layer) = doc.layers().iter().find(|layer| Some(layer.id.as_str()) == pass.layer_id.as_deref()) else { continue; };
                    let Some(target) = layer_targets.remove(&layer.id) else { continue; };
                    let next = 1 - current;
                    let uniform = BlendUniform {
                        mode: layer.blend.as_u32(),
                        opacity: layer.opacity,
                        pad: [0, 0],
                        rect: target.rect,
                    };
                    let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("ude-blend-uniform"),
                        size: std::mem::size_of::<BlendUniform>() as u64,
                        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                    self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
                    let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("ude-blend-bind-group"),
                        layout: &self.blend_layout,
                        entries: &[
                            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&views[current]) },
                            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&target.view) },
                            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Buffer(uniform_buffer.as_entire_buffer_binding()) },
                        ],
                    });
                    {
                        let encoder = frame_encoder.as_mut().expect("frame encoder");
                        let mut blend_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("ude-blend-pass"),
                            color_attachments: &[Some(color_attachment(&views[next], None, wgpu::LoadOp::Clear(wgpu::Color::BLACK), wgpu::StoreOp::Store))],
                            depth_stencil_attachment: None,
                            timestamp_writes: None,
                            occlusion_query_set: None,
                            multiview_mask: None,
                        });
                        blend_pass.set_pipeline(&self.blend_pipeline);
                        blend_pass.set_bind_group(0, &bind_group, &[]);
                        blend_pass.draw(0..3, 0..1);
                    }
                    blend_keep.push((uniform_buffer, bind_group));
                    current = next;
                    layer_textures.push(target.texture);
                    if self.chunk_texture_bytes.get() >= texture_budget {
                        if let Some(encoder) = frame_encoder.take() {
                            self.executor.push(encoder.finish());
                        }
                        self.flush_pending();
                        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
                        frame_encoder = Some(self.device.create_command_encoder(&Default::default()));
                        self.chunk_texture_bytes.set(0);
                        layer_textures.clear();
                        content_keep = FrameKeep::default();
                        blend_keep.clear();
                        self.effect_textures.borrow_mut().clear();
                        self.recycle_staging();
                        *self.upload_keep.borrow_mut() = FrameKeep::default();
                    }
                }
                FramePassKind::CanvasFilter => {
                    let Some(index) = pass.index else { continue; };
                    let Some(entry) = doc.filters().get(index) else { continue; };
                    if filter_encoder.is_none() {
                        filter_encoder = Some(frame_encoder.take().unwrap_or_else(|| self.device.create_command_encoder(&Default::default())));
                    }
                    if pass.backend == PassBackend::Cpu {
                        let encoder = filter_encoder.take().expect("filter encoder");
                        self.executor.push(encoder.finish());
                        self.flush_pending();
                        let source = glass_texture.as_ref().unwrap_or(&textures[current]);
                        let rgba = self.read_texture_rgba(source, width, height)?;
                        let processed = effects::apply_canvas_filters(rgba, width, height, std::slice::from_ref(entry))?;
                        let image = RgbaImage::from_raw(width, height, processed).ok_or_else(|| {
                            UdeError::InvalidDocument("CPU filter output does not match the canvas".to_string())
                        })?;
                        let mut encoder = self.device.create_command_encoder(&Default::default());
                        let (output, _view) = self.stage_rgba(&image, &mut encoder, &mut self.upload_keep.borrow_mut());
                        filter_encoder = Some(encoder);
                        glass_texture = Some(output);
                        continue;
                    }
                    let before = glass_texture.clone().unwrap_or_else(|| textures[current].clone());
                    let mut filtered: Option<wgpu::Texture> = None;
                    {
                        let encoder = filter_encoder.as_mut().expect("filter encoder");
                        if matches!(entry.filter(), CanvasFilter::Blur { .. }) {
                            if let Some((output, keep)) = self.record_blur_filter(&before, entry, width, height, encoder)? {
                                blur_keep.extend(keep);
                                filtered = Some(output);
                            }
                        } else if matches!(entry.filter(), CanvasFilter::Curves { .. }) {
                            filtered = self.apply_curves_filter(&before, entry, width, height, encoder)?;
                        } else if matches!(entry.filter(), CanvasFilter::Duotone { .. }) {
                            filtered = self.apply_duotone_filter(&before, entry, width, height, encoder)?;
                        } else if matches!(entry.filter(), CanvasFilter::Vignette { .. }) {
                            filtered = self.apply_vignette_filter(&before, entry, width, height, encoder)?;
                        } else if matches!(entry.filter(), CanvasFilter::HueSaturation { .. }) {
                            filtered = self.apply_hue_filter(&before, entry, width, height, encoder)?;
                        } else if matches!(entry.filter(), CanvasFilter::Levels { .. }) {
                            filtered = self.apply_levels_filter(&before, entry, width, height, encoder)?;
                        } else if matches!(entry.filter(), CanvasFilter::Posterize { .. }) {
                            filtered = self.apply_posterize_filter(&before, entry, width, height, encoder)?;
                        } else if matches!(entry.filter(), CanvasFilter::Glass { .. }) {
                            filtered = self.apply_glass_filter(&before, entry, width, height, encoder)?;
                        }
                    }
                    if let Some(output) = filtered {
                        let output = if let Some(scope) = entry.scope() {
                            self.apply_scope_mix(&before, &output, scope, width, height, scale, &mut filter_encoder)?
                        } else {
                            output
                        };
                        glass_texture = Some(output);
                        continue;
                    }
                }
                FramePassKind::Composite | FramePassKind::Readback => {}
            }
        }

        if filter_encoder.is_none() {
            filter_encoder = Some(frame_encoder.take().unwrap_or_else(|| self.device.create_command_encoder(&Default::default())));
        }
        let mut filter_encoder = filter_encoder.take().expect("filter encoder");
        let mut extension_keep: Vec<wgpu::Texture> = Vec::new();
        let mut extension_final: Option<wgpu::Texture> = None;
        {
            let extension_count = self.extensions.borrow().len();
            for index in 0..extension_count {
                let id_input = extension_final.as_ref().or(glass_texture.as_ref()).unwrap_or(&textures[current]);
                let input_view = id_input.create_view(&Default::default());
                let mut ctx = ExtensionContext::new(
                    &self.device,
                    &self.queue,
                    &mut filter_encoder,
                    doc,
                    width,
                    height,
                    scale,
                    &input_view,
                    &mut extension_keep,
                );
                let extension_result = self.extensions.borrow()[index].record(&mut ctx)?;
                if let Some(texture) = extension_result {
                    extension_final = Some(texture);
                }
            }
        }
        let final_texture = extension_final
            .as_ref()
            .or(glass_texture.as_ref())
            .unwrap_or(&textures[current]);
        if !readback {
            let view = final_texture.create_view(&Default::default());
            self.executor.push(filter_encoder.finish());
            let mut keep = FrameKeep::default();
            keep.textures.extend(layer_textures.drain(..));
            keep.textures.extend(content_keep.textures.drain(..));
            keep.buffers.extend(content_keep.buffers.drain(..));
            keep.bind_groups.extend(content_keep.bind_groups.drain(..));
            keep.textures.extend(blur_keep.drain(..));
            for (buffer, bind_group) in blend_keep.drain(..) {
                keep.buffers.push(buffer);
                keep.bind_groups.push(bind_group);
            }
            for texture in textures {
                keep.textures.push(texture);
            }
            if let Some(texture) = glass_texture.take() {
                keep.textures.push(texture);
            }
            return Ok(FrameOutput::Texture(FrameTexture { view, keep }));
        }
        let unpadded_bytes_per_row = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-readback"),
            size: (padded_bytes_per_row as u64) * (height as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        filter_encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: final_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.executor.push(filter_encoder.finish());
        self.flush_pending();
        drop(blend_keep);

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| UdeError::Gpu(format!("device poll failed: {error}")))?;
        self.recycle_staging();
        self.recycle_textures(layer_textures.drain(..));
        self.recycle_textures(self.effect_textures.borrow_mut().drain(..));
        self.recycle_textures(content_keep.textures.drain(..));
        self.recycle_textures(textures);
        if let Some(texture) = glass_texture.take() {
            self.recycle_texture(texture);
        }
        drop(content_keep);
        rx.recv()
            .map_err(|error| UdeError::Gpu(format!("readback channel failed: {error}")))?
            .map_err(|error| UdeError::Gpu(format!("readback map failed: {error}")))?;

        let data = slice
            .get_mapped_range()
            .map_err(|error| UdeError::Gpu(format!("mapped range failed: {error:?}")))?;
        let mut rgba = Vec::with_capacity((width as usize) * (height as usize) * 4);
        for row in 0..height as usize {
            let start = row * padded_bytes_per_row as usize;
            rgba.extend_from_slice(&data[start..start + unpadded_bytes_per_row as usize]);
        }
        drop(data);
        readback.unmap();
        unpremultiply_rgba_in_place(&mut rgba);

        let report = RenderReport {
            width,
            height,
            scale,
            layer_count: doc.flatten_layers().len(),
            visible_layer_count,
            filter_count: doc.filters().len(),
            renderer: self.renderer_name(),
            elapsed_ms: started.elapsed().as_millis(),
            submit_count: self.executor.count(),
            texture_count: self.texture_count.get(),
            texture_bytes: self.texture_bytes.get(),
            peak_texture_bytes: self.peak_texture_bytes.get(),
        };
        Ok(FrameOutput::Image(RenderOutput {
            width,
            height,
            rgba,
            report,
        }))
    }

    pub(crate) fn render_texture(
        &self,
        doc: &Document,
        scale: f32,
        base_dir: &Path,
    ) -> Result<FrameTexture> {
        match self.render_inner(doc, scale, base_dir, None, false)? {
            FrameOutput::Texture(frame) => Ok(frame),
            FrameOutput::Image(_) => Err(UdeError::Gpu("unexpected image frame".to_string())),
        }
    }

    /// Render one layer at document scale and crop to its alpha bounds. Hidden
    /// layers are still rendered; the caller decides whether to include them.
    pub fn render_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        base_dir: &Path,
    ) -> Result<Option<LayerRender>> {
        doc.validate()?;
        *self.upload_keep.borrow_mut() = FrameKeep::default();
        let width = doc.canvas().width;
        let height = doc.canvas().height;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut keep = FrameKeep::default();
        let (msaa, msaa_view) = self.msaa_texture("ude-single-layer-msaa", width, height);
        keep.textures.push(msaa);
        let (texture, view) = match layer.kind {
            LayerKind::Rect | LayerKind::Ellipse => {
                self.record_solid_layer(doc, layer, width, height, &msaa_view, &mut encoder, &mut keep)?
            }
            LayerKind::Image => self.record_image_layer(doc, layer, 1.0, base_dir, width, height, &mut encoder, &mut keep)?,
            LayerKind::Video => self.record_video_layer(doc, layer, 1.0, base_dir, width, height, &mut encoder, &mut keep)?,
            LayerKind::Text => self.record_text_layer(doc, layer, 1.0, width, height, &mut encoder, &mut keep)?,
            LayerKind::Particle => self.record_particle_layer(doc, layer, 1.0, width, height, &mut encoder, &mut keep)?,
            LayerKind::Path => self.record_path_layer(doc, layer, width, height, &msaa_view, &mut encoder, &mut keep)?,
            LayerKind::Scene3d => self.record_scene3d_layer(doc, layer, 1.0, base_dir, width, height, &mut encoder, &mut keep)?,
            LayerKind::Group => self.record_group_layer(doc, layer, 1.0, base_dir, width, height, &mut encoder, &mut keep)?,
            LayerKind::Precomp => self.record_precomp_layer(doc, layer, 1.0, base_dir, width, height, &mut encoder, &mut keep)?,
        };
        let mut effect_encoder: Option<wgpu::CommandEncoder> = Some(encoder);
        let (mut texture, mut view) = (texture, view);
        for index in 0..layer.effects.len() {
            let (next_texture, next_view) = self.apply_effects_if_needed(
                layer,
                texture,
                view,
                width,
                height,
                &[index],
                1.0,
                &mut effect_encoder,
            )?;
            texture = next_texture;
            view = next_view;
        }
        if let Some(encoder) = effect_encoder.take() {
            self.executor.push(encoder.finish());
        }
        self.flush_pending();
        let (texture, _view) = self.apply_mask_if_needed(layer, texture, view, width, height, 1.0, &mut effect_encoder)?;
        if let Some(encoder) = effect_encoder.take() {
            self.executor.push(encoder.finish());
        }
        self.flush_pending();
        let mut rgba = self.read_texture_rgba(&texture, width, height)?;
        unpremultiply_rgba_in_place(&mut rgba);
        Ok(crop_alpha(&rgba, width, height))
    }
}
