//! Vulkan scene backend lifecycle owned by the engine service.

use ude_core::{Result, UdeError};
use ude_scene3d::Scene3d;

use crate::session::Session;

pub fn ensure_vulkan(session: &mut Session, width: u32, height: u32) -> Result<()> {
    let workspace = session.workspace()?;
    let resize = session
        .vulkan
        .as_ref()
        .map(|backend| backend.width != width || backend.height != height)
        .unwrap_or(true);
    if resize {
        session.vulkan = None;
        session.vulkan = Some(crate::vulkan_bridge::VulkanBridge::load(
            width, height, &workspace,
        )?);
    }
    Ok(())
}

pub fn vulkan_render(
    session: &mut Session,
    scene: &Scene3d,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    let workspace = session.workspace()?;
    let resize = session
        .vulkan
        .as_ref()
        .map(|backend| backend.width != width || backend.height != height)
        .unwrap_or(true);
    if resize {
        session.vulkan = None;
        session.vulkan = Some(crate::vulkan_bridge::VulkanBridge::load(
            width, height, &workspace,
        )?);
    }
    let backend = session
        .vulkan
        .as_ref()
        .ok_or_else(|| UdeError::Gpu("Vulkan backend was not initialised".to_string()))?;
    use ude_scene3d::{ScenePort, SceneRequest};
    backend
        .render_scene(&SceneRequest { scene, width, height, frame: 0 })
        .map_err(UdeError::Unsupported)
}

