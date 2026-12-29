use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};

pub fn serve_recorder(port: u16, workspace: PathBuf) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|error| format!("bind 127.0.0.1:{port}: {error}"))?;
    let mut recorder = ude_service::recorder::RecorderService::new();
    eprintln!("ude recorder listening on http://127.0.0.1:{port}");
    for stream in listener.incoming() {
        let mut stream = match stream {
            Ok(stream) => stream,
            Err(_) => continue,
        };
        let mut reader = BufReader::new(match stream.try_clone() {
            Ok(clone) => clone,
            Err(_) => continue,
        });
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).is_err() {
            continue;
        }
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or("");
        let path = parts.next().unwrap_or("");
        let mut content_length = 0usize;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                content_length = value.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0u8; content_length];
        if content_length > 0 && reader.read_exact(&mut body).is_err() {
            continue;
        }
        let response = handle_recorder_request(&mut recorder, &workspace, method, path, &body);
        let payload = serde_json::to_vec(&response).unwrap_or_else(|_| b"{\"ok\":false}".to_vec());
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&payload);
    }
    Ok(())
}

pub(crate) fn handle_recorder_request(
    recorder: &mut ude_service::recorder::RecorderService,
    workspace: &Path,
    method: &str,
    path: &str,
    body: &[u8],
) -> serde_json::Value {
    match (method, path) {
        ("GET", "/sources") => recorder.sources(workspace),
        ("GET", "/status") => recorder.status(),
        ("POST", "/stop") => recorder
            .stop()
            .unwrap_or_else(|error| serde_json::json!({ "ok": false, "error": error.to_string() })),
        ("POST", "/start") => {
            let args: serde_json::Value = match serde_json::from_slice(body) {
                Ok(value) => value,
                Err(error) => {
                    return serde_json::json!({ "ok": false, "error": format!("invalid JSON: {error}") });
                }
            };
            let source = args
                .get("source")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            if source.is_empty() {
                return serde_json::json!({ "ok": false, "error": "source is required" });
            }
            let output = args
                .get("outputDir")
                .and_then(|value| value.as_str())
                .unwrap_or("output/recordings");
            let output_dir = if Path::new(output).is_absolute() {
                PathBuf::from(output)
            } else {
                workspace.join(output)
            };
            let config = ude_service::recorder::RecordingConfig {
                source: source.to_string(),
                audio: args
                    .get("audio")
                    .and_then(|value| value.as_str())
                    .map(str::to_string),
                fps: args
                    .get("fps")
                    .and_then(|value| value.as_u64())
                    .unwrap_or(30) as u32,
                codec: args
                    .get("codec")
                    .and_then(|value| value.as_str())
                    .unwrap_or("h264")
                    .to_string(),
                bitrate_kbps: args
                    .get("bitrateKbps")
                    .and_then(|value| value.as_u64())
                    .unwrap_or(12000) as u32,
                output_dir,
            };
            recorder.start(workspace, config).unwrap_or_else(
                |error| serde_json::json!({ "ok": false, "error": error.to_string() }),
            )
        }
        _ => serde_json::json!({ "ok": false, "error": "not found" }),
    }
}
