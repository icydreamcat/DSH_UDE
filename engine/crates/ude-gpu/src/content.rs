//! 2D/3D content recording methods.

use crate::*;

impl GpuRenderer {
    pub(crate) fn record_group_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        scale: f32,
        base_dir: &Path,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let mut child = doc.clone();
        child.composition.layers = layer.children.clone();
        child.composition.canvas.background = "#00000000".to_string();
        child.composition.filters.clear();
        child.composition.filter_keyframes.clear();
        child.composition.audio = None;
        child.composition.audio_tracks.clear();
        let child_frame = self.render_texture(&child, scale, base_dir)?;
        let source_view = child_frame.view;
        let output = self.record_texture_view_layer(doc, layer, &source_view, width, height, [0.0, 0.0, 1.0, 1.0], encoder, keep)?;
        keep.textures.extend(child_frame.keep.textures);
        keep.buffers.extend(child_frame.keep.buffers);
        keep.bind_groups.extend(child_frame.keep.bind_groups);
        Ok(output)
    }

    pub(crate) fn record_precomp_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        scale: f32,
        base_dir: &Path,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let precomp_id = layer
            .precomp_id
            .as_deref()
            .ok_or_else(|| UdeError::InvalidDocument("precomp layer has no id".to_string()))?;
        let composition = doc.precomps.get(precomp_id).ok_or_else(|| {
            UdeError::InvalidDocument(format!("unknown precomp \"{precomp_id}\""))
        })?;
        if composition.id == doc.composition.id {
            return Err(UdeError::InvalidDocument(
                "precomp cannot reference its own composition".to_string(),
            ));
        }
        let mut child = doc.clone();
        child.composition = composition.clone();
        child.composition.canvas.background = "#00000000".to_string();
        child.composition.audio = None;
        child.composition.audio_tracks.clear();
        let frame = if composition.duration.frames == 0 {
            0
        } else {
            layer.evaluated_frame % composition.duration.frames
        };
        let evaluated = child.evaluate(frame)?;
        let child_frame = self.render_texture(&evaluated, scale, base_dir)?;
        let child_w = evaluated.canvas().width as f32;
        let child_h = evaluated.canvas().height as f32;
        let target_aspect = (layer.w / layer.h.max(0.0001)).max(0.0001);
        let child_aspect = (child_w / child_h.max(0.0001)).max(0.0001);
        let uv_rect = if child_aspect > target_aspect {
            let w = target_aspect / child_aspect;
            [(1.0 - w) * 0.5, 0.0, w, 1.0]
        } else {
            let h = child_aspect / target_aspect;
            [0.0, (1.0 - h) * 0.5, 1.0, h]
        };
        let source_view = child_frame.view;
        let output = self.record_texture_view_layer(doc, layer, &source_view, width, height, uv_rect, encoder, keep)?;
        keep.textures.extend(child_frame.keep.textures);
        keep.buffers.extend(child_frame.keep.buffers);
        keep.bind_groups.extend(child_frame.keep.bind_groups);
        Ok(output)
    }

    pub(crate) fn record_texture_view_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        source_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        uv_rect: [f32; 4],
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let vertices = textured_vertices_uv(doc, layer, uv_rect);
        let bind_group = self.texture_bind_group(source_view);
        let buffer = self.vertex_buffer("ude-group-vertices", &vertices);
        keep.bind_groups.push(bind_group);
        keep.buffers.push(buffer);
        let (texture, view) = self.layer_texture("ude-layer-group", width, height);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-group-pass"),
                color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.texture_pipeline);
            pass.set_bind_group(0, keep.bind_groups.last().expect("group bind group"), &[]);
            pass.set_vertex_buffer(0, keep.buffers.last().expect("group buffer").slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        Ok((texture, view))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_solid_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        width: u32,
        height: u32,
        msaa_view: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let (texture, view) = self.layer_texture("ude-layer-solid", width, height);
        let vertices = solid_vertices(doc, layer, width, height)?;
        if vertices.is_empty() {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-solid-clear"),
                color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            return Ok((texture, view));
        }
        let buffer = self.vertex_buffer("ude-solid-vertices", &vertices);
        keep.buffers.push(buffer);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-solid-pass"),
                color_attachments: &[Some(color_attachment(msaa_view, Some(&view), wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Discard))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.solid_pipeline_msaa);
            pass.set_vertex_buffer(0, keep.buffers.last().expect("solid buffer").slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        Ok((texture, view))
    }

    fn path_cache_key(&self, doc: &Document, layer: &Layer, path: &ude_core::PathSpec) -> u64 {
        let mut key = String::new();
        key.push_str(&format!("{}x{}|{}|{}|{}|{}|{}|{}|{}|{}|", doc.canvas().width, doc.canvas().height,
            layer.x.to_bits(), layer.y.to_bits(), layer.w.to_bits(), layer.h.to_bits(),
            layer.transform.scale_x.to_bits(), layer.transform.scale_y.to_bits(),
            layer.transform.rotation.to_bits(), layer.transform.skew_x.to_bits()));
        if let Ok(bytes) = serde_json::to_vec(path) { key.push_str(&String::from_utf8_lossy(&bytes)); }
        fnv1a(key.as_bytes())
    }

    pub(crate) fn record_path_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        width: u32,
        height: u32,
        msaa_view: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let path = layer.path.as_ref().ok_or_else(|| UdeError::InvalidDocument("path layer has no path".to_string()))?;
        let key = self.path_cache_key(doc, layer, path);
        let vertices = if let Some(cached) = self.path_cache.borrow().get(&key) {
            self.path_cache_hits.set(self.path_cache_hits.get() + 1);
            cached.clone()
        } else {
            let mut built = path_fill_vertices(doc, layer)?;
            built.extend(path_vertices(doc, layer)?);
            self.path_cache.borrow_mut().insert(key, built.clone());
            self.path_cache_order.borrow_mut().push_back(key);
            while self.path_cache_order.borrow().len() > 128 {
                if let Some(old) = self.path_cache_order.borrow_mut().pop_front() {
                    self.path_cache.borrow_mut().remove(&old);
                }
            }
            built
        };
        let (texture, view) = self.layer_texture("ude-layer-path", width, height);
        if vertices.is_empty() {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-path-clear"),
                color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            return Ok((texture, view));
        }
        let buffer = self.vertex_buffer("ude-path-vertices", &vertices);
        keep.buffers.push(buffer);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-path-pass"),
                color_attachments: &[Some(color_attachment(msaa_view, Some(&view), wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Discard))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.solid_pipeline_msaa);
            pass.set_vertex_buffer(0, keep.buffers.last().expect("path buffer").slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        Ok((texture, view))
    }

    pub(crate) fn record_particle_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        scale: f32,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let spec = layer.particle.as_ref().ok_or_else(|| {
            UdeError::InvalidDocument("particle layer has no particle data".to_string())
        })?;
        let (texture, view) = self.layer_texture("ude-layer-particle", width, height);
        let vertices = particle_vertices(layer, spec, scale)?;
        if vertices.is_empty() {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-particle-clear"),
                color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            return Ok((texture, view));
        }
        let buffer = self.vertex_buffer("ude-particle-vertices", &vertices);
        keep.buffers.push(buffer);
        let vertex_index = keep.buffers.len() - 1;
        let fps = parse_fps(&doc.composition.duration.fps);
        let time = layer.evaluated_frame as f32 / fps;
        let uniform = ParticleUniform {
            viewport: [width as f32, height as f32],
            _pad0: [0.0, 0.0],
            rect: [
                layer.x * scale,
                layer.y * scale,
                layer.w * scale,
                layer.h * scale,
            ],
            time: [time, if spec.wrap { 1.0 } else { 0.0 }, 0.0, 0.0],
            xform: [
                layer.transform.scale_x,
                layer.transform.scale_y,
                layer.transform.rotation.to_radians(),
                0.0,
            ],
            anchor: [layer.transform.anchor_x, layer.transform.anchor_y, 0.0, 0.0],
        };
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-particle-uniform"),
            size: std::mem::size_of::<ParticleUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-particle-bind-group"),
            layout: &self.particle_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(uniform_buffer.as_entire_buffer_binding()),
            }],
        });
        keep.buffers.push(uniform_buffer);
        keep.bind_groups.push(bind_group);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-particle-pass"),
                color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.particle_pipeline);
            pass.set_bind_group(0, keep.bind_groups.last().expect("particle bind group"), &[]);
            pass.set_vertex_buffer(0, keep.buffers[vertex_index].slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        Ok((texture, view))
    }

    fn decode_image(&self, image: &ude_core::ImageSpec, target_w: u32, target_h: u32) -> Result<RgbaImage> {
        let decoded = self
            .asset_source
            .borrow()
            .as_ref()
            .ok_or_else(|| UdeError::Gpu("asset source is not prepared".to_string()))?
            .image(&image.src)?;
        Ok(fit_image(&decoded, target_w, target_h, image.fit))
    }

    fn image_cache_key(&self, base_dir: &Path, image: &ude_core::ImageSpec, target_w: u32, target_h: u32) -> Option<u64> {
        if self.asset_custom.get() { return None; }
        let path = base_dir.join(&image.src);
        let metadata = std::fs::metadata(&path).ok()?;
        let modified = metadata.modified().ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let key = format!("{}|{}|{}|{}|{}|{:?}", path.display(), metadata.len(), modified, target_w, target_h, image.fit);
        Some(fnv1a(key.as_bytes()))
    }

    pub(crate) fn record_image_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        scale: f32,
        base_dir: &Path,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let image = layer
            .image
            .as_ref()
            .ok_or_else(|| UdeError::InvalidDocument("image layer has no image".to_string()))?;
        let target_w = ((layer.w * scale).round() as u32).max(1);
        let target_h = ((layer.h * scale).round() as u32).max(1);
        let cache_key = self.image_cache_key(base_dir, image, target_w, target_h);
        let image_view = if let Some(key) = cache_key {
            if let Some((_, view)) = self.image_cache.borrow().get(&key) {
                self.image_cache_hits.set(self.image_cache_hits.get() + 1);
                view.clone()
            } else {
                let decoded = self.decode_image(image, target_w, target_h)?;
                let (texture, view) = self.stage_rgba(&decoded, encoder, &mut self.upload_keep.borrow_mut());
                self.image_cache.borrow_mut().insert(key, (texture, view.clone()));
                self.image_cache_order.borrow_mut().push_back(key);
                while self.image_cache_order.borrow().len() > 64 {
                    if let Some(old) = self.image_cache_order.borrow_mut().pop_front() {
                        self.image_cache.borrow_mut().remove(&old);
                    }
                }
                view
            }
        } else {
            let fitted = self.decode_image(image, target_w, target_h)?;
            let (texture, view) = self.stage_rgba(&fitted, encoder, keep);
            keep.textures.push(texture);
            view
        };
        let vertices = textured_vertices(doc, layer);
        let bind_group = self.texture_bind_group(&image_view);
        let buffer = self.vertex_buffer("ude-texture-vertices", &vertices);
        keep.bind_groups.push(bind_group);
        keep.buffers.push(buffer);

        let (texture, view) = self.layer_texture("ude-layer-image", width, height);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-image-pass"),
                color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.texture_pipeline);
            pass.set_bind_group(0, keep.bind_groups.last().expect("image bind group"), &[]);
            pass.set_vertex_buffer(0, keep.buffers.last().expect("image buffer").slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        Ok((texture, view))
    }

    pub(crate) fn record_scene3d_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        scale: f32,
        base_dir: &Path,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let scene = layer
            .scene3d
            .as_ref()
            .ok_or_else(|| UdeError::InvalidDocument("scene3d layer has no scene".to_string()))?
            .clone();
        if scene.render.mode == "raster" {
            return self.record_scene3d_gpu_layer(doc, layer, &scene, scale, width, height, encoder, keep);
        }
        if matches!(scene.render.mode.as_str(), "raytrace" | "pathtrace" | "gi")
            && scene.render.scope != "selected"
            && scene.objects.len() <= 64
        {
            return self.record_scene3d_gpu_ray_layer(doc, layer, &scene, scale, base_dir, width, height, encoder, keep);
        }
        let target_w = ((layer.w * scale).round() as u32).max(1);
        let target_h = ((layer.h * scale).round() as u32).max(1);
        let (rgba, _stats) =
            ude_scene3d::render_with_stats_at(&scene, target_w, target_h, layer.evaluated_frame);
        let decoded = image::RgbaImage::from_raw(target_w, target_h, rgba).ok_or_else(|| {
            UdeError::InvalidDocument("scene3d render returned an invalid buffer".to_string())
        })?;
        let (image_texture, image_view) = self.stage_rgba(&decoded, encoder, keep);
        let vertices = textured_vertices(doc, layer);
        let bind_group = self.texture_bind_group(&image_view);
        let buffer = self.vertex_buffer("ude-scene3d-vertices", &vertices);
        keep.textures.push(image_texture);
        keep.bind_groups.push(bind_group);
        keep.buffers.push(buffer);

        let (texture, view) = self.layer_texture("ude-layer-scene3d", width, height);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-scene3d-pass"),
                color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.texture_pipeline);
            pass.set_bind_group(0, keep.bind_groups.last().expect("scene3d bind group"), &[]);
            pass.set_vertex_buffer(0, keep.buffers.last().expect("scene3d buffer").slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        Ok((texture, view))
    }

    fn empty_atlas_buffers(&self) -> std::sync::Arc<[wgpu::Buffer; 3]> {
        let zero = [0.0f32; 4];
        let make = |label: &str| {
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: std::mem::size_of_val(&zero) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&zero));
            buffer
        };
        std::sync::Arc::new([
            make("ude-scene3d-ray-albedo"),
            make("ude-scene3d-ray-data"),
            make("ude-scene3d-ray-extra"),
        ])
    }

    fn scene3d_atlas_buffers(
        &self,
        scene: &ude_scene3d::Scene3d,
        base_dir: &Path,
    ) -> (
        u32,
        Option<Vec<Option<ude_scene3d::AtlasObject>>>,
        std::sync::Arc<[wgpu::Buffer; 3]>,
    ) {
        let tile = ude_scene3d::atlas_tile_for_quality(&scene.render.quality);
        let Some(key) = ude_scene3d::scene_atlas_cache_key(scene, tile, base_dir) else {
            return (0, None, self.empty_atlas_buffers());
        };
        if let Some(entry) = self.scene3d_atlas_cache.borrow().get(&key) {
            self.scene3d_atlas_cache_hits
                .set(self.scene3d_atlas_cache_hits.get() + 1);
            return (
                entry.size,
                Some(entry.objects.clone()),
                std::sync::Arc::clone(&entry.buffers),
            );
        }
        let atlas = match ude_scene3d::bake_scene_atlas(scene, tile, base_dir) {
            Ok(atlas) => atlas,
            Err(error) => {
                eprintln!("ude-gpu: material atlas unavailable: {error}");
                return (0, None, self.empty_atlas_buffers());
            }
        };
        if atlas.size == 0 {
            return (0, None, self.empty_atlas_buffers());
        }
        let make = |label: &str, data: &[f32]| {
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (std::mem::size_of::<f32>() * data.len().max(1)) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            if !data.is_empty() {
                self.queue.write_buffer(&buffer, 0, bytemuck::cast_slice(data));
            }
            buffer
        };
        let buffers = std::sync::Arc::new([
            make("ude-scene3d-ray-albedo", &atlas.albedo),
            make("ude-scene3d-ray-data", &atlas.data),
            make("ude-scene3d-ray-extra", &atlas.extra),
        ]);
        let size = atlas.size;
        let objects = atlas.objects;
        let mut cache = self.scene3d_atlas_cache.borrow_mut();
        let mut order = self.scene3d_atlas_cache_order.borrow_mut();
        while cache.len() >= 8 {
            if let Some(oldest) = order.pop_front() {
                cache.remove(&oldest);
            } else {
                break;
            }
        }
        cache.insert(
            key,
            CachedScene3dAtlas {
                size,
                objects: objects.clone(),
                buffers: std::sync::Arc::clone(&buffers),
            },
        );
        order.push_back(key);
        (size, Some(objects), buffers)
    }

    pub(crate) fn record_scene3d_gpu_ray_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        scene: &ude_scene3d::Scene3d,
        scale: f32,
        base_dir: &Path,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let target_w = ((layer.w * scale).round() as u32).max(1);
        let target_h = ((layer.h * scale).round() as u32).max(1);
        let compiled = ude_scene3d::compile(scene, target_w, target_h, layer.evaluated_frame);
        let scene = compiled.scene;
        let tiles = compiled.tiles;
        let bvh = compiled.bvh;
        let (atlas_size, atlas_objects, atlas_buffers) =
            self.scene3d_atlas_buffers(&scene, base_dir);
        let mut uniform = scene3d_ray_uniform(&scene, &tiles, target_w, target_h);
        uniform.counts[1] = atlas_size;
        let current_view_proj = scene3d_uniform(&scene, target_w, target_h).view_proj;
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-scene3d-ray-uniform"),
            size: std::mem::size_of::<Scene3dRayUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));

        let mut objects = scene3d_ray_objects(&scene, atlas_objects.as_deref());
        if objects.is_empty() {
            objects.push(Scene3dRayObject {
                kind: [0; 4],
                position: [0.0; 4],
                rotation: [0.0; 4],
                size: [1.0, 0.0, 1.0, 0.0],
                color: [0.0, 0.0, 0.0, 0.0],
                material: [0.0; 4],
                atlas: [0.0; 4],
            });
        }
        let object_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-scene3d-ray-objects"),
            size: (std::mem::size_of::<Scene3dRayObject>() * objects.len()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&object_buffer, 0, bytemuck::cast_slice(&objects));
        let mut bvh = if scene.objects.len() > 8 {
            bvh
        } else {
            Vec::new()
        };
        if bvh.is_empty() {
            bvh.push(ude_scene3d::BvhNode {
                bounds_min: [0.0; 4],
                bounds_max: [0.0; 4],
                meta: [u32::MAX, u32::MAX, 0, 0],
            });
        }
        let bvh_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-scene3d-ray-bvh"),
            size: (std::mem::size_of::<ude_scene3d::BvhNode>() * bvh.len()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&bvh_buffer, 0, bytemuck::cast_slice(&bvh));
        let tile_samples = tiles.samples.clone();
        let tile_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-scene3d-ray-tiles"),
            size: (std::mem::size_of::<u32>() * tile_samples.len().max(1)) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&tile_buffer, 0, bytemuck::cast_slice(&tile_samples));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-scene3d-ray-bind-group"),
            layout: &self.scene3d_ray_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(
                        uniform_buffer.as_entire_buffer_binding(),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Buffer(
                        object_buffer.as_entire_buffer_binding(),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(bvh_buffer.as_entire_buffer_binding()),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Buffer(tile_buffer.as_entire_buffer_binding()),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Buffer(
                        atlas_buffers[0].as_entire_buffer_binding(),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Buffer(
                        atlas_buffers[1].as_entire_buffer_binding(),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::Buffer(
                        atlas_buffers[2].as_entire_buffer_binding(),
                    ),
                },
            ],
        });

        let scene_texture = self.tracked_texture(&wgpu::TextureDescriptor {
            label: Some("ude-scene3d-ray-color"),
            size: wgpu::Extent3d {
                width: target_w,
                height: target_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: WORKING_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let scene_view = scene_texture.create_view(&Default::default());
        let world_texture = self.tracked_texture(&wgpu::TextureDescriptor {
            label: Some("ude-scene3d-ray-world"),
            size: wgpu::Extent3d {
                width: target_w,
                height: target_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let world_view = world_texture.create_view(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-scene3d-ray-pass"),
                color_attachments: &[
                    Some(color_attachment(&scene_view, None, wgpu::LoadOp::Clear(wgpu::Color::BLACK), wgpu::StoreOp::Store)),
                    Some(color_attachment(&world_view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store)),
                ],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let ray_pipeline = if scene.objects.len() > 8 {
                &self.scene3d_ray_pipeline
            } else {
                &self.scene3d_ray_pipeline_linear
            };
            pass.set_pipeline(ray_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        keep.bind_groups.push(bind_group);
        keep.buffers.push(uniform_buffer);
        keep.buffers.push(object_buffer);
        keep.buffers.push(bvh_buffer);
        keep.buffers.push(tile_buffer);
        keep.buffers.extend(atlas_buffers.iter().cloned());

        let mut denoise_texture: Option<wgpu::Texture> = None;
        let mut denoise_view: Option<wgpu::TextureView> = None;
        if scene.render.mode == "pathtrace" || scene.render.mode == "gi" {
            let texture = self.tracked_texture(&wgpu::TextureDescriptor {
                label: Some("ude-scene3d-denoise-color"),
                size: wgpu::Extent3d {
                    width: target_w,
                    height: target_h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: WORKING_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let bind_group = self.texture_bind_group(&scene_view);
                {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ude-scene3d-denoise-pass"),
                    color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::BLACK), wgpu::StoreOp::Store))],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.scene3d_denoise_pipeline);
                pass.set_bind_group(0, &bind_group, &[]);
                pass.draw(0..3, 0..1);
            }
            keep.bind_groups.push(bind_group);
                denoise_texture = Some(texture);
            denoise_view = Some(view);
        }
        let pathtrace = scene.render.mode == "pathtrace" || scene.render.mode == "gi";
        let history = if pathtrace {
            self.scene3d_history.borrow_mut().remove(&layer.id)
        } else {
            None
        };
        let mut temporal_texture: Option<wgpu::Texture> = None;
        let mut temporal_view: Option<wgpu::TextureView> = None;
        if let Some(history) = history {
            if history.width == target_w && history.height == target_h {
                let current_source = denoise_view.as_ref().unwrap_or(&scene_view);
                let texture = self.tracked_texture(&wgpu::TextureDescriptor {
                    label: Some("ude-scene3d-temporal-color"),
                    size: wgpu::Extent3d {
                        width: target_w,
                        height: target_h,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: WORKING_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let view = texture.create_view(&Default::default());
                let temporal_uniform = Scene3dTemporalUniform {
                    previous_view_proj: history.view_proj,
                };
                let temporal_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("ude-scene3d-temporal-uniform"),
                    size: std::mem::size_of::<Scene3dTemporalUniform>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.queue
                    .write_buffer(&temporal_buffer, 0, bytemuck::bytes_of(&temporal_uniform));
                let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("ude-scene3d-temporal-bind-group"),
                    layout: &self.scene3d_temporal_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(current_source),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(&world_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::TextureView(&history.view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 4,
                            resource: wgpu::BindingResource::Buffer(
                                temporal_buffer.as_entire_buffer_binding(),
                            ),
                        },
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: wgpu::BindingResource::TextureView(&history.world_view),
                        },
                    ],
                });
                        {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("ude-scene3d-temporal-pass"),
                        color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::BLACK), wgpu::StoreOp::Store))],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    pass.set_pipeline(&self.scene3d_temporal_pipeline);
                    pass.set_bind_group(0, &bind_group, &[]);
                    pass.draw(0..3, 0..1);
                }
                keep.bind_groups.push(bind_group);
                keep.buffers.push(temporal_buffer);
                        temporal_texture = Some(texture);
                temporal_view = Some(view);
            }
        }
        let source_view = temporal_view
            .as_ref()
            .or(denoise_view.as_ref())
            .unwrap_or(&scene_view);
        let vertices = textured_vertices(doc, layer);
        let source_bind_group = self.texture_bind_group(source_view);
        let composite_buffer = self.vertex_buffer("ude-scene3d-ray-composite", &vertices);
        let (texture, view) = self.layer_texture("ude-layer-scene3d-ray", width, height);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-scene3d-ray-composite-pass"),
                color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.texture_pipeline);
            pass.set_bind_group(0, &source_bind_group, &[]);
            pass.set_vertex_buffer(0, composite_buffer.slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        keep.bind_groups.push(source_bind_group);
        keep.buffers.push(composite_buffer);
        let mut world_texture = Some(world_texture);
        let mut world_view = Some(world_view);
        let mut stored_history = false;
        if pathtrace {
            if let (Some(t), Some(v)) = (temporal_texture.take(), temporal_view.take()) {
                self.scene3d_history.borrow_mut().insert(
                    layer.id.clone(),
                    Scene3dHistory {
                        _texture: t,
                        view: v,
                        _world_texture: world_texture.take().expect("world texture"),
                        world_view: world_view.take().expect("world view"),
                        view_proj: current_view_proj,
                        width: target_w,
                        height: target_h,
                    },
                );
                stored_history = true;
            } else if let (Some(t), Some(v)) = (denoise_texture.take(), denoise_view.take()) {
                self.scene3d_history.borrow_mut().insert(
                    layer.id.clone(),
                    Scene3dHistory {
                        _texture: t,
                        view: v,
                        _world_texture: world_texture.take().expect("world texture"),
                        world_view: world_view.take().expect("world view"),
                        view_proj: current_view_proj,
                        width: target_w,
                        height: target_h,
                    },
                );
                stored_history = true;
            }
        }
        keep.textures.push(scene_texture);
        if !stored_history {
            if let Some(world) = world_texture.take() {
                keep.textures.push(world);
            }
        }
        if temporal_view.is_some() {
            if let Some(denoise) = denoise_texture.take() {
                keep.textures.push(denoise);
            }
        }
        Ok((texture, view))
    }

    pub(crate) fn record_scene3d_gpu_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        scene: &ude_scene3d::Scene3d,
        scale: f32,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let target_w = ((layer.w * scale).round() as u32).max(1);
        let target_h = ((layer.h * scale).round() as u32).max(1);
        let compiled = ude_scene3d::compile(scene, target_w, target_h, layer.evaluated_frame);
        let scene = compiled.scene;
        let vertices = compiled.mesh;
        let uniform = scene3d_uniform(&scene, target_w, target_h);
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-scene3d-uniform"),
            size: std::mem::size_of::<Scene3dUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-scene3d-bind-group"),
            layout: &self.scene3d_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(uniform_buffer.as_entire_buffer_binding()),
            }],
        });
        let gpu_vertices: Vec<Scene3dVertex> = vertices
            .iter()
            .map(|vertex| Scene3dVertex {
                position: vertex.position,
                normal: vertex.normal,
                color: [
                    srgb_to_linear(vertex.color[0]),
                    srgb_to_linear(vertex.color[1]),
                    srgb_to_linear(vertex.color[2]),
                ],
            })
            .collect();
        let vertex_buffer = self.vertex_buffer("ude-scene3d-vertices", &gpu_vertices);
        keep.buffers.push(uniform_buffer);
        keep.bind_groups.push(bind_group);
        keep.buffers.push(vertex_buffer);
        let scene_texture = self.tracked_texture(&wgpu::TextureDescriptor {
            label: Some("ude-scene3d-color"),
            size: wgpu::Extent3d {
                width: target_w,
                height: target_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: WORKING_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let scene_view = scene_texture.create_view(&Default::default());
        let msaa_texture = self.tracked_texture(&wgpu::TextureDescriptor {
            label: Some("ude-scene3d-msaa"),
            size: wgpu::Extent3d {
                width: target_w,
                height: target_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 4,
            dimension: wgpu::TextureDimension::D2,
            format: WORKING_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let msaa_view = msaa_texture.create_view(&Default::default());
        let depth_texture = self.tracked_texture(&wgpu::TextureDescriptor {
            label: Some("ude-scene3d-depth"),
            size: wgpu::Extent3d {
                width: target_w,
                height: target_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 4,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth_texture.create_view(&Default::default());
        keep.textures.push(msaa_texture);
        keep.textures.push(depth_texture);
        let background = scene3d_clear_color(&scene.background);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-scene3d-gpu-pass"),
                color_attachments: &[Some(color_attachment(&msaa_view, Some(&scene_view), wgpu::LoadOp::Clear(background), wgpu::StoreOp::Store))],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.scene3d_pipeline_msaa);
            pass.set_bind_group(0, keep.bind_groups.last().expect("scene3d bind group"), &[]);
            pass.set_vertex_buffer(0, keep.buffers.last().expect("scene3d vertices").slice(..));
            pass.draw(0..gpu_vertices.len() as u32, 0..1);
        }
        keep.textures.push(scene_texture);

        let vertices = textured_vertices(doc, layer);
        let source_bind_group = self.texture_bind_group(&scene_view);
        let composite_buffer = self.vertex_buffer("ude-scene3d-composite", &vertices);
        keep.bind_groups.push(source_bind_group);
        keep.buffers.push(composite_buffer);
        let (texture, view) = self.layer_texture("ude-layer-scene3d", width, height);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-scene3d-composite-pass"),
                color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.texture_pipeline);
            pass.set_bind_group(0, keep.bind_groups.last().expect("scene3d composite bind group"), &[]);
            pass.set_vertex_buffer(0, keep.buffers.last().expect("scene3d composite vertices").slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        Ok((texture, view))
    }

    pub(crate) fn record_video_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        scale: f32,
        _base_dir: &Path,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let video = layer
            .video
            .as_ref()
            .ok_or_else(|| UdeError::InvalidDocument("video layer has no video".to_string()))?;
        let fps_text = video
            .fps
            .clone()
            .unwrap_or_else(|| doc.composition.duration.fps.clone());
        let source_frame = layer.evaluated_frame.saturating_add(video.start_frame);
        let decoded = self
            .asset_source
            .borrow()
            .as_ref()
            .ok_or_else(|| UdeError::Gpu("asset source is not prepared".to_string()))?
            .video_frame(&video.src, source_frame, &fps_text)?;
        let target_w = ((layer.w * scale).round() as u32).max(1);
        let target_h = ((layer.h * scale).round() as u32).max(1);
        let fitted = fit_image(&decoded, target_w, target_h, video.fit);
        let (image_texture, image_view) = self.stage_rgba(&fitted, encoder, keep);
        let vertices = textured_vertices(doc, layer);
        let bind_group = self.texture_bind_group(&image_view);
        let buffer = self.vertex_buffer("ude-video-vertices", &vertices);
        keep.textures.push(image_texture);
        keep.bind_groups.push(bind_group);
        keep.buffers.push(buffer);

        let (texture, view) = self.layer_texture("ude-layer-video", width, height);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-video-pass"),
                color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.texture_pipeline);
            pass.set_bind_group(0, keep.bind_groups.last().expect("video bind group"), &[]);
            pass.set_vertex_buffer(0, keep.buffers.last().expect("video buffer").slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        Ok((texture, view))
    }

    pub(crate) fn record_text_layer(
        &self,
        doc: &Document,
        layer: &Layer,
        scale: f32,
        width: u32,
        height: u32,
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> Result<(wgpu::Texture, wgpu::TextureView)> {
        let spec = layer
            .text
            .as_ref()
            .ok_or_else(|| UdeError::InvalidDocument("text layer has no text".to_string()))?;
        let target_w = ((layer.w * scale).round() as u32).max(1);
        let target_h = ((layer.h * scale).round() as u32).max(1);

        let mut engine_ref = self.text_engine.borrow_mut();
        let engine = engine_ref.get_or_insert_with(TextEngine::new);
        let text_image = text::render_text(engine, spec, target_w, target_h, scale)?;
        drop(engine_ref);

        let (image_texture, image_view) = self.stage_rgba(&text_image, encoder, keep);
        let vertices = textured_vertices(doc, layer);
        let bind_group = self.texture_bind_group(&image_view);
        let buffer = self.vertex_buffer("ude-text-vertices", &vertices);
        keep.textures.push(image_texture);
        keep.bind_groups.push(bind_group);
        keep.buffers.push(buffer);

        let (texture, view) = self.layer_texture("ude-layer-text", width, height);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ude-text-pass"),
                color_attachments: &[Some(color_attachment(&view, None, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), wgpu::StoreOp::Store))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.texture_pipeline);
            pass.set_bind_group(0, keep.bind_groups.last().expect("text bind group"), &[]);
            pass.set_vertex_buffer(0, keep.buffers.last().expect("text buffer").slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        Ok((texture, view))
    }
}
