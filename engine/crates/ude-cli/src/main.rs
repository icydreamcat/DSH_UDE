use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod recorder_server;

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
        Command::RenderFrame {
            doc,
            out,
            frame,
            scale,
            base,
        } => {
            let base = base
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
            match ude_mcp::render_frame_file(&doc, &out, frame, scale, &base) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("ude: {}: {error}", error.code());
                    ExitCode::FAILURE
                }
            }
        }
    }
}
