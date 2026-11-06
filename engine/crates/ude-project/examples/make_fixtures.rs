//! Generate the static `.udep` fixtures used by the compatibility tests.
//!
//! Run from the workspace:
//! `cargo run -p ude-project --example make-fixtures`

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde_json::json;
use ude_project::{AssetRecord, Project};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixtures = root.join("tests/fixtures");
    fs::create_dir_all(&fixtures)?;

    let plan = json!({
        "name": "Fixture",
        "width": 320,
        "height": 200,
        "frames": 30,
        "fps": "30/1",
        "background": "#080A0D",
        "shots": [
            { "id": "intro", "start_frame": 0, "end_frame": 15,
              "elements": [{ "id": "title", "kind": "text", "x": 10, "y": 10,
                             "w": 200, "h": 40, "text": "FIXTURE", "size": 24,
                             "color": "#FFFFFF" }] },
            { "id": "body", "start_frame": 15, "end_frame": 30,
              "elements": [{ "id": "bar", "kind": "rect", "x": 10, "y": 80,
                             "w": 160, "h": 20, "fill": "#D7FF3F" }] }
        ]
    });

    let minimal = fixtures.join("v1-minimal.udep");
    Project::from_plan(&plan)?.write_to(&minimal)?;

    let assets_project = Project::from_plan(&plan)?.with_assets(vec![AssetRecord {
        asset_id: "asset-fixture".to_string(),
        kind: "image".to_string(),
        original_name: "plate.png".to_string(),
        stored_path: "assets/images/plate.png".to_string(),
        content_hash: "sha256:00".to_string(),
        byte_size: 0,
        status: "resolved".to_string(),
        extensions: BTreeMap::new(),
    }]);
    assets_project.write_to(fixtures.join("v1-assets.udep"))?;

    let journal_path = fixtures.join("v1-journal.udep");
    fs::copy(&minimal, &journal_path)?;
    let mut shot = Project::open(&journal_path)?.shot("intro")?;
    shot["elements"][0]["text"] = json!("FIXTURE-REVISED");
    Project::patch_shot(&journal_path, "intro", shot)?;
    let _ = fs::remove_file(journal_path.with_extension("udep.bak"));

    let legacy = fixtures.join("legacy-header-crc.udep");
    fs::copy(&minimal, &legacy)?;
    let mut bytes = fs::read(&legacy)?;
    let legacy_crc = crc32fast::hash(&bytes[0..44]);
    bytes[44..48].copy_from_slice(&legacy_crc.to_le_bytes());
    fs::write(&legacy, bytes)?;

    let v0 = fixtures.join("v0-schema.udep");
    fs::copy(&minimal, &v0)?;
    let mut bytes = fs::read(&v0)?;
    bytes[12..16].copy_from_slice(&0u32.to_le_bytes());
    refresh_header_crc(&mut bytes);
    fs::write(&v0, bytes)?;

    let future_schema = fixtures.join("future-schema.udep");
    fs::copy(&minimal, &future_schema)?;
    let mut bytes = fs::read(&future_schema)?;
    bytes[12..16].copy_from_slice(&2u32.to_le_bytes());
    refresh_header_crc(&mut bytes);
    fs::write(&future_schema, bytes)?;

    let future_encoding = fixtures.join("future-encoding.udep");
    fs::copy(&minimal, &future_encoding)?;
    let mut bytes = fs::read(&future_encoding)?;
    bytes[52..56].copy_from_slice(&2u32.to_le_bytes());
    refresh_header_crc(&mut bytes);
    fs::write(&future_encoding, bytes)?;

    let truncated = fixtures.join("truncated.udep");
    let bytes = fs::read(&minimal)?;
    fs::write(&truncated, &bytes[..100.min(bytes.len())])?;

    let bad_toc = fixtures.join("bad-toc.udep");
    let mut bytes = fs::read(&minimal)?;
    let toc_offset = u64::from_le_bytes(bytes[24..32].try_into()?) as usize;
    if toc_offset < bytes.len() {
        bytes[toc_offset] ^= 0xFF;
    }
    fs::write(&bad_toc, bytes)?;

    let bad_section = fixtures.join("bad-section-crc.udep");
    let mut bytes = fs::read(&minimal)?;
    if bytes.len() > 80 {
        bytes[80] ^= 0xFF;
    }
    fs::write(&bad_section, bytes)?;

    println!("wrote fixtures to {}", fixtures.display());
    Ok(())
}

fn refresh_header_crc(bytes: &mut [u8]) {
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(&bytes[0..44]);
    hasher.update(&bytes[48..56]);
    let crc = hasher.finalize();
    bytes[44..48].copy_from_slice(&crc.to_le_bytes());
}
