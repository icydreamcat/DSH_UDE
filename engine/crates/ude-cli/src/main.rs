use std::path::PathBuf;
use std::process::ExitCode;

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
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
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
