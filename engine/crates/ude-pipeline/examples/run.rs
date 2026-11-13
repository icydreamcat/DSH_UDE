use ude_pipeline::{run, PipelineOptions};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: run <image> <out.svg> [tol]"); std::process::exit(2); }
    let image = image::open(&args[1]).expect("image").to_rgba8();
    let tol = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let trace_dir = args.get(4).map(std::path::PathBuf::from);
    if let Some(dir) = &trace_dir { std::fs::create_dir_all(dir).unwrap(); }
    let out = run(&image, PipelineOptions { tolerance: tol, trace_dir }).expect("pipeline");
    std::fs::write(&args[2], out.svg).unwrap();
    println!("size={}x{} faces={}", out.width, out.height, out.faces);
}
