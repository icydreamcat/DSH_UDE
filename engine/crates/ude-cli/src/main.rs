use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod coord_protocol;
mod coord_state;
mod http_server;
mod recorder_server;
mod settings_store;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "ude", version, about = "UDE — Universal Design Engine (M1)")]
struct Cli {
    #[command(subcommand)]
    command: Command,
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
    /// Run the loopback HTTP JSON-RPC server (tool mode).
    Serve {
        #[arg(long, default_value_t = 43120)]
        port: u16,
        #[arg(long)]
        workspace: Option<PathBuf>,
        #[arg(long)]
        admin_token: Option<String>,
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

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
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
        Command::Serve { port, workspace, admin_token } => {
            let workspace = workspace.unwrap_or_else(|| {
                std::env::var("UDE_WORKSPACE").ok().filter(|value| !value.trim().is_empty())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join("output"))
            });
            let admin_token = admin_token
                .or_else(|| std::env::var("UDE_ADMIN_TOKEN").ok().filter(|v| !v.trim().is_empty()));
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
