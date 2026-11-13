use std::path::Path;
use ude_core::Document;

fn main() {
    let doc = Document::new(320, 240, "#ffffff").expect("doc");
    let options = ude_service::benchmark::BenchmarkOptions { frames: 2, scale: 1.0 };
    match ude_service::benchmark::run(&doc, Path::new("."), &options) {
        Ok(r) => println!("frames={} mean_ms={:.1} p95_ms={:.1}", r.frames, r.mean_ms, r.p95_ms),
        Err(e) => println!("benchmark unavailable: {}: {e}", e.code()),
    }
}
