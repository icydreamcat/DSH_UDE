//! Offline frame rendering execution owned by the engine service.

use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ude_core::{Result, UdeError};

use crate::session::JobQueue;

#[allow(clippy::too_many_arguments)]
pub fn render_hard_frames(
    doc_path: &Path,
    frames_dir: &Path,
    frames: u32,
    scale: f32,
    workspace: &Path,
    cancelled: &AtomicBool,
    children: &Arc<Mutex<Vec<Child>>>,
    cache_enabled: bool,
    queue: &JobQueue,
    id: &str,
) -> Result<()> {
    let exe = std::env::current_exe()?;
    for frame in 0..frames {
        if cancelled.load(Ordering::SeqCst) {
            return Err(UdeError::Unsupported("cancelled".to_string()));
        }
        let frame_path = frames_dir.join(format!("frame-{frame:06}.png"));
        if cache_enabled && frame_path.exists() {
            continue;
        }
        let child = std::process::Command::new(&exe)
            .arg("render-frame")
            .arg("--doc")
            .arg(doc_path)
            .arg("--out")
            .arg(&frame_path)
            .arg("--frame")
            .arg(frame.to_string())
            .arg("--scale")
            .arg(scale.to_string())
            .arg("--base")
            .arg(workspace)
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|error| UdeError::Encode(format!("hard-cancel worker failed: {error}")))?;
        let pid = child.id();
        children.lock().expect("worker lock").push(child);
        let status = loop {
            if cancelled.load(Ordering::SeqCst) {
                if let Ok(mut workers) = children.lock()
                    && let Some(worker) = workers.iter_mut().find(|worker| worker.id() == pid)
                {
                    let _ = worker.kill();
                }
                return Err(UdeError::Unsupported("cancelled".to_string()));
            }
            let mut workers = children.lock().expect("worker lock");
            let Some(index) = workers.iter().position(|worker| worker.id() == pid) else {
                return Err(UdeError::Encode(
                    "hard-cancel worker disappeared".to_string(),
                ));
            };
            match workers[index].try_wait()? {
                Some(status) => {
                    let mut worker = workers.remove(index);
                    let _ = worker.wait();
                    break status;
                }
                None => {
                    drop(workers);
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        };
        if !status.success() {
            return Err(UdeError::Encode(format!(
                "hard-cancel worker exited with {status}"
            )));
        }
        let progress = 0.02 + 0.78 * ((frame + 1) as f32 / frames as f32);
        queue.update(id, "running", progress, 0, None);
    }
    Ok(())
}

