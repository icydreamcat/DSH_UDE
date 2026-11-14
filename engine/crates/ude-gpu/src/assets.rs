//! Native asset bridge for render passes.
//!
//! Passes never open workspace files or spawn ffmpeg directly. They ask the
//! renderer's `AssetSource`; the default implementation is workspace-backed,
//! while services/tests can inject a different source.

use std::path::{Path, PathBuf};

use ude_core::{Result, UdeError};

use crate::{fnv1a, resolve_asset};

pub type RgbaImage = image::RgbaImage;

pub trait AssetSource {
    fn image(&self, src: &str) -> Result<RgbaImage>;
    fn video_frame(&self, src: &str, frame: u32, fps: &str) -> Result<RgbaImage>;
}

pub struct WorkspaceAssets {
    base_dir: PathBuf,
}

impl WorkspaceAssets {
    pub fn new(base_dir: impl Into<PathBuf>) -> Self {
        Self { base_dir: base_dir.into() }
    }

    fn ffmpeg(&self) -> String {
        std::env::var("FFMPEG_PATH")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| {
                let local = self.base_dir.join("tools").join("bin").join("ffmpeg.exe");
                let sibling = self
                    .base_dir
                    .parent()
                    .map(|parent| parent.join("tools").join("bin").join("ffmpeg.exe"));
                if local.exists() {
                    local.display().to_string()
                } else if sibling.as_ref().is_some_and(|path| path.exists()) {
                    sibling.expect("checked above").display().to_string()
                } else {
                    "ffmpeg".to_string()
                }
            })
    }
}

impl AssetSource for WorkspaceAssets {
    fn image(&self, src: &str) -> Result<RgbaImage> {
        let path = resolve_asset(&self.base_dir, src)?;
        Ok(image::open(&path)
            .map_err(|error| UdeError::Asset(format!("{}: {error}", path.display())))?
            .to_rgba8())
    }

    fn video_frame(&self, src: &str, frame: u32, fps: &str) -> Result<RgbaImage> {
        let path = resolve_asset(&self.base_dir, src)?;
        if !path.exists() {
            return Err(UdeError::Asset(format!(
                "video asset does not exist: {}",
                path.display()
            )));
        }
        let fps = fps
            .split_once('/')
            .and_then(|(n, d)| Some(n.parse::<f32>().ok()? / d.parse::<f32>().ok()?))
            .filter(|value| *value > 0.0)
            .unwrap_or(30.0);
        let seconds = frame as f32 / fps;
        let key = fnv1a(path.to_string_lossy().as_bytes());
        let cache_dir = self.base_dir.join("cache").join("video_frames");
        std::fs::create_dir_all(&cache_dir)?;
        let frame_path = cache_dir.join(format!("{key:016x}-{frame:06}.png"));
        if !frame_path.exists() {
            let output = std::process::Command::new(self.ffmpeg())
                .arg("-y")
                .arg("-ss")
                .arg(format!("{seconds}"))
                .arg("-i")
                .arg(&path)
                .arg("-frames:v")
                .arg("1")
                .arg(&frame_path)
                .output()
                .map_err(|error| {
                    if error.kind() == std::io::ErrorKind::NotFound {
                        UdeError::Unsupported("ffmpeg_missing".to_string())
                    } else {
                        UdeError::Io(error)
                    }
                })?;
            if !output.status.success() {
                return Err(UdeError::Asset(format!(
                    "ffmpeg could not decode video frame: {}",
                    String::from_utf8_lossy(&output.stderr)
                )));
            }
        }
        Ok(image::open(&frame_path)
            .map_err(|error| UdeError::Asset(format!("{}: {error}", frame_path.display())))?
            .to_rgba8())
    }
}
