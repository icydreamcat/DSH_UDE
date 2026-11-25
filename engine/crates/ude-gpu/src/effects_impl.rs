//! Layer effect and mask recording methods.

use crate::*;

impl GpuRenderer {
    fn apply_color_overlay_gpu(
        &self,
        source: &wgpu::Texture,
        effect: &ude_core::LayerEffect,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let ude_core::LayerEffect::ColorOverlay { color, opacity, blend } = effect else {
            return Err(UdeError::Unsupported("not a color overlay".into()));
        };
        let [r,g,b,a] = parse_hex(color)?;
        let mode = match blend {
            ude_core::BlendMode::Normal => 0.0,
            ude_core::BlendMode::Multiply => 1.0,
            ude_core::BlendMode::Screen => 2.0,
            ude_core::BlendMode::Overlay => 3.0,
            ude_core::BlendMode::Darken => 4.0,
            ude_core::BlendMode::Lighten => 5.0,
            _ => return Err(UdeError::Unsupported("color overlay blend not on GPU".into())),
        };
        let uniform = ColorOverlayUniform { color: [r as f32/255.0, g as f32/255.0, b as f32/255.0, a as f32/255.0 * *opacity], params: [mode,0.0,0.0,0.0] };
        let output = self.attachment_texture("ude-color-overlay-output", width, height);
        let output_view = output.create_view(&Default::default());
        let source_view = source.create_view(&Default::default());
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-color-overlay-uniform"), size: std::mem::size_of::<ColorOverlayUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-color-overlay-bind-group"), layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-color-overlay-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view, resolve_target: None, depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.color_overlay_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        let view = output.create_view(&Default::default());
        Ok((output, view))
    }

    fn apply_stroke_gpu(
        &self,
        source: &wgpu::Texture,
        effect: &ude_core::LayerEffect,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let ude_core::LayerEffect::Stroke { color, opacity, size, position, .. } = effect else {
            return Err(UdeError::Unsupported("not a stroke".into()));
        };
        let mode = match position {
            ude_core::StrokePosition::Outside => 0.0,
            ude_core::StrokePosition::Inside => 1.0,
            ude_core::StrokePosition::Center => 2.0,
        };
        let [r,g,b,a] = parse_hex(color)?;
        let uniform = StrokeUniform {
            color: [r as f32/255.0, g as f32/255.0, b as f32/255.0, a as f32/255.0],
            params: [size.round().max(1.0), *opacity, mode, 0.0],
        };
        let output = self.attachment_texture("ude-stroke-output", width, height);
        let output_view = output.create_view(&Default::default());
        let source_view = source.create_view(&Default::default());
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-stroke-uniform"), size: std::mem::size_of::<StrokeUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-stroke-bind-group"), layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-stroke-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view, resolve_target: None, depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.stroke_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        let view = output.create_view(&Default::default());
        Ok((output, view))
    }

    fn apply_drop_shadow_gpu(
        &self,
        source: &wgpu::Texture,
        effect: &ude_core::LayerEffect,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let ude_core::LayerEffect::DropShadow { color, opacity, angle, distance, spread, size, .. } = effect else {
            return Err(UdeError::Unsupported("not a drop shadow".into()));
        };
        if *size >= 0.5 {
            return Err(UdeError::Unsupported("drop shadow blur not on GPU".into()));
        }
        let [r,g,b,a] = parse_hex(color)?;
        let radians = angle.to_radians();
        let dx = -radians.sin() * *distance;
        let dy = radians.cos() * *distance;
        let uniform = DropShadowUniform {
            color: [r as f32/255.0, g as f32/255.0, b as f32/255.0, a as f32/255.0 * *opacity],
            params: [dx, dy, spread.round().max(0.0), 0.0],
        };
        let output = self.attachment_texture("ude-drop-shadow-output", width, height);
        let output_view = output.create_view(&Default::default());
        let source_view = source.create_view(&Default::default());
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-drop-shadow-uniform"), size: std::mem::size_of::<DropShadowUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-drop-shadow-bind-group"), layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-drop-shadow-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view, resolve_target: None, depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.drop_shadow_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        let view = output.create_view(&Default::default());
        Ok((output, view))
    }

    fn halo_downsample(size: f32) -> u32 {
        if let Ok(value) = std::env::var("UDE_GPU_HALO_FACTOR") {
            if let Ok(factor) = value.parse::<u32>() {
                return factor.max(1);
            }
        }
        if size >= 32.0 { 8 } else if size >= 8.0 { 4 } else if size >= 2.0 { 2 } else { 1 }
    }

    fn apply_blurred_halo_gpu(
        &self,
        source: &wgpu::Texture,
        color: &str,
        opacity: f32,
        dx: f32,
        dy: f32,
        spread: f32,
        size: f32,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(wgpu::Texture, wgpu::TextureView, Vec<wgpu::Texture>)> {
        let started = std::time::Instant::now();
        let [r,g,b,a] = parse_hex(color)?;
        let factor = Self::halo_downsample(size);
        let bw = (width / factor).max(1);
        let bh = (height / factor).max(1);
        let shadow_uniform = DropShadowUniform {
            color: [r as f32/255.0, g as f32/255.0, b as f32/255.0, a as f32/255.0 * opacity],
            params: [dx / factor as f32, dy / factor as f32, (spread / factor as f32).round().max(0.0), 0.0],
        };
        let shadow = self.attachment_texture("ude-shadow-only", bw, bh);
        let shadow_view = shadow.create_view(&Default::default());
        let source_view = source.create_view(&Default::default());
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-shadow-only-uniform"), size: std::mem::size_of::<DropShadowUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&shadow_uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-shadow-only-bind-group"), layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-shadow-only-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &shadow_view, resolve_target: None, depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_only_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        let blur_entry = FilterEntry::Plain(CanvasFilter::Blur { radius: size / factor as f32 });
        let mut keep = vec![shadow];
        let (blurred, blur_keep) = self.record_blur_filter(&keep[0], &blur_entry, bw, bh, encoder)?
            .ok_or_else(|| UdeError::Unsupported("shadow blur failed".into()))?;
        keep.extend(blur_keep);

        let output = self.attachment_texture("ude-shadow-composite", width, height);
        let output_view = output.create_view(&Default::default());
        let shadow_view = blurred.create_view(&Default::default());
        let layer_view = source.create_view(&Default::default());
        let blend_uniform = BlendUniform { mode: 0, opacity: 1.0, pad: [0,0], rect: [0.0,0.0,1.0,1.0] };
        let blend_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-shadow-over-uniform"), size: std::mem::size_of::<BlendUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        self.queue.write_buffer(&blend_buffer, 0, bytemuck::bytes_of(&blend_uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-shadow-over-bind-group"), layout: &self.blend_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&shadow_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&layer_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: blend_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-shadow-over-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view, resolve_target: None, depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_over_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        keep.push(blurred);
        self.effect_textures.borrow_mut().extend(keep.drain(..));
        let view = output.create_view(&Default::default());
        if std::env::var_os("UDE_GPU_TRACE_EFFECT").is_some() {
            eprintln!("halo size={size} factor={factor} {bw}x{bh} {}ms", started.elapsed().as_millis());
        }
        Ok((output, view, keep))
    }

    fn apply_inner_halo_gpu(
        &self,
        source: &wgpu::Texture,
        color: &str,
        opacity: f32,
        dx: f32,
        dy: f32,
        choke: f32,
        size: f32,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let [r,g,b,a] = parse_hex(color)?;
        let factor = 1u32;
        let bw = (width / factor).max(1);
        let bh = (height / factor).max(1);
        let uniform = DropShadowUniform {
            color: [r as f32/255.0, g as f32/255.0, b as f32/255.0, a as f32/255.0 * opacity],
            params: [dx / factor as f32, dy / factor as f32, (choke / factor as f32).round().max(0.0), 0.0],
        };
        let inner = self.attachment_texture("ude-inner-only", bw, bh);
        let inner_view = inner.create_view(&Default::default());
        let source_view = source.create_view(&Default::default());
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-inner-only-uniform"), size: std::mem::size_of::<DropShadowUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-inner-only-bind-group"), layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-inner-only-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &inner_view, resolve_target: None, depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.inner_only_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        let (halo, keep) = if size >= 0.5 {
            let entry = FilterEntry::Plain(CanvasFilter::Blur { radius: size });
            self.record_blur_filter(&inner, &entry, width, height, encoder)?
                .ok_or_else(|| UdeError::Unsupported("inner blur failed".into()))?
        } else {
            (inner, Vec::new())
        };

        let output = self.attachment_texture("ude-inner-composite", width, height);
        let output_view = output.create_view(&Default::default());
        let halo_view = halo.create_view(&Default::default());
        let layer_view = source.create_view(&Default::default());
        let blend_uniform = BlendUniform { mode: 0, opacity: 1.0, pad: [0,0], rect: [0.0,0.0,1.0,1.0] };
        let blend_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-inner-over-uniform"), size: std::mem::size_of::<BlendUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        self.queue.write_buffer(&blend_buffer, 0, bytemuck::bytes_of(&blend_uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-inner-over-bind-group"), layout: &self.blend_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&halo_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&layer_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: blend_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-inner-over-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view, resolve_target: None, depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.inner_over_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        let view = output.create_view(&Default::default());
        Ok((output, view))
    }

    fn apply_gradient_overlay_gpu(
        &self,
        source: &wgpu::Texture,
        effect: &ude_core::LayerEffect,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Option<wgpu::Texture>> {
        let ude_core::LayerEffect::GradientOverlay { gradient, opacity, blend } = effect else {
            return Ok(None);
        };
        if !matches!(blend, ude_core::BlendMode::Normal) || gradient.stops.len() < 2 || gradient.stops.len() > 16 {
            return Ok(None);
        }
        let mut stops = [[0.0f32; 4]; 16];
        for (i, stop) in gradient.stops.iter().enumerate() {
            let [r,g,b,a] = parse_hex(stop)?;
            stops[i] = [r as f32/255.0, g as f32/255.0, b as f32/255.0, a as f32/255.0];
        }
        let uniform = GradientOverlayUniform {
            stops,
            params: [
                gradient.stops.len() as f32,
                gradient.angle.to_radians(),
                gradient.scale,
                if gradient.reverse { 1.0 } else { 0.0 },
            ],
            extra: [*opacity, width as f32, height as f32, 0.0],
        };
        let output = self.attachment_texture("ude-gradient-overlay-output", width, height);
        let output_view = output.create_view(&Default::default());
        let source_view = source.create_view(&Default::default());
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-gradient-overlay-uniform"), size: std::mem::size_of::<GradientOverlayUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-gradient-overlay-bind-group"), layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-gradient-overlay-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view, resolve_target: None, depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.gradient_overlay_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        Ok(Some(output))
    }

    fn effect_encoder<'a>(
        &self,
        slot: &'a mut Option<wgpu::CommandEncoder>,
    ) -> &'a mut wgpu::CommandEncoder {
        if slot.is_none() {
            *slot = Some(self.device.create_command_encoder(&Default::default()));
        }
        slot.as_mut().expect("effect encoder")
    }

    pub(crate) fn apply_effects_if_needed(
        &self,
        layer: &Layer,
        texture: wgpu::Texture,
        view: wgpu::TextureView,
        width: u32,
        height: u32,
        effect_indices: &[usize],
        effect_encoder: &mut Option<wgpu::CommandEncoder>,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let ordered: Vec<_> = effect_indices.iter().filter_map(|i| layer.effects.get(*i).cloned()).collect();
        if ordered.is_empty() {
            return Ok((texture, view));
        }
        let force_cpu = std::env::var_os("UDE_CPU_FILTER_ORACLE").is_some();
        if !force_cpu && ordered.len() == 1 && ordered[0].scope().is_none() {
            match ordered[0].effect() {
                ude_core::LayerEffect::DropShadow { color, opacity, angle, distance, spread, size, blend: ude_core::BlendMode::Normal } => {
                    if *size < 0.5 {
                        return self.apply_drop_shadow_gpu(&texture, ordered[0].effect(), width, height, self.effect_encoder(effect_encoder));
                    }
                    let radians = angle.to_radians();
                    let dx = -radians.sin() * *distance;
                    let dy = radians.cos() * *distance;
                    let encoder = self.effect_encoder(effect_encoder);
                    let (out, view, _keep) = self.apply_blurred_halo_gpu(&texture, color, *opacity, dx, dy, *spread, *size, width, height, encoder)?;
                    return Ok((out, view));
                }
                ude_core::LayerEffect::GradientOverlay { gradient, opacity, blend: ude_core::BlendMode::Normal }
                    if gradient.stops.len() <= 16 =>
                {
                    if let Some(output) = self.apply_gradient_overlay_gpu(&texture, ordered[0].effect(), width, height, self.effect_encoder(effect_encoder))? {
                        let view = output.create_view(&Default::default());
                        return Ok((output, view));
                    }
                }
                ude_core::LayerEffect::InnerShadow { color, opacity, angle, distance, choke, size, blend: ude_core::BlendMode::Normal } => {
                    let radians = angle.to_radians();
                    let dx = -radians.sin() * *distance;
                    let dy = radians.cos() * *distance;
                    let encoder = self.effect_encoder(effect_encoder);
                    return self.apply_inner_halo_gpu(&texture, color, *opacity, dx, dy, *choke, *size, width, height, encoder);
                }
                ude_core::LayerEffect::InnerGlow { color, opacity, choke, size, blend: ude_core::BlendMode::Normal } => {
                    let encoder = self.effect_encoder(effect_encoder);
                    return self.apply_inner_halo_gpu(&texture, color, *opacity, 0.0, 0.0, *choke, *size, width, height, encoder);
                }
                ude_core::LayerEffect::OuterGlow { color, opacity, spread, size, blend: ude_core::BlendMode::Normal } => {
                    if *size < 0.5 { return Err(UdeError::Unsupported("outer glow size0 not on GPU".into())); }
                    let encoder = self.effect_encoder(effect_encoder);
                    let (out, view, _keep) = self.apply_blurred_halo_gpu(&texture, color, *opacity, 0.0, 0.0, *spread, *size, width, height, encoder)?;
                    return Ok((out, view));
                }
                ude_core::LayerEffect::Stroke { blend: ude_core::BlendMode::Normal, .. } => {
                    return self.apply_stroke_gpu(&texture, ordered[0].effect(), width, height, self.effect_encoder(effect_encoder));
                }
                ude_core::LayerEffect::ColorOverlay { blend, .. }
                    if matches!(blend, ude_core::BlendMode::Normal | ude_core::BlendMode::Multiply | ude_core::BlendMode::Screen | ude_core::BlendMode::Overlay | ude_core::BlendMode::Darken | ude_core::BlendMode::Lighten) =>
                {
                    return self.apply_color_overlay_gpu(&texture, ordered[0].effect(), width, height, self.effect_encoder(effect_encoder));
                }
                _ => {}
            }
        }
        if let Some(encoder) = effect_encoder.take() {
            self.executor.push(encoder.finish());
        }
        self.flush_pending();
        let rgba = self.read_texture_rgba(&texture, width, height)?;
        let processed = effects::apply_layer_effects(rgba, width, height, &ordered)?;
        let mut image = RgbaImage::from_raw(width, height, processed).ok_or_else(|| {
            UdeError::InvalidDocument("effect output does not match the canvas".to_string())
        })?;
        for pixel in image.pixels_mut() {
            let a = pixel[3] as u32;
            for c in 0..3 { pixel[c] = ((pixel[c] as u32 * a) / 255) as u8; }
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let (new_texture, new_view) = self.stage_rgba(&image, &mut encoder, &mut self.upload_keep.borrow_mut());
        *effect_encoder = Some(encoder);
        Ok((new_texture, new_view))
    }

    pub(crate) fn apply_mask_if_needed(
        &self,
        layer: &Layer,
        texture: wgpu::Texture,
        view: wgpu::TextureView,
        width: u32,
        height: u32,
        encoder: &mut Option<wgpu::CommandEncoder>,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let Some(mask) = &layer.mask else {
            return Ok((texture, view));
        };
        let rgba = self.read_texture_rgba(&texture, width, height)?;
        let processed = effects::apply_mask(rgba, width, height, mask)?;
        let image = RgbaImage::from_raw(width, height, processed).ok_or_else(|| {
            UdeError::InvalidDocument("mask output does not match the canvas".to_string())
        })?;
        let encoder = encoder.get_or_insert_with(|| self.device.create_command_encoder(&Default::default()));
        let (new_texture, new_view) = self.stage_rgba(&image, encoder, &mut self.upload_keep.borrow_mut());
        Ok((new_texture, new_view))
    }
}
