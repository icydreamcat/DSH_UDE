//! Loopback HTTP JSON-RPC server for `ude serve` (tool mode).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use ude_service::EngineService;

const MAX_BODY: usize = 4 * 1024 * 1024;

pub fn serve(port: u16, workspace: PathBuf) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|error| format!("bind 127.0.0.1:{port}: {error}"))?;
    eprintln!("ude serve listening on http://127.0.0.1:{port}");
    serve_listener(listener, workspace)
}

pub fn serve_listener(listener: TcpListener, workspace: PathBuf) -> Result<(), String> {
    std::fs::create_dir_all(&workspace)
        .map_err(|error| format!("workspace {}: {error}", workspace.display()))?;
    let mut sessions: HashMap<String, EngineService> = HashMap::new();
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue; };
        let Ok(clone) = stream.try_clone() else { continue; };
        let mut reader = BufReader::new(clone);
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).is_err() { continue; }
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or("");
        let path = parts.next().unwrap_or("");
        let mut content_length = 0usize;
        let mut session_id = "default".to_string();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() || line.trim().is_empty() { break; }
            let lower = line.to_ascii_lowercase();
            if let Some(value) = lower.strip_prefix("content-length:") {
                content_length = value.trim().parse().unwrap_or(0);
            }
            if let Some(value) = lower.strip_prefix("x-ude-session:") {
                session_id = value.trim().to_string();
            }
        }
        if content_length > MAX_BODY {
            let _ = write_response(&mut stream, 413, &json!({"error":"request body exceeds 4 MiB"}));
            continue;
        }
        let mut body = vec![0u8; content_length];
        if content_length > 0 && reader.read_exact(&mut body).is_err() { continue; }
        let response = match (method, path) {
            ("GET", "/health") => (200, json!({
                "ok": true,
                "mode": "tool",
                "version": env!("CARGO_PKG_VERSION"),
                "sessions": sessions.keys().cloned().collect::<Vec<_>>(),
            })),
            ("GET", "/manifest") => {
                let session = session_for(&mut sessions, "default", &workspace);
                (200, ude_mcp::tool_manifest(session))
            }
            ("POST", "/rpc") => {
                let Ok(message) = serde_json::from_slice::<Value>(&body) else {
                    let _ = write_response(&mut stream, 400, &json!({
                        "jsonrpc": "2.0", "id": null,
                        "error": { "code": -32700, "message": "parse error" }
                    }));
                    continue;
                };
                if let Some(id) = message.get("params").and_then(Value::as_object)
                    .and_then(|params| params.get("_session")).and_then(Value::as_str)
                {
                    session_id = id.to_string();
                }
                let session = session_for(&mut sessions, &session_id, &workspace);
                let response = ude_mcp::handle_jsonrpc(session, message);
                (200, response.unwrap_or(Value::Null))
            }
            _ => (404, json!({"error":"not found"})),
        };
        let _ = write_response(&mut stream, response.0, &response.1);
    }
    Ok(())
}

fn session_for<'a>(sessions: &'a mut HashMap<String, EngineService>, id: &str, workspace: &Path) -> &'a mut EngineService {
    sessions.entry(id.to_string()).or_insert_with(|| {
        let mut service = EngineService::with_workspace(workspace);
        service.set_design_mode("tool".to_string());
        service.set_plan_lock(false);
        service
    })
}

fn write_response(stream: &mut std::net::TcpStream, status: u16, value: &Value) -> std::io::Result<()> {
    let payload = serde_json::to_vec(value).unwrap_or_else(|_| b"null".to_vec());
    let reason = match status { 200 => "OK", 400 => "Bad Request", 404 => "Not Found", 413 => "Payload Too Large", _ => "Error" };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    fn request(port: u16, method: &str, path: &str, session: Option<&str>, body: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let mut head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
        if let Some(session) = session { head.push_str(&format!("X-UDE-Session: {session}\r\n")); }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).expect("head");
        stream.write_all(body.as_bytes()).expect("body");
        let mut response = String::new();
        stream.read_to_string(&mut response).expect("response");
        response
    }

    fn json_body(response: &str) -> Value {
        let body = response.split_once("\r\n\r\n").expect("headers").1;
        serde_json::from_str(body).expect("json")
    }

    #[test]
    fn health_manifest_and_stateful_sessions() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let workspace = std::env::temp_dir().join(format!("ude-http-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&workspace);
        std::thread::spawn(move || { let _ = serve_listener(listener, workspace); });
        std::thread::sleep(std::time::Duration::from_millis(150));

        let health = json_body(&request(port, "GET", "/health", None, ""));
        assert_eq!(health["ok"], true);
        assert_eq!(health["mode"], "tool");
        let manifest = json_body(&request(port, "GET", "/manifest", None, ""));
        assert!(manifest["toolCount"].as_u64().unwrap_or(0) > 0);

        let create = json_body(&request(port, "POST", "/rpc", Some("a"), r##"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"doc_create","arguments":{"width":32,"height":24,"background":"#000000"}}}"##));
        assert_eq!(create["result"]["isError"], false);
        let rpc = |id: u64, name: &str, args: Value| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}}).to_string();
        let add = json_body(&request(port, "POST", "/rpc", Some("a"), &rpc(2, "layer_add", json!({"x":1,"y":1,"w":10,"h":10,"fill":"#F00"}))));
        assert_eq!(add["result"]["isError"], false);
        let state = json_body(&request(port, "POST", "/rpc", Some("a"), &rpc(3, "doc_get", json!({"mode":"summary"}))));
        let state_text = state["result"]["content"][0]["text"].as_str().unwrap_or("");
        let state_json: Value = serde_json::from_str(state_text).expect("summary");
        assert_eq!(state_json["summary"]["layerCount"], 1);

        let _b = json_body(&request(port, "POST", "/rpc", Some("b"), &rpc(4, "doc_create", json!({"width":8,"height":8,"background":"#000"}))));
        let b_state = json_body(&request(port, "POST", "/rpc", Some("b"), &rpc(5, "doc_get", json!({"mode":"summary"}))));
        let text = b_state["result"]["content"][0]["text"].as_str().unwrap_or("");
        let parsed: Value = serde_json::from_str(text).expect("summary");
        assert_eq!(parsed["summary"]["layerCount"], 0);
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("ude-http-{}", std::process::id())));
    }
}
