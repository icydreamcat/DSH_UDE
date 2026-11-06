use std::fs;
use std::path::PathBuf;

use ude_project::Project;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn minimal_fixture_opens() {
    let project = Project::open(fixture("v1-minimal.udep")).expect("minimal fixture");
    assert_eq!(project.shots.len(), 2);
    assert_eq!(
        project.shot("intro").unwrap()["elements"][0]["text"],
        "FIXTURE"
    );
}

#[test]
fn assets_fixture_exposes_external_asset_index() {
    let project = Project::open(fixture("v1-assets.udep")).expect("assets fixture");
    assert_eq!(project.assets.len(), 1);
    assert_eq!(project.assets[0].stored_path, "assets/images/plate.png");
}

#[test]
fn journal_fixture_has_before_after() {
    let project = Project::open(fixture("v1-journal.udep")).expect("journal fixture");
    assert_eq!(project.journal.len(), 1);
    assert!(project.journal[0].before.is_some());
    assert!(project.journal[0].after.is_some());
    assert_eq!(
        project.shot("intro").unwrap()["elements"][0]["text"],
        "FIXTURE-REVISED"
    );
}

#[test]
fn legacy_header_crc_fixture_still_opens() {
    let project = Project::open(fixture("legacy-header-crc.udep")).expect("legacy fixture");
    assert_eq!(project.shots.len(), 2);
}

#[test]
fn v0_schema_migrates_on_next_commit() {
    let path = std::env::temp_dir().join(format!(
        "ude-v0-{}-{}.udep",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::copy(fixture("v0-schema.udep"), &path).unwrap();
    let project = Project::open(&path).expect("v0 schema should migrate");
    assert_eq!(project.meta.asset_root, "assets");
    let mut shot = project.shot("body").unwrap();
    shot["elements"][0]["fill"] = serde_json::json!("#FFFFFF");
    Project::patch_shot(&path, "body", shot).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 1);
}

#[test]
fn future_schema_is_actionable() {
    let error = Project::open(fixture("future-schema.udep"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("schema 2"), "{error}");
    assert!(error.contains("Update UDE"), "{error}");
    assert!(error.contains("not modified"), "{error}");
}

#[test]
fn future_encoding_is_actionable() {
    let error = Project::open(fixture("future-encoding.udep"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("section encoding 2"), "{error}");
    assert!(error.contains("Update UDE"), "{error}");
}

#[test]
fn truncation_and_bitflip_matrix_never_panics() {
    let base = fs::read(fixture("v1-minimal.udep")).unwrap();
    for length in 0..base.len() {
        let bytes = &base[..length];
        let path =
            std::env::temp_dir().join(format!("ude-fuzz-{}-{length}.udep", std::process::id()));
        fs::write(&path, bytes).unwrap();
        let result = std::panic::catch_unwind(|| Project::open(&path));
        assert!(result.is_ok(), "panic at truncated length {length}");
        let _ = fs::remove_file(path);
    }
    for index in 0..base.len() {
        let mut bytes = base.clone();
        bytes[index] ^= 0x5A;
        let path =
            std::env::temp_dir().join(format!("ude-bitflip-{}-{index}.udep", std::process::id()));
        fs::write(&path, bytes).unwrap();
        let result = std::panic::catch_unwind(|| Project::open(&path));
        assert!(result.is_ok(), "panic at byte {index}");
        let _ = fs::remove_file(path);
    }
}

#[test]
fn damaged_fixtures_fail_without_panic() {
    for name in ["truncated.udep", "bad-toc.udep", "bad-section-crc.udep"] {
        let result = std::panic::catch_unwind(|| Project::open(fixture(name)));
        assert!(result.is_ok(), "{name} panicked");
        assert!(result.unwrap().is_err(), "{name} should fail");
    }
}
