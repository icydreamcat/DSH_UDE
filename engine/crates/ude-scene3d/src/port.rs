//! Scene backend port: one request shape for CPU, wgpu and Vulkan paths.
//!
//! This is the boundary that keeps 3D backends from becoming separate tools.

use crate::{render_at, Scene3d};

#[derive(Debug, Clone, Copy)]
pub struct SceneRequest<'a> {
    pub scene: &'a Scene3d,
    pub width: u32,
    pub height: u32,
    pub frame: u32,
}

impl SceneRequest<'_> {
    pub fn validate(&self) -> Result<(), String> {
        if self.width == 0 || self.height == 0 || self.width > 4096 || self.height > 4096 {
            return Err("scene size must be in 1..=4096".to_string());
        }
        Ok(())
    }
}

pub trait ScenePort {
    fn backend(&self) -> &'static str;
    fn render_scene(&self, request: &SceneRequest<'_>) -> Result<Vec<u8>, String>;
}

pub struct CpuScenePort;

impl ScenePort for CpuScenePort {
    fn backend(&self) -> &'static str {
        "cpu"
    }

    fn render_scene(&self, request: &SceneRequest<'_>) -> Result<Vec<u8>, String> {
        request.validate()?;
        Ok(render_at(request.scene, request.width, request.height, request.frame))
    }
}
