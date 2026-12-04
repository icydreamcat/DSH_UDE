//! System font discovery.
//!
//! UDE does not maintain a separate font registry. `cosmic-text` builds a
//! `fontdb` database from the operating system's installed font directories
//! (Windows system Fonts + per-user fonts, macOS system/library fonts,
//! Linux fontconfig directories and per-user font dirs).
//! This module exposes that database read-only so agents and clients can pick
//! a family that actually exists on the current machine.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use cosmic_text::FontSystem;
use serde::Serialize;

/// One face inside a system-installed font family.
#[derive(Debug, Clone, Serialize)]
pub struct FontFace {
    pub post_script_name: String,
    pub style: String,
    pub weight: u16,
    pub stretch: String,
    pub monospaced: bool,
}

/// A family discovered from the operating system font database.
#[derive(Debug, Clone, Serialize)]
pub struct FontFamily {
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    pub faces: Vec<FontFace>,
    /// True when at least one face contains representative CJK glyphs.
    pub supports_cjk: bool,
    /// True when at least one face contains basic Latin glyphs.
    pub supports_latin: bool,
}

/// Counts for `engine.capabilities`; no font data duplication.
#[derive(Debug, Clone, Serialize)]
pub struct FontSummary {
    pub source: &'static str,
    pub families: usize,
    pub faces: usize,
}

static CACHE: OnceLock<Vec<FontFamily>> = OnceLock::new();

/// List families from the OS font database, sorted by family name.
///
/// Loaded once per process. Installing a font after engine startup requires a
/// restart, which is the same lifecycle Adobe apps use for installed fonts.
pub fn system_font_families() -> &'static [FontFamily] {
    CACHE.get_or_init(scan_system_fonts)
}

/// Summary suitable for MCP capabilities or UI headers.
pub fn system_font_summary() -> FontSummary {
    let families = system_font_families();
    FontSummary {
        source: "os-font-dirs",
        families: families.len(),
        faces: families.iter().map(|family| family.faces.len()).sum(),
    }
}

/// True when an explicit family or one of its aliases exists in the OS database.
/// Generic CSS-style families are intentionally allowed and resolved by the
/// shaping engine from installed fonts.
pub fn has_font_family(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return false;
    }
    let generic = matches!(
        name.to_ascii_lowercase().as_str(),
        "sans-serif"
            | "serif"
            | "monospace"
            | "cursive"
            | "fantasy"
            | "system-ui"
            | "ui-sans-serif"
            | "ui-serif"
            | "ui-monospace"
    );
    if generic {
        return true;
    }
    system_font_families().iter().any(|family| {
        family.name.eq_ignore_ascii_case(name)
            || family
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(name))
    })
}

fn scan_system_fonts() -> Vec<FontFamily> {
    let font_system = FontSystem::new();
    let mut grouped: BTreeMap<String, (Vec<String>, Vec<FontFace>, bool, bool)> = BTreeMap::new();

    for face in font_system.db().faces() {
        let aliases: Vec<String> = {
            let mut names: Vec<String> =
                face.families.iter().map(|(name, _)| name.clone()).collect();
            names.sort();
            names.dedup();
            names
        };
        let primary = match aliases.first() {
            Some(name) => name.clone(),
            None if !face.post_script_name.is_empty() => face.post_script_name.clone(),
            None => continue,
        };
        let (supports_cjk, supports_latin) = font_system
            .db()
            .with_face_data(face.id, |data, index| {
                ttf_parser::Face::parse(data, index)
                    .map(|parsed| {
                        let cjk = ['永', '设', '计'].iter().all(|ch| parsed.glyph_index(*ch).is_some());
                        (cjk, parsed.glyph_index('A').is_some())
                    })
                    .unwrap_or((false, false))
            })
            .unwrap_or((false, false));
        let entry = grouped
            .entry(primary.clone())
            .or_insert_with(|| (aliases.clone(), Vec::new(), false, false));
        entry.2 |= supports_cjk;
        entry.3 |= supports_latin;
        for alias in aliases {
            if !entry.0.contains(&alias) {
                entry.0.push(alias);
            }
        }
        entry.1.push(FontFace {
            post_script_name: face.post_script_name.clone(),
            style: format!("{:?}", face.style).to_lowercase(),
            weight: face.weight.0,
            stretch: format!("{:?}", face.stretch).to_lowercase(),
            monospaced: face.monospaced,
        });
    }

    grouped
        .into_iter()
        .map(|(name, (aliases, mut faces, supports_cjk, supports_latin))| {
            faces.sort_by(|a, b| {
                (a.weight, &a.style, &a.post_script_name).cmp(&(
                    b.weight,
                    &b.style,
                    &b.post_script_name,
                ))
            });
            FontFamily {
                name,
                aliases,
                faces,
                supports_cjk,
                supports_latin,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_font_is_allowed_and_unknown_is_not() {
        assert!(has_font_family("sans-serif"));
        assert!(!has_font_family("__ude_font_that_does_not_exist__"));
    }

    #[test]
    fn reads_os_font_database() {
        let families = system_font_families();
        assert!(
            !families.is_empty(),
            "fontdb should discover at least one installed family"
        );
        assert!(families.iter().any(|family| !family.name.is_empty()));
        assert!(
            families.iter().any(|family| !family.faces.is_empty()),
            "each family should expose at least one face"
        );
    }
}
