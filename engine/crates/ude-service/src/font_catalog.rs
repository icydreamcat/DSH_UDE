//! Local font inventory and readable annotation sheets.
//!
//! The catalog is intentionally workspace-local: font files are not copied and
//! the LLM sees indexed, readable pages rather than one unreadable poster.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ude_core::{BlendMode, Document, LayerKind, LayerSpec, TextAlign, TextSpec};
use ude_encode::{ImageFormat, encode_image};
use ude_gpu::{FontFamily, GpuRenderer};

const CELL_W: u32 = 800;
const CELL_H: u32 = 300;
const PAGE_COLS: usize = 2;
const PAGE_ROWS: usize = 4;
const PAGE_SIZE: usize = PAGE_COLS * PAGE_ROWS;

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogPage {
    pub page: usize,
    pub image: String,
    pub slots: Vec<FontSlot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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


const USAGE: &[&str] = &[
    "title", "subtitle", "body", "caption", "ui", "code",
    "display", "poster", "long-text", "print", "screen",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontAnnotation {
    pub index: usize,
    pub family: String,
    #[serde(default)]
    pub serif: Option<bool>,
    #[serde(default)]
    pub usage: Vec<String>,
    #[serde(default)]
    pub personality: Vec<String>,
    #[serde(default)]
    pub confidence: Option<f32>,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportIssue {
    pub index: usize,
    pub family: String,
    pub issue: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportReport {
    pub accepted: usize,
    pub rejected: usize,
    pub issues: Vec<ImportIssue>,
    pub catalog: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub index: usize,
    pub family: String,
    pub serif: Option<bool>,
    pub cjk_coverage: bool,
    pub latin_coverage: bool,
    pub usage: Vec<String>,
    pub personality: Vec<String>,
    pub confidence: f32,
    pub status: String,
}

pub fn import(directory: &Path, annotations: &[FontAnnotation]) -> ude_core::Result<ImportReport> {
    let inventory_path = directory.join("inventory.json");
    let inventory: CatalogBuild = serde_json::from_slice(&std::fs::read(&inventory_path)?)
        .map_err(|error| ude_core::UdeError::InvalidDocument(format!("invalid font inventory: {error}")))?;
    let mut by_index = std::collections::HashMap::new();
    for page in &inventory.catalog {
        for slot in &page.slots {
            by_index.insert(slot.index, slot.clone());
        }
    }
    let mut accepted = Vec::new();
    let mut issues = Vec::new();
    for annotation in annotations {
        let Some(slot) = by_index.get(&annotation.index) else {
            issues.push(ImportIssue { index: annotation.index, family: annotation.family.clone(), issue: "index not found in inventory".to_string() });
            continue;
        };
        if !slot.family.eq_ignore_ascii_case(&annotation.family) {
            issues.push(ImportIssue { index: annotation.index, family: annotation.family.clone(), issue: format!("family mismatch: inventory has {}", slot.family) });
            continue;
        }
        let mut bad = None;
        for usage in &annotation.usage {
            if !USAGE.contains(&usage.as_str()) {
                bad = Some(format!("unknown usage `{usage}`"));
                break;
            }
        }
        if let Some(issue) = bad {
            issues.push(ImportIssue { index: annotation.index, family: annotation.family.clone(), issue });
            continue;
        }
        let confidence = annotation.confidence.unwrap_or(0.0);
        if !(0.0..=1.0).contains(&confidence) {
            issues.push(ImportIssue { index: annotation.index, family: annotation.family.clone(), issue: "confidence outside 0..=1".to_string() });
            continue;
        }
        let status = match annotation.status.as_deref().unwrap_or("annotated") {
            "annotated" | "unverified" => annotation.status.clone().unwrap_or_else(|| "annotated".to_string()),
            other => {
                issues.push(ImportIssue { index: annotation.index, family: annotation.family.clone(), issue: format!("unknown status `{other}`") });
                continue;
            }
        };
        accepted.push(CatalogEntry {
            index: annotation.index,
            family: slot.family.clone(),
            serif: annotation.serif,
            cjk_coverage: slot.cjk_coverage,
            latin_coverage: slot.latin_coverage,
            usage: annotation.usage.clone(),
            personality: annotation.personality.clone(),
            confidence,
            status,
        });
    }
    let catalog_path = directory.join("catalog-v1.json");
    let document = serde_json::json!({
        "version": 1,
        "source": "font-catalog-import",
        "families": accepted,
    });
    std::fs::write(&catalog_path, serde_json::to_vec_pretty(&document)?)?;
    Ok(ImportReport {
        accepted: accepted.len(),
        rejected: issues.len(),
        issues,
        catalog: catalog_path.display().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_validates_usage_and_uses_inventory_coverage() {
        let dir = std::env::temp_dir().join(format!("ude-font-catalog-{}-import", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let build = CatalogBuild {
            families: 1,
            pages: 1,
            directory: dir.display().to_string(),
            catalog: vec![CatalogPage {
                page: 1,
                image: "page-001.png".to_string(),
                slots: vec![FontSlot {
                    index: 1,
                    family: "Test Sans".to_string(),
                    aliases: vec![],
                    faces: 1,
                    cjk_sample: "通用设计".to_string(),
                    latin_sample: "Hamburgefontsiv".to_string(),
                    cjk_coverage: false,
                    latin_coverage: true,
                }],
            }],
        };
        std::fs::write(dir.join("inventory.json"), serde_json::to_vec(&build).unwrap()).unwrap();
        let annotations = vec![
            FontAnnotation { index: 1, family: "Test Sans".to_string(), serif: Some(false), usage: vec!["ui".to_string()], personality: vec![], confidence: Some(0.8), status: Some("annotated".to_string()) },
            FontAnnotation { index: 1, family: "Test Sans".to_string(), serif: None, usage: vec!["nonsense".to_string()], personality: vec![], confidence: Some(0.5), status: None },
            FontAnnotation { index: 99, family: "Missing".to_string(), serif: None, usage: vec![], personality: vec![], confidence: None, status: None },
        ];
        let report = import(&dir, &annotations).expect("import");
        assert_eq!(report.accepted, 1);
        assert_eq!(report.rejected, 2);
        let catalog: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("catalog-v1.json")).unwrap()).unwrap();
        assert_eq!(catalog["families"][0]["cjk_coverage"], false);
        assert_eq!(lookup(&dir, &FontQuery::default()).unwrap().len(), 1);
        assert_eq!(lookup(&dir, &FontQuery { usage: Some("ui".to_string()), ..Default::default() }).unwrap().len(), 1);
        assert_eq!(lookup(&dir, &FontQuery { usage: Some("body".to_string()), ..Default::default() }).unwrap().len(), 0);
        std::fs::write(dir.join("pipeline.json"), br#"{"phase":"reviewing","reviewed":0,"total":1}"#).unwrap();
        assert!(lookup(&dir, &FontQuery::default()).is_err());
        std::fs::write(dir.join("pipeline.json"), br#"{"phase":"catalog_ready","reviewed":1,"total":1}"#).unwrap();
        assert_eq!(lookup(&dir, &FontQuery::default()).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}


#[derive(Debug, Clone, Default, Deserialize)]
pub struct FontQuery {
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub usage: Option<String>,
    #[serde(default)]
    pub serif: Option<bool>,
    #[serde(default)]
    pub cjk: Option<bool>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub fn lookup(directory: &Path, query: &FontQuery) -> ude_core::Result<Vec<CatalogEntry>> {
    let pipeline = std::fs::read(directory.join("pipeline.json")).ok()
        .and_then(|raw| serde_json::from_slice::<serde_json::Value>(&raw).ok());
    if let Some(state) = &pipeline {
        if state.get("phase").and_then(serde_json::Value::as_str) != Some("catalog_ready") {
            return Err(ude_core::UdeError::InvalidDocument(format!(
                "font catalog incomplete (phase={}); finish font review before lookup",
                state.get("phase").and_then(serde_json::Value::as_str).unwrap_or("unknown")
            )));
        }
    }
    let path = directory.join("catalog-v1.json");
    let raw = std::fs::read(&path).map_err(|_| {
        ude_core::UdeError::InvalidDocument(format!(
            "font catalog missing at {}; run font_catalog_build and font_catalog_import first",
            path.display()
        ))
    })?;
    let document: serde_json::Value = serde_json::from_slice(&raw)?;
    let families = document.get("families").and_then(serde_json::Value::as_array)
        .ok_or_else(|| ude_core::UdeError::InvalidDocument("font catalog has no families[]".to_string()))?;
    let tags: Vec<String> = query.tags.iter().map(|tag| tag.to_ascii_lowercase()).collect();
    let text = query.text.as_ref().map(|value| value.to_ascii_lowercase());
    let mut entries: Vec<CatalogEntry> = families.iter()
        .filter_map(|value| serde_json::from_value(value.clone()).ok())
        .filter(|entry: &CatalogEntry| {
            if let Some(usage) = &query.usage {
                if !entry.usage.iter().any(|item| item.eq_ignore_ascii_case(usage)) { return false; }
            }
            if let Some(serif) = query.serif {
                if entry.serif != Some(serif) { return false; }
            }
            if let Some(cjk) = query.cjk {
                if entry.cjk_coverage != cjk { return false; }
            }
            if let Some(needle) = &text {
                if !entry.family.to_ascii_lowercase().contains(needle) { return false; }
            }
            if !tags.is_empty() {
                let haystack: Vec<String> = entry.usage.iter().chain(entry.personality.iter())
                    .map(|tag| tag.to_ascii_lowercase()).collect();
                if !tags.iter().any(|tag| haystack.iter().any(|item| item == tag)) { return false; }
            }
            true
        })
        .collect();
    entries.sort_by_key(|entry| entry.index);
    if let Some(limit) = query.limit { entries.truncate(limit); }
    Ok(entries)
}
