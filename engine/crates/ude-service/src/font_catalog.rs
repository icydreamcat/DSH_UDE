//! Local font inventory and readable annotation sheets.
//!
//! The catalog is intentionally workspace-local: font files are not copied and
//! the LLM sees indexed, readable pages rather than one unreadable poster.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use ude_core::{BlendMode, Document, LayerKind, LayerSpec, TextAlign, TextSpec};
use ude_encode::{ImageFormat, encode_image};
use ude_gpu::{FontFamily, GpuRenderer};

const CELL_W: u32 = 800;
const CELL_H: u32 = 300;
const PAGE_COLS: usize = 2;
const PAGE_ROWS: usize = 4;
const PAGE_SIZE: usize = PAGE_COLS * PAGE_ROWS;

#[derive(Debug, Clone, Serialize)]
pub struct FontSlot {
    pub index: usize,
    pub family: String,
    pub aliases: Vec<String>,
    pub faces: usize,
    pub cjk_sample: String,
    pub latin_sample: String,
    pub cjk_coverage: bool,
    pub latin_coverage: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogPage {
    pub page: usize,
    pub image: String,
    pub slots: Vec<FontSlot>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogBuild {
    pub families: usize,
    pub pages: usize,
    pub directory: String,
    pub catalog: Vec<CatalogPage>,
}

pub struct FontCatalogOptions {
    pub output: PathBuf,
    pub limit: Option<usize>,
}

impl Default for FontCatalogOptions {
    fn default() -> Self {
        Self { output: PathBuf::from("cache/fonts"), limit: None }
    }
}

pub fn inventory() -> &'static [FontFamily] {
    ude_gpu::system_font_families()
}

pub fn build(options: FontCatalogOptions) -> ude_core::Result<CatalogBuild> {
    let families = inventory();
    let take = options.limit.unwrap_or(families.len()).min(families.len());
    fs::create_dir_all(&options.output)?;
    let renderer = GpuRenderer::new()?;
    let mut pages = Vec::new();
    for (page_index, chunk) in families[..take].chunks(PAGE_SIZE).enumerate() {
        let mut doc = Document::new(CELL_W * PAGE_COLS as u32, CELL_H * PAGE_ROWS as u32, "#FFFFFF")?;
        let mut slots = Vec::new();
        for (local, family) in chunk.iter().enumerate() {
            let index = page_index * PAGE_SIZE + local + 1;
            let col = local % PAGE_COLS;
            let row = local / PAGE_COLS;
            let x = (col as u32 * CELL_W) as f32;
            let y = (row as u32 * CELL_H) as f32;
            slots.push(FontSlot {
                index,
                family: family.name.clone(),
                aliases: family.aliases.clone(),
                faces: family.faces.len(),
                cjk_sample: if family.supports_cjk {
                    "通用设计 字体引擎 人工智能 字体标本".to_string()
                } else {
                    "CJK not covered".to_string()
                },
                latin_sample: "Hamburgefontsiv 0123456789".to_string(),
                cjk_coverage: family.supports_cjk,
                latin_coverage: family.supports_latin,
            });
            add_text(&mut doc, x + 20.0, y + 10.0, 680.0, 32.0, 24.0, &format!("{index:03}  {}", family.name), &family.name, 600)?;
            if family.supports_cjk {
                add_text(&mut doc, x + 20.0, y + 48.0, 760.0, 42.0, 28.0, "通用设计 字体引擎 人工智能 字体标本", &family.name, 400)?;
            } else {
                add_text(&mut doc, x + 20.0, y + 48.0, 760.0, 42.0, 26.0, "CJK not covered", &family.name, 400)?;
            }
            add_text(&mut doc, x + 20.0, y + 96.0, 760.0, 30.0, 20.0, "Hamburgefontsiv 0123456789", &family.name, 400)?;
            add_text(&mut doc, x + 20.0, y + 128.0, 760.0, 28.0, 20.0, "，。！？“”（）《》 Bold 粗体 Regular 正文", &family.name, 400)?;
            if family.supports_cjk {
                add_text(&mut doc, x + 20.0, y + 162.0, 760.0, 60.0, 16.0, "设计把意图翻译成可复现的帧。The quick brown fox jumps over the lazy dog.", &family.name, 400)?;
            } else {
                add_text(&mut doc, x + 20.0, y + 162.0, 760.0, 60.0, 16.0, "Type turns intent into reproducible frames. The quick brown fox jumps over the lazy dog.", &family.name, 400)?;
            }
        }
        let output = renderer.render(&doc, 1.0, &options.output)?;
        let image_name = format!("page-{:03}.png", page_index + 1);
        let image_path = options.output.join(&image_name);
        let bytes = encode_image(ImageFormat::Png, output.width, output.height, &output.rgba, None)?;
        fs::write(&image_path, bytes)?;
        let page = CatalogPage {
            page: page_index + 1,
            image: image_path.display().to_string(),
            slots,
        };
        fs::write(
            options.output.join(format!("page-{:03}.json", page_index + 1)),
            serde_json::to_vec_pretty(&page)?,
        )?;
        pages.push(page);
    }
    let build = CatalogBuild {
        families: take,
        pages: pages.len(),
        directory: options.output.display().to_string(),
        catalog: pages,
    };
    fs::write(options.output.join("inventory.json"), serde_json::to_vec_pretty(&build)?)?;
    Ok(build)
}

fn add_text(
    doc: &mut Document,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    text: &str,
    font: &str,
    weight: u16,
) -> ude_core::Result<()> {
    let mut spec = LayerSpec::new(LayerKind::Text, x, y, w, h);
    spec.blend = BlendMode::Normal;
    spec.text = Some(TextSpec {
        text: text.to_string(),
        size,
        font: font.to_string(),
        weight,
        color: "#111111".to_string(),
        italic: false,
        vertical: false,
        align: TextAlign::Left,
        line_height: 1.2,
        runs: Vec::new(),
    });
    doc.add_layer(spec)?;
    Ok(())
}
