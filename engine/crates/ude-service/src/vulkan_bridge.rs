//! Lazy, session-scoped bridge to the standalone Vulkan 3D renderer.
//!
//! The DLL is not loaded until the first Vulkan preview request. Once loaded,
//! its Vulkan device/context survives for the rest of the project session.

use std::ffi::c_void;
use std::path::Path;

use libloading::Library;
use serde_json::Value;
use ude_core::UdeError;
use ude_scene3d::{Scene3d, ScenePort, SceneRequest};

#[repr(C)]
struct UdeVkImage {
    data: *mut u8,
    len: usize,
    width: u32,
    height: u32,
}

type CreateFn = unsafe extern "C" fn(u32, u32) -> *mut c_void;
type RenderFn = unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut UdeVkImage) -> i32;
type FreeFn = unsafe extern "C" fn(*mut UdeVkImage);
type DestroyFn = unsafe extern "C" fn(*mut c_void);

pub struct VulkanBridge {
    _library: Library,
    handle: *mut c_void,
    render: RenderFn,
    free: FreeFn,
    destroy: DestroyFn,
    pub width: u32,
    pub height: u32,
}

impl VulkanBridge {
    pub fn load(width: u32, height: u32, workspace: &Path) -> Result<Self, UdeError> {
        let path = std::env::var_os("UDE_VULKAN_DLL")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                workspace
                    .join("tools")
                    .join("bin")
                    .join("ude_vulkan_3d.dll")
            });
        if !path.exists() {
            return Err(UdeError::Unsupported(format!(
                "Vulkan backend is not built at {}; set UDE_VULKAN_DLL",
                path.display()
            )));
        }
        let library = unsafe { Library::new(&path) }
            .map_err(|error| UdeError::Unsupported(format!("load Vulkan backend: {error}")))?;
        let create: CreateFn = unsafe {
            let symbol = library
                .get::<CreateFn>(b"ude_vk_create\0")
                .map_err(|error| UdeError::Unsupported(format!("ude_vk_create: {error}")))?;
            *symbol
        };
        let render: RenderFn = unsafe {
            let symbol = library
                .get::<RenderFn>(b"ude_vk_render_scene\0")
                .map_err(|error| UdeError::Unsupported(format!("ude_vk_render_scene: {error}")))?;
            *symbol
        };
        let free: FreeFn = unsafe {
            let symbol = library
                .get::<FreeFn>(b"ude_vk_free_image\0")
                .map_err(|error| UdeError::Unsupported(format!("ude_vk_free_image: {error}")))?;
            *symbol
        };
        let destroy: DestroyFn = unsafe {
            let symbol = library
                .get::<DestroyFn>(b"ude_vk_destroy\0")
                .map_err(|error| UdeError::Unsupported(format!("ude_vk_destroy: {error}")))?;
            *symbol
        };
        let handle = unsafe { create(width, height) };
        if handle.is_null() {
            return Err(UdeError::Gpu(
                "Vulkan backend could not create a device".to_string(),
            ));
        }
        Ok(Self {
            _library: library,
            handle,
            render,
            free,
            destroy,
            width,
            height,
        })
    }

    pub fn render(&self, scene: &Scene3d) -> Result<Vec<u8>, UdeError> {
        let json = serde_json::to_vec(scene)?;
        let mut image = UdeVkImage {
            data: std::ptr::null_mut(),
            len: 0,
            width: 0,
            height: 0,
        };
        let code = unsafe { (self.render)(self.handle, json.as_ptr(), json.len(), &mut image) };
        if code != 0 || image.data.is_null() {
            return Err(UdeError::Gpu(format!(
                "Vulkan render failed with code {code}"
            )));
        }
        let rgba = unsafe { std::slice::from_raw_parts(image.data, image.len).to_vec() };
        unsafe { (self.free)(&mut image) };
        Ok(rgba)
    }
}

impl ScenePort for VulkanBridge {
    fn backend(&self) -> &'static str {
        "vulkan"
    }

    fn render_scene(&self, request: &SceneRequest<'_>) -> std::result::Result<Vec<u8>, String> {
        if self.width != request.width || self.height != request.height {
            return Err(format!(
                "Vulkan backend is {}x{}, request is {}x{}",
                self.width, self.height, request.width, request.height
            ));
        }
        self.render(request.scene).map_err(|error| error.to_string())
    }
}

impl Drop for VulkanBridge {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.destroy)(self.handle) };
            self.handle = std::ptr::null_mut();
        }
    }
}

pub fn scene_from_value(value: &Value) -> Result<Scene3d, UdeError> {
    Ok(serde_json::from_value(value.clone())?)
}
