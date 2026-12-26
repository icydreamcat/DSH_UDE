//! M2 GPU renderer: per-layer textures, 16 blend modes, rect/ellipse/image/text content.

mod effects;
use crate::frame_graph::{FrameExecutor, FrameGraph, FramePassKind, PassBackend};
use std::collections::HashMap;

/// One color attachment with the shared wgpu 30 defaults already applied.
pub(crate) fn color_attachment<'a>(
    view: &'a wgpu::TextureView,
    resolve_target: Option<&'a wgpu::TextureView>,
    load: wgpu::LoadOp<wgpu::Color>,
    store: wgpu::StoreOp,
) -> wgpu::RenderPassColorAttachment<'a> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target,
        ops: wgpu::Operations { load, store },
    }
}

enum FrameOutput {
    Image(RenderOutput),
    Texture(FrameTexture),
}

struct FrameTexture {
    view: wgpu::TextureView,
    keep: FrameKeep,
}

#[derive(Default)]
struct FrameKeep {
    textures: Vec<wgpu::Texture>,
    buffers: Vec<wgpu::Buffer>,
    bind_groups: Vec<wgpu::BindGroup>,
}

struct LayerTargetState {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
    rect: [f32; 4],
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TextureKey {
    width: u32,
    height: u32,
    depth: u32,
    sample_count: u32,
    format: wgpu::TextureFormat,
    usage: u32,
}

impl TextureKey {
    fn from_descriptor(descriptor: &wgpu::TextureDescriptor<'_>) -> Self {
        Self {
            width: descriptor.size.width,
            height: descriptor.size.height,
            depth: descriptor.size.depth_or_array_layers,
            sample_count: descriptor.sample_count,
            format: descriptor.format,
            usage: descriptor.usage.bits(),
        }
    }

    fn from_texture(texture: &wgpu::Texture) -> Self {
        Self {
            width: texture.width(),
            height: texture.height(),
            depth: texture.depth_or_array_layers(),
            sample_count: texture.sample_count(),
            format: texture.format(),
            usage: texture.usage().bits(),
        }
    }

    fn bytes(self) -> u64 {
        let bpp = match self.format {
            wgpu::TextureFormat::Rgba32Float => 16u64,
            wgpu::TextureFormat::Depth32Float => 4u64,
            _ => 4u64,
        };
        self.width as u64
            * self.height as u64
            * self.depth as u64
            * self.sample_count as u64
            * bpp
    }
}

const TEXTURE_POOL_BYTES: u64 = 1024 * 1024 * 1024;

mod assets;
mod content;
mod device;
mod effects_impl;
mod frame;
mod filters;
mod extension;
mod fonts;
pub mod frame_graph;
pub use assets::{AssetSource, RgbaImage, WorkspaceAssets};
pub use extension::{ExtensionContext, FrameExtension};
mod text;

pub use fonts::{
    FontFace, FontFamily, FontSummary, has_font_family, system_font_families, system_font_summary,
};

use std::cell::{Cell, RefCell};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use image::imageops::{self, FilterType};
use serde::Serialize;

/// 2D working format: sRGB-encoded values in a non-sRGB texture, so shaders
/// and blend formulas operate on gamma-encoded colour explicitly.
pub const WORKING_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Explicit runtime choices passed from the engine boundary.
///
/// `None` means "use the process environment fallback" for compatibility.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuntimeConfig {
    pub cpu_cores: Option<usize>,
    pub gpu_mode: Option<String>,
    pub gpu_memory_mb: Option<u64>,
}

use ude_core::{
    CanvasFilter, Document, FilterEntry, ImageFit, Layer, LayerKind, MAX_CANVAS, MaskSpec,
    ParticleSpec, Result, UdeError, hex_to_srgb_rgba, parse_hex,
};

use text::TextEngine;

/// Measure per-character advance widths against the OS font database.
pub fn measure_text_advances(font: &str, size: f32, weight: u16, text: &str) -> Vec<f32> {
    text::measure_advances(font, size, weight, text)
}

const SOLID_SHADER: &str = include_str!("rect.wgsl");
const TEXTURE_SHADER: &str = include_str!("texture.wgsl");
const SCENE3D_SHADER: &str = concat!(
    include_str!("scene3d_tonemap.wgsl"),
    include_str!("scene3d.wgsl")
);
const SCENE3D_RAY_SHADER: &str = concat!(
    include_str!("scene3d_tonemap.wgsl"),
    include_str!("scene3d_common.wgsl"),
    include_str!("scene3d_ray.wgsl")
);
const SCENE3D_RAY_LINEAR_SHADER: &str = concat!(
    include_str!("scene3d_tonemap.wgsl"),
    include_str!("scene3d_common.wgsl"),
    include_str!("scene3d_ray_linear.wgsl")
);
const SCENE3D_DENOISE_SHADER: &str = include_str!("scene3d_denoise.wgsl");
const SCENE3D_TEMPORAL_SHADER: &str = include_str!("scene3d_temporal.wgsl");
const BLEND_SHADER: &str = include_str!("blend.wgsl");
const MASK_SHADER: &str = include_str!("mask.wgsl");
const PARTICLE_SHADER: &str = include_str!("particle.wgsl");
const GLASS_SHADER: &str = include_str!("glass.wgsl");
const POSTERIZE_SHADER: &str = include_str!("posterize.wgsl");
const LEVELS_SHADER: &str = include_str!("levels.wgsl");
const HUE_SHADER: &str = include_str!("hue_saturation.wgsl");
const VIGNETTE_SHADER: &str = include_str!("vignette.wgsl");
const DUOTONE_SHADER: &str = include_str!("duotone.wgsl");
const CURVES_SHADER: &str = include_str!("curves.wgsl");
const BLUR_SHADER: &str = include_str!("blur.wgsl");
const COLOR_OVERLAY_SHADER: &str = include_str!("color_overlay.wgsl");
const STROKE_SHADER: &str = include_str!("stroke.wgsl");
const DROP_SHADOW_SHADER: &str = include_str!("drop_shadow.wgsl");
const GRADIENT_OVERLAY_SHADER: &str = include_str!("gradient_overlay.wgsl");
const SHADOW_ONLY_SHADER: &str = include_str!("shadow_only.wgsl");
const SHADOW_OVER_SHADER: &str = include_str!("shadow_over.wgsl");
const INNER_ONLY_SHADER: &str = include_str!("inner_only.wgsl");
const INNER_OVER_SHADER: &str = include_str!("inner_over.wgsl");

/// A rendered RGBA8 frame plus the facts a caller can check.
#[derive(Debug, Clone)]
pub struct RenderOutput {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub report: RenderReport,
}

/// A single rendered layer cropped to its non-transparent bounds.
#[derive(Debug, Clone)]
pub struct LayerRender {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// What the renderer actually did. This is a report, not a gate.
#[derive(Debug, Clone, Serialize)]
pub struct RenderReport {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub layer_count: usize,
    pub visible_layer_count: usize,
    pub filter_count: usize,
    pub renderer: String,
    pub elapsed_ms: u128,
    pub submit_count: u32,
    pub texture_count: u32,
    pub texture_bytes: u64,
    pub peak_texture_bytes: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SolidVertex {
    position: [f32; 2],
    color: [f32; 4],
}

impl SolidVertex {
    fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 2] =
            wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRS,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Scene3dVertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
}

impl Scene3dVertex {
    fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 3] =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRS,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Scene3dUniform {
    view_proj: [f32; 16],
    light: [f32; 4],
    light_color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Scene3dRayUniform {
    camera_position: [f32; 4],
    camera_right: [f32; 4],
    camera_up: [f32; 4],
    camera_forward: [f32; 4],
    params: [f32; 4],
    background: [f32; 4],
    light: [f32; 4],
    light_color: [f32; 4],
    light_params: [f32; 4],
    tile: [u32; 4],
    counts: [u32; 4],
    env_sky: [f32; 4],
    env_horizon: [f32; 4],
    env_ground: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Scene3dRayObject {
    kind: [u32; 4],
    position: [f32; 4],
    rotation: [f32; 4],
    size: [f32; 4],
    color: [f32; 4],
    material: [f32; 4],
    atlas: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Scene3dTemporalUniform {
    previous_view_proj: [f32; 16],
}

struct Scene3dHistory {
    // Kept alive for the lifetime of the cached history views.
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    _world_texture: wgpu::Texture,
    world_view: wgpu::TextureView,
    view_proj: [f32; 16],
    width: u32,
    height: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TextureVertex {
    position: [f32; 2],
    uv: [f32; 2],
}

impl TextureVertex {
    fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 2] =
            wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRS,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlendUniform {
    mode: u32,
    opacity: f32,
    pad: [u32; 2],
    rect: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaskUniform {
    mode: u32,
    shape: u32,
    invert: u32,
    pad0: u32,
    opacity: f32,
    feather: f32,
    radius: f32,
    pad1: f32,
    rect: [f32; 4],
    size: [f32; 2],
    pad2: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlassUniform {
    size: [f32; 2],
    pad: [f32; 2],
    params: [f32; 4],
    tint: [f32; 4],
    scope: [f32; 4],
    extra: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PosterizeUniform {
    levels: f32,
    pad: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LevelsUniform {
    black: f32,
    white: f32,
    gamma: f32,
    pad: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct HueUniform {
    hue: f32,
    saturation: f32,
    lightness: f32,
    pad: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct VignetteUniform { amount: f32, radius: f32, width: f32, height: f32 }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DuotoneUniform {
    shadows: [f32; 4],
    midtones: [f32; 4],
    highlights: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CurvesUniform {
    count: f32,
    pad: [f32; 3],
    points: [[f32; 4]; 16],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlurUniform { dir: f32, radius: f32, width: f32, height: f32 }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ColorOverlayUniform { color: [f32; 4], params: [f32; 4] }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct StrokeUniform { color: [f32; 4], params: [f32; 4] }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DropShadowUniform { color: [f32; 4], params: [f32; 4] }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GradientOverlayUniform {
    stops: [[f32; 4]; 16],
    params: [f32; 4],
    extra: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ParticleVertex {
    center: [f32; 2],
    velocity: [f32; 2],
    size: f32,
    corner: [f32; 2],
    color: [f32; 4],
    phase: f32,
    jitter: f32,
}

impl ParticleVertex {
    fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
            0 => Float32x2,
            1 => Float32x2,
            2 => Float32,
            3 => Float32x2,
            4 => Float32x4,
            5 => Float32,
            6 => Float32
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRS,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ParticleUniform {
    viewport: [f32; 2],
    _pad0: [f32; 2],
    rect: [f32; 4],
    time: [f32; 4],
    xform: [f32; 4],
    anchor: [f32; 4],
}

/// A headless wgpu renderer.
pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    info: wgpu::AdapterInfo,
    solid_pipeline_msaa: wgpu::RenderPipeline,
    texture_pipeline: wgpu::RenderPipeline,
    blend_pipeline: wgpu::RenderPipeline,
    mask_layout: wgpu::BindGroupLayout,
    mask_pipeline: wgpu::RenderPipeline,
    glass_pipeline: wgpu::RenderPipeline,
    posterize_pipeline: wgpu::RenderPipeline,
    levels_pipeline: wgpu::RenderPipeline,
    hue_pipeline: wgpu::RenderPipeline,
    vignette_pipeline: wgpu::RenderPipeline,
    duotone_pipeline: wgpu::RenderPipeline,
    curves_pipeline: wgpu::RenderPipeline,
    blur_pipeline: wgpu::RenderPipeline,
    color_overlay_pipeline: wgpu::RenderPipeline,
    stroke_pipeline: wgpu::RenderPipeline,
    drop_shadow_pipeline: wgpu::RenderPipeline,
    gradient_overlay_pipeline: wgpu::RenderPipeline,
    shadow_only_pipeline: wgpu::RenderPipeline,
    shadow_over_pipeline: wgpu::RenderPipeline,
    inner_only_pipeline: wgpu::RenderPipeline,
    inner_over_pipeline: wgpu::RenderPipeline,
    particle_pipeline: wgpu::RenderPipeline,
    particle_layout: wgpu::BindGroupLayout,
    scene3d_pipeline_msaa: wgpu::RenderPipeline,
    scene3d_layout: wgpu::BindGroupLayout,
    scene3d_ray_pipeline: wgpu::RenderPipeline,
    scene3d_ray_pipeline_linear: wgpu::RenderPipeline,
    scene3d_ray_layout: wgpu::BindGroupLayout,
    scene3d_denoise_pipeline: wgpu::RenderPipeline,
    scene3d_temporal_pipeline: wgpu::RenderPipeline,
    scene3d_temporal_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    blend_layout: wgpu::BindGroupLayout,
    glass_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    text_engine: RefCell<Option<TextEngine>>,
    scene3d_history: RefCell<std::collections::HashMap<String, Scene3dHistory>>,
    executor: FrameExecutor,
    effect_textures: RefCell<Vec<wgpu::Texture>>,
    texture_count: Cell<u32>,
    texture_bytes: Cell<u64>,
    upload_keep: RefCell<FrameKeep>,
    staging_buffers: RefCell<Vec<wgpu::Buffer>>,
    extensions: RefCell<Vec<Box<dyn FrameExtension>>>,
    asset_source: RefCell<Option<Box<dyn AssetSource>>>,
    asset_custom: Cell<bool>,
    texture_pool: RefCell<Vec<(TextureKey, wgpu::Texture)>>,
    texture_pool_bytes: Cell<u64>,
    chunk_texture_bytes: Cell<u64>,
    peak_texture_bytes: Cell<u64>,
    texture_budget_mb: u64,
    image_cache: RefCell<std::collections::HashMap<u64, (wgpu::Texture, wgpu::TextureView)>>,
    image_cache_order: RefCell<std::collections::VecDeque<u64>>,
    image_cache_hits: Cell<u64>,
    path_cache: RefCell<std::collections::HashMap<u64, Vec<SolidVertex>>>,
    path_cache_order: RefCell<std::collections::VecDeque<u64>>,
    path_cache_hits: Cell<u64>,
    scene3d_atlas_cache: RefCell<std::collections::HashMap<u64, CachedScene3dAtlas>>,
    scene3d_atlas_cache_order: RefCell<std::collections::VecDeque<u64>>,
    scene3d_atlas_cache_hits: Cell<u64>,
    mask_uploads: Cell<u64>,
}

pub(crate) struct CachedScene3dAtlas {
    pub(crate) size: u32,
    pub(crate) objects: Vec<Option<ude_scene3d::AtlasObject>>,
    pub(crate) buffers: std::sync::Arc<[wgpu::Buffer; 3]>,
}

impl GpuRenderer {
    pub fn image_cache_hits(&self) -> u64 { self.image_cache_hits.get() }
    pub fn path_cache_hits(&self) -> u64 { self.path_cache_hits.get() }
    pub fn scene3d_atlas_cache_hits(&self) -> u64 { self.scene3d_atlas_cache_hits.get() }
    pub fn mask_uploads(&self) -> u64 { self.mask_uploads.get() }

    /// Register a post-frame extension. Extensions run after canvas filters and
    /// before readback; multiple extensions run in registration order.
    pub fn add_extension(&self, extension: Box<dyn FrameExtension>) {
        self.extensions.borrow_mut().push(extension);
    }

    /// Inject the native asset source used by image/video passes.
    pub fn set_asset_source(&self, source: Box<dyn AssetSource>) {
        *self.asset_source.borrow_mut() = Some(source);
        self.asset_custom.set(true);
    }

    fn prepare_assets(&self, base_dir: &Path) {
        if !self.asset_custom.get() || self.asset_source.borrow().is_none() {
            *self.asset_source.borrow_mut() = Some(Box::new(WorkspaceAssets::new(base_dir.to_path_buf())));
        }
    }

    fn read_texture_rgba(
        &self,
        texture: &wgpu::Texture,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>> {
        let unpadded_bytes_per_row = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ude-layer-readback"),
            size: (padded_bytes_per_row as u64) * (height as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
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
        self.flush_pending();
        let was_deferred = self.executor.is_deferred();
        self.executor.set_deferred(false);
        self.submit(encoder.finish());
        self.executor.set_deferred(was_deferred);

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| UdeError::Gpu(format!("device poll failed: {error}")))?;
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
        Ok(rgba)
    }

    fn tracked_texture(&self, descriptor: &wgpu::TextureDescriptor<'_>) -> wgpu::Texture {
        let bytes_per_pixel = match descriptor.format {
            WORKING_FORMAT
            | wgpu::TextureFormat::Bgra8UnormSrgb
            | wgpu::TextureFormat::Bgra8Unorm => 4u64,
            wgpu::TextureFormat::Rgba32Float => 16u64,
            wgpu::TextureFormat::Depth32Float => 4u64,
            _ => 4u64,
        };
        let pixels = descriptor.size.width as u64
            * descriptor.size.height as u64
            * descriptor.size.depth_or_array_layers as u64;
        let bytes = pixels * bytes_per_pixel * descriptor.sample_count as u64;
        let key = TextureKey::from_descriptor(descriptor);
        let pooled = {
            let pool = self.texture_pool.borrow();
            pool.iter().position(|(pooled, _)| *pooled == key)
        };
        if let Some(index) = pooled {
            let (_, texture) = self.texture_pool.borrow_mut().remove(index);
            self.texture_pool_bytes
                .set(self.texture_pool_bytes.get().saturating_sub(bytes));
            return texture;
        }
        self.texture_count.set(self.texture_count.get() + 1);
        self.texture_bytes.set(self.texture_bytes.get() + bytes);
        let chunk = self.chunk_texture_bytes.get() + bytes;
        self.chunk_texture_bytes.set(chunk);
        if chunk > self.peak_texture_bytes.get() {
            self.peak_texture_bytes.set(chunk);
        }
        self.device.create_texture(descriptor)
    }

    fn recycle_texture(&self, texture: wgpu::Texture) {
        let key = TextureKey::from_texture(&texture);
        let bytes = key.bytes();
        let mut pool = self.texture_pool.borrow_mut();
        let used = self.texture_pool_bytes.get();
        if used + bytes > TEXTURE_POOL_BYTES {
            return;
        }
        self.texture_pool_bytes.set(used + bytes);
        pool.push((key, texture));
    }

    fn recycle_textures(&self, textures: impl IntoIterator<Item = wgpu::Texture>) {
        for texture in textures {
            self.recycle_texture(texture);
        }
    }

    fn attachment_texture(&self, label: &str, width: u32, height: u32) -> wgpu::Texture {
        self.tracked_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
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
        })
    }

    fn layer_texture(
        &self,
        label: &str,
        width: u32,
        height: u32,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = self.tracked_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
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
        let view = texture.create_view(&Default::default());
        (texture, view)
    }

    fn msaa_texture(
        &self,
        label: &str,
        width: u32,
        height: u32,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = self.tracked_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 4,
            dimension: wgpu::TextureDimension::D2,
            format: WORKING_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        (texture, view)
    }

    fn recycle_staging(&self) {
        let mut keep = self.upload_keep.borrow_mut();
        let mut pool = self.staging_buffers.borrow_mut();
        for buffer in keep.buffers.drain(..) {
            if buffer.size() <= 8 * 1024 * 1024 && pool.len() < 32 {
                pool.push(buffer);
            }
        }
    }

    fn stage_rgba(
        &self,
        image: &RgbaImage,
        encoder: &mut wgpu::CommandEncoder,
        keep: &mut FrameKeep,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let width = image.width();
        let height = image.height();
        let unpadded = (width * 4) as usize;
        let padded = unpadded.div_ceil(256) * 256;
        let mut bytes = vec![0u8; padded * height as usize];
        for row in 0..height as usize {
            let src = &image.as_raw()[row * unpadded..(row + 1) * unpadded];
            bytes[row * padded..row * padded + unpadded].copy_from_slice(src);
        }
        let needed = bytes.len() as u64;
        let pooled = {
            let mut pool = self.staging_buffers.borrow_mut();
            pool.iter().position(|buffer| buffer.size() >= needed).map(|index| pool.remove(index))
        };
        let buffer = pooled.unwrap_or_else(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ude-upload-staging"),
                size: needed,
                usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        self.queue.write_buffer(&buffer, 0, &bytes);
        let texture = self.tracked_texture(&wgpu::TextureDescriptor {
            label: Some("ude-upload-texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: WORKING_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded as u32),
                    rows_per_image: Some(height),
                },
            },
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        keep.buffers.push(buffer);
        let view = texture.create_view(&Default::default());
        (texture, view)
    }

    fn texture_bind_group(&self, view: &wgpu::TextureView) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ude-texture-bind-group"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    fn vertex_buffer<T: Pod>(&self, label: &str, data: &[T]) -> wgpu::Buffer {
        let bytes = bytemuck::cast_slice(data);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&buffer, 0, bytes);
        buffer
    }

}

fn shader_module(device: &wgpu::Device, label: &str, source: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

fn color_target() -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format: WORKING_FORMAT,
        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    }
}

pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn crop_alpha(rgba: &[u8], width: u32, height: u32) -> Option<LayerRender> {
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;
    for y in 0..height {
        for x in 0..width {
            let alpha = rgba[((y * width + x) * 4 + 3) as usize];
            if alpha == 0 {
                continue;
            }
            found = true;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    if !found {
        return None;
    }
    let crop_width = max_x - min_x + 1;
    let crop_height = max_y - min_y + 1;
    let mut out = Vec::with_capacity(crop_width as usize * crop_height as usize * 4);
    for y in min_y..=max_y {
        let start = ((y * width + min_x) * 4) as usize;
        out.extend_from_slice(&rgba[start..start + crop_width as usize * 4]);
    }
    Some(LayerRender {
        x: min_x,
        y: min_y,
        width: crop_width,
        height: crop_height,
        rgba: out,
    })
}

fn transform_point(layer: &Layer, x: f32, y: f32) -> (f32, f32) {
    let transform = &layer.transform;
    let anchor_x = layer.x + layer.w * transform.anchor_x;
    let anchor_y = layer.y + layer.h * transform.anchor_y;
    let dx = (x - anchor_x) * transform.scale_x;
    let dy = (y - anchor_y) * transform.scale_y;

    // Affine skew, then an optional projective divide around the anchor.
    let sx = dx + transform.skew_x.to_radians().tan() * dy;
    let sy = dy + transform.skew_y.to_radians().tan() * dx;
    let half_w = (layer.w * 0.5).max(1.0);
    let half_h = (layer.h * 0.5).max(1.0);
    let w = 1.0 + transform.perspective_x * sx / half_w + transform.perspective_y * sy / half_h;
    let (px, py) = if w.abs() < 0.0001 {
        (sx, sy)
    } else {
        (sx / w, sy / w)
    };

    let radians = transform.rotation.to_radians();
    let cos = radians.cos();
    let sin = radians.sin();
    (
        anchor_x + px * cos - py * sin,
        anchor_y + px * sin + py * cos,
    )
}

fn path_doc_points(layer: &Layer, path: &ude_core::PathSpec) -> Vec<(f32, f32)> {
    let to_doc = |point: [f32; 2]| {
        transform_point(
            layer,
            layer.x + point[0] * layer.w,
            layer.y + point[1] * layer.h,
        )
    };
    let mut points: Vec<(f32, f32)> = Vec::new();
    if path.curves.is_empty() {
        for point in &path.points {
            points.push(to_doc(*point));
        }
    } else {
        let Some(start) = path.points.first() else {
            return Vec::new();
        };
        let mut current = to_doc(*start);
        points.push(current);
        for curve in &path.curves {
            let c1 = to_doc([curve[0], curve[1]]);
            let c2 = to_doc([curve[2], curve[3]]);
            let end = to_doc([curve[4], curve[5]]);
            for step in 1..=16 {
                let t = step as f32 / 16.0;
                let inv = 1.0 - t;
                let x = inv * inv * inv * current.0
                    + 3.0 * inv * inv * t * c1.0
                    + 3.0 * inv * t * t * c2.0
                    + t * t * t * end.0;
                let y = inv * inv * inv * current.1
                    + 3.0 * inv * inv * t * c1.1
                    + 3.0 * inv * t * t * c2.1
                    + t * t * t * end.1;
                points.push((x, y));
            }
            current = end;
        }
    }
    if path.closed && points.len() > 2 {
        points.push(points[0]);
    }
    points
}

#[derive(Clone, Copy)]
struct FillCross {
    x_mid: f32,
    x_top: f32,
    x_bottom: f32,
    direction: i32,
}

fn path_fill_vertices(doc: &Document, layer: &Layer) -> Result<Vec<SolidVertex>> {
    let path = layer
        .path
        .as_ref()
        .ok_or_else(|| UdeError::InvalidDocument("path layer has no path".to_string()))?;
    if path.progress < 0.999 {
        return Ok(Vec::new());
    }
    let cw = doc.canvas().width as f32;
    let ch = doc.canvas().height as f32;
    let nonzero = path.fill_rule == "nonzero";
    let to_contour = |points: &[[f32; 2]]| -> Vec<(f32, f32)> {
        points.iter().map(|point| transform_point(layer, layer.x + point[0] * layer.w, layer.y + point[1] * layer.h)).collect()
    };
    let mut vertices = Vec::new();
    let top = path_doc_points(layer, path);
    if let Some(fill) = path.fill.as_ref() {
        let mut contours = vec![top];
        for hole in &path.holes {
            if hole.len() >= 3 {
                contours.push(to_contour(hole));
            }
        }
        vertices.extend(tessellate_contours(&contours, fill, nonzero, cw, ch)?);
    }
    // Paint subpaths in authored order.  Grouping by colour would let a later
    // colour group cover an earlier one, unlike PS compound-shape semantics.
    for subpath in &path.subpaths {
        if subpath.points.len() < 3 { continue; }
        let fill = subpath.fill.as_ref().or(path.fill.as_ref());
        if let Some(fill) = fill {
            vertices.extend(tessellate_contours(&[to_contour(&subpath.points)], fill, nonzero, cw, ch)?);
        }
    }
    Ok(vertices)
}

fn tessellate_contours(contours: &[Vec<(f32, f32)>], fill: &str, nonzero: bool, cw: f32, ch: f32) -> Result<Vec<SolidVertex>> {
    let mut edges: Vec<((f32, f32), (f32, f32))> = Vec::new();
    let mut ys: Vec<f32> = Vec::new();
    for contour in contours {
        if contour.len() < 3 { continue; }
        for i in 0..contour.len() {
            let a = contour[i];
            let b = contour[(i + 1) % contour.len()];
            edges.push((a, b));
            ys.push(a.1);
        }
    }
    if edges.is_empty() { return Ok(Vec::new()); }
    if edges.len() <= 512 {
        for i in 0..edges.len() {
            for j in (i + 1)..edges.len() {
                let (a, b) = edges[i];
                let (c, d) = edges[j];
                let denom = (b.0 - a.0) * (d.1 - c.1) - (b.1 - a.1) * (d.0 - c.0);
                if denom.abs() < 0.0001 { continue; }
                let t = ((c.0 - a.0) * (d.1 - c.1) - (c.1 - a.1) * (d.0 - c.0)) / denom;
                let u = ((c.0 - a.0) * (b.1 - a.1) - (c.1 - a.1) * (b.0 - a.0)) / denom;
                if (0.001..0.999).contains(&t) && (0.001..0.999).contains(&u) {
                    ys.push(a.1 + (b.1 - a.1) * t);
                }
            }
        }
    }
    ys.sort_by(|a, b| a.total_cmp(b));
    ys.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    let color = hex_to_srgb_rgba(fill)?;
    let mut vertices = Vec::new();
    for band in ys.windows(2) {
        let y0 = band[0];
        let y1 = band[1];
        if y1 - y0 < 0.01 { continue; }
        let ymid = (y0 + y1) * 0.5;
        let mut crossings: Vec<FillCross> = Vec::new();
        for (a, b) in &edges {
            let crosses = (a.1 <= ymid && b.1 > ymid) || (b.1 <= ymid && a.1 > ymid);
            if !crosses { continue; }
            let dy = b.1 - a.1;
            if dy.abs() < 0.0001 { continue; }
            let x_at = |y: f32| {
                let t = ((y - a.1) / dy).clamp(0.0, 1.0);
                a.0 + (b.0 - a.0) * t
            };
            crossings.push(FillCross {
                x_mid: x_at(ymid),
                x_top: x_at(y0),
                x_bottom: x_at(y1),
                direction: if b.1 > a.1 { 1 } else { -1 },
            });
        }
        crossings.sort_by(|a, b| a.x_mid.total_cmp(&b.x_mid));
        let mut winding = 0;
        for i in 0..crossings.len().saturating_sub(1) {
            winding += crossings[i].direction;
            let inside = if nonzero { winding != 0 } else { winding % 2 != 0 };
            if !inside { continue; }
            let left = crossings[i];
            let right = crossings[i + 1];
            if (right.x_top - left.x_top).abs() < 0.001 && (right.x_bottom - left.x_bottom).abs() < 0.001 { continue; }
            let points = [
                (left.x_top, y0),
                (right.x_top, y0),
                (right.x_bottom, y1),
                (left.x_bottom, y1),
            ];
            for triangle in [[0usize, 1, 2], [0, 2, 3]] {
                for index in triangle {
                    vertices.push(SolidVertex {
                        position: [ndc_x(points[index].0, cw), ndc_y(points[index].1, ch)],
                        color,
                    });
                }
            }
        }
    }
    Ok(vertices)
}

fn path_vertices(doc: &Document, layer: &Layer) -> Result<Vec<SolidVertex>> {
    let path = layer
        .path
        .as_ref()
        .ok_or_else(|| UdeError::InvalidDocument("path layer has no path".to_string()))?;
    let color = hex_to_srgb_rgba(&path.stroke)?;
    let cw = doc.canvas().width as f32;
    let ch = doc.canvas().height as f32;
    let points = path_doc_points(layer, path);
    if points.len() < 2 {
        return Ok(Vec::new());
    }
    let segments: Vec<(f32, f32, f32, f32, f32)> = points
        .windows(2)
        .map(|pair| {
            let dx = pair[1].0 - pair[0].0;
            let dy = pair[1].1 - pair[0].1;
            let length = (dx * dx + dy * dy).sqrt();
            (pair[0].0, pair[0].1, pair[1].0, pair[1].1, length)
        })
        .collect();
    let total: f32 = segments.iter().map(|segment| segment.4).sum();
    if total <= 0.0 || path.progress <= 0.0 {
        return Ok(Vec::new());
    }
    let cutoff = total * path.progress.clamp(0.0, 1.0);
    let width_at = |distance: f32| -> f32 {
        if path.width_profile.len() < 2 {
            return path.width;
        }
        let position = (distance / total).clamp(0.0, 1.0) * (path.width_profile.len() - 1) as f32;
        let index = position.floor() as usize;
        let next = (index + 1).min(path.width_profile.len() - 1);
        let t = position - index as f32;
        path.width
            * (path.width_profile[index]
                + (path.width_profile[next] - path.width_profile[index]) * t)
    };
    let dash_cycle: f32 = path.dash.iter().sum();
    let dash_state = |distance: f32| -> (bool, f32) {
        if path.dash.len() < 2 || dash_cycle <= 0.0 {
            return (true, f32::INFINITY);
        }
        let mut remaining = distance % dash_cycle;
        for (index, length) in path.dash.iter().enumerate() {
            if remaining < *length {
                let boundary = distance + (*length - remaining);
                return (index % 2 == 0, boundary);
            }
            remaining -= *length;
        }
        (true, f32::INFINITY)
    };
    let mut vertices = Vec::new();
    let mut emit = |a: (f32, f32), b: (f32, f32), wa: f32, wb: f32| {
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let length = (dx * dx + dy * dy).sqrt();
        if length <= 0.00001 {
            return;
        }
        let nx = -dy / length;
        let ny = dx / length;
        let p0 = [
            ndc_x(a.0 + nx * wa * 0.5, cw),
            ndc_y(a.1 + ny * wa * 0.5, ch),
        ];
        let p1 = [
            ndc_x(b.0 + nx * wb * 0.5, cw),
            ndc_y(b.1 + ny * wb * 0.5, ch),
        ];
        let p2 = [
            ndc_x(b.0 - nx * wb * 0.5, cw),
            ndc_y(b.1 - ny * wb * 0.5, ch),
        ];
        let p3 = [
            ndc_x(a.0 - nx * wa * 0.5, cw),
            ndc_y(a.1 - ny * wa * 0.5, ch),
        ];
        for position in [p0, p1, p2, p0, p2, p3] {
            vertices.push(SolidVertex { position, color });
        }
    };
    let mut traveled = 0.0;
    for (x0, y0, x1, y1, length) in segments {
        if traveled >= cutoff {
            break;
        }
        let mut local = 0.0;
        while local < length && traveled + local < cutoff {
            let global = traveled + local;
            let (on, dash_end) = dash_state(global);
            let next = (dash_end - global).min(length - local).min(cutoff - global);
            if next <= 0.00001 {
                break;
            }
            if on {
                let t0 = local / length;
                let t1 = (local + next) / length;
                let a = (x0 + (x1 - x0) * t0, y0 + (y1 - y0) * t0);
                let b = (x0 + (x1 - x0) * t1, y0 + (y1 - y0) * t1);
                emit(a, b, width_at(global), width_at(global + next));
            }
            local += next;
        }
        traveled += length;
    }
    // Round caps and joins: quads alone leave wedge-shaped gaps at vertices,
    // which read as "dots" in thin vector line art.
    if path.fill.is_none() {
        let mut distance = 0.0f32;
        for (index, point) in points.iter().enumerate() {
            let radius = width_at(distance).max(0.2) * 0.5;
            let segments = 10;
            for step in 0..segments {
                let a = std::f32::consts::TAU * step as f32 / segments as f32;
                let b = std::f32::consts::TAU * (step + 1) as f32 / segments as f32;
                vertices.push(SolidVertex {
                    position: [ndc_x(point.0, cw), ndc_y(point.1, ch)],
                    color,
                });
                vertices.push(SolidVertex {
                    position: [ndc_x(point.0 + a.cos() * radius, cw), ndc_y(point.1 + a.sin() * radius, ch)],
                    color,
                });
                vertices.push(SolidVertex {
                    position: [ndc_x(point.0 + b.cos() * radius, cw), ndc_y(point.1 + b.sin() * radius, ch)],
                    color,
                });
            }
            if index + 1 < points.len() {
                let dx = points[index + 1].0 - point.0;
                let dy = points[index + 1].1 - point.1;
                distance += (dx * dx + dy * dy).sqrt();
            }
        }
    }
    Ok(vertices)
}

fn parse_fps(text: &str) -> f32 {
    let mut parts = text.split('/');
    let numerator = parts.next().and_then(|value| value.parse::<f32>().ok());
    let denominator = parts.next().and_then(|value| value.parse::<f32>().ok());
    match (numerator, denominator) {
        (Some(numerator), Some(denominator)) if denominator > 0.0 => numerator / denominator,
        (Some(numerator), None) if numerator > 0.0 => numerator,
        _ => 30.0,
    }
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E3779B97F4A7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

fn unit_float(state: &mut u64) -> f32 {
    (splitmix64(state) >> 40) as f32 / (1u32 << 24) as f32
}

fn particle_vertices(
    layer: &Layer,
    spec: &ParticleSpec,
    scale: f32,
) -> Result<Vec<ParticleVertex>> {
    let colors = spec
        .colors
        .iter()
        .map(|color| hex_to_srgb_rgba(color))
        .collect::<Result<Vec<_>>>()?;
    let mut state = spec.seed ^ ((layer.x as u64) << 32) ^ (layer.y as u64);
    let mut vertices = Vec::with_capacity(spec.count as usize * 6);
    let corners = [
        [-1.0, -1.0],
        [1.0, -1.0],
        [-1.0, 1.0],
        [1.0, -1.0],
        [1.0, 1.0],
        [-1.0, 1.0],
    ];
    for index in 0..spec.count as usize {
        let center = [unit_float(&mut state), unit_float(&mut state)];
        let speed_scale = 1.0 + spec.speed_jitter * (unit_float(&mut state) * 2.0 - 1.0);
        let velocity = [spec.speed_x * speed_scale, spec.speed_y * speed_scale];
        let size =
            (spec.size_min + (spec.size_max - spec.size_min) * unit_float(&mut state)) * scale;
        let alpha = spec.alpha_min + (spec.alpha_max - spec.alpha_min) * unit_float(&mut state);
        let phase = unit_float(&mut state) * std::f32::consts::TAU;
        let mut color = colors[index % colors.len()];
        color[3] *= alpha;
        for corner in corners {
            vertices.push(ParticleVertex {
                center,
                velocity,
                size,
                corner,
                color,
                phase,
                jitter: spec.speed_jitter,
            });
        }
    }
    Ok(vertices)
}

fn rounded_rect_vertices(layer: &Layer, cw: f32, ch: f32, color: [f32; 4]) -> Vec<SolidVertex> {
    let radius = layer.corner_radius.min(layer.w * 0.5).min(layer.h * 0.5);
    if radius <= 0.5 {
        return Vec::new();
    }
    let segments = ((radius * 0.8).clamp(4.0, 32.0)) as u32;
    let mut points: Vec<[f32; 2]> = Vec::new();
    let corners = [
        (
            layer.x + layer.w - radius,
            layer.y + radius,
            -std::f32::consts::FRAC_PI_2,
        ),
        (layer.x + layer.w - radius, layer.y + layer.h - radius, 0.0),
        (
            layer.x + radius,
            layer.y + layer.h - radius,
            std::f32::consts::FRAC_PI_2,
        ),
        (layer.x + radius, layer.y + radius, std::f32::consts::PI),
    ];
    for (cx, cy, start) in corners {
        for i in 0..=segments {
            let angle = start + (i as f32 / segments as f32) * std::f32::consts::FRAC_PI_2;
            points.push([cx + radius * angle.cos(), cy + radius * angle.sin()]);
        }
    }
    let center = [layer.x + layer.w * 0.5, layer.y + layer.h * 0.5];
    let mut vertices = Vec::with_capacity(points.len() * 3);
    let push = |vertices: &mut Vec<SolidVertex>, p: [f32; 2]| {
        let (tx, ty) = transform_point(layer, p[0], p[1]);
        vertices.push(SolidVertex {
            position: [ndc_x(tx, cw), ndc_y(ty, ch)],
            color,
        });
    };
    for i in 0..points.len() {
        push(&mut vertices, center);
        push(&mut vertices, points[i]);
        push(&mut vertices, points[(i + 1) % points.len()]);
    }
    vertices
}

fn has_perspective(layer: &Layer) -> bool {
    layer.transform.perspective_x.abs() > 0.0001 || layer.transform.perspective_y.abs() > 0.0001
}

fn perspective_rect_vertices(layer: &Layer, cw: f32, ch: f32, color: [f32; 4]) -> Vec<SolidVertex> {
    let steps = 12u32;
    let mut points = Vec::with_capacity(((steps + 1) * (steps + 1)) as usize);
    for y in 0..=steps {
        for x in 0..=steps {
            let u = x as f32 / steps as f32;
            let v = y as f32 / steps as f32;
            points.push((
                u,
                v,
                transform_point(layer, layer.x + u * layer.w, layer.y + v * layer.h),
            ));
        }
    }
    let stride = (steps + 1) as usize;
    let mut vertices = Vec::with_capacity((steps * steps * 6) as usize);
    let push = |vertices: &mut Vec<SolidVertex>, p: (f32, f32, (f32, f32))| {
        vertices.push(SolidVertex {
            position: [ndc_x(p.2.0, cw), ndc_y(p.2.1, ch)],
            color,
        });
    };
    for y in 0..steps as usize {
        for x in 0..steps as usize {
            let tl = points[y * stride + x];
            let tr = points[y * stride + x + 1];
            let bl = points[(y + 1) * stride + x];
            let br = points[(y + 1) * stride + x + 1];
            push(&mut vertices, tl);
            push(&mut vertices, tr);
            push(&mut vertices, bl);
            push(&mut vertices, tr);
            push(&mut vertices, br);
            push(&mut vertices, bl);
        }
    }
    vertices
}

fn local_layer_bounds(layer: &Layer) -> Option<[f32; 4]> {
    if !matches!(
        layer.kind,
        LayerKind::Rect
            | LayerKind::Ellipse
            | LayerKind::Path
            | LayerKind::Image
            | LayerKind::Video
            | LayerKind::Text
            | LayerKind::Particle
    ) {
        return None;
    }
    if !layer.effects.is_empty() || layer.mask.is_some() {
        return None;
    }
    let corners = [
        (layer.x, layer.y),
        (layer.x + layer.w, layer.y),
        (layer.x, layer.y + layer.h),
        (layer.x + layer.w, layer.y + layer.h),
    ];
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (x, y) in corners {
        let (tx, ty) = transform_point(layer, x, y);
        min_x = min_x.min(tx);
        min_y = min_y.min(ty);
        max_x = max_x.max(tx);
        max_y = max_y.max(ty);
    }
    let margin = if layer.kind == LayerKind::Path {
        layer.path.as_ref().map(|path| path.width * 2.0).unwrap_or(8.0)
    } else {
        1.0
    };
    let x = min_x - margin;
    let y = min_y - margin;
    let w = (max_x - min_x + margin * 2.0).max(1.0);
    let h = (max_y - min_y + margin * 2.0).max(1.0);
    Some([x, y, w, h])
}

pub(crate) fn unpremultiply_rgba_in_place(rgba: &mut [u8]) {
    for pixel in rgba.chunks_exact_mut(4) {
        let a = pixel[3] as u32;
        if a == 0 || a == 255 { continue; }
        for channel in 0..3 {
            pixel[channel] = ((pixel[channel] as u32 * 255 + a / 2) / a).min(255) as u8;
        }
    }
}

fn solid_vertices(doc: &Document, layer: &Layer, width: u32, height: u32) -> Result<Vec<SolidVertex>> {
    let fill = layer
        .fill
        .as_deref()
        .ok_or_else(|| UdeError::InvalidDocument("shape layer has no fill".to_string()))?;
    let color = hex_to_srgb_rgba(fill)?;
    let cw = doc.canvas().width as f32;
    let ch = doc.canvas().height as f32;
    let mut vertices = Vec::new();

    match layer.kind {
        LayerKind::Rect if layer.corner_radius > 0.5 => {
            vertices = rounded_rect_vertices(layer, cw, ch, color);
        }
        LayerKind::Rect if has_perspective(layer) => {
            vertices = perspective_rect_vertices(layer, cw, ch, color);
        }
        LayerKind::Rect => {
            let (lx0, ty0) = transform_point(layer, layer.x, layer.y);
            let (rx0, ty1) = transform_point(layer, layer.x + layer.w, layer.y);
            let (lx1, by0) = transform_point(layer, layer.x, layer.y + layer.h);
            let (rx1, by1) = transform_point(layer, layer.x + layer.w, layer.y + layer.h);
            let x0 = ndc_x(lx0, cw);
            let y0 = ndc_y(ty0, ch);
            let x1 = ndc_x(rx0, cw);
            let y1 = ndc_y(ty1, ch);
            let x2 = ndc_x(lx1, cw);
            let y2 = ndc_y(by0, ch);
            let x3 = ndc_x(rx1, cw);
            let y3 = ndc_y(by1, ch);
            vertices.extend_from_slice(&[
                SolidVertex {
                    position: [x0, y0],
                    color,
                },
                SolidVertex {
                    position: [x1, y1],
                    color,
                },
                SolidVertex {
                    position: [x2, y2],
                    color,
                },
                SolidVertex {
                    position: [x1, y1],
                    color,
                },
                SolidVertex {
                    position: [x3, y3],
                    color,
                },
                SolidVertex {
                    position: [x2, y2],
                    color,
                },
            ]);
        }
        LayerKind::Ellipse => {
            let cx = layer.x + layer.w * 0.5;
            let cy = layer.y + layer.h * 0.5;
            let rx = layer.w * 0.5;
            let ry = layer.h * 0.5;
            let (tcx, tcy) = transform_point(layer, cx, cy);
            let center = [ndc_x(tcx, cw), ndc_y(tcy, ch)];
            let sx = width as f32 / cw.max(1.0);
            let sy = height as f32 / ch.max(1.0);
            let radius_px = (rx * sx).max(ry * sy).max(1.0);
            let segments = ((radius_px * std::f32::consts::TAU / 1.5).ceil() as u32).clamp(64, 8192);
            for index in 0..segments {
                let a0 = (index as f32 / segments as f32) * std::f32::consts::TAU;
                let a1 = ((index + 1) as f32 / segments as f32) * std::f32::consts::TAU;
                let (p0x, p0y) = transform_point(layer, cx + rx * a0.cos(), cy + ry * a0.sin());
                let (p1x, p1y) = transform_point(layer, cx + rx * a1.cos(), cy + ry * a1.sin());
                vertices.push(SolidVertex {
                    position: center,
                    color,
                });
                vertices.push(SolidVertex {
                    position: [ndc_x(p0x, cw), ndc_y(p0y, ch)],
                    color,
                });
                vertices.push(SolidVertex {
                    position: [ndc_x(p1x, cw), ndc_y(p1y, ch)],
                    color,
                });
            }
        }
        _ => {
            return Err(UdeError::InvalidDocument(
                "solid_vertices called for a non-shape layer".to_string(),
            ));
        }
    }
    Ok(vertices)
}

fn textured_vertices(doc: &Document, layer: &Layer) -> Vec<TextureVertex> {
    textured_vertices_uv(doc, layer, [0.0, 0.0, 1.0, 1.0])
}

fn textured_vertices_uv(doc: &Document, layer: &Layer, uv_rect: [f32; 4]) -> Vec<TextureVertex> {
    let cw = doc.canvas().width as f32;
    let ch = doc.canvas().height as f32;
    let steps = if has_perspective(layer) { 12u32 } else { 1u32 };
    let stride = (steps + 1) as usize;
    let mut points = Vec::with_capacity(stride * stride);
    for y in 0..=steps {
        for x in 0..=steps {
            let u = x as f32 / steps as f32;
            let v = y as f32 / steps as f32;
            let (tx, ty) = transform_point(layer, layer.x + u * layer.w, layer.y + v * layer.h);
            let uu = uv_rect[0] + u * (uv_rect[2] - uv_rect[0]);
            let vv = uv_rect[1] + v * (uv_rect[3] - uv_rect[1]);
            points.push((ndc_x(tx, cw), ndc_y(ty, ch), uu, vv));
        }
    }
    let mut vertices = Vec::with_capacity((steps * steps * 6) as usize);
    let push = |vertices: &mut Vec<TextureVertex>, p: (f32, f32, f32, f32)| {
        vertices.push(TextureVertex {
            position: [p.0, p.1],
            uv: [p.2, p.3],
        });
    };
    for y in 0..steps as usize {
        for x in 0..steps as usize {
            let tl = points[y * stride + x];
            let tr = points[y * stride + x + 1];
            let bl = points[(y + 1) * stride + x];
            let br = points[(y + 1) * stride + x + 1];
            push(&mut vertices, tl);
            push(&mut vertices, tr);
            push(&mut vertices, bl);
            push(&mut vertices, tr);
            push(&mut vertices, br);
            push(&mut vertices, bl);
        }
    }
    vertices
}

fn ndc_x(x: f32, width: f32) -> f32 {
    (x / width) * 2.0 - 1.0
}

fn ndc_y(y: f32, height: f32) -> f32 {
    1.0 - (y / height) * 2.0
}

pub(crate) fn resolve_asset(base: &Path, src: &str) -> Result<PathBuf> {
    let path = Path::new(src);
    if path.is_absolute()
        || path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(UdeError::PathEscape(src.to_string()));
    }
    Ok(base.join(path))
}

fn fit_image(source: &RgbaImage, target_w: u32, target_h: u32, fit: ImageFit) -> RgbaImage {
    match fit {
        ImageFit::Stretch => imageops::resize(source, target_w, target_h, FilterType::Triangle),
        ImageFit::Cover => {
            let sw = source.width() as f32;
            let sh = source.height() as f32;
            let target_ratio = target_w as f32 / target_h as f32;
            let source_ratio = sw / sh;
            let (crop_w, crop_h) = if source_ratio > target_ratio {
                ((sh * target_ratio).round().max(1.0) as u32, sh as u32)
            } else {
                (sw as u32, (sw / target_ratio).round().max(1.0) as u32)
            };
            let x = (source.width().saturating_sub(crop_w)) / 2;
            let y = (source.height().saturating_sub(crop_h)) / 2;
            let cropped = imageops::crop_imm(source, x, y, crop_w, crop_h).to_image();
            imageops::resize(&cropped, target_w, target_h, FilterType::Triangle)
        }
        ImageFit::Contain => {
            let sw = source.width() as f32;
            let sh = source.height() as f32;
            let ratio = (target_w as f32 / sw).min(target_h as f32 / sh);
            let draw_w = (sw * ratio).round().max(1.0) as u32;
            let draw_h = (sh * ratio).round().max(1.0) as u32;
            let resized = imageops::resize(source, draw_w, draw_h, FilterType::Triangle);
            let mut canvas = RgbaImage::new(target_w, target_h);
            let x = ((target_w - draw_w) / 2) as i64;
            let y = ((target_h - draw_h) / 2) as i64;
            imageops::overlay(&mut canvas, &resized, x, y);
            canvas
        }
    }
}

#[derive(Clone, Copy)]
struct GpuVec3 {
    x: f32,
    y: f32,
    z: f32,
}

impl GpuVec3 {
    fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
    fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }
    fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }
    fn length(self) -> f32 {
        self.dot(self).sqrt().max(0.00001)
    }
    fn normalize(self) -> Self {
        let inv = 1.0 / self.length();
        Self::new(self.x * inv, self.y * inv, self.z * inv)
    }
}

fn scene3d_color(value: &str) -> wgpu::Color {
    let raw = value.trim().trim_start_matches('#');
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(raw.get(range).unwrap_or("ff"), 16).unwrap_or(255) as f64 / 255.0
    };
    if raw.len() >= 6 {
        wgpu::Color {
            r: channel(0..2),
            g: channel(2..4),
            b: channel(4..6),
            a: if raw.len() >= 8 { channel(6..8) } else { 1.0 },
        }
    } else {
        wgpu::Color::BLACK
    }
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn scene3d_clear_color(value: &str) -> wgpu::Color {
    let srgb = scene3d_color(value);
    wgpu::Color {
        r: srgb_to_linear(srgb.r as f32) as f64,
        g: srgb_to_linear(srgb.g as f32) as f64,
        b: srgb_to_linear(srgb.b as f32) as f64,
        a: srgb.a,
    }
}

fn scene3d_mat4_mul(a: [f32; 16], b: [f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for column in 0..4 {
        for row in 0..4 {
            let mut sum = 0.0;
            for k in 0..4 {
                sum += a[k * 4 + row] * b[column * 4 + k];
            }
            out[column * 4 + row] = sum;
        }
    }
    out
}

fn scene3d_uniform(scene: &ude_scene3d::Scene3d, width: u32, height: u32) -> Scene3dUniform {
    let position = GpuVec3::new(
        scene.camera.position[0],
        scene.camera.position[1],
        scene.camera.position[2],
    );
    let target = GpuVec3::new(
        scene.camera.target[0],
        scene.camera.target[1],
        scene.camera.target[2],
    );
    let up = GpuVec3::new(scene.camera.up[0], scene.camera.up[1], scene.camera.up[2]).normalize();
    let forward = target.sub(position).normalize();
    let right = forward.cross(up).normalize();
    let up = right.cross(forward).normalize();
    let view = [
        right.x,
        up.x,
        -forward.x,
        0.0,
        right.y,
        up.y,
        -forward.y,
        0.0,
        right.z,
        up.z,
        -forward.z,
        0.0,
        -right.dot(position),
        -up.dot(position),
        forward.dot(position),
        1.0,
    ];
    let aspect = width as f32 / height.max(1) as f32;
    let f = 1.0 / (scene.camera.fov.to_radians() * 0.5).tan();
    let projection = [
        f / aspect,
        0.0,
        0.0,
        0.0,
        0.0,
        f,
        0.0,
        0.0,
        0.0,
        0.0,
        scene.camera.far / (scene.camera.near - scene.camera.far),
        -1.0,
        0.0,
        0.0,
        (scene.camera.far * scene.camera.near) / (scene.camera.near - scene.camera.far),
        0.0,
    ];
    let view_proj = scene3d_mat4_mul(projection, view);
    let light = GpuVec3::new(
        -scene.light.direction[0],
        -scene.light.direction[1],
        -scene.light.direction[2],
    )
    .normalize();
    let light_color = scene3d_color(&scene.light.color);
    Scene3dUniform {
        view_proj,
        light: [light.x, light.y, light.z, scene.light.intensity],
        light_color: [
            srgb_to_linear(light_color.r as f32),
            srgb_to_linear(light_color.g as f32),
            srgb_to_linear(light_color.b as f32),
            scene.light.ambient,
        ],
    }
}

fn scene3d_ray_uniform(
    scene: &ude_scene3d::Scene3d,
    tiles: &ude_scene3d::TilePlan,
    width: u32,
    height: u32,
) -> Scene3dRayUniform {
    let position = GpuVec3::new(
        scene.camera.position[0],
        scene.camera.position[1],
        scene.camera.position[2],
    );
    let target = GpuVec3::new(
        scene.camera.target[0],
        scene.camera.target[1],
        scene.camera.target[2],
    );
    let up = GpuVec3::new(scene.camera.up[0], scene.camera.up[1], scene.camera.up[2]).normalize();
    let forward = target.sub(position).normalize();
    let right = forward.cross(up).normalize();
    let up = right.cross(forward).normalize();
    let light = GpuVec3::new(
        -scene.light.direction[0],
        -scene.light.direction[1],
        -scene.light.direction[2],
    )
    .normalize();
    let light_color = scene3d_color(&scene.light.color);
    let background = scene3d_color(&scene.background);
    let sky = scene3d_color(&scene.environment.sky);
    let horizon = scene3d_color(&scene.environment.horizon);
    let ground = scene3d_color(&scene.environment.ground);
    Scene3dRayUniform {
        camera_position: [position.x, position.y, position.z, 0.0],
        camera_right: [right.x, right.y, right.z, 0.0],
        camera_up: [up.x, up.y, up.z, 0.0],
        camera_forward: [forward.x, forward.y, forward.z, 0.0],
        params: [
            width as f32,
            height as f32,
            (scene.camera.fov.to_radians() * 0.5).tan(),
            width as f32 / height.max(1) as f32,
        ],
        background: [
            srgb_to_linear(background.r as f32),
            srgb_to_linear(background.g as f32),
            srgb_to_linear(background.b as f32),
            1.0,
        ],
        light: [light.x, light.y, light.z, scene.light.intensity],
        light_color: [
            srgb_to_linear(light_color.r as f32),
            srgb_to_linear(light_color.g as f32),
            srgb_to_linear(light_color.b as f32),
            scene.light.ambient,
        ],
        light_params: [
            scene.light.radius.max(0.0),
            scene.light.shadow_samples.clamp(1, 16) as f32,
            0.0,
            0.0,
        ],
        tile: [tiles.tile_size, tiles.tiles_x, tiles.tiles_y, 0],
        counts: [
            scene.objects.len() as u32,
            if scene.render.mode == "pathtrace" || scene.render.mode == "gi" {
                scene.render.effective_samples().clamp(1, 16)
            } else {
                0
            },
            if scene.render.mode == "pathtrace" || scene.render.mode == "gi" {
                1
            } else {
                0
            },
            0,
        ],
        env_sky: [
            srgb_to_linear(sky.r as f32),
            srgb_to_linear(sky.g as f32),
            srgb_to_linear(sky.b as f32),
            scene.environment.intensity,
        ],
        env_horizon: [
            srgb_to_linear(horizon.r as f32),
            srgb_to_linear(horizon.g as f32),
            srgb_to_linear(horizon.b as f32),
            0.0,
        ],
        env_ground: [
            srgb_to_linear(ground.r as f32),
            srgb_to_linear(ground.g as f32),
            srgb_to_linear(ground.b as f32),
            0.0,
        ],
    }
}

fn scene3d_ray_objects(
    scene: &ude_scene3d::Scene3d,
    atlas_objects: Option<&[Option<ude_scene3d::AtlasObject>]>,
) -> Vec<Scene3dRayObject> {
    scene
        .objects
        .iter()
        .enumerate()
        .map(|(object_index, object)| {
            let atlas_rect = atlas_objects
                .and_then(|objects| objects.get(object_index).and_then(|entry| entry.as_ref()))
                .map(|entry| entry.rect)
                .unwrap_or([0.0; 4]);
            let color = scene3d_color(object.effective_color());
            let kind = match object.shape.as_str() {
                "plane" => 0,
                "sphere" => 2,
                _ => 1,
            };
            let mat = object.material.as_ref();
            let transmission = mat.map(|m| m.transmission.clamp(0.0, 1.0)).unwrap_or(0.0);
            let ior = mat.map(|m| m.ior.max(1.0)).unwrap_or(1.5);
            let roughness = mat.map(|m| m.roughness.clamp(0.03, 1.0)).unwrap_or(0.5);
            let metalness = mat.map(|m| m.metalness.clamp(0.0, 1.0)).unwrap_or(0.0);
            let specular = mat.map(|m| m.specular.clamp(0.0, 1.0)).unwrap_or(0.5);
            Scene3dRayObject {
                kind: [kind, 0, 0, 0],
                position: [
                    object.position[0],
                    object.position[1],
                    object.position[2],
                    transmission,
                ],
                rotation: [
                    object.rotation[0],
                    object.rotation[1],
                    object.rotation[2],
                    ior,
                ],
                size: [object.size[0], object.size[1], object.size[2], 0.0],
                color: [
                    srgb_to_linear(color.r as f32),
                    srgb_to_linear(color.g as f32),
                    srgb_to_linear(color.b as f32),
                    object.effective_reflectivity(),
                ],
                material: [
                    object.effective_emissive().max(0.0),
                    roughness,
                    metalness,
                    specular,
                ],
                atlas: atlas_rect,
            }
        })
        .collect()
}

#[cfg(test)]
mod gpu_filter_tests {
    use super::*;

    #[test]
    fn gpu_posterize_matches_expected_levels() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(8, 8, "#808080").expect("doc");
        doc.add_filter(FilterEntry::Plain(CanvasFilter::Posterize { levels: 4 })).expect("filter");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let p = &out.rgba[..4];
        // 128/255 * 3 = 1.505 -> round 2 -> 2/3 * 255 = 170
        assert!((p[0] as i32 - 170).abs() <= 4, "got {:?}", &out.rgba[..4]);
        assert!((p[1] as i32 - 170).abs() <= 4, "got {:?}", &out.rgba[..4]);
        assert!((p[2] as i32 - 170).abs() <= 4, "got {:?}", &out.rgba[..4]);
    }
}

#[cfg(test)]
mod gpu_levels_tests {
    use super::*;

    #[test]
    fn gpu_levels_matches_cpu_formula() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(8, 8, "#808080").expect("doc");
        doc.add_filter(FilterEntry::Plain(CanvasFilter::Levels { black: 0.2, white: 0.8, gamma: 1.0 })).expect("filter");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let p = &out.rgba[..4];
        // (0.502 - 0.2) / 0.6 = 0.503 -> 128
        assert!((p[0] as i32 - 128).abs() <= 5, "got {:?}", &out.rgba[..4]);
    }
}

#[cfg(test)]
mod gpu_hue_tests {
    use super::*;

    #[test]
    fn gpu_hue_lightness_on_gray() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(8, 8, "#808080").expect("doc");
        doc.add_filter(FilterEntry::Plain(CanvasFilter::HueSaturation { hue: 0.0, saturation: 0.5, lightness: 0.1 })).expect("filter");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let p = &out.rgba[..4];
        assert!((p[0] as i32 - 154).abs() <= 6, "got {:?}", &out.rgba[..4]);
    }
}

#[cfg(test)]
mod gpu_vignette_tests {
    use super::*;

    #[test]
    fn gpu_vignette_darkens_corner() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(16, 16, "#808080").expect("doc");
        doc.add_filter(FilterEntry::Plain(CanvasFilter::Vignette { amount: 1.0, radius: 0.5 })).expect("filter");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let corner = &out.rgba[..4];
        let center_idx = ((8 * 16 + 8) * 4) as usize;
        let center = &out.rgba[center_idx..center_idx + 4];
        assert!(corner[0] < 60, "corner {:?}", corner);
        assert!((center[0] as i32 - 128).abs() <= 8, "center {:?}", center);
    }
}

#[cfg(test)]
mod gpu_duotone_tests {
    use super::*;

    #[test]
    fn gpu_duotone_white_maps_to_white() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(8, 8, "#808080").expect("doc");
        doc.add_filter(FilterEntry::Plain(CanvasFilter::Duotone {
            shadows: "#000000".into(), midtones: "#FFFFFF".into(), highlights: "#FFFFFF".into(), strength: 1.0,
        })).expect("filter");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let p = &out.rgba[..4];
        assert!((p[0] as i32 - 255).abs() <= 5, "got {:?}", &out.rgba[..4]);
    }
}

#[cfg(test)]
mod gpu_curves_tests {
    use super::*;

    #[test]
    fn gpu_curves_invert_maps_mid_gray() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(8, 8, "#808080").expect("doc");
        doc.add_filter(FilterEntry::Plain(CanvasFilter::Curves {
            points: vec![[0.0, 1.0], [1.0, 0.0]],
        })).expect("filter");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let p = &out.rgba[..4];
        assert!((p[0] as i32 - 127).abs() <= 5, "got {:?}", &out.rgba[..4]);
    }
}

#[cfg(test)]
mod gpu_blur_tests {
    use super::*;

    #[test]
    fn gpu_blur_keeps_flat_gray() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(16, 16, "#808080").expect("doc");
        doc.add_filter(FilterEntry::Plain(CanvasFilter::Blur { radius: 3.0 })).expect("filter");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let p = &out.rgba[..4];
        assert!((p[0] as i32 - 128).abs() <= 6, "got {:?}", &out.rgba[..4]);
    }
}

#[cfg(test)]
mod gpu_effect_tests {
    use super::*;

    #[test]
    fn gpu_color_overlay_multiply_keeps_red() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(8, 8, "#000000").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 0.0, 0.0, 8.0, 8.0);
        spec.fill = Some("#ffffff".to_string());
        let id = doc.add_layer(spec).expect("layer").id.clone();
        doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::ColorOverlay {
            color: "#ff0000".into(), opacity: 1.0, blend: ude_core::BlendMode::Multiply,
        })).expect("effect");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let p = &out.rgba[..4];
        assert!(p[0] > 240 && p[1] < 15 && p[2] < 15, "got {:?}", &out.rgba[..4]);
    }

    #[test]
    fn gpu_color_overlay_replaces_opaque_layer() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(8, 8, "#000000").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 0.0, 0.0, 8.0, 8.0);
        spec.fill = Some("#ffffff".to_string());
        let id = doc.add_layer(spec).expect("layer").id.clone();
        doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::ColorOverlay {
            color: "#ff0000".into(), opacity: 1.0, blend: ude_core::BlendMode::Normal,
        })).expect("effect");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let p = &out.rgba[..4];
        assert!(p[0] > 240 && p[1] < 15 && p[2] < 15, "got {:?}", &out.rgba[..4]);
    }
}

#[cfg(test)]
mod gpu_stroke_tests {
    use super::*;

    #[test]
    fn gpu_center_stroke_is_a_band_not_fill() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(16, 16, "#000000").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 4.0, 4.0, 8.0, 8.0);
        spec.fill = Some("#ffffff".to_string());
        let id = doc.add_layer(spec).expect("layer").id.clone();
        doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::Stroke {
            color: "#ff0000".into(), opacity: 1.0, size: 2.0, position: ude_core::StrokePosition::Center, blend: ude_core::BlendMode::Normal,
        })).expect("effect");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let at = |x: usize, y: usize| { let i=(y*16+x)*4; [out.rgba[i],out.rgba[i+1],out.rgba[i+2]] };
        let edge = at(4, 8);
        let center = at(8, 8);
        assert!(edge[0] > 180 && edge[1] < 80, "edge {:?}", edge);
        assert!(center[0] > 230 && center[1] > 230, "center {:?}", center);
    }

    #[test]
    fn gpu_inside_stroke_stays_inside() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(16, 16, "#000000").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 4.0, 4.0, 8.0, 8.0);
        spec.fill = Some("#ffffff".to_string());
        let id = doc.add_layer(spec).expect("layer").id.clone();
        doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::Stroke {
            color: "#ff0000".into(), opacity: 1.0, size: 2.0, position: ude_core::StrokePosition::Inside, blend: ude_core::BlendMode::Normal,
        })).expect("effect");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let at = |x: usize, y: usize| { let i=(y*16+x)*4; [out.rgba[i],out.rgba[i+1],out.rgba[i+2]] };
        let edge = at(4, 8);
        let center = at(8, 8);
        assert!(edge[0] > 180 && edge[1] < 80, "edge {:?}", edge);
        assert!(center[0] > 230 && center[1] > 230, "center {:?}", center);
    }

    #[test]
    fn gpu_outside_stroke_appears_next_to_rect() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(16, 16, "#000000").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 6.0, 6.0, 4.0, 4.0);
        spec.fill = Some("#ffffff".to_string());
        let id = doc.add_layer(spec).expect("layer").id.clone();
        doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::Stroke {
            color: "#ff0000".into(), opacity: 1.0, size: 2.0, position: ude_core::StrokePosition::Outside, blend: ude_core::BlendMode::Normal,
        })).expect("effect");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let at = |x: usize, y: usize| { let i=(y*16+x)*4; [out.rgba[i],out.rgba[i+1],out.rgba[i+2],out.rgba[i+3]] };
        let band = at(4, 8);
        let inside = at(8, 8);
        assert!(band[0] > 180 && band[1] < 60, "band {:?}", band);
        assert!(inside[0] > 230 && inside[1] > 230, "inside {:?}", inside);
        assert_eq!(out.report.submit_count, 1, "stroke must stay on GPU");
    }
}

#[cfg(test)]
mod gpu_shadow_tests {
    use super::*;

    #[test]
    fn gpu_drop_shadow_offsets_without_blur() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(16, 16, "#000000").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 4.0, 4.0, 6.0, 6.0);
        spec.fill = Some("#ffffff".to_string());
        let id = doc.add_layer(spec).expect("layer").id.clone();
        doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::DropShadow {
            color: "#ff0000".into(), opacity: 1.0, angle: 0.0, distance: 4.0, spread: 0.0, size: 0.0, blend: ude_core::BlendMode::Normal,
        })).expect("effect");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let at = |x: usize, y: usize| { let i=(y*16+x)*4; [out.rgba[i],out.rgba[i+1],out.rgba[i+2]] };
        let below = at(7, 12);
        let above = at(7, 2);
        assert!(below[0] > 150, "below {:?}", below);
        assert!(above[0] < 60, "above {:?}", above);
        assert_eq!(out.report.submit_count, 1);
    }
}

#[cfg(test)]
mod gpu_shadow_blur_tests {
    use super::*;

    #[test]
    fn gpu_drop_shadow_with_blur_stays_gpu() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(32, 32, "#000000").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 8.0, 8.0, 10.0, 10.0);
        spec.fill = Some("#ffffff".to_string());
        let id = doc.add_layer(spec).expect("layer").id.clone();
        doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::DropShadow {
            color: "#ff0000".into(), opacity: 1.0, angle: 0.0, distance: 5.0, spread: 0.0, size: 3.0, blend: ude_core::BlendMode::Normal,
        })).expect("effect");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let at = |x: usize, y: usize| { let i=(y*32+x)*4; [out.rgba[i],out.rgba[i+1],out.rgba[i+2]] };
        let below = at(12, 20);
        assert!(below[0] > 40, "below {:?}", below);
        assert_eq!(out.report.submit_count, 1);
    }
}

#[cfg(test)]
mod gpu_glow_tests {
    use super::*;

    #[test]
    fn gpu_outer_glow_surrounds_rect() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(32, 32, "#000000").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 10.0, 10.0, 12.0, 12.0);
        spec.fill = Some("#ffffff".to_string());
        let id = doc.add_layer(spec).expect("layer").id.clone();
        doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::OuterGlow {
            color: "#ff0000".into(), opacity: 1.0, spread: 2.0, size: 3.0, blend: ude_core::BlendMode::Normal,
        })).expect("effect");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let at = |x: usize, y: usize| { let i=(y*32+x)*4; [out.rgba[i],out.rgba[i+1],out.rgba[i+2]] };
        let outside = at(16, 6);
        let center = at(16, 16);
        assert!(outside[0] > 30, "outside {:?}", outside);
        assert!(center[0] > 230 && center[1] > 230, "center {:?}", center);
        assert_eq!(out.report.submit_count, 1);
    }
}

#[cfg(test)]
mod gpu_inner_glow_tests {
    use super::*;

    #[test]
    fn gpu_inner_glow_stays_inside() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(32, 32, "#000000").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 8.0, 8.0, 16.0, 16.0);
        spec.fill = Some("#ffffff".to_string());
        let id = doc.add_layer(spec).expect("layer").id.clone();
        doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::InnerGlow {
            color: "#ff0000".into(), opacity: 1.0, choke: 2.0, size: 3.0, blend: ude_core::BlendMode::Normal,
        })).expect("effect");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let at = |x: usize, y: usize| { let i=(y*32+x)*4; [out.rgba[i],out.rgba[i+1],out.rgba[i+2]] };
        let edge = at(9, 16);
        let center = at(16, 16);
        let outside = at(4, 16);
        assert!(edge[0] > 150 && edge[1] < 100, "edge {:?}", edge);
        assert!(center[0] > 230 && center[1] > 230, "center {:?}", center);
        assert!(outside[0] < 40, "outside {:?}", outside);
        assert_eq!(out.report.submit_count, 1);
    }
}

#[cfg(test)]
mod gpu_scoped_filter_tests {
    use super::*;

    #[test]
    fn scoped_filter_runs_gpu_by_default() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(8, 8, "#808080").expect("doc");
        doc.add_filter(FilterEntry::Scoped {
            id: None,
            filter: CanvasFilter::Posterize { levels: 2 },
            scope: Some(ude_core::MaskSpec::Rect { x: 0.0, y: 0.0, w: 4.0, h: 8.0, corner_radius: 0.0, feather: 0.0, invert: false, opacity: 1.0 }),
        }).expect("filter");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let left = &out.rgba[..4];
        let right_idx = ((4 * 8 + 6) * 4) as usize;
        let right = &out.rgba[right_idx..right_idx + 4];
        assert_ne!(left[0], 128, "left should be filtered: {:?}", left);
        assert_eq!(right[0], 128, "right should stay unfiltered: {:?}", right);
        assert_eq!(out.report.submit_count, 1, "GPU mask/scope must stay in one submit");
    }
}

#[cfg(test)]
mod gpu_gradient_overlay_tests {
    use super::*;

    #[test]
    fn gpu_gradient_overlay_runs_horizontally() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(32, 16, "#000000").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 0.0, 0.0, 32.0, 16.0);
        spec.fill = Some("#ffffff".to_string());
        let id = doc.add_layer(spec).expect("layer").id.clone();
        doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::GradientOverlay {
            gradient: ude_core::GradientSpec { angle: 0.0, stops: vec!["#000000".into(), "#ffffff".into()], scale: 1.0, reverse: false },
            opacity: 1.0,
            blend: ude_core::BlendMode::Normal,
        })).expect("effect");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let at = |x: usize, y: usize| { let i=(y*32+x)*4; [out.rgba[i],out.rgba[i+1],out.rgba[i+2]] };
        let left = at(1, 8);
        let right = at(30, 8);
        assert!(left[0] < 40, "left {:?}", left);
        assert!(right[0] > 210, "right {:?}", right);
        assert_eq!(out.report.submit_count, 1);
    }
}

#[cfg(test)]
mod gpu_group_recorder_tests {
    use super::*;

    #[test]
    fn group_renders_without_nested_readback() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(32, 32, "#000000").expect("doc");
        let mut red = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 8.0, 8.0, 16.0, 16.0);
        red.id = Some("red".into());
        red.fill = Some("#ff0000".to_string());
        doc.add_layer(red).expect("layer");
        doc.group_layers(&["red".to_string()], Some("g".into()), Some("group".into())).expect("group");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let at = |x: usize, y: usize| { let i=(y*32+x)*4; [out.rgba[i],out.rgba[i+1],out.rgba[i+2]] };
        assert!(at(16, 16)[0] > 200, "center {:?}", at(16,16));
        assert!(at(2, 2)[0] < 30, "corner {:?}", at(2,2));
        assert_eq!(out.report.submit_count, 1);
    }
}

#[cfg(test)]
mod gpu_precomp_recorder_tests {
    use super::*;

    #[test]
    fn precomp_renders_without_nested_readback() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(32, 32, "#000000").expect("doc");
        let mut red = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 8.0, 8.0, 16.0, 16.0);
        red.id = Some("red".into());
        red.fill = Some("#ff0000".to_string());
        doc.add_layer(red).expect("layer");
        doc.group_layers(&["red".to_string()], Some("g".into()), Some("group".into())).expect("group");
        doc.precomp_from_group("g").expect("precomp");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        let at = |x: usize, y: usize| { let i=(y*32+x)*4; [out.rgba[i],out.rgba[i+1],out.rgba[i+2]] };
        assert!(at(16, 16)[0] > 200, "center {:?}", at(16,16));
        assert_eq!(out.report.submit_count, 1);
    }
}

#[cfg(test)]
mod complex_frame_tests {
    use super::*;

    #[test]
    fn complex_frame_is_deterministic_with_barriers() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(128, 96, "#101018").expect("doc");
        let mut ids = Vec::new();
        for i in 0..8u32 {
            let mut spec = ude_core::LayerSpec::new(
                if i % 2 == 0 { ude_core::LayerKind::Rect } else { ude_core::LayerKind::Ellipse },
                8.0 + (i % 4) as f32 * 26.0,
                8.0 + (i / 4) as f32 * 34.0,
                24.0,
                18.0,
            );
            spec.id = Some(format!("s{i}"));
            spec.fill = Some(format!("#{:02x}{:02x}{:02x}", 60 + i * 20, 120 + i * 10, 200 - i * 15));
            spec.opacity = 0.8;
            spec.mask = if i % 3 == 0 {
                Some(ude_core::MaskSpec::Rect { x: 8.0 + (i % 4) as f32 * 26.0, y: 8.0, w: 24.0, h: 18.0, corner_radius: 2.0, feather: 0.0, invert: false, opacity: 1.0 })
            } else { None };
            let id = doc.add_layer(spec).expect("layer").id.clone();
            if i % 2 == 0 {
                doc.add_effect(&id, ude_core::EffectEntry::Plain(ude_core::LayerEffect::ColorOverlay {
                    color: "#ff6688".into(), opacity: 0.35, blend: ude_core::BlendMode::Overlay,
                })).expect("overlay");
            }
            ids.push(id);
        }
        doc.group_layers(&ids[0..4].to_vec(), Some("g1".into()), Some("g1".into())).expect("g1");
        doc.group_layers(&["g1".to_string(), ids[4].clone()], Some("g2".into()), Some("g2".into())).expect("g2");
        doc.precomp_from_group("g2").expect("precomp");
        doc.add_filter(ude_core::FilterEntry::Plain(ude_core::CanvasFilter::FilmGrain { intensity: 0.2, amount: 0.1, seed: 3 })).expect("grain");
        doc.add_filter(ude_core::FilterEntry::Plain(ude_core::CanvasFilter::Posterize { levels: 6 })).expect("posterize");
        doc.add_filter(ude_core::FilterEntry::Scoped {
            id: None,
            filter: ude_core::CanvasFilter::HueSaturation { hue: 20.0, saturation: 0.1, lightness: 0.0 },
            scope: Some(ude_core::MaskSpec::Rect { x: 0.0, y: 0.0, w: 64.0, h: 96.0, corner_radius: 0.0, feather: 0.0, invert: false, opacity: 1.0 }),
        }).expect("scoped");
        let a = renderer.render(&doc, 1.0, Path::new(".")).expect("a");
        let b = renderer.render(&doc, 1.0, Path::new(".")).expect("b");
        assert_eq!(a.rgba, b.rgba, "repeat render must be deterministic");
        assert!(a.rgba.chunks(4).filter(|p| p[3] > 0).count() > 128 * 96 / 2);
        assert!(a.report.submit_count >= 2, "CPU barrier must be explicit");
    }
}

#[cfg(test)]
mod scene3d_frame_tests {
    use super::*;

    fn scene(mode: &str) -> ude_scene3d::Scene3d {
        serde_json::from_value(serde_json::json!({
            "camera": { "position": [0.0, 0.0, 4.0], "target": [0.0, 0.0, 0.0] },
            "objects": [{ "shape": "sphere", "position": [0.0, 0.0, 0.0], "size": [1.0, 1.0, 1.0], "color": "#ff4444" }],
            "render": { "mode": mode }
        })).expect("scene")
    }

    fn doc(mode: &str) -> Document {
        let mut doc = Document::new(64, 64, "#101010").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Scene3d, 0.0, 0.0, 64.0, 64.0);
        spec.scene3d = Some(scene(mode));
        doc.add_layer(spec).expect("layer");
        doc
    }

    #[test]
    fn scene3d_raster_records_single_submit() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let out = renderer.render(&doc("raster"), 1.0, Path::new(".")).expect("render");
        assert_eq!(out.report.submit_count, 1, "raster scene3d must use the frame encoder");
    }

    #[test]
    fn scene3d_pathtrace_records_single_submit_across_history() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let doc = doc("pathtrace");
        for pass in 0..2 {
            let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
            assert_eq!(out.report.submit_count, 1, "pathtrace pass {pass} must use the frame encoder");
        }
    }
}

#[cfg(test)]
mod texture_pool_tests {
    use super::*;

    #[test]
    fn transient_textures_are_reused_across_frames() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let mut doc = Document::new(32, 32, "#000000").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 0.0, 0.0, 32.0, 32.0);
        spec.fill = Some("#ffffff".to_string());
        doc.add_layer(spec).expect("layer");
        let first = renderer.render(&doc, 1.0, Path::new(".")).expect("first");
        let second = renderer.render(&doc, 1.0, Path::new(".")).expect("second");
        assert!(
            second.report.texture_count < first.report.texture_count,
            "pool did not reuse textures: first={} second={}",
            first.report.texture_count,
            second.report.texture_count
        );
    }
}

#[cfg(test)]
mod extension_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    struct Mark(Arc<AtomicBool>);

    impl FrameExtension for Mark {
        fn id(&self) -> &str { "test-mark" }
        fn record(&self, _ctx: &mut ExtensionContext<'_>) -> Result<Option<wgpu::Texture>> {
            self.0.store(true, Ordering::SeqCst);
            Ok(None)
        }
    }

    #[test]
    fn frame_extension_runs_before_readback() {
        let Ok(renderer) = GpuRenderer::new() else { return; };
        let ran = Arc::new(AtomicBool::new(false));
        renderer.add_extension(Box::new(Mark(ran.clone())));
        let mut doc = Document::new(8, 8, "#000000").expect("doc");
        let mut spec = ude_core::LayerSpec::new(ude_core::LayerKind::Rect, 0.0, 0.0, 8.0, 8.0);
        spec.fill = Some("#ffffff".to_string());
        doc.add_layer(spec).expect("layer");
        let out = renderer.render(&doc, 1.0, Path::new(".")).expect("render");
        assert!(ran.load(Ordering::SeqCst), "extension hook was not called");
        assert_eq!(out.rgba.len(), 8 * 8 * 4);
    }
}
