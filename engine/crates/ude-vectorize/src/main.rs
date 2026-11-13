use std::path::PathBuf;

use clap::Parser;
use ude_vectorize::{vectorize, write_svg, VectorizeOptions};

#[derive(Parser)]
#[command(name = "ude-vectorize", about = "Standalone raster to editable vector regions")]
struct Args {
    input: PathBuf,
    #[arg(long, default_value = "scene.json")]
    out: PathBuf,
    #[arg(long)]
    svg: Option<PathBuf>,
    #[arg(long)]
    ude_out: Option<PathBuf>,
    #[arg(long)]
    udep_out: Option<PathBuf>,
    #[arg(long, default_value_t = 18.0)]
    tolerance: f32,
    #[arg(long, default_value_t = 24)]
    min_area: usize,
    #[arg(long, default_value_t = 300)]
    max_objects: usize,
    #[arg(long, default_value_t = 0)]
    max_dimension: u32,
    #[arg(long, default_value_t = 1.2)]
    simplify: f32,
    #[arg(long, default_value_t = 1)]
    bleed: u32,
    #[arg(long)]
    edges: bool,
    #[arg(long)]
    edge_barrier: bool,
    #[arg(long)]
    region_consistency: bool,
    #[arg(long)]
    competitive_bleed: bool,
    #[arg(long)]
    guided_bleed: bool,
    #[arg(long, default_value_t = 0.97)]
    edge_percentile: f32,
    #[arg(long, default_value_t = 18.0)]
    edge_threshold: f32,
    #[arg(long, default_value_t = 0.15)]
    min_stroke_support: f32,
    #[arg(long, default_value_t = 2.5)]
    snap_radius: f32,
    #[arg(long, default_value = "stacked")]
    hierarchical: String,
    #[arg(long, default_value_t = 12)]
    good_min_area: usize,
    #[arg(long, default_value_t = 12.0)]
    merge_diff: f32,
    #[arg(long)]
    underlay: bool,
    #[arg(long)]
    absorb_thin: bool,
    #[arg(long, default_value_t = 8)]
    color_bits: u8,
    #[arg(long)]
    report_clusters: bool,
    #[arg(long, default_value = "regions")]
    frontend: String,
    #[arg(long)]
    boundary_lines: bool,
    #[arg(long)]
    legacy_fit: bool,
    #[arg(long)]
    evenodd: bool,
    #[arg(long, default_value = "guided")]
    smooth: String,
    #[arg(long, default_value_t = 24.0)]
    smooth_sigma: f32,
    #[arg(long)]
    no_underlay: bool,
    #[arg(long)]
    boundary_chains: bool,
    #[arg(long)]
    gradient_merge: bool,
    #[arg(long)]
    line_layer: bool,
    #[arg(long, default_value_t = 0)]
    palette_colors: usize,
    #[arg(long)]
    preset: Option<String>,
    #[arg(long, default_value_t = 4)]
    guided_radius: u32,
    #[arg(long, default_value_t = 100.0)]
    guided_eps: f32,
    #[arg(long, default_value_t = 120000)]
    ude_point_budget: usize,
    #[arg(long, default_value_t = 0.8)]
    fit_epsilon: f32,
    #[arg(long, default_value_t = 2)]
    contour_smoothing: usize,
    #[arg(long)]
    geometric: bool,
    #[arg(long)]
    subpixel: bool,
    #[arg(long)]
    region_denoise: bool,
    #[arg(long, default_value_t = 0.25)]
    denoise_detail: f32,
    #[arg(long)]
    edge_refine: bool,
    #[arg(long)]
    no_line_layer: bool,
    #[arg(long)]
    mesh_preview: Option<PathBuf>,
    #[arg(long)]
    component_preview: Option<PathBuf>,
    #[arg(long)]
    tree_report: bool,
    #[arg(long, default_value_t = 32)]
    mesh_cols: usize,
    #[arg(long, default_value_t = 24)]
    mesh_rows: usize,
}

fn main() {
    // Deep contour/merge recursion on high-resolution images needs a larger
    // stack than the platform default. This is virtual memory, not a heap cost.
    let handle = std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(real_main)
        .expect("spawn vectorize worker");
    if handle.join().is_err() {
        eprintln!("ude-vectorize: worker failed");
        std::process::exit(1);
    }
}

fn real_main() {
    let mut args = Args::parse();
    if args.preset.as_deref() == Some("color") {
        args.frontend = "hierarchical".to_string();
        args.hierarchical = "mosaic".to_string();
        args.underlay = true;
        args.palette_colors = 0;
        args.good_min_area = 30;
        args.merge_diff = 30.0;
        args.guided_radius = 4;
        args.guided_eps = 100.0;
        args.max_objects = args.max_objects.max(2000);
        args.min_area = 8;
        args.fit_epsilon = 0.5;
        args.geometric = true;
        args.line_layer = true;
        args.no_line_layer = false;
    }
    if args.preset.as_deref() == Some("sketch") {
        args.frontend = "regions".to_string();
        args.hierarchical = "mosaic".to_string();
        args.palette_colors = 0;
        args.good_min_area = 30;
        args.merge_diff = 30.0;
        args.guided_radius = 4;
        args.guided_eps = 100.0;
        args.max_objects = args.max_objects.max(4000);
        args.min_area = 4;
        args.line_layer = true;
        args.no_line_layer = false;
    }
    if args.preset.as_deref() == Some("lineart") {
        args.frontend = "hierarchical".to_string();
        args.hierarchical = "mosaic".to_string();
        args.underlay = true;
        args.palette_colors = 4;
        args.good_min_area = 300;
        args.merge_diff = 100.0;
        args.guided_radius = 8;
        args.guided_eps = 400.0;
        args.max_objects = args.max_objects.max(2000);
        args.line_layer = true;
        args.no_line_layer = false;
        args.geometric = true;
        args.fit_epsilon = 0.8;
    }
    let options = VectorizeOptions {
        tolerance: args.tolerance,
        min_area: args.min_area,
        max_objects: args.max_objects,
        max_dimension: args.max_dimension,
        simplify: args.simplify,
        bleed: args.bleed,
        detail_edges: args.edges,
        edge_barrier: args.edge_barrier,
        region_consistency: args.region_consistency,
        competitive_bleed: args.competitive_bleed,
        guided_bleed: args.guided_bleed,
        edge_percentile: args.edge_percentile,
        edge_threshold: args.edge_threshold,
        min_stroke_support: args.min_stroke_support,
        snap_radius: args.snap_radius,
        hierarchical: args.hierarchical,
        good_min_area: args.good_min_area,
        merge_diff: args.merge_diff,
        underlay: args.underlay,
        absorb_thin: args.absorb_thin,
        color_bits: args.color_bits,
        frontend: args.frontend,
        boundary_lines: args.boundary_lines,
        legacy_fit: args.legacy_fit,
        evenodd: args.evenodd,
        smooth: args.smooth,
        smooth_sigma: args.smooth_sigma,
        no_underlay: args.no_underlay,
        boundary_chains: args.boundary_chains,
        gradient_merge: args.gradient_merge,
        line_layer: !args.no_line_layer,
        palette_colors: args.palette_colors,
        guided_radius: args.guided_radius,
        guided_eps: args.guided_eps,
        ude_point_budget: args.ude_point_budget,
        fit_epsilon: args.fit_epsilon,
        contour_smoothing: args.contour_smoothing,
        geometric: args.geometric,
        subpixel: args.subpixel,
        region_denoise: args.region_denoise,
        denoise_detail: args.denoise_detail,
        edge_refine: args.edge_refine,
    };
    if args.report_clusters {
        let image = image::open(&args.input).expect("open image").to_rgba8();
        let segmented = ude_vectorize::hierarchical::cluster_segmentation(&image, ude_vectorize::hierarchical::ClusterOptions {
            tolerance: args.tolerance,
            merge_diff: args.merge_diff,
            good_min_area: args.good_min_area,
        });
        let flat = segmented.flatten();
        let coverage = flat.iter().filter(|label| **label != usize::MAX).count();
        let total = (image.width() * image.height()) as usize;
        println!("clusters={} coverage={} uncovered={} size={}x{}", segmented.layers.len(), coverage, total - coverage, image.width(), image.height());
        return;
    }
    if args.tree_report {
        let image = image::open(&args.input).expect("open image").to_rgba8();
        let tree = ude_vectorize::cluster_tree::ClusterTree::build(&image, args.tolerance);
        let max_level = tree.nodes.iter().map(|node| node.level).max().unwrap_or(0);
        let mut level = 0u32;
        while level <= max_level {
            let cut = tree.cut(level);
            let mut counts: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
            for node in &cut { *counts.entry(*node).or_default() += 1; }
            let largest = counts.values().copied().max().unwrap_or(0);
            println!("level={} layers={} largest={} ratio={:.2}", level, counts.len(), largest, largest as f32 / cut.len() as f32);
            level += 10;
        }
        return;
    }
    if let Some(path) = &args.component_preview {
        let image = image::open(&args.input).expect("open image").to_rgba8();
        let segmented = ude_vectorize::hierarchical::cluster_segmentation(&image, ude_vectorize::hierarchical::ClusterOptions {
            tolerance: args.tolerance,
            merge_diff: args.merge_diff,
            good_min_area: args.good_min_area,
        });
        let mut canvas = image::RgbaImage::from_pixel(image.width(), image.height(), image::Rgba([255, 255, 255, 255]));
        for layer in &segmented.layers {
            let field = ude_vectorize::mesh::ComponentField::from_mask(&image, &layer.mask, layer.bbox, args.mesh_cols.max(2), args.mesh_rows.max(2));
            field.render_into(&mut canvas, &layer.mask);
        }
        canvas.save(path).expect("save component preview");
        println!("components={} preview={}", segmented.layers.len(), path.display());
        return;
    }
    if let Some(path) = &args.mesh_preview {
        let image = image::open(&args.input).expect("open image").to_rgba8();
        let mesh = ude_vectorize::mesh::ColorMesh::from_image(&image, args.mesh_cols, args.mesh_rows);
        mesh.render_preview().save(path).expect("save mesh preview");
        println!("mesh={}x{} preview={}", mesh.cols, mesh.rows, path.display());
        return;
    }
    let scene = match vectorize(&args.input, &options) {
        Ok(scene) => scene,
        Err(error) => {
            eprintln!("ude-vectorize: {error}");
            std::process::exit(1);
        }
    };
    let json = serde_json::to_string_pretty(&scene).expect("serialize scene");
    if let Err(error) = std::fs::write(&args.out, json) {
        eprintln!("ude-vectorize: cannot write {}: {error}", args.out.display());
        std::process::exit(1);
    }
    if let Some(svg) = &args.svg {
        if let Err(error) = write_svg(&scene, svg) {
            eprintln!("ude-vectorize: {error}");
            std::process::exit(1);
        }
    }
    if let Some(path) = &args.ude_out {
        let document = ude_vectorize::ude_export::to_ude_document_with_budget(&scene, options.ude_point_budget);
        if let Err(error) = std::fs::write(path, serde_json::to_vec(&document).unwrap_or_default()) {
            eprintln!("ude-vectorize: cannot write UDE document: {error}");
            std::process::exit(1);
        }
    }
    if let Some(path) = &args.udep_out {
        if let Err(error) = ude_vectorize::ude_export::to_udep(&scene, path, options.ude_point_budget) {
            eprintln!("ude-vectorize: cannot write .udep: {error}");
            std::process::exit(1);
        }
    }
    println!(
        "objects={} paths={} strokes={} regions={} layers={} coverage={} uncovered={} size={}x{}",
        scene.metrics.objects, scene.metrics.paths, scene.metrics.strokes,
        scene.metrics.regions, scene.metrics.layers, scene.metrics.coverage, scene.metrics.uncovered,
        scene.metrics.width, scene.metrics.height
    );
}
