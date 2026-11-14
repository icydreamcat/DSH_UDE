//! Public post-frame extension point.
//!
//! Extensions are registered on `GpuRenderer` and run after the planned
//! CanvasFilter passes, before final readback. They receive the current final
//! texture view plus the native document/device/encoder and may return a new
//! final texture. This is the insertion point for future stylized passes and
//! external render features without editing the core layer loop.

use ude_core::{Document, Result};

pub struct ExtensionContext<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub document: &'a Document,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub input: &'a wgpu::TextureView,
    keep: &'a mut Vec<wgpu::Texture>,
}

impl<'a> ExtensionContext<'a> {
    pub(crate) fn new(
        device: &'a wgpu::Device,
        queue: &'a wgpu::Queue,
        encoder: &'a mut wgpu::CommandEncoder,
        document: &'a Document,
        width: u32,
        height: u32,
        scale: f32,
        input: &'a wgpu::TextureView,
        keep: &'a mut Vec<wgpu::Texture>,
    ) -> Self {
        Self { device, queue, encoder, document, width, height, scale, input, keep }
    }

    /// Keep a texture alive until the frame is submitted. Use this for any
    /// intermediate texture created by the extension.
    pub fn keep_texture(&mut self, texture: wgpu::Texture) {
        self.keep.push(texture);
    }
}

pub trait FrameExtension: Send + Sync {
    fn id(&self) -> &str;

    /// Record GPU work. Returning a texture replaces the final texture; return
    /// `None` to leave the input as final.
    fn record(&self, ctx: &mut ExtensionContext<'_>) -> Result<Option<wgpu::Texture>>;

}
