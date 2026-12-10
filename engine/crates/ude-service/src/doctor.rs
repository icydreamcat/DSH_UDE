//! Environment self-check for `ude doctor`.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct DoctorCheck {
    pub name: String,
    pub status: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    pub ok: bool,
    pub checks: Vec<DoctorCheck>,
}

fn check(name: &str, status: &str, detail: impl Into<String>, fix: Option<&str>) -> DoctorCheck {
    DoctorCheck { name: name.into(), status: status.into(), detail: detail.into(), fix: fix.map(str::to_string) }
}

fn default_workspace() -> PathBuf {
    std::env::var("UDE_WORKSPACE").ok().filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join("output"))
}

pub fn run_doctor(workspace: Option<&Path>) -> DoctorReport {
    let workspace = workspace.map(Path::to_path_buf).unwrap_or_else(default_workspace);
    let mut checks = Vec::new();

    let workspace_check = if !workspace.exists() {
        check("workspace", "error", format!("workspace does not exist: {}", workspace.display()),
            Some("create the workspace or set UDE_WORKSPACE"))
    } else {
        let probe = workspace.join(".ude-doctor-write");
        match std::fs::write(&probe, b"ok").and_then(|_| std::fs::remove_file(&probe)) {
            Ok(()) => check("workspace", "ok", format!("writable: {}", workspace.display()), None),
            Err(error) => check("workspace", "error", format!("not writable: {error}"), Some("fix workspace permissions")),
        }
    };
    checks.push(workspace_check);

    let font = ude_gpu::system_font_summary();
    checks.push(if font.families > 0 {
        check("fonts", "ok", format!("{} families / {} faces", font.families, font.faces), None)
    } else {
        check("fonts", "error", "no system font families found", Some("install system fonts and restart UDE"))
    });

    checks.push(match crate::RenderService::new() {
        Ok(service) => check("gpu", "ok", format!("wgpu backend: {}", service.renderer_name()), None),
        Err(error) => check("gpu", "error", format!("wgpu adapter unavailable: {error}"), Some("install/update the GPU driver")),
    });

    let ffmpeg = std::env::var("FFMPEG_PATH").ok().filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let local = workspace.join("tools").join("bin").join("ffmpeg.exe");
            if local.is_file() { Some(local) } else { None }
        });
    let ffmpeg_program = ffmpeg.clone().unwrap_or_else(|| PathBuf::from("ffmpeg"));
    checks.push(match Command::new(&ffmpeg_program).arg("-version").output() {
        Ok(output) if output.status.success() => {
            let first = String::from_utf8_lossy(&output.stdout).lines().next().unwrap_or("ffmpeg").to_string();
            check("ffmpeg", "ok", first, None)
        }
        _ => check("ffmpeg", "warn", format!("not found: {}", ffmpeg_program.display()),
            Some("set FFMPEG_PATH or place ffmpeg.exe under <workspace>/tools/bin")),
    });

    let vulkan = std::env::var("UDE_VULKAN_DLL").ok().filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace.join("tools").join("bin").join("ude_vulkan_3d.dll"));
    checks.push(if vulkan.is_file() {
        check("vulkan", "ok", format!("found: {}", vulkan.display()), None)
    } else {
        check("vulkan", "warn", format!("not found: {}", vulkan.display()),
            Some("optional: set UDE_VULKAN_DLL or install the Vulkan native layer"))
    });

    let ok = !checks.iter().any(|item| item.status == "error");
    DoctorReport { ok, checks }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doctor_reports_all_five_checks_with_valid_shape() {
        let workspace = std::env::temp_dir().join(format!("ude-doctor-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&workspace);
        let report = run_doctor(Some(&workspace));
        assert_eq!(report.checks.len(), 5);
        let names: Vec<&str> = report.checks.iter().map(|check| check.name.as_str()).collect();
        assert_eq!(names, ["workspace", "fonts", "gpu", "ffmpeg", "vulkan"]);
        for check in &report.checks {
            assert!(matches!(check.status.as_str(), "ok" | "warn" | "error"));
            assert!(!check.detail.is_empty());
        }
        assert_eq!(report.ok, !report.checks.iter().any(|check| check.status == "error"));
        let _ = std::fs::remove_dir_all(&workspace);
    }
}
