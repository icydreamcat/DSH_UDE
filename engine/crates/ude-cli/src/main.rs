use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

mod coord_protocol;
mod coord_state;
mod dispatch;
mod dispatcher;
mod http_server;
mod recorder_server;
mod settings_store;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "ude", version, about = "UDE — Universal Design Engine (M1)")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the MCP server.
    Mcp {
        /// Use newline-delimited JSON over stdio.
        #[arg(long)]
        stdio: bool,
    },
    /// Print the concrete workspace/output/build/experiment roots.
    Paths,
    /// Print the direct-call capability manifest (tool mode).
    ToolManifest,
    /// Build readable local font annotation sheets.
    FontCatalog {
        #[arg(long)]
        output: Option<PathBuf>,
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Import validated AI annotations into the local font catalog.
    FontCatalogImport {
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Render one frame from a document snapshot (isolated worker).
    RenderFrame {
        #[arg(long)]
        doc: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, default_value_t = 1.0)]
        scale: f32,
        #[arg(long)]
        base: Option<PathBuf>,
    },
    /// Benchmark a full document through RenderService.
    Benchmark {
        #[arg(long)] doc: PathBuf,
        #[arg(long)] base: Option<PathBuf>,
        #[arg(long, default_value_t = 5)] frames: usize,
        #[arg(long, default_value_t = 1.0)] scale: f32,
    },
    /// Flatten an image to the frozen vector baseline.
    VectorFlatten {
        #[arg(long)] input: PathBuf,
        #[arg(long)] output: PathBuf,
        #[arg(long, default_value_t = 4)] scale: u32,
        #[arg(long, default_value_t = 20.0)] tolerance: f32,
        #[arg(long, default_value_t = 256)] colors: usize,
    },
    /// Standalone magic wand selection.
    Wand {
        #[arg(long)] input: PathBuf,
        #[arg(long)] output: PathBuf,
        #[arg(long)] x: u32,
        #[arg(long)] y: u32,
        #[arg(long, default_value_t = 20.0)] tolerance: f32,
    },
    /// Start (or attach to) UDE Control Plane and open Web Studio in the browser.
    Studio {
        #[arg(long, default_value_t = 43120)]
        port: u16,
        #[arg(long)]
        workspace: Option<PathBuf>,
        #[arg(long)]
        admin_token: Option<String>,
        #[arg(long)]
        no_open: bool,
    },
    /// Run the loopback HTTP JSON-RPC server (pro mode).
    Serve {
        #[arg(long, default_value_t = 43120)]
        port: u16,
        #[arg(long)]
        workspace: Option<PathBuf>,
        #[arg(long)]
        admin_token: Option<String>,
        #[arg(long)]
        open: bool,
    },
    /// Run environment self-checks and print JSON.
    Doctor {
        #[arg(long)]
        workspace: Option<PathBuf>,
    },
    /// Standalone recording control service for the DSH Settings panel.
    Recorder {
        #[command(subcommand)]
        action: RecorderCommand,
    },
}

#[derive(Debug, Subcommand)]
enum RecorderCommand {
    Serve {
        #[arg(long, default_value_t = 43118)]
        port: u16,
        #[arg(long)]
        workspace: Option<PathBuf>,
    },
}

fn resolve_workspace(workspace: Option<PathBuf>) -> PathBuf {
    workspace.unwrap_or_else(|| {
        std::env::var("UDE_WORKSPACE").ok().filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join("output"))
    })
}

fn should_open_browser(no_open: bool) -> bool {
    !no_open
        && !std::env::var("UDE_NO_OPEN").is_ok_and(|v| v == "1")
        && std::env::var("CI").is_err()
}

fn probe_health(port: u16, timeout: Duration) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, timeout) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let req = format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut buf = [0u8; 256];
    let Ok(n) = stream.read(&mut buf) else {
        return false;
    };
    let head = String::from_utf8_lossy(&buf[..n]);
    head.lines().next().is_some_and(|line| line.contains(" 200"))
}

fn open_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let res = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let res = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let res = std::process::Command::new("xdg-open").arg(url).spawn();
    if let Err(err) = res {
        eprintln!("ude studio: failed to open browser for {url}: {err}");
    }
}

fn spawn_open_when_ready(port: u16, studio_url: String) {
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if probe_health(port, Duration::from_millis(200)) {
                open_browser(&studio_url);
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}

fn env_admin_token(explicit: Option<String>) -> Option<String> {
    explicit.or_else(|| std::env::var("UDE_ADMIN_TOKEN").ok().filter(|v| !v.trim().is_empty()))
}

fn run_studio(port: u16, workspace: Option<PathBuf>, admin_token: Option<String>, no_open: bool) -> ExitCode {
    let studio_url = format!("http://127.0.0.1:{port}/studio");
    let open = should_open_browser(no_open);
    if probe_health(port, Duration::from_millis(300)) {
        eprintln!("ude studio: control plane already running at http://127.0.0.1:{port}");
        if open {
            open_browser(&studio_url);
        }
        return ExitCode::SUCCESS;
    }
    let workspace = resolve_workspace(workspace);
    let admin_token = env_admin_token(admin_token);
    if open {
        spawn_open_when_ready(port, studio_url);
    }
    match http_server::serve_with_options(port, workspace, admin_token) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => { eprintln!("ude studio: {error}"); ExitCode::FAILURE }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let Some(command) = cli.command else {
        return run_studio(43120, None, None, false);
    };
    match command {
        Command::Paths => {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            let output = std::env::var("UDE_WORKSPACE")
                .ok()
                .filter(|value| !value.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| cwd.join("output"));
            let root = if output.file_name().is_some_and(|name| name == "output") {
                output
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| output.clone())
            } else {
                output.clone()
            };
            let paths = serde_json::json!({
                "workspace": root,
                "output": output,
                "build": output.join("build"),
                "experiments": root.join("experiments"),
                "tools": root.join("tools").join("bin"),
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&paths).unwrap_or_default()
            );
            ExitCode::SUCCESS
        }
        Command::ToolManifest => {
            let session = ude_service::EngineService::new();
            let manifest = ude_mcp::tool_manifest(&session);
            println!("{}", serde_json::to_string_pretty(&manifest).unwrap_or_default());
            ExitCode::SUCCESS
        }
        Command::FontCatalog { output, limit } => {
            let output = output.unwrap_or_else(|| {
                std::env::var("UDE_WORKSPACE")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
                    .join("cache").join("fonts")
            });
            let options = ude_service::font_catalog::FontCatalogOptions { output, limit };
            match ude_service::font_catalog::build(options) {
                Ok(build) => {
                    println!("{}", serde_json::to_string_pretty(&build).unwrap_or_default());
                    ExitCode::SUCCESS
                }
                Err(error) => { eprintln!("ude: {}: {error}", error.code()); ExitCode::FAILURE }
            }
        }
        Command::FontCatalogImport { file, output } => {
            let output = output.unwrap_or_else(|| {
                std::env::var("UDE_WORKSPACE")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
                    .join("cache").join("fonts")
            });
            let raw = match std::fs::read(&file) {
                Ok(raw) => raw,
                Err(error) => { eprintln!("ude: cannot read {}: {error}", file.display()); return ExitCode::FAILURE; }
            };
            let value: serde_json::Value = match serde_json::from_slice(&raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("ude: invalid annotation JSON: {error}"); return ExitCode::FAILURE; }
            };
            let annotations_value = value.get("annotations").cloned().unwrap_or(value);
            let annotations: Vec<ude_service::font_catalog::FontAnnotation> = match serde_json::from_value(annotations_value) {
                Ok(value) => value,
                Err(error) => { eprintln!("ude: invalid annotations: {error}"); return ExitCode::FAILURE; }
            };
            match ude_service::font_catalog::import(&output, &annotations) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default()); ExitCode::SUCCESS }
                Err(error) => { eprintln!("ude: {}: {error}", error.code()); ExitCode::FAILURE }
            }
        }
        Command::Mcp { stdio } => {
            if !stdio {
                eprintln!("ude mcp: only --stdio is supported in M1");
                return ExitCode::from(2);
            }
            match ude_mcp::serve_stdio() {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("ude: {}: {error}", error.code());
                    ExitCode::FAILURE
                }
            }
        }
        Command::Studio { port, workspace, admin_token, no_open } => {
            run_studio(port, workspace, admin_token, no_open)
        }
        Command::Serve { port, workspace, admin_token, open } => {
            let workspace = resolve_workspace(workspace);
            let admin_token = env_admin_token(admin_token);
            if open && should_open_browser(false) {
                spawn_open_when_ready(port, format!("http://127.0.0.1:{port}/studio"));
            }
            match http_server::serve_with_options(port, workspace, admin_token) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => { eprintln!("ude serve: {error}"); ExitCode::FAILURE }
            }
        }
        Command::Doctor { workspace } => {
            let report = ude_service::doctor::run_doctor(workspace.as_deref());
            println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
            if report.ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Command::Recorder { action } => match action {
            RecorderCommand::Serve { port, workspace } => {
                let workspace = workspace
                    .or_else(|| std::env::var_os("UDE_WORKSPACE").map(PathBuf::from))
                    .unwrap_or_else(|| {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                    });
                match recorder_server::serve_recorder(port, workspace) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(error) => {
                        eprintln!("ude recorder: {error}");
                        ExitCode::FAILURE
                    }
                }
            }
        },
        Command::Benchmark { doc, base, frames, scale } => {
            let base = base.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
            let options = ude_service::benchmark::BenchmarkOptions { frames, scale };
            match ude_service::benchmark::run_json(&doc, &base, &options) {
                Ok(r) => {
                    println!("frames={} total_ms={:.1} mean_ms={:.1} p95_ms={:.1} min_ms={:.1} max_ms={:.1}",
                        r.frames, r.total_ms, r.mean_ms, r.p95_ms, r.min_ms, r.max_ms);
                    ExitCode::SUCCESS
                }
                Err(e) => { eprintln!("ude: {}: {e}", e.code()); ExitCode::FAILURE }
            }
        }
        Command::VectorFlatten { input, output, scale, tolerance, colors } => {
            let options = ude_service::vector::FlattenOptions { scale, tolerance, colors };
            match ude_service::vector::flatten(&input, &output, &options) {
                Ok(r) => { println!("size={}x{} regions={}", r.width, r.height, r.regions); ExitCode::SUCCESS }
                Err(e) => { eprintln!("ude: {}: {e}", e.code()); ExitCode::FAILURE }
            }
        }
        Command::Wand { input, output, x, y, tolerance } => {
            let options = ude_service::vector::WandOptions { x, y, tolerance };
            match ude_service::vector::wand(&input, &output, &options) {
                Ok(r) => { println!("selected={} partial={}", r.selected, r.partial); ExitCode::SUCCESS }
                Err(e) => { eprintln!("ude: {}: {e}", e.code()); ExitCode::FAILURE }
            }
        }
        Command::RenderFrame {
            doc,
            out,
            frame,
            scale,
            base,
        } => {
            let base = base
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
            match ude_service::render_frame_file(&doc, &out, frame, scale, &base) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("ude: {}: {error}", error.code());
                    ExitCode::FAILURE
                }
            }
        }
    }
}
