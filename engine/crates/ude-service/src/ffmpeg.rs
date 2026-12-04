//! FFmpeg export execution owned by the engine service.

use std::io::Read;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};

use ude_core::{Result, UdeError};

#[derive(Debug, Clone)]
pub struct AudioInput {
    pub path: std::path::PathBuf,
    pub offset_seconds: f32,
    pub volume: f32,
}

pub fn run_ffmpeg(
    workspace: &Path,
    format: &str,
    fps: f32,
    temp: &Path,
    output: &Path,
    audio: &[AudioInput],
    cancel: &AtomicBool,
) -> Result<()> {
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let ffmpeg = std::env::var("FFMPEG_PATH")
        .ok()
        .filter(|path| !path.trim().is_empty())
        .unwrap_or_else(|| {
            let local = workspace.join("tools").join("bin").join("ffmpeg.exe");
            let sibling = workspace
                .parent()
                .map(|parent| parent.join("tools").join("bin").join("ffmpeg.exe"));
            if local.exists() {
                local.display().to_string()
            } else if sibling.as_ref().is_some_and(|path| path.exists()) {
                sibling.expect("checked above").display().to_string()
            } else {
                "ffmpeg".to_string()
            }
        });
    let pattern = temp.join("frame-%06d.png");
    let mut command = std::process::Command::new(&ffmpeg);
    command
        .arg("-y")
        .arg("-loglevel")
        .arg("error")
        .arg("-nostats")
        .arg("-framerate")
        .arg(format!("{fps}"))
        .arg("-i")
        .arg(&pattern);
    for track in audio {
        if track.offset_seconds > 0.0 {
            command
                .arg("-itsoffset")
                .arg(format!("{}", track.offset_seconds));
        } else if track.offset_seconds < 0.0 {
            command.arg("-ss").arg(format!("{}", -track.offset_seconds));
        }
        command.arg("-i").arg(&track.path);
    }
    match format {
        "mp4" => {
            command
                .arg("-vf")
                .arg("pad=ceil(iw/2)*2:ceil(ih/2)*2")
                .arg("-c:v")
                .arg("libx264")
                .arg("-crf")
                .arg("18")
                .arg("-preset")
                .arg("medium")
                .arg("-pix_fmt")
                .arg("yuv420p")
                .arg("-movflags")
                .arg("+faststart");
            if !audio.is_empty() {
                command.arg("-c:a").arg("aac").arg("-b:a").arg("192k");
            }
        }
        "webm" => {
            command
                .arg("-vf")
                .arg("pad=ceil(iw/2)*2:ceil(ih/2)*2")
                .arg("-c:v")
                .arg("libvpx-vp9")
                .arg("-pix_fmt")
                .arg("yuv420p")
                .arg("-b:v")
                .arg("0")
                .arg("-crf")
                .arg("30");
            if !audio.is_empty() {
                command.arg("-c:a").arg("libopus").arg("-b:a").arg("160k");
            }
        }
        "gif" => {
            command.arg("-vf").arg(format!(
                "fps={fps},pad=ceil(iw/2)*2:ceil(ih/2)*2,split[s0][s1];[s0]palettegen=stats_mode=single[p];[s1][p]paletteuse"
            ));
        }
        other => {
            return Err(UdeError::Unsupported(format!(
                "unsupported video format \"{other}\""
            )));
        }
    }
    if !audio.is_empty() {
        let mut filter = String::new();
        for (index, track) in audio.iter().enumerate() {
            if index > 0 {
                filter.push(';');
            }
            filter.push_str(&format!(
                "[{}:a]volume={}[a{}]",
                index + 1,
                track.volume,
                index
            ));
        }
        if audio.len() == 1 {
            filter.push_str(";[a0]anull[aout]");
        } else {
            let labels: String = (0..audio.len())
                .map(|index| format!("[a{index}]"))
                .collect();
            filter.push_str(&format!(
                ";{labels}amix=inputs={}:duration=longest[aout]",
                audio.len()
            ));
        }
        command
            .arg("-filter_complex")
            .arg(filter)
            .arg("-map")
            .arg("0:v:0")
            .arg("-map")
            .arg("[aout]")
            .arg("-shortest");
    } else {
        command.arg("-an");
    }
    command.arg(output);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            UdeError::Unsupported("ffmpeg_missing".to_string())
        } else {
            UdeError::Io(error)
        }
    })?;
    // Drain stderr on a worker. Reading only after the child exits deadlocks
    // once ffmpeg's diagnostics fill the pipe buffer.
    let stderr_reader = child.stderr.take().map(|mut stderr| {
        std::thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = stderr.read_to_end(&mut buffer);
            buffer
        })
    });
    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(UdeError::Unsupported("cancelled".to_string()));
        }
        match child.try_wait()? {
            Some(status) => {
                let stderr = stderr_reader
                    .map(|reader| reader.join().unwrap_or_default())
                    .unwrap_or_default();
                if !status.success() {
                    return Err(UdeError::Encode(format!(
                        "ffmpeg failed: {}",
                        String::from_utf8_lossy(&stderr)
                    )));
                }
                return Ok(());
            }
            None => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
}

