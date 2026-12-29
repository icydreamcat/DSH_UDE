//! Layer effect and mask recording methods.

use crate::*;

impl GpuRenderer {
    fn glass_bind_group(&self, label: &str, source: &wgpu::TextureView, uniform: &wgpu::Buffer) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(source) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform.as_entire_binding() },
            ],
        })
    }

    fn blend_bind_group(&self, label: &str, a: &wgpu::TextureView, b: &wgpu::TextureView, buffer: &wgpu::Buffer) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.blend_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(a) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(b) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: buffer.as_entire_binding() },
            ],
        })
    }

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
        let bind_group = self.glass_bind_group("ude-color-overlay-bind-group", &source_view, &uniform_buffer);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-color-overlay-pass"),
                color_attachments: &[Some(color_attachment(&output_view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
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
        let bind_group = self.glass_bind_group("ude-stroke-bind-group", &source_view, &uniform_buffer);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-stroke-pass"),
                color_attachments: &[Some(color_attachment(&output_view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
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
        let bind_group = self.glass_bind_group("ude-drop-shadow-bind-group", &source_view, &uniform_buffer);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-drop-shadow-pass"),
                color_attachments: &[Some(color_attachment(&output_view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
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
        let bind_group = self.glass_bind_group("ude-shadow-only-bind-group", &source_view, &uniform_buffer);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-shadow-only-pass"),
                color_attachments: &[Some(color_attachment(&shadow_view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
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
        let bind_group = self.blend_bind_group("ude-shadow-over-bind-group", &shadow_view, &layer_view, &blend_buffer);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-shadow-over-pass"),
                color_attachments: &[Some(color_attachment(&output_view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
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
        let bind_group = self.glass_bind_group("ude-inner-only-bind-group", &source_view, &uniform_buffer);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-inner-only-pass"),
                color_attachments: &[Some(color_attachment(&inner_view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.inner_only_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        let (halo, _keep) = if size >= 0.5 {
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
        let bind_group = self.blend_bind_group("ude-inner-over-bind-group", &halo_view, &layer_view, &blend_buffer);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-inner-over-pass"),
                color_attachments: &[Some(color_attachment(&output_view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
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
        let bind_group = self.glass_bind_group("ude-gradient-overlay-bind-group", &source_view, &uniform_buffer);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-gradient-overlay-pass"),
                color_attachments: &[Some(color_attachment(&output_view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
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

    fn combine_fill_opacity(
        &self,
        base: &wgpu::Texture,
        effected: &wgpu::Texture,
        effected_view: wgpu::TextureView,
        width: u32,
        height: u32,
        fill_opacity: f32,
        encoder: &mut Option<wgpu::CommandEncoder>,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        if let Some(pending) = encoder.take() {
            self.executor.push(pending.finish());
        }
        self.flush_pending();
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let base_rgba = self.read_texture_rgba(base, width, height)?;
        let effected_rgba = if std::ptr::eq(base, effected) {
            base_rgba.clone()
        } else {
            self.read_texture_rgba(effected, width, height)?
        };
        let mut out = vec![0u8; base_rgba.len()];
        for (index, pixel) in out.chunks_exact_mut(4).enumerate() {
            let offset = index * 4;
            let ba = base_rgba[offset + 3] as f32 / 255.0;
            let ea = effected_rgba[offset + 3] as f32 / 255.0;
            if ba <= 0.004 {
                // Outside original shape (e.g. dropShadow / outerGlow): keep premultiplied effect as-is.
                pixel.copy_from_slice(&effected_rgba[offset..offset + 4]);
                continue;
            }
            // GPU textures are premultiplied RGBA; unpremultiply before blending fill vs effect.
            let b_straight = [
                (base_rgba[offset] as f32 / ba).clamp(0.0, 255.0),
                (base_rgba[offset + 1] as f32 / ba).clamp(0.0, 255.0),
                (base_rgba[offset + 2] as f32 / ba).clamp(0.0, 255.0),
            ];
            let e_straight = if ea > 0.004 {
                [
                    (effected_rgba[offset] as f32 / ea).clamp(0.0, 255.0),
                    (effected_rgba[offset + 1] as f32 / ea).clamp(0.0, 255.0),
                    (effected_rgba[offset + 2] as f32 / ea).clamp(0.0, 255.0),
                ]
            } else {
                [0.0; 3]
            };
            let max_rgb_delta = (0..3)
                .map(|c| (e_straight[c] - b_straight[c]).abs())
                .fold(0.0f32, f32::max) / 255.0;
            let alpha_delta = (ea - ba).abs();
            let effect_cov = max_rgb_delta.max(alpha_delta).clamp(0.0, 1.0);
            let out_a = (ba * fill_opacity + (1.0 - ba * fill_opacity) * effect_cov * ea.max(effect_cov)).clamp(0.0, 1.0);
            if out_a <= 0.002 {
                pixel.copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let fill_w = ba * fill_opacity;
            let eff_w = (out_a - fill_w).max(0.0);
            for c in 0..3 {
                let b = b_straight[c];
                let e = e_straight[c];
                let isolated = if max_rgb_delta > 0.004 && e >= b { 255.0_f32.min(b + (e - b) / max_rgb_delta) }
                    else if max_rgb_delta > 0.004 { 0.0_f32.max(b + (e - b) / max_rgb_delta) }
                    else { e };
                let rgb_straight = if fill_w + eff_w > 0.0001 { (b * fill_w + isolated * eff_w) / (fill_w + eff_w) } else { e };
                // Re-premultiply before uploading back to WORKING_FORMAT GPU texture.
                pixel[c] = (rgb_straight * out_a).round().clamp(0.0, 255.0) as u8;
            }
            pixel[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        let image = RgbaImage::from_raw(width, height, out).ok_or_else(|| UdeError::InvalidDocument("fill opacity output mismatch".into()))?;
        let encoder = encoder.get_or_insert_with(|| self.device.create_command_encoder(&Default::default()));
        let (texture, view) = self.stage_rgba(&image, encoder, &mut self.upload_keep.borrow_mut());
        let _ = effected_view;
        Ok((texture, view))
    }

    pub(crate) fn apply_fill_opacity_only(
        &self,
        layer: &Layer,
        texture: wgpu::Texture,
        view: wgpu::TextureView,
        width: u32,
        height: u32,
        encoder: &mut Option<wgpu::CommandEncoder>,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let base = texture.clone();
        self.combine_fill_opacity(&base, &texture, view, width, height, layer.fill_opacity, encoder)
    }

    pub(crate) fn apply_effects_if_needed(
        &self,
        layer: &Layer,
        texture: wgpu::Texture,
        view: wgpu::TextureView,
        width: u32,
        height: u32,
        effect_indices: &[usize],
        scale: f32,
        effect_encoder: &mut Option<wgpu::CommandEncoder>,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let ordered: Vec<_> = effect_indices.iter().filter_map(|i| layer.effects.get(*i).cloned()).collect();
        if layer.fill_opacity < 0.999 {
            let base = texture.clone();
            let mut full = layer.clone();
            full.fill_opacity = 1.0;
            let (effected, effect_view) = self.apply_effects_if_needed(
                &full, texture, view, width, height, effect_indices, scale, effect_encoder,
            )?;
            return self.combine_fill_opacity(&base, &effected, effect_view, width, height, layer.fill_opacity, effect_encoder);
        }
        if ordered.is_empty() {
            return Ok((texture, view));
        }
        let force_cpu = std::env::var_os("UDE_CPU_FILTER_ORACLE").is_some();
        if !force_cpu && ordered.len() == 1 {
            let entry = ordered[0].clone();
            let before = texture.clone();
            let gpu: Option<(wgpu::Texture, wgpu::TextureView)> = match entry.effect() {
                ude_core::LayerEffect::DropShadow { color, opacity, angle, distance, spread, size, blend: ude_core::BlendMode::Normal } => {
                    if *size < 0.5 {
                        Some(self.apply_drop_shadow_gpu(&texture, entry.effect(), width, height, self.effect_encoder(effect_encoder))?)
                    } else {
                        let radians = angle.to_radians();
                        let dx = -radians.sin() * *distance;
                        let dy = radians.cos() * *distance;
                        let encoder = self.effect_encoder(effect_encoder);
                        let (out, view, _keep) = self.apply_blurred_halo_gpu(&texture, color, *opacity, dx, dy, *spread, *size, width, height, encoder)?;
                        Some((out, view))
                    }
                }
                ude_core::LayerEffect::GradientOverlay { gradient, blend: ude_core::BlendMode::Normal, .. }
                    if gradient.stops.len() <= 16 =>
                {
                    self.apply_gradient_overlay_gpu(&texture, entry.effect(), width, height, self.effect_encoder(effect_encoder))?
                        .map(|output| { let view = output.create_view(&Default::default()); (output, view) })
                }
                ude_core::LayerEffect::InnerShadow { color, opacity, angle, distance, choke, size, blend: ude_core::BlendMode::Normal } => {
                    let radians = angle.to_radians();
                    let dx = -radians.sin() * *distance;
                    let dy = radians.cos() * *distance;
                    let encoder = self.effect_encoder(effect_encoder);
                    Some(self.apply_inner_halo_gpu(&texture, color, *opacity, dx, dy, *choke, *size, width, height, encoder)?)
                }
                ude_core::LayerEffect::InnerGlow { color, opacity, choke, size, blend: ude_core::BlendMode::Normal } => {
                    let encoder = self.effect_encoder(effect_encoder);
                    Some(self.apply_inner_halo_gpu(&texture, color, *opacity, 0.0, 0.0, *choke, *size, width, height, encoder)?)
                }
                ude_core::LayerEffect::OuterGlow { color, opacity, spread, size, blend: ude_core::BlendMode::Normal } => {
                    if *size < 0.5 { None } else {
                        let encoder = self.effect_encoder(effect_encoder);
                        let (out, view, _keep) = self.apply_blurred_halo_gpu(&texture, color, *opacity, 0.0, 0.0, *spread, *size, width, height, encoder)?;
                        Some((out, view))
                    }
                }
                ude_core::LayerEffect::Stroke { blend: ude_core::BlendMode::Normal, .. } => {
                    Some(self.apply_stroke_gpu(&texture, entry.effect(), width, height, self.effect_encoder(effect_encoder))?)
                }
                ude_core::LayerEffect::ColorOverlay { blend, .. }
                    if matches!(blend, ude_core::BlendMode::Normal | ude_core::BlendMode::Multiply | ude_core::BlendMode::Screen | ude_core::BlendMode::Overlay | ude_core::BlendMode::Darken | ude_core::BlendMode::Lighten) =>
                {
                    Some(self.apply_color_overlay_gpu(&texture, entry.effect(), width, height, self.effect_encoder(effect_encoder))?)
                }
                _ => None,
            };
            if let Some((output, output_view)) = gpu {
                if let Some(scope) = entry.scope() {
                    let output = self.apply_scope_mix(&before, &output, scope, width, height, scale, effect_encoder)?;
                    let view = output.create_view(&Default::default());
                    return Ok((output, view));
                }
                return Ok((output, output_view));
            }
        }
        if let Some(encoder) = effect_encoder.take() {
            self.executor.push(encoder.finish());
        }
        self.flush_pending();
        let mut rgba = self.read_texture_rgba(&texture, width, height)?;
        unpremultiply_rgba_in_place(&mut rgba);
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

    fn scaled_mask(mask: &MaskSpec, scale: f32) -> MaskSpec {
        if (scale - 1.0).abs() < 0.0001 {
            return mask.clone();
        }
        match mask {
            MaskSpec::Rect { x, y, w, h, corner_radius, feather, invert, opacity } => MaskSpec::Rect {
                x: x * scale, y: y * scale, w: w * scale, h: h * scale,
                corner_radius: corner_radius * scale, feather: feather * scale,
                invert: *invert, opacity: *opacity,
            },
            MaskSpec::Ellipse { x, y, w, h, feather, invert, opacity } => MaskSpec::Ellipse {
                x: x * scale, y: y * scale, w: w * scale, h: h * scale,
                feather: feather * scale, invert: *invert, opacity: *opacity,
            },
            MaskSpec::Path { points, feather, invert, opacity } => MaskSpec::Path {
                points: points.iter().map(|p| [p[0] * scale, p[1] * scale]).collect(),
                feather: feather * scale, invert: *invert, opacity: *opacity,
            },
        }
    }

    fn mask_coverage_rgba(&self, mask: &MaskSpec, width: u32, height: u32, scale: f32) -> Vec<u8> {
        let white = vec![255u8; width as usize * height as usize * 4];
        effects::apply_mask(white, width, height, &Self::scaled_mask(mask, scale))
            .expect("mask coverage dimensions")
    }

    fn mask_texture(
        &self,
        mask: &MaskSpec,
        width: u32,
        height: u32,
        scale: f32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> wgpu::TextureView {
        let rgba = self.mask_coverage_rgba(mask, width, height, scale);
        self.mask_uploads.set(self.mask_uploads.get() + 1);
        let image = RgbaImage::from_raw(width, height, rgba).expect("mask plane dimensions");
        let (texture, view) = self.stage_rgba(&image, encoder, &mut self.upload_keep.borrow_mut());
        self.effect_textures.borrow_mut().push(texture);
        view
    }

    fn placeholder_mask(&self) -> wgpu::TextureView {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ude-mask-placeholder"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: WORKING_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        self.effect_textures.borrow_mut().push(texture);
        view
    }

    fn mask_bind_group(
        &self,
        before: &wgpu::TextureView,
        after: &wgpu::TextureView,
        mask: &wgpu::TextureView,
        mode: u32,
        shape: u32,
        invert: bool,
        opacity: f32,
        feather: f32,
        radius: f32,
        rect: [f32; 4],
        size: [f32; 2],
    ) -> wgpu::BindGroup {
        let uniform = MaskUniform {
            mode, shape, invert: u32::from(invert), pad0: 0,
            opacity, feather, radius, pad1: 0.0, rect, size, pad2: [0.0; 2],
        };
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-mask-uniform"),
            size: std::mem::size_of::<MaskUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-mask-bind-group"),
            layout: &self.mask_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(before) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(after) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(mask) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Buffer(buffer.as_entire_buffer_binding()) },
            ],
        });
        self.upload_keep.borrow_mut().buffers.push(buffer);
        self.upload_keep.borrow_mut().bind_groups.push(bind_group.clone());
        bind_group
    }

    fn masked_output(
        &self,
        before: &wgpu::TextureView,
        after: &wgpu::TextureView,
        mask: &MaskSpec,
        mode: u32,
        width: u32,
        height: u32,
        scale: f32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let (shape, mask_view, invert, opacity, feather, radius, rect) = match mask {
            MaskSpec::Rect { x, y, w, h, corner_radius, feather, invert, opacity } => (
                1, self.placeholder_mask(), *invert, *opacity, feather * scale,
                corner_radius * scale, [x * scale, y * scale, w * scale, h * scale],
            ),
            MaskSpec::Ellipse { x, y, w, h, feather, invert, opacity } => (
                2, self.placeholder_mask(), *invert, *opacity, feather * scale,
                0.0, [x * scale, y * scale, w * scale, h * scale],
            ),
            MaskSpec::Path { feather, invert, opacity, .. } => (
                0, self.mask_texture(mask, width, height, scale, encoder), *invert, *opacity,
                feather * scale, 0.0, [0.0, 0.0, width as f32, height as f32],
            ),
        };
        let (texture, view) = self.layer_texture("ude-mask-output", width, height);
        let bind_group = self.mask_bind_group(
            before, after, &mask_view, mode, shape, invert, opacity, feather, radius, rect,
            [width as f32, height as f32],
        );
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-mask-pass"),
                color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.mask_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        (texture, view)
    }

    pub(crate) fn apply_scope_mix(
        &self,
        before: &wgpu::Texture,
        after: &wgpu::Texture,
        scope: &MaskSpec,
        width: u32,
        height: u32,
        scale: f32,
        encoder: &mut Option<wgpu::CommandEncoder>,
    ) -> Result<wgpu::Texture> {
        let encoder = encoder.get_or_insert_with(|| self.device.create_command_encoder(&Default::default()));
        let before_view = before.create_view(&Default::default());
        let after_view = after.create_view(&Default::default());
        let (texture, _view) = self.masked_output(&before_view, &after_view, scope, 1, width, height, scale, encoder);
        Ok(texture)
    }

    pub(crate) fn apply_mask_if_needed(
        &self,
        layer: &Layer,
        texture: wgpu::Texture,
        view: wgpu::TextureView,
        width: u32,
        height: u32,
        scale: f32,
        encoder: &mut Option<wgpu::CommandEncoder>,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let Some(mask) = &layer.mask else {
            return Ok((texture, view));
        };
        if std::env::var_os("UDE_CPU_FILTER_ORACLE").is_some() {
            let rgba = self.read_texture_rgba(&texture, width, height)?;
            let processed = effects::apply_mask(rgba, width, height, &Self::scaled_mask(mask, scale))?;
            let image = RgbaImage::from_raw(width, height, processed).ok_or_else(|| {
                UdeError::InvalidDocument("mask output does not match the canvas".to_string())
            })?;
            let encoder = encoder.get_or_insert_with(|| self.device.create_command_encoder(&Default::default()));
            let (new_texture, new_view) = self.stage_rgba(&image, encoder, &mut self.upload_keep.borrow_mut());
            return Ok((new_texture, new_view));
        }
        let encoder = encoder.get_or_insert_with(|| self.device.create_command_encoder(&Default::default()));
        // Reuse the source texture as both inputs; mode 0 multiplies by coverage.
        let view_ref = texture.create_view(&Default::default());
        let (output, output_view) = self.masked_output(&view_ref, &view_ref, mask, 0, width, height, scale, encoder);
        self.effect_textures.borrow_mut().push(texture);
        let _ = view;
        Ok((output, output_view))
    }
}
