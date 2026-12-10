//! Brand Kit schema, workspace persistence and document validation.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ude_core::{Document, Result, UdeError};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrandKit {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub palette: HashMap<String, String>,
    #[serde(default)]
    pub allowed_colors: Vec<String>,
    #[serde(default)]
    pub fonts: Vec<String>,
    #[serde(default)]
    pub forbidden_styles: Vec<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrandKitIssue {
    pub layer_id: String,
    pub field: String,
    pub value: String,
    pub message: String,
}

fn normalized(value: &str) -> String {
    value.trim().trim_start_matches('#').to_ascii_uppercase()
}

fn allowed(kit: &BrandKit, value: &str) -> bool {
    let value = normalized(value);
    if value.ends_with("00") || value.is_empty() { return true; }
    kit.allowed_colors.iter().any(|color| normalized(color) == value)
        || kit.palette.values().any(|color| normalized(color) == value)
}

pub fn save_kit(workspace: &Path, kit: &BrandKit) -> Result<PathBuf> {
    if kit.id.trim().is_empty() || kit.id.contains(['/', '\\']) {
        return Err(UdeError::PathEscape("brand kit id must be a filename".to_string()));
    }
    let path = workspace.join("brand-kits").join(format!("{}.json", kit.id));
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    std::fs::write(&path, serde_json::to_vec_pretty(kit)?)?;
    Ok(path)
}

pub fn load_kit(workspace: &Path, id: &str) -> Result<BrandKit> {
    if id.trim().is_empty() || id.contains(['/', '\\']) {
        return Err(UdeError::PathEscape("brand kit id must be a filename".to_string()));
    }
    let path = workspace.join("brand-kits").join(format!("{id}.json"));
    let text = std::fs::read_to_string(&path)
        .map_err(|error| UdeError::InvalidDocument(format!("brand kit {id}: {error}")))?;
    Ok(serde_json::from_str(&text)?)
}

pub fn list_kits(workspace: &Path) -> Vec<BrandKit> {
    let directory = workspace.join("brand-kits");
    let Ok(entries) = std::fs::read_dir(directory) else { return Vec::new(); };
    let mut kits = Vec::new();
    for entry in entries.flatten() {
        if entry.path().extension().and_then(|value| value.to_str()) != Some("json") { continue; }
        if let Ok(text) = std::fs::read_to_string(entry.path())
            && let Ok(kit) = serde_json::from_str::<BrandKit>(&text)
        {
            kits.push(kit);
        }
    }
    kits.sort_by(|a, b| a.id.cmp(&b.id));
    kits
}

pub fn validate_document_against_kit(doc: &Document, kit: &BrandKit) -> Vec<BrandKitIssue> {
    let mut issues = Vec::new();
    for layer in doc.renderable_layers() {
        if let Some(fill) = layer.fill.as_deref()
            && !allowed(kit, fill)
        {
            issues.push(BrandKitIssue {
                layer_id: layer.id.clone(), field: "fill".into(), value: fill.into(),
                message: format!("fill {fill} is outside the brand palette"),
            });
        }
        if let Some(text) = layer.text.as_ref() {
            if !allowed(kit, &text.color) {
                issues.push(BrandKitIssue {
                    layer_id: layer.id.clone(), field: "text.color".into(), value: text.color.clone(),
                    message: format!("text color {} is outside the brand palette", text.color),
                });
            }
            if !kit.fonts.is_empty()
                && !kit.fonts.iter().any(|font| font.eq_ignore_ascii_case(&text.font))
            {
                issues.push(BrandKitIssue {
                    layer_id: layer.id.clone(), field: "text.font".into(), value: text.font.clone(),
                    message: format!("font {} is not approved by the brand kit", text.font),
                });
            }
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use ude_core::{LayerKind, LayerSpec, TextSpec};

    #[test]
    fn validation_passes_and_reports_violations() {
        let mut doc = Document::new(64, 64, "#FFFFFF").unwrap();
        let mut rect = LayerSpec::new(LayerKind::Rect, 0.0, 0.0, 20.0, 20.0);
        rect.fill = Some("#112233".into());
        doc.add_layer(rect).unwrap();
        let mut text = LayerSpec::new(LayerKind::Text, 0.0, 0.0, 40.0, 20.0);
        text.text = Some(TextSpec { text: "Hi".into(), size: 12.0, font: "Arial".into(), weight: 400, color: "#112233".into(), italic: false, vertical: false, align: ude_core::TextAlign::Left, line_height: 1.2, runs: Vec::new() });
        doc.add_layer(text).unwrap();
        let kit = BrandKit { allowed_colors: vec!["#112233".into()], fonts: vec!["Arial".into()], ..Default::default() };
        assert!(validate_document_against_kit(&doc, &kit).is_empty());
        let kit = BrandKit { allowed_colors: vec!["#FFFFFF".into()], fonts: vec!["Inter".into()], ..Default::default() };
        let issues = validate_document_against_kit(&doc, &kit);
        assert!(issues.iter().any(|issue| issue.field == "fill"));
        assert!(issues.iter().any(|issue| issue.field == "text.font"));
    }
}
