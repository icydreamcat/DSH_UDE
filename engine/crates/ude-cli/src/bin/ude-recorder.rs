#![cfg_attr(windows, windows_subsystem = "windows")]

#[path = "../recorder_server.rs"]
mod recorder_server;

use std::path::PathBuf;

fn main() {
    let mut port = 43118u16;
    let mut workspace: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                if let Some(value) = args.next() {
                    port = value.parse().unwrap_or(43118);
                }
            }
            "--workspace" => {
                workspace = args.next().map(PathBuf::from);
            }
            _ => {}
        }
    }
    let workspace = workspace
        .or_else(|| std::env::var_os("UDE_WORKSPACE").map(PathBuf::from))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    if let Err(_error) = recorder_server::serve_recorder(port, workspace) {
        std::process::exit(1);
    }
}
