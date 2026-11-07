//! Thin Rust bridge to the vendored drawai trace core.
//!
//! The JS core is the quality oracle; this module only translates its
//! `includeDrawing` output into UDE path layers.  If Node is unavailable the
//! caller falls back to the native simplified tracer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use ude_core::{LayerKind, LayerSpec, PathSpec, Result, UdeError};

pub struct DrawaiOutput {
    pub layers: Vec<LayerSpec>,
    pub metrics: Value,
    pub trace_id: String,
}

fn node() -> Option<String> {
    if let Ok(value) = std::env::var("UDE_NODE") {
        if !value.trim().is_empty() { return Some(value); }
    }
    if let Ok(value) = std::env::var("NODE") {
        if !value.trim().is_empty() { return Some(value); }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let bundled = Path::new(&profile)
            .join(".dsh")
            .join("dsh-runtimes")
            .join("dsh-primary-runtime")
            .join("dependencies")
            .join("node")
            .join("bin")
            .join("node.exe");
        if bundled.is_file() { return Some(bundled.to_string_lossy().to_string()); }
    }
    None
}

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("vendor")
        .join("drawai")
        .join("trace_cli.mjs")
}

pub fn trace(path: &Path, options: &Value) -> Result<DrawaiOutput> {
    let node = node().unwrap_or_else(|| "node".to_string());
    let output = Command::new(node)
        .arg(script())
        .arg(path)
        .arg(serde_json::to_string(options)?)
        .output()
        .map_err(|error| UdeError::Unsupported(format!("drawai trace node unavailable: {error}")))?;
    if !output.status.success() {
        return Err(UdeError::InvalidDocument(format!(
            "drawai trace failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let value: Value = serde_json::from_slice(&output.stdout)?;
    let drawing = value
        .get("drawing")
        .ok_or_else(|| UdeError::InvalidDocument("drawai trace returned no drawing".to_string()))?;
    let view = drawing
        .get("viewBox")
        .and_then(Value::as_array)
        .ok_or_else(|| UdeError::InvalidDocument("drawai drawing has no viewBox".to_string()))?;
    let width = view.get(2).and_then(Value::as_f64).unwrap_or(1.0).max(1.0) as f32;
    let height = view.get(3).and_then(Value::as_f64).unwrap_or(1.0).max(1.0) as f32;
    let fills = drawing
        .get("fills")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let steps = drawing
        .get("steps")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut by_fill: BTreeMap<usize, Vec<Vec<[f32; 2]>>> = BTreeMap::new();
    for step in steps {
        let layer = step.get("layer").and_then(Value::as_u64).unwrap_or(0) as usize;
        let Some(d) = step.get("d").and_then(Value::as_str) else { continue; };
        let loops = parse_path(d, width, height);
        if loops.is_empty() { continue; }
        by_fill.entry(layer).or_default().extend(loops);
    }
    let mut layers = Vec::new();
    for (index, loops) in by_fill {
        if loops.is_empty() { continue; }
        let fill = fills.get(index).and_then(Value::as_str).unwrap_or("#000000").to_string();
        let Some(first) = loops.first() else { continue; };
        if first.len() < 3 { continue; }
        let mut subpaths = Vec::new();
        for loop_points in loops.iter().skip(1) {
            if loop_points.len() >= 3 { subpaths.push(loop_points.clone()); }
        }
        let mut spec = LayerSpec::new(LayerKind::Path, 0.0, 0.0, width, height);
        spec.id = Some(format!("drawai-{index:02}"));
        spec.name = Some(format!("drawai/{fill}"));
        spec.path = Some(PathSpec {
            points: first.clone(),
            subpaths,
            fill: Some(fill.clone()),
            holes: Vec::new(),
            fill_rule: "nonzero".to_string(),
            stroke: "#00000000".to_string(),
            width: 0.01,
            closed: true,
            progress: 1.0,
            curves: Vec::new(),
            width_profile: Vec::new(),
            dash: Vec::new(),
        });
        layers.push(spec);
    }
    if layers.is_empty() {
        return Err(UdeError::InvalidDocument("drawai trace produced no paths".to_string()));
    }
    let source = std::fs::read(path).unwrap_or_default();
    let mut hash = 1469598103934665603u64;
    for byte in source {
        hash = (hash ^ u64::from(byte)).wrapping_mul(1099511628211);
    }
    let metrics = value.get("metrics").cloned().unwrap_or_else(|| json!({}));
    Ok(DrawaiOutput {
        layers,
        metrics,
        trace_id: format!("{hash:016x}"),
    })
}

fn parse_path(data: &str, width: f32, height: f32) -> Vec<Vec<[f32; 2]>> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in data.chars() {
        if ch.is_ascii_alphabetic() {
            if !current.is_empty() { tokens.push(std::mem::take(&mut current)); }
            tokens.push(ch.to_string());
        } else if ch.is_ascii_digit() || matches!(ch, '-' | '+' | '.') {
            current.push(ch);
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() { tokens.push(current); }
    let mut loops = Vec::new();
    let mut points: Vec<[f32; 2]> = Vec::new();
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut start_x = 0.0f32;
    let mut start_y = 0.0f32;
    let mut command = ' ';
    let mut i = 0usize;
    let mut close = |points: &mut Vec<[f32; 2]>, loops: &mut Vec<Vec<[f32; 2]>>| {
        if points.len() >= 3 {
            let mut closed = points.clone();
            if closed.first() != closed.last() { closed.push(closed[0]); }
            loops.push(closed);
        }
        points.clear();
    };
    while i < tokens.len() {
        let token = &tokens[i];
        if token.len() == 1 && token.chars().next().is_some_and(|ch| ch.is_ascii_alphabetic()) {
            command = token.chars().next().unwrap();
            i += 1;
            if command == 'Z' || command == 'z' {
                close(&mut points, &mut loops);
                x = start_x; y = start_y;
                continue;
            }
            if command == 'M' || command == 'm' {
                let (nx, ny, ni) = number(&tokens, i);
                if command == 'm' { x += nx; y += ny; } else { x = nx; y = ny; }
                start_x = x; start_y = y;
                points.push([(x / width).clamp(0.0, 1.0), (y / height).clamp(0.0, 1.0)]);
                i = ni;
                command = if command == 'm' { 'l' } else { 'L' };
                continue;
            }
        }
        match command {
            'L' | 'l' => {
                let (nx, ny, ni) = number(&tokens, i);
                if command == 'l' { x += nx; y += ny; } else { x = nx; y = ny; }
                points.push([(x / width).clamp(0.0, 1.0), (y / height).clamp(0.0, 1.0)]);
                i = ni;
            }
            'H' | 'h' => {
                let (nx, _, ni) = number(&tokens, i);
                x = if command == 'h' { x + nx } else { nx };
                points.push([(x / width).clamp(0.0, 1.0), (y / height).clamp(0.0, 1.0)]);
                i = ni;
            }
            'V' | 'v' => {
                let (_, ny, ni) = number(&tokens, i);
                y = if command == 'v' { y + ny } else { ny };
                points.push([(x / width).clamp(0.0, 1.0), (y / height).clamp(0.0, 1.0)]);
                i = ni;
            }
            _ => { i += 1; }
        }
    }
    close(&mut points, &mut loops);
    loops
}

fn number(tokens: &[String], index: usize) -> (f32, f32, usize) {
    let x = tokens.get(index).and_then(|value| value.parse::<f32>().ok()).unwrap_or(0.0);
    let y = tokens.get(index + 1).and_then(|value| value.parse::<f32>().ok()).unwrap_or(0.0);
    (x, y, index + 2)
}
