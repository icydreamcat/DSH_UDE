//! Project asset index and relinking.

use crate::*;

pub fn project_root(path: &Path) -> PathBuf {
    path.parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf()
}

pub fn asset_dir(root: &Path, asset_root: &str) -> PathBuf {
    let relative = Path::new(asset_root);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return root.join("assets");
    }
    root.join(relative)
}

pub fn ensure_asset_layout(root: &Path, asset_root: &str) -> Result<PathBuf> {
    let assets = asset_dir(root, asset_root);
    for name in ["images", "video", "audio", "fonts", ".inbox"] {
        fs::create_dir_all(assets.join(name))?;
    }
    Ok(assets)
}

/// Scan every file under the project's asset directory. This is intentionally
/// path-based: users drop files in, then the caller decides which ones to bind.
pub fn scan_assets(root: &Path, asset_root: &str) -> Result<Vec<AssetRecord>> {
    let assets = ensure_asset_layout(root, asset_root)?;
    let mut records = Vec::new();
    walk_assets(root, &assets, &mut records)?;
    records.sort_by(|a, b| a.stored_path.cmp(&b.stored_path));
    Ok(records)
}

fn walk_assets(root: &Path, dir: &Path, records: &mut Vec<AssetRecord>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = entry.metadata()?;
        if metadata.is_dir() {
            walk_assets(root, &path, records)?;
            continue;
        }
        if !metadata.is_file() {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .map_err(|_| ProjectError::Invalid("asset outside project root".to_string()))?;
        let stored_path = relative.to_string_lossy().replace('\\', "/");
        if stored_path.ends_with(".udep") {
            continue;
        }
        let bytes = fs::read(&path)?;
        let content_hash = hash_bytes(&bytes);
        records.push(AssetRecord {
            asset_id: format!("asset-{:016x}", stable_id(&content_hash)),
            kind: asset_kind(&path),
            original_name: path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default(),
            stored_path,
            content_hash,
            byte_size: bytes.len() as u64,
            status: "resolved".to_string(),
            extensions: BTreeMap::new(),
        });
    }
    Ok(())
}

fn hash_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    format!("sha256:{hex}")
}

/// Verify size and content hash for assets that still exist. Returns
/// `(asset_id, reason)` pairs; missing files are reported separately by
/// `missing_assets`.
pub fn verify_assets(root: &Path, assets: &[AssetRecord]) -> Vec<(String, String)> {
    let mut failures = Vec::new();
    for asset in assets {
        let path = match resolve_asset(root, asset) {
            Ok(path) => path,
            Err(error) => {
                failures.push((asset.asset_id.clone(), error.to_string()));
                continue;
            }
        };
        if !path.is_file() {
            continue;
        }
        if !asset.content_hash.starts_with("sha256:") {
            failures.push((
                asset.asset_id.clone(),
                "legacy content hash; run project_assets_scan to upgrade".to_string(),
            ));
            continue;
        }
        match fs::metadata(&path) {
            Ok(metadata) if metadata.len() != asset.byte_size => failures.push((
                asset.asset_id.clone(),
                format!(
                    "size changed: expected {}, got {}",
                    asset.byte_size,
                    metadata.len()
                ),
            )),
            Ok(_) => match fs::read(&path) {
                Ok(bytes) if hash_bytes(&bytes) != asset.content_hash => {
                    failures.push((asset.asset_id.clone(), "content hash changed".to_string()))
                }
                Ok(_) => {}
                Err(error) => failures.push((asset.asset_id.clone(), error.to_string())),
            },
            Err(error) => failures.push((asset.asset_id.clone(), error.to_string())),
        }
    }
    failures
}

fn asset_kind(path: &Path) -> String {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" | "jpg" | "jpeg" | "webp" | "gif" => "image",
        "mp4" | "webm" | "mov" | "mkv" => "video",
        "mp3" | "wav" | "aac" | "flac" | "ogg" => "audio",
        "ttf" | "otf" | "woff" | "woff2" => "font",
        _ => "other",
    }
    .to_string()
}

pub fn resolve_asset(root: &Path, record: &AssetRecord) -> Result<PathBuf> {
    let relative = Path::new(&record.stored_path);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(ProjectError::AssetPathNotRelative(
            record.stored_path.clone(),
        ));
    }
    Ok(root.join(relative))
}

/// Find missing assets by content hash first, then unique original filename.
/// Ambiguous matches are marked `ambiguous` and left for a human/MCP relink.
pub fn auto_relink_assets(root: &Path, assets: &mut [AssetRecord]) -> Result<usize> {
    if missing_assets(root, assets).is_empty() {
        return Ok(0);
    }
    let scanned = scan_assets(root, "assets")?;
    let mut changed = 0usize;
    for record in assets.iter_mut() {
        if resolve_asset(root, record)
            .map(|path| path.is_file())
            .unwrap_or(false)
        {
            continue;
        }
        let hash_matches: Vec<&AssetRecord> = scanned
            .iter()
            .filter(|candidate| candidate.content_hash == record.content_hash)
            .collect();
        let candidates = if hash_matches.is_empty() {
            scanned
                .iter()
                .filter(|candidate| candidate.original_name == record.original_name)
                .collect::<Vec<_>>()
        } else {
            hash_matches
        };
        match candidates.as_slice() {
            [candidate] => {
                record.stored_path = candidate.stored_path.clone();
                record.original_name = candidate.original_name.clone();
                record.content_hash = candidate.content_hash.clone();
                record.byte_size = candidate.byte_size;
                record.status = "resolved".to_string();
                changed += 1;
            }
            [] => {
                record.status = "missing".to_string();
            }
            _ => {
                record.status = "ambiguous".to_string();
            }
        }
    }
    Ok(changed)
}

/// Attach stable asset ids to image/video elements in a plan. The original
/// `src` stays for renderer compatibility; `asset_id` is the project binding.
pub fn bind_plan_assets(plan: &mut Value, assets: &[AssetRecord]) -> usize {
    fn walk(value: &mut Value, assets: &[AssetRecord], bound: &mut usize) {
        match value {
            Value::Object(map) => {
                let by_id = map
                    .get("asset_id")
                    .and_then(Value::as_str)
                    .and_then(|id| assets.iter().find(|asset| asset.asset_id == id))
                    .cloned();
                let by_src = map
                    .get("src")
                    .and_then(Value::as_str)
                    .and_then(|src| assets.iter().find(|asset| asset.stored_path == src))
                    .cloned();
                if let Some(asset) = by_id.or(by_src) {
                    map.insert(
                        "asset_id".to_string(),
                        Value::String(asset.asset_id.clone()),
                    );
                    map.insert("src".to_string(), Value::String(asset.stored_path.clone()));
                    *bound += 1;
                }
                for child in map.values_mut() {
                    walk(child, assets, bound);
                }
            }
            Value::Array(items) => {
                for child in items {
                    walk(child, assets, bound);
                }
            }
            _ => {}
        }
    }
    let mut bound = 0;
    walk(plan, assets, &mut bound);
    bound
}

/// Replace a project-relative source path inside one shot payload. Returns the
/// number of replacements; used when an asset is relinked.
pub fn replace_shot_src(shot: &mut Value, old_path: &str, new_path: &str) -> usize {
    fn walk(value: &mut Value, old_path: &str, new_path: &str, changed: &mut usize) {
        match value {
            Value::Object(map) => {
                if map.get("src").and_then(Value::as_str) == Some(old_path) {
                    map.insert("src".to_string(), Value::String(new_path.to_string()));
                    *changed += 1;
                }
                for child in map.values_mut() {
                    walk(child, old_path, new_path, changed);
                }
            }
            Value::Array(items) => {
                for child in items {
                    walk(child, old_path, new_path, changed);
                }
            }
            _ => {}
        }
    }
    let mut changed = 0;
    walk(shot, old_path, new_path, &mut changed);
    changed
}

/// Upgrade legacy CRC-based asset hashes to SHA-256 without changing ids.
/// Existing shots keep their asset_id; only the index metadata changes.
pub fn upgrade_asset_hashes(root: &Path, assets: &mut [AssetRecord]) -> Result<usize> {
    let mut changed = 0usize;
    for asset in assets.iter_mut() {
        if asset.content_hash.starts_with("sha256:") {
            continue;
        }
        let path = resolve_asset(root, asset)?;
        if !path.is_file() {
            continue;
        }
        let bytes = fs::read(&path)?;
        asset.content_hash = hash_bytes(&bytes);
        asset.byte_size = bytes.len() as u64;
        changed += 1;
    }
    Ok(changed)
}

pub fn missing_assets(root: &Path, assets: &[AssetRecord]) -> Vec<AssetRecord> {
    assets
        .iter()
        .filter(|record| {
            resolve_asset(root, record)
                .map(|path| !path.is_file())
                .unwrap_or(true)
        })
        .cloned()
        .collect()
}

/// Update one record to a new project-relative path. The caller is responsible
/// for writing the updated project.
pub fn relink_asset(
    root: &Path,
    assets: &mut [AssetRecord],
    asset_id: &str,
    new_path: &str,
) -> Result<()> {
    let relative = Path::new(new_path);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(ProjectError::AssetPathNotRelative(new_path.to_string()));
    }
    let full = root.join(relative);
    if !full.is_file() {
        return Err(ProjectError::MissingAsset(new_path.to_string()));
    }
    let canonical_root = root.canonicalize()?;
    let canonical_full = full.canonicalize()?;
    if !canonical_full.starts_with(&canonical_root) {
        return Err(ProjectError::AssetPathNotRelative(new_path.to_string()));
    }
    let record = assets
        .iter_mut()
        .find(|record| record.asset_id == asset_id)
        .ok_or_else(|| ProjectError::MissingAsset(asset_id.to_string()))?;
    record.stored_path = new_path.replace('\\', "/");
    record.original_name = full
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    record.byte_size = full.metadata()?.len();
    record.content_hash = format!(
        "{:08x}-{}",
        crc32fast::hash(&fs::read(&full)?),
        record.byte_size
    );
    record.status = "resolved".to_string();
    Ok(())
}
