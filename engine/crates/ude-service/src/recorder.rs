//! Standalone screen/window recorder service.
//!
//! First slice: Windows + FFmpeg (`gdigrab` video, `dshow` audio). The service owns
//! at most one child process; panel and MCP tools use the same instance. It is
//! deliberately independent from RenderGraph.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use ude_core::{Result, UdeError};

#[derive(Debug, Clone)]
pub struct RecordingConfig {
    pub source: String,
    pub audio: Option<String>,
    pub fps: u32,
    pub codec: String,
    pub bitrate_kbps: u32,
    pub output_dir: PathBuf,
}

struct ActiveRecording {
    id: String,
    child: Child,
    output: PathBuf,
    source: String,
    audio: Option<String>,
    codec: String,
    started: Instant,
}

pub struct RecorderService {
    active: Option<ActiveRecording>,
    last_output: Option<PathBuf>,
    counter: u64,
}

impl Default for RecorderService {
    fn default() -> Self {
        Self::new()
    }
}

impl RecorderService {
    pub fn new() -> Self {
        Self {
            active: None,
            last_output: None,
            counter: 0,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.active.is_some()
    }

    fn ffmpeg(workspace: &Path) -> Option<PathBuf> {
        if let Some(path) = std::env::var_os("FFMPEG_PATH") {
            let path = PathBuf::from(path);
            if path.exists() {
                return Some(path);
            }
        }
        for candidate in [
            workspace.join("tools").join("bin").join("ffmpeg.exe"),
            workspace.join("tools").join("bin").join("ffmpeg"),
        ] {
            if candidate.exists() {
                return Some(candidate);
            }
        }
        which("ffmpeg")
    }

    pub fn sources(&self, workspace: &Path) -> Value {
        let ffmpeg = Self::ffmpeg(workspace);
        let mut audio: Vec<Value> = Vec::new();
        if let Some(ffmpeg) = &ffmpeg {
            if cfg!(windows) {
                let output = Command::new(ffmpeg)
                    .args([
                        "-hide_banner",
                        "-list_devices",
                        "true",
                        "-f",
                        "dshow",
                        "-i",
                        "dummy",
                    ])
                    .output();
                if let Ok(output) = output {
                    let text = String::from_utf8_lossy(&output.stderr);
                    for line in text.lines() {
                        if let Some(name) = line.split("(audio)").next() {
                            if line.contains("(audio)") {
                                let name = name.rsplit('"').nth(1).unwrap_or(name.trim());
                                if !name.is_empty() {
                                    audio
                                        .push(json!({ "id": name, "name": name, "kind": "audio" }));
                                }
                            }
                        }
                    }
                }
            }
        }
        let windows = if cfg!(windows) {
            Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; Get-Process | Where-Object { $_.MainWindowTitle } | Select-Object -First 40 Id,MainWindowTitle | ConvertTo-Json -Compress",
                ])
                .output()
                .ok()
                .and_then(|output| String::from_utf8(output.stdout).ok())
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .map(|value| {
                    let list = value.as_array().cloned().unwrap_or_else(|| vec![value]);
                    list.into_iter()
                        .filter_map(|item| {
                            let title = item.get("MainWindowTitle")?.as_str()?.to_string();
                            let pid = item.get("Id")?.as_u64()?;
                            Some(json!({ "id": format!("window:{title}"), "name": title, "pid": pid, "kind": "window" }))
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        json!({
            "ok": true,
            "ffmpeg": ffmpeg.map(|path| path.display().to_string()),
            "displays": [{
                "id": "desktop",
                "name": "Primary display",
                "kind": "display"
            }],
            "windows": windows,
            "audio": audio,
            "notes": [
                "Windows first: gdigrab video + dshow audio.",
                "System loopback needs a loopback device; not enabled in this slice."
            ]
        })
    }

    pub fn start(&mut self, workspace: &Path, config: RecordingConfig) -> Result<Value> {
        if self.active.is_some() {
            return Err(UdeError::Unsupported(
                "a recording is already active".to_string(),
            ));
        }
        let ffmpeg = Self::ffmpeg(workspace)
            .ok_or_else(|| UdeError::Unsupported("ffmpeg_missing: set FFMPEG_PATH".to_string()))?;
        if !(1..=120).contains(&config.fps) {
            return Err(UdeError::InvalidDocument(
                "recording fps must be 1..=120".to_string(),
            ));
        }
        if !(100..=100_000).contains(&config.bitrate_kbps) {
            return Err(UdeError::InvalidDocument(
                "recording bitrate must be 100..=100000 kbps".to_string(),
            ));
        }
        let (encoder, extension) = match config.codec.to_ascii_lowercase().as_str() {
            "h264" => ("libx264", "mp4"),
            "h265" | "hevc" => ("libx265", "mp4"),
            "vp9" => ("libvpx-vp9", "webm"),
            "prores" => ("prores_ks", "mov"),
            other => {
                return Err(UdeError::Unsupported(format!(
                    "unsupported recording codec \"{other}\""
                )));
            }
        };
        let source = config.source.trim();
        if source.is_empty() {
            return Err(UdeError::InvalidDocument(
                "recording source is required".to_string(),
            ));
        }
        if cfg!(not(windows)) && source == "desktop" {
            return Err(UdeError::Unsupported(
                "desktop recording is Windows-first; backend not available".to_string(),
            ));
        }
        let output_dir = if config.output_dir.is_absolute() {
            config.output_dir.clone()
        } else {
            workspace.join(&config.output_dir)
        };
        std::fs::create_dir_all(&output_dir)?;
        self.counter += 1;
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0);
        let id = format!("rec-{timestamp}-{}", self.counter);
        let output = output_dir.join(format!("{id}.{extension}"));

        let mut command = Command::new(&ffmpeg);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        command.args(["-hide_banner", "-loglevel", "warning", "-y"]);
        if cfg!(windows) {
            command.args(["-f", "gdigrab", "-framerate", &config.fps.to_string()]);
            if let Some(window) = source.strip_prefix("window:") {
                command.args(["-i", &format!("title={window}")]);
            } else {
                command.args(["-i", "desktop"]);
            }
        } else {
            return Err(UdeError::Unsupported(
                "recording backend is Windows-first".to_string(),
            ));
        }
        if let Some(audio) = config
            .audio
            .as_deref()
            .filter(|value| !value.is_empty() && *value != "none")
        {
            command.args(["-f", "dshow", "-i", &format!("audio={audio}")]);
        }
        command.args([
            "-c:v",
            encoder,
            "-b:v",
            &format!("{}k", config.bitrate_kbps),
        ]);
        if encoder == "prores_ks" {
            command.args(["-profile:v", "3"]);
        } else {
            command.args(["-pix_fmt", "yuv420p"]);
        }
        if config.audio.is_some() {
            command.args(["-c:a", "aac", "-b:a", "192k"]);
        }
        command.arg(&output);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let child = command
            .spawn()
            .map_err(|error| UdeError::Unsupported(format!("recording start failed: {error}")))?;
        self.active = Some(ActiveRecording {
            id: id.clone(),
            child,
            output: output.clone(),
            source: source.to_string(),
            audio: config.audio.clone(),
            codec: config.codec.clone(),
            started: Instant::now(),
        });
        Ok(json!({
            "ok": true,
            "recording": true,
            "recordingId": id,
            "path": output.display().to_string(),
            "source": source,
            "audio": config.audio,
            "codec": config.codec,
            "fps": config.fps,
            "bitrateKbps": config.bitrate_kbps
        }))
    }

    pub fn status(&mut self) -> Value {
        let Some(active) = self.active.as_mut() else {
            return json!({
                "ok": true,
                "recording": false,
                "lastPath": self.last_output.as_ref().map(|path| path.display().to_string())
            });
        };
        let mut exited = None;
        if let Ok(Some(status)) = active.child.try_wait() {
            exited = Some(status);
        }
        let bytes = std::fs::metadata(&active.output)
            .map(|meta| meta.len())
            .unwrap_or(0);
        json!({
            "ok": true,
            "recording": exited.is_none(),
            "recordingId": active.id,
            "path": active.output.display().to_string(),
            "source": active.source,
            "audio": active.audio,
            "codec": active.codec,
            "elapsedMs": active.started.elapsed().as_millis(),
            "bytes": bytes,
            "exited": exited.map(|status| status.success())
        })
    }

    pub fn stop(&mut self) -> Result<Value> {
        let Some(mut active) = self.active.take() else {
            return Ok(json!({
                "ok": true,
                "recording": false,
                "lastPath": self.last_output.as_ref().map(|path| path.display().to_string())
            }));
        };
        if let Some(stdin) = active.child.stdin.as_mut() {
            let _ = stdin.write_all(b"q\n");
            let _ = stdin.flush();
        }
        let status = active.child.wait();
        self.last_output = Some(active.output.clone());
        Ok(json!({
            "ok": status.as_ref().map(|status| status.success()).unwrap_or(false),
            "recording": false,
            "recordingId": active.id,
            "path": active.output.display().to_string(),
            "bytes": std::fs::metadata(&active.output).map(|meta| meta.len()).unwrap_or(0),
            "elapsedMs": active.started.elapsed().as_millis(),
            "exit": status.map(|status| status.code()).unwrap_or(None)
        }))
    }
}

impl Drop for RecorderService {
    fn drop(&mut self) {
        if let Some(mut active) = self.active.take() {
            let _ = active.child.kill();
            let _ = active.child.wait();
        }
    }
}

fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for entry in std::env::split_paths(&path) {
        let candidate = entry.join(name);
        if candidate.exists() {
            return Some(candidate);
        }
        if cfg!(windows) {
            let exe = entry.join(format!("{name}.exe"));
            if exe.exists() {
                return Some(exe);
            }
        }
    }
    None
}
