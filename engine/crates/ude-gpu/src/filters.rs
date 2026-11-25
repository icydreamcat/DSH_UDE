//! Canvas filter GPU/CPU recording methods.

use crate::*;

impl GpuRenderer {
    pub(crate) fn apply_glass_filter(
        &self,
        source: &wgpu::Texture,
        entry: &FilterEntry,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Option<wgpu::Texture>> {
        let CanvasFilter::Glass {
            blur,
            tint,
            fill,
            reflection,
        } = entry.filter()
        else {
            return Ok(None);
        };
        let (scope, corner_radius) = match entry.scope() {
            None => ([0.0, 0.0, 1.0, 1.0], 0.0),
            Some(MaskSpec::Rect {
                x,
                y,
                w,
                h,
                corner_radius,
                ..
            }) => (
                [
                    (*x / width as f32).clamp(0.0, 1.0),
                    (*y / height as f32).clamp(0.0, 1.0),
                    (*w / width as f32).clamp(0.0, 1.0),
                    (*h / height as f32).clamp(0.0, 1.0),
                ],
                *corner_radius,
            ),
            Some(_) => return Ok(None),
        };
        let tint = parse_hex(tint)?;
        let source_view = source.create_view(&Default::default());
        let output = self.attachment_texture("ude-glass-output", width, height);
        let output_view = output.create_view(&Default::default());
        let uniform = GlassUniform {
            size: [width as f32, height as f32],
            pad: [0.0, 0.0],
            params: [*blur, *fill, *reflection, 0.0],
            tint: [
                tint[0] as f32 / 255.0,
                tint[1] as f32 / 255.0,
                tint[2] as f32 / 255.0,
                *fill,
            ],
            scope,
            extra: [0.0, corner_radius, 0.0, 0.0],
        };
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-glass-uniform"),
            size: std::mem::size_of::<GlassUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-glass-bind-group"),
            layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&source_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(
                        uniform_buffer.as_entire_buffer_binding(),
                    ),
                },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-glass-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.glass_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        Ok(Some(output))
    }

    pub(crate) fn apply_posterize_filter(
        &self,
        source: &wgpu::Texture,
        entry: &FilterEntry,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Option<wgpu::Texture>> {
        let CanvasFilter::Posterize { levels } = entry.filter() else {
            return Ok(None);
        };
        let output = self.attachment_texture("ude-posterize-output", width, height);
        let output_view = output.create_view(&Default::default());
        let source_view = source.create_view(&Default::default());
        let uniform = PosterizeUniform { levels: *levels as f32, pad: [0.0; 3] };
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-posterize-uniform"),
            size: std::mem::size_of::<PosterizeUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-posterize-bind-group"),
            layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-posterize-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.posterize_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        Ok(Some(output))
    }

    pub(crate) fn apply_levels_filter(
        &self,
        source: &wgpu::Texture,
        entry: &FilterEntry,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Option<wgpu::Texture>> {
        let CanvasFilter::Levels { black, white, gamma } = entry.filter() else {
            return Ok(None);
        };
        let output = self.attachment_texture("ude-levels-output", width, height);
        let output_view = output.create_view(&Default::default());
        let source_view = source.create_view(&Default::default());
        let uniform = LevelsUniform { black: *black, white: *white, gamma: *gamma, pad: 0.0 };
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-levels-uniform"),
            size: std::mem::size_of::<LevelsUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-levels-bind-group"),
            layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-levels-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.levels_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        Ok(Some(output))
    }

    pub(crate) fn apply_hue_filter(
        &self,
        source: &wgpu::Texture,
        entry: &FilterEntry,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Option<wgpu::Texture>> {
        let CanvasFilter::HueSaturation { hue, saturation, lightness } = entry.filter() else {
            return Ok(None);
        };
        let output = self.attachment_texture("ude-hue-output", width, height);
        let output_view = output.create_view(&Default::default());
        let source_view = source.create_view(&Default::default());
        let uniform = HueUniform { hue: *hue, saturation: *saturation, lightness: *lightness, pad: 0.0 };
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-hue-uniform"),
            size: std::mem::size_of::<HueUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-hue-bind-group"),
            layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-hue-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.hue_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        Ok(Some(output))
    }

    pub(crate) fn apply_vignette_filter(
        &self,
        source: &wgpu::Texture,
        entry: &FilterEntry,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Option<wgpu::Texture>> {
        let CanvasFilter::Vignette { amount, radius } = entry.filter() else { return Ok(None); };
        let output = self.attachment_texture("ude-vignette-output", width, height);
        let output_view = output.create_view(&Default::default());
        let source_view = source.create_view(&Default::default());
        let uniform = VignetteUniform { amount: *amount, radius: *radius, width: width as f32, height: height as f32 };
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-vignette-uniform"), size: std::mem::size_of::<VignetteUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-vignette-bind-group"), layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-vignette-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view, resolve_target: None, depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.vignette_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        Ok(Some(output))
    }

    pub(crate) fn apply_duotone_filter(
        &self,
        source: &wgpu::Texture,
        entry: &FilterEntry,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Option<wgpu::Texture>> {
        let CanvasFilter::Duotone { shadows, midtones, highlights, strength } = entry.filter() else { return Ok(None); };
        let lo = parse_hex(shadows)?; let mid = parse_hex(midtones)?; let hi = parse_hex(highlights)?;
        let c = |p: [u8;4]| [p[0] as f32/255.0, p[1] as f32/255.0, p[2] as f32/255.0, 1.0];
        let uniform = DuotoneUniform { shadows: c(lo), midtones: c(mid), highlights: c(hi), params: [*strength,0.0,0.0,0.0] };
        let output = self.attachment_texture("ude-duotone-output", width, height);
        let output_view = output.create_view(&Default::default());
        let source_view = source.create_view(&Default::default());
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-duotone-uniform"), size: std::mem::size_of::<DuotoneUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-duotone-bind-group"), layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-duotone-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view, resolve_target: None, depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.duotone_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        Ok(Some(output))
    }

    pub(crate) fn apply_curves_filter(
        &self,
        source: &wgpu::Texture,
        entry: &FilterEntry,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Option<wgpu::Texture>> {
        let CanvasFilter::Curves { points } = entry.filter() else { return Ok(None); };
        let mut sorted = points.clone();
        sorted.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut table = [[0.0f32; 4]; 16];
        let count = sorted.len().min(16);
        for (i, p) in sorted.iter().take(count).enumerate() {
            table[i] = [p[0], p[1], 0.0, 0.0];
        }
        let uniform = CurvesUniform { count: count as f32, pad: [0.0; 3], points: table };
        let output = self.attachment_texture("ude-curves-output", width, height);
        let output_view = output.create_view(&Default::default());
        let source_view = source.create_view(&Default::default());
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-curves-uniform"), size: std::mem::size_of::<CurvesUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-curves-bind-group"), layout: &self.glass_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&source_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-curves-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view, resolve_target: None, depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.curves_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        Ok(Some(output))
    }

    pub(crate) fn record_blur_filter(
        &self,
        source: &wgpu::Texture,
        entry: &FilterEntry,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Option<(wgpu::Texture, Vec<wgpu::Texture>)>> {
        let CanvasFilter::Blur { radius } = entry.filter() else { return Ok(None); };
        if *radius < 0.5 { return Ok(None); }
        let third = ((*radius / 3.0).round() as u32).max(1);
        let mut current = source.create_view(&Default::default());
        let mut textures = Vec::new();
        for iteration in 0..3 {
            for dir in 0..2 {
                let output = self.attachment_texture("ude-blur-output", width, height);
                let output_view = output.create_view(&Default::default());
                let uniform = BlurUniform { dir: dir as f32, radius: third as f32, width: width as f32, height: height as f32 };
                let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("ude-blur-uniform"), size: std::mem::size_of::<BlurUniform>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
                });
                self.queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
                let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("ude-blur-bind-group"), layout: &self.glass_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&current) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                        wgpu::BindGroupEntry { binding: 2, resource: uniform_buffer.as_entire_binding() },
                    ],
                });
                        {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("ude-blur-pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &output_view, resolve_target: None, depth_slice: None,
                            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                        })],
                        depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
                    });
                    pass.set_pipeline(&self.blur_pipeline);
                    pass.set_bind_group(0, &bind_group, &[]);
                    pass.draw(0..3, 0..1);
                }
                        textures.push(output);
                current = textures.last().unwrap().create_view(&Default::default());
                let _ = iteration;
            }
        }
        let final_texture = textures.pop().expect("blur output");
        Ok(Some((final_texture, textures)))
    }
}
