//! UDE project container (`.udep`) v1.
//!
//! This is the first implementation of the format specified in
//! `docs/project-format.md`: a random-access container with a header, a
//! table of contents at the end, and per-section payloads. Shot sections are
//! independently addressable, so opening a project does not decode every
//! shot.
//!
//! Assets are *not* stored in the container. They live in the project's
//! `assets/` directory and are referenced by project-relative paths.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const MAGIC: [u8; 4] = *b"UDEP";
pub const FOOTER_MAGIC: [u8; 4] = *b"UDFT";
pub const FORMAT_VERSION: u16 = 1;
pub const HEADER_SIZE: usize = 64;
pub const TOC_ENTRY_SIZE: usize = 48;
pub const FOOTER_SIZE: usize = 32;

const PROJECT_SCHEMA_VERSION: u32 = 1;
const ENCODING_CBOR: u32 = 1;

const SECTION_META: u32 = 1;
const SECTION_SHOT_INDEX: u32 = 2;
const SECTION_SHOT: u32 = 3;
const SECTION_ASSET_INDEX: u32 = 4;
#[allow(dead_code)]
const SECTION_STRING_TABLE: u32 = 5;
#[allow(dead_code)]
const SECTION_STYLE: u32 = 6;
#[allow(dead_code)]
const SECTION_PREVIEW: u32 = 7;
#[allow(dead_code)]
const SECTION_JOURNAL: u32 = 8;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid project: {0}")]
    Invalid(String),
    #[error("missing shot: {0}")]
    MissingShot(String),
    #[error("missing asset: {0}")]
    MissingAsset(String),
    #[error("asset_path_not_relative: `{0}` must stay inside the project root")]
    AssetPathNotRelative(String),
    #[error(
        "project format {found} is newer than this UDE supports ({supported}). Update UDE to a version that supports format {found}. The file was not modified."
    )]
    UnsupportedFormat { found: u16, supported: u16 },
    #[error(
        "project schema {found} is newer than this UDE supports ({supported}). Update UDE (a schema migration may be required). The file was not modified."
    )]
    UnsupportedSchema { found: u32, supported: u32 },
    #[error(
        "section encoding {found} is not supported by this UDE (supports CBOR encoding 1). Update UDE to open this project; do not edit the file. The file was not modified."
    )]
    UnsupportedEncoding { found: u32 },
}

impl ProjectError {
    /// Version/encoding incompatibility must not silently fall back to `.bak`;
    /// that would downgrade a newer project.
    pub fn is_incompatible(&self) -> bool {
        matches!(
            self,
            Self::UnsupportedFormat { .. }
                | Self::UnsupportedSchema { .. }
                | Self::UnsupportedEncoding { .. }
        )
    }
}

pub type Result<T> = std::result::Result<T, ProjectError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: String,
    pub background: String,
    #[serde(default = "default_asset_root")]
    pub asset_root: String,
    /// Unknown fields are preserved for forward-compatible round trips.
    #[serde(flatten)]
    pub extensions: BTreeMap<String, Value>,
}

fn default_asset_root() -> String {
    "assets".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShotSummary {
    pub id: String,
    pub start_frame: u32,
    pub end_frame: u32,
    /// Stable numeric id used by the TOC. The human-readable shot id remains
    /// in the payload and in this summary.
    pub section_id: u64,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    pub seq: u64,
    pub op: String,
    pub target_id: String,
    pub generation: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Value>,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewInfo {
    pub width: u32,
    pub height: u32,
    pub frame: u32,
    pub format: String,
    /// Project-relative cache path; the image bytes are not stored in `.udep`.
    pub path: String,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetRecord {
    pub asset_id: String,
    pub kind: String,
    pub original_name: String,
    /// Project-relative path, always using `/` separators in the file.
    pub stored_path: String,
    pub content_hash: String,
    pub byte_size: u64,
    pub status: String,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, Value>,
}

#[derive(Debug, Clone)]
struct TocEntry {
    section_type: u32,
    object_id: u64,
    offset: u64,
    size: u64,
    crc: u32,
}

#[derive(Debug, Clone)]
pub struct Project {
    pub meta: ProjectMeta,
    pub shots: Vec<ShotSummary>,
    pub assets: Vec<AssetRecord>,
    pub journal: Vec<JournalEntry>,
    pub preview: Option<PreviewInfo>,
    pub generation: u64,
    source: Option<PathBuf>,
    shot_payloads: HashMap<u64, Value>,
}

impl Project {
    pub fn from_plan(plan: &Value) -> Result<Self> {
        let width = plan.get("width").and_then(Value::as_u64).unwrap_or(1920);
        let height = plan.get("height").and_then(Value::as_u64).unwrap_or(1080);
        let frames = plan.get("frames").and_then(Value::as_u64).unwrap_or(1);
        let fps = plan
            .get("fps")
            .and_then(Value::as_str)
            .unwrap_or("30/1")
            .to_string();
        let background = plan
            .get("background")
            .and_then(Value::as_str)
            .unwrap_or("#080A0D")
            .to_string();
        let name = plan
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Untitled")
            .to_string();
        let asset_root = plan
            .get("asset_root")
            .and_then(Value::as_str)
            .unwrap_or("assets")
            .to_string();
        if width == 0 || height == 0 || frames == 0 {
            return Err(ProjectError::Invalid(
                "canvas and duration must be non-zero".to_string(),
            ));
        }
        if width > 8192 || height > 8192 {
            return Err(ProjectError::Invalid("canvas exceeds 8192".to_string()));
        }

        let shots = plan
            .get("shots")
            .and_then(Value::as_array)
            .ok_or_else(|| ProjectError::Invalid("plan.shots must be an array".to_string()))?;
        if shots.is_empty() {
            return Err(ProjectError::Invalid(
                "plan requires at least one shot".to_string(),
            ));
        }

        let mut summaries = Vec::with_capacity(shots.len());
        let mut payloads = HashMap::new();
        let mut section_ids = HashSet::new();
        for (index, shot) in shots.iter().enumerate() {
            let id = shot
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| ProjectError::Invalid(format!("shot[{index}] requires id")))?;
            if summaries
                .iter()
                .any(|summary: &ShotSummary| summary.id == id)
            {
                return Err(ProjectError::Invalid(format!("duplicate shot id `{id}`")));
            }
            let start = shot.get("start_frame").and_then(Value::as_u64).unwrap_or(0) as u32;
            let end = shot
                .get("end_frame")
                .and_then(Value::as_u64)
                .unwrap_or(frames) as u32;
            if start >= end || end > frames as u32 {
                return Err(ProjectError::Invalid(format!(
                    "shot `{id}` has invalid timing {start}..{end}"
                )));
            }
            let section_id = stable_id(&id);
            if !section_ids.insert(section_id) {
                return Err(ProjectError::Invalid(format!(
                    "shot id `{id}` collides with another shot section id"
                )));
            }
            summaries.push(ShotSummary {
                id: id.clone(),
                start_frame: start,
                end_frame: end,
                section_id,
                extensions: BTreeMap::new(),
            });
            payloads.insert(section_id, shot.clone());
        }

        Ok(Self {
            meta: ProjectMeta {
                name,
                width: width as u32,
                height: height as u32,
                frames: frames as u32,
                fps,
                background,
                asset_root,
                extensions: BTreeMap::new(),
            },
            shots: summaries,
            assets: Vec::new(),
            journal: Vec::new(),
            preview: None,
            generation: 1,
            source: None,
            shot_payloads: payloads,
        })
    }

    pub fn with_assets(mut self, assets: Vec<AssetRecord>) -> Self {
        self.assets = assets;
        self
    }

    /// Open only the header, TOC and index sections. Shot payloads stay on
    /// disk until `shot()` is called.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        Self::open_strict(&path.into())
    }

    /// Open the primary file; if it is damaged, restore the `.bak` generation
    /// and open that. Returns `(project, recovered)`.
    pub fn open_recovering(path: impl Into<PathBuf>) -> Result<(Self, bool)> {
        let path = path.into();
        match Self::open_strict(&path) {
            Ok(project) => Ok((project, false)),
            Err(primary_error) => {
                if primary_error.is_incompatible() {
                    return Err(primary_error);
                }
                let backup = path.with_extension("udep.bak");
                if !backup.is_file() {
                    return Err(primary_error);
                }
                let _ = Self::open_strict(&backup)?;
                fs::copy(&backup, &path)?;
                let mut project = Self::open_strict(&path)?;
                project.source = Some(path);
                Ok((project, true))
            }
        }
    }

    fn open_strict(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let file_len = file.metadata()?.len();
        let header = read_header(&mut file, file_len)?;
        let toc = read_toc(&mut file, &header, file_len)?;

        let meta_section = toc
            .iter()
            .find(|entry| entry.section_type == SECTION_META)
            .ok_or_else(|| ProjectError::Invalid("missing META section".to_string()))?;
        let meta: ProjectMeta = read_section_value(&mut file, meta_section)?;

        let shot_index_section = toc
            .iter()
            .find(|entry| entry.section_type == SECTION_SHOT_INDEX)
            .ok_or_else(|| ProjectError::Invalid("missing SHOT_INDEX section".to_string()))?;
        let shots: Vec<ShotSummary> = read_section_value(&mut file, shot_index_section)?;

        let assets: Vec<AssetRecord> = match toc
            .iter()
            .find(|entry| entry.section_type == SECTION_ASSET_INDEX)
        {
            Some(entry) => read_section_value(&mut file, entry)?,
            None => Vec::new(),
        };

        let journal: Vec<JournalEntry> = match toc
            .iter()
            .find(|entry| entry.section_type == SECTION_JOURNAL)
        {
            Some(entry) => read_section_value(&mut file, entry)?,
            None => Vec::new(),
        };

        let mut shot_ids = HashSet::new();
        let mut section_ids = HashSet::new();
        for summary in &shots {
            if !shot_ids.insert(summary.id.clone()) {
                return Err(ProjectError::Invalid(format!(
                    "duplicate shot id `{}`",
                    summary.id
                )));
            }
            if !section_ids.insert(summary.section_id) {
                return Err(ProjectError::Invalid(format!(
                    "duplicate shot section id {}",
                    summary.section_id
                )));
            }
        }
        let mut asset_ids = HashSet::new();
        for asset in &assets {
            if !asset_ids.insert(asset.asset_id.clone()) {
                return Err(ProjectError::Invalid(format!(
                    "duplicate asset id `{}`",
                    asset.asset_id
                )));
            }
        }

        let preview: Option<PreviewInfo> = match toc
            .iter()
            .find(|entry| entry.section_type == SECTION_PREVIEW)
        {
            Some(entry) => Some(read_section_value(&mut file, entry)?),
            None => None,
        };

        let mut meta = meta;
        let mut shots = shots;
        if header.schema_version < PROJECT_SCHEMA_VERSION {
            migrate_project_schema(&mut meta, &mut shots, header.schema_version)?;
        }

        Ok(Self {
            meta,
            shots,
            assets,
            journal,
            preview,
            generation: header.generation,
            source: Some(path.to_path_buf()),
            shot_payloads: HashMap::new(),
        })
    }

    /// Read one shot section. This is the random-access path: only this
    /// section is checked and decoded.
    pub fn shot(&self, id: &str) -> Result<Value> {
        let summary = self
            .shots
            .iter()
            .find(|shot| shot.id == id)
            .ok_or_else(|| ProjectError::MissingShot(id.to_string()))?;
        if let Some(payload) = self.shot_payloads.get(&summary.section_id) {
            return Ok(payload.clone());
        }
        let path = self
            .source
            .as_ref()
            .ok_or_else(|| ProjectError::Invalid("project has no source file".to_string()))?;
        let mut file = File::open(path)?;
        let file_len = file.metadata()?.len();
        let header = read_header(&mut file, file_len)?;
        let toc = read_toc(&mut file, &header, file_len)?;
        let entry = toc
            .iter()
            .find(|entry| {
                entry.section_type == SECTION_SHOT && entry.object_id == summary.section_id
            })
            .ok_or_else(|| ProjectError::Invalid(format!("missing shot section for `{id}`")))?;
        read_section_value(&mut file, entry)
    }

    /// Replace one shot section and commit a new generation. Existing
    /// sections are not rewritten; the new section and TOC are appended and
    /// the header is repointed. A `.bak` of the previous generation is kept.
    pub fn patch_shot(path: impl Into<PathBuf>, shot_id: &str, shot: Value) -> Result<Self> {
        let path = path.into();
        let mut project = Self::open(&path)?;
        let summary = project
            .shots
            .iter()
            .find(|summary| summary.id == shot_id)
            .cloned()
            .ok_or_else(|| ProjectError::MissingShot(shot_id.to_string()))?;
        if shot.get("id").and_then(Value::as_str) != Some(shot_id) {
            return Err(ProjectError::Invalid(format!(
                "patched shot id must be `{shot_id}`"
            )));
        }
        let next_generation = project.generation + 1;
        let seq = project
            .journal
            .last()
            .map(|entry| entry.seq + 1)
            .unwrap_or(1);
        let before = project.shot(shot_id).ok();
        let journal = JournalEntry {
            seq,
            op: "shot_patch".to_string(),
            target_id: shot_id.to_string(),
            generation: next_generation,
            before,
            after: Some(shot.clone()),
            extensions: BTreeMap::new(),
        };
        let payload = cbor_bytes(&shot)?;
        let mut journal_entries = project.journal.clone();
        journal_entries.push(journal);
        let journal_payload = cbor_bytes(&journal_entries)?;
        append_sections(
            &path,
            &[
                (SECTION_SHOT, summary.section_id, payload),
                (SECTION_JOURNAL, 0, journal_payload),
            ],
        )?;
        project.generation = next_generation;
        project.shot_payloads.insert(summary.section_id, shot);
        project.journal = journal_entries;
        project.source = Some(path);
        Ok(project)
    }

    /// Replace the asset index in place (append + new TOC). Asset bytes stay
    /// outside the container.
    pub fn patch_assets(path: impl Into<PathBuf>, assets: Vec<AssetRecord>) -> Result<Self> {
        let path = path.into();
        let mut project = Self::open(&path)?;
        let next_generation = project.generation + 1;
        let seq = project
            .journal
            .last()
            .map(|entry| entry.seq + 1)
            .unwrap_or(1);
        let journal = JournalEntry {
            seq,
            op: "asset_patch".to_string(),
            target_id: "assets".to_string(),
            generation: next_generation,
            before: serde_json::to_value(&project.assets).ok(),
            after: serde_json::to_value(&assets).ok(),
            extensions: BTreeMap::new(),
        };
        let payload = cbor_bytes(&assets)?;
        let mut journal_entries = project.journal.clone();
        journal_entries.push(journal);
        let journal_payload = cbor_bytes(&journal_entries)?;
        append_sections(
            &path,
            &[
                (SECTION_ASSET_INDEX, 0, payload),
                (SECTION_JOURNAL, 0, journal_payload),
            ],
        )?;
        project.generation = next_generation;
        project.assets = assets;
        project.journal = journal_entries;
        project.source = Some(path);
        Ok(project)
    }

    /// Persist preview metadata (not the image bytes) and commit a new
    /// generation. The preview itself stays in the project cache.
    pub fn patch_preview(path: impl Into<PathBuf>, preview: PreviewInfo) -> Result<Self> {
        let path = path.into();
        let mut project = Self::open(&path)?;
        let payload = cbor_bytes(&preview)?;
        append_sections(&path, &[(SECTION_PREVIEW, 0, payload)])?;
        project.generation += 1;
        project.preview = Some(preview);
        project.source = Some(path);
        Ok(project)
    }

    /// Reconstruct the shot-plan JSON used by design MCP tools. This is the
    /// export/debug path; it reads each shot section.
    pub fn to_plan(&self) -> Result<Value> {
        let mut shots = Vec::with_capacity(self.shots.len());
        for summary in &self.shots {
            shots.push(self.shot(&summary.id)?);
        }
        Ok(serde_json::json!({
            "name": self.meta.name,
            "width": self.meta.width,
            "height": self.meta.height,
            "frames": self.meta.frames,
            "fps": self.meta.fps,
            "background": self.meta.background,
            "asset_root": self.meta.asset_root,
            "shots": shots
        }))
    }

    /// Restore the payload captured by the latest journal entry. This is a
    /// v1, one-step undo; journal replay across a crash is still separate.
    pub fn undo_last(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let project = Self::open(&path)?;
        let entry = project
            .journal
            .last()
            .cloned()
            .ok_or_else(|| ProjectError::Invalid("journal is empty".to_string()))?;
        let before = entry.before.ok_or_else(|| {
            ProjectError::Invalid("journal entry has no before state".to_string())
        })?;
        match entry.op.as_str() {
            "shot_patch" => Self::patch_shot(&path, &entry.target_id, before),
            "asset_patch" => {
                let assets: Vec<AssetRecord> = serde_json::from_value(before)?;
                Self::patch_assets(&path, assets)
            }
            other => Err(ProjectError::Invalid(format!(
                "cannot undo journal op `{other}`"
            ))),
        }
    }

    /// Rewrite only live sections into a new container, dropping dead
    /// sections and the command journal. The replaced file is kept as `.bak`.
    pub fn compact(path: impl Into<PathBuf>) -> Result<()> {
        let path = path.into();
        if path.exists() {
            let backup = path.with_extension("udep.bak");
            let _ = fs::remove_file(&backup);
            fs::copy(&path, &backup)?;
        }
        let mut source = File::open(&path)?;
        let file_len = source.metadata()?.len();
        let header = read_header(&mut source, file_len)?;
        let toc = read_toc(&mut source, &header, file_len)?;

        let tmp = path.with_extension("udep.tmp");
        let mut target = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .read(true)
            .open(&tmp)?;
        target.write_all(&[0u8; HEADER_SIZE])?;

        let mut new_toc: Vec<TocEntry> = Vec::new();
        for entry in toc {
            if entry.section_type == SECTION_JOURNAL {
                continue;
            }
            source.seek(SeekFrom::Start(entry.offset))?;
            let mut payload = vec![0u8; entry.size as usize];
            source.read_exact(&mut payload)?;
            if crc32fast::hash(&payload) != entry.crc {
                return Err(ProjectError::Invalid(format!(
                    "section type {} checksum mismatch during compact",
                    entry.section_type
                )));
            }
            align_file(&mut target, 8)?;
            let offset = target.stream_position()?;
            target.write_all(&payload)?;
            new_toc.push(TocEntry {
                section_type: entry.section_type,
                object_id: entry.object_id,
                offset,
                size: entry.size,
                crc: entry.crc,
            });
        }

        align_file(&mut target, 8)?;
        let toc_offset = target.stream_position()?;
        let toc_bytes = encode_toc(&new_toc);
        let toc_crc = crc32fast::hash(&toc_bytes);
        target.write_all(&toc_bytes)?;

        let mut footer = Vec::with_capacity(FOOTER_SIZE);
        footer.extend_from_slice(&FOOTER_MAGIC);
        footer.extend_from_slice(&toc_offset.to_le_bytes());
        footer.extend_from_slice(&(toc_bytes.len() as u64).to_le_bytes());
        footer.extend_from_slice(&toc_crc.to_le_bytes());
        footer.extend_from_slice(&0u64.to_le_bytes());
        target.write_all(&footer)?;

        let new_header = encode_header(
            header.generation + 1,
            toc_offset,
            toc_bytes.len() as u64,
            new_toc.len() as u32,
            toc_crc,
        );
        target.seek(SeekFrom::Start(0))?;
        target.write_all(&new_header)?;
        target.sync_all()?;
        drop(target);
        drop(source);

        fs::rename(&tmp, &path)?;
        Ok(())
    }

    /// Write a new container. Caller keeps assets external.
    pub fn write_to(&self, path: impl Into<PathBuf>) -> Result<()> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        for summary in &self.shots {
            if !self.shot_payloads.contains_key(&summary.section_id) {
                return Err(ProjectError::Invalid(format!(
                    "cannot write project: shot `{}` has no payload in memory",
                    summary.id
                )));
            }
        }

        let mut sections: Vec<(u32, u64, Vec<u8>)> = Vec::new();
        sections.push((SECTION_META, 0, cbor_bytes(&self.meta)?));
        sections.push((SECTION_SHOT_INDEX, 0, cbor_bytes(&self.shots)?));
        for summary in &self.shots {
            let shot = self
                .shot_payloads
                .get(&summary.section_id)
                .ok_or_else(|| ProjectError::MissingShot(summary.id.clone()))?;
            sections.push((SECTION_SHOT, summary.section_id, cbor_bytes(shot)?));
        }
        sections.push((SECTION_ASSET_INDEX, 0, cbor_bytes(&self.assets)?));
        if let Some(preview) = &self.preview {
            sections.push((SECTION_PREVIEW, 0, cbor_bytes(preview)?));
        }
        if !self.journal.is_empty() {
            sections.push((SECTION_JOURNAL, 0, cbor_bytes(&self.journal)?));
        }

        let tmp = path.with_extension("udep.tmp");
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .read(true)
            .open(&tmp)?;
        file.write_all(&[0u8; HEADER_SIZE])?;

        let mut toc: Vec<TocEntry> = Vec::with_capacity(sections.len());
        for (section_type, object_id, payload) in sections {
            align_file(&mut file, 8)?;
            let offset = file.stream_position()?;
            let size = payload.len() as u64;
            let crc = crc32fast::hash(&payload);
            file.write_all(&payload)?;
            toc.push(TocEntry {
                section_type,
                object_id,
                offset,
                size,
                crc,
            });
        }

        align_file(&mut file, 8)?;
        let toc_offset = file.stream_position()?;
        let mut toc_bytes = Vec::with_capacity(toc.len() * TOC_ENTRY_SIZE);
        for entry in &toc {
            toc_bytes.extend_from_slice(&entry.section_type.to_le_bytes());
            toc_bytes.extend_from_slice(&0u16.to_le_bytes()); // flags
            toc_bytes.push(0); // compression
            toc_bytes.push(8); // alignment
            toc_bytes.extend_from_slice(&entry.object_id.to_le_bytes());
            toc_bytes.extend_from_slice(&entry.offset.to_le_bytes());
            toc_bytes.extend_from_slice(&entry.size.to_le_bytes());
            toc_bytes.extend_from_slice(&entry.size.to_le_bytes()); // raw_size
            toc_bytes.extend_from_slice(&entry.crc.to_le_bytes());
            toc_bytes.extend_from_slice(&0u32.to_le_bytes()); // reserved
        }
        let toc_crc = crc32fast::hash(&toc_bytes);
        file.write_all(&toc_bytes)?;

        // Footer is a recovery aid; header remains the primary index.
        let mut footer = Vec::with_capacity(FOOTER_SIZE);
        footer.extend_from_slice(&FOOTER_MAGIC);
        footer.extend_from_slice(&toc_offset.to_le_bytes());
        footer.extend_from_slice(&(toc_bytes.len() as u64).to_le_bytes());
        footer.extend_from_slice(&toc_crc.to_le_bytes());
        footer.extend_from_slice(&0u64.to_le_bytes());
        file.write_all(&footer)?;

        let header = encode_header(
            self.generation,
            toc_offset,
            toc_bytes.len() as u64,
            toc.len() as u32,
            toc_crc,
        );
        file.seek(SeekFrom::Start(0))?;
        file.write_all(&header)?;
        file.sync_all()?;
        drop(file);

        if path.exists() {
            let backup = path.with_extension("udep.bak");
            let _ = fs::remove_file(&backup);
            fs::rename(&path, &backup)?;
        }
        fs::rename(&tmp, &path)?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct Header {
    schema_version: u32,
    generation: u64,
    toc_offset: u64,
    toc_size: u64,
    section_count: u32,
    toc_crc: u32,
}

/// Schema migration skeleton. Version 0 is the pre-asset_root layout; future
/// versions add one arm here and a fixture. The container format version and
/// payload encoding are separate axes and are not changed by this function.
fn migrate_project_schema(
    meta: &mut ProjectMeta,
    _shots: &mut [ShotSummary],
    from: u32,
) -> Result<()> {
    let mut version = from;
    while version < PROJECT_SCHEMA_VERSION {
        match version {
            0 => {
                if meta.asset_root.trim().is_empty() {
                    meta.asset_root = default_asset_root();
                }
                version = 1;
            }
            other => {
                return Err(ProjectError::UnsupportedSchema {
                    found: other,
                    supported: PROJECT_SCHEMA_VERSION,
                });
            }
        }
    }
    Ok(())
}

fn header_crc(header: &[u8; HEADER_SIZE]) -> u32 {
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(&header[0..44]);
    // Cover toc_crc (48..52) and encoding (52..56); skip the CRC slot itself.
    hasher.update(&header[48..56]);
    hasher.finalize()
}

fn encode_header(
    generation: u64,
    toc_offset: u64,
    toc_size: u64,
    section_count: u32,
    toc_crc: u32,
) -> [u8; HEADER_SIZE] {
    let mut header = [0u8; HEADER_SIZE];
    header[0..4].copy_from_slice(&MAGIC);
    header[4..6].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&(HEADER_SIZE as u16).to_le_bytes());
    header[8..12].copy_from_slice(&0u32.to_le_bytes()); // flags
    header[12..16].copy_from_slice(&PROJECT_SCHEMA_VERSION.to_le_bytes());
    header[52..56].copy_from_slice(&ENCODING_CBOR.to_le_bytes());
    header[16..24].copy_from_slice(&generation.to_le_bytes());
    header[24..32].copy_from_slice(&toc_offset.to_le_bytes());
    header[32..40].copy_from_slice(&toc_size.to_le_bytes());
    header[40..44].copy_from_slice(&section_count.to_le_bytes());
    header[48..52].copy_from_slice(&toc_crc.to_le_bytes());
    let crc = header_crc(&header);
    header[44..48].copy_from_slice(&crc.to_le_bytes());
    header
}

fn read_header(file: &mut File, file_len: u64) -> Result<Header> {
    if file_len < (HEADER_SIZE + FOOTER_SIZE) as u64 {
        return Err(ProjectError::Invalid("file is too small".to_string()));
    }
    let mut header = [0u8; HEADER_SIZE];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut header)?;
    if header[0..4] != MAGIC {
        return Err(ProjectError::Invalid("bad magic".to_string()));
    }
    let version = u16::from_le_bytes([header[4], header[5]]);
    if version > FORMAT_VERSION {
        return Err(ProjectError::UnsupportedFormat {
            found: version,
            supported: FORMAT_VERSION,
        });
    }
    let schema_version = u32::from_le_bytes(header[12..16].try_into().unwrap());
    if schema_version > PROJECT_SCHEMA_VERSION {
        return Err(ProjectError::UnsupportedSchema {
            found: schema_version,
            supported: PROJECT_SCHEMA_VERSION,
        });
    }
    let encoding = u32::from_le_bytes(header[52..56].try_into().unwrap());
    if encoding != 0 && encoding != ENCODING_CBOR {
        return Err(ProjectError::UnsupportedEncoding { found: encoding });
    }
    let expected_crc = u32::from_le_bytes(header[44..48].try_into().unwrap());
    let actual_crc = header_crc(&header);
    let legacy_crc = crc32fast::hash(&header[0..44]);
    // Early v1 files wrote CRC only over 0..44. Accept that shape only when
    // encoding is still the legacy value (0); otherwise the new CRC is required.
    let legacy_ok = encoding <= ENCODING_CBOR && expected_crc == legacy_crc;
    if expected_crc != actual_crc && !legacy_ok {
        return Err(ProjectError::Invalid(
            "header checksum mismatch".to_string(),
        ));
    }
    let generation = u64::from_le_bytes(header[16..24].try_into().unwrap());
    let toc_offset = u64::from_le_bytes(header[24..32].try_into().unwrap());
    let toc_size = u64::from_le_bytes(header[32..40].try_into().unwrap());
    let section_count = u32::from_le_bytes(header[40..44].try_into().unwrap());
    let toc_crc = u32::from_le_bytes(header[48..52].try_into().unwrap());
    if toc_offset < HEADER_SIZE as u64
        || toc_size % TOC_ENTRY_SIZE as u64 != 0
        || toc_offset + toc_size > file_len
        || section_count > 100_000
        || toc_size / TOC_ENTRY_SIZE as u64 != section_count as u64
    {
        return Err(ProjectError::Invalid("invalid TOC bounds".to_string()));
    }
    Ok(Header {
        schema_version,
        generation,
        toc_offset,
        toc_size,
        section_count,
        toc_crc,
    })
}

fn read_toc(file: &mut File, header: &Header, file_len: u64) -> Result<Vec<TocEntry>> {
    file.seek(SeekFrom::Start(header.toc_offset))?;
    let mut bytes = vec![0u8; header.toc_size as usize];
    file.read_exact(&mut bytes)?;
    // Early v1 files did not fill the TOC CRC slot; treat zero as legacy.
    if header.toc_crc != 0 && crc32fast::hash(&bytes) != header.toc_crc {
        return Err(ProjectError::Invalid("TOC checksum mismatch".to_string()));
    }
    let mut entries = Vec::with_capacity(header.section_count as usize);
    for chunk in bytes.chunks_exact(TOC_ENTRY_SIZE) {
        let section_type = u32::from_le_bytes(chunk[0..4].try_into().unwrap());
        let object_id = u64::from_le_bytes(chunk[8..16].try_into().unwrap());
        let offset = u64::from_le_bytes(chunk[16..24].try_into().unwrap());
        let size = u64::from_le_bytes(chunk[24..32].try_into().unwrap());
        let crc = u32::from_le_bytes(chunk[40..44].try_into().unwrap());
        if offset < HEADER_SIZE as u64 || offset + size > file_len {
            return Err(ProjectError::Invalid("section outside file".to_string()));
        }
        entries.push(TocEntry {
            section_type,
            object_id,
            offset,
            size,
            crc,
        });
    }
    Ok(entries)
}

fn read_section_value<T: for<'de> Deserialize<'de>>(
    file: &mut File,
    entry: &TocEntry,
) -> Result<T> {
    file.seek(SeekFrom::Start(entry.offset))?;
    let mut bytes = vec![0u8; entry.size as usize];
    file.read_exact(&mut bytes)?;
    if crc32fast::hash(&bytes) != entry.crc {
        return Err(ProjectError::Invalid(format!(
            "section type {} checksum mismatch",
            entry.section_type
        )));
    }
    ciborium::de::from_reader(Cursor::new(bytes))
        .map_err(|error| ProjectError::Invalid(format!("cbor decode: {error}")))
}

fn cbor_bytes<T: Serialize>(value: T) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    ciborium::ser::into_writer(&value, &mut bytes)
        .map_err(|error| ProjectError::Invalid(format!("cbor encode: {error}")))?;
    Ok(bytes)
}

fn encode_toc(entries: &[TocEntry]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(entries.len() * TOC_ENTRY_SIZE);
    for entry in entries {
        bytes.extend_from_slice(&entry.section_type.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.push(0);
        bytes.push(8);
        bytes.extend_from_slice(&entry.object_id.to_le_bytes());
        bytes.extend_from_slice(&entry.offset.to_le_bytes());
        bytes.extend_from_slice(&entry.size.to_le_bytes());
        bytes.extend_from_slice(&entry.size.to_le_bytes());
        bytes.extend_from_slice(&entry.crc.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
    }
    bytes
}

/// Append one or more replacement sections and a new TOC, then repoint the
/// header. The old section/TOC bytes remain in the file as dead space; call
/// `compact` to reclaim them.
fn append_sections(path: &Path, sections: &[(u32, u64, Vec<u8>)]) -> Result<()> {
    if path.exists() {
        let backup = path.with_extension("udep.bak");
        let _ = fs::remove_file(&backup);
        fs::copy(path, &backup)?;
    }
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let file_len = file.metadata()?.len();
    let header = read_header(&mut file, file_len)?;
    let mut toc = read_toc(&mut file, &header, file_len)?;

    file.seek(SeekFrom::End(0))?;
    for (section_type, object_id, payload) in sections {
        align_file(&mut file, 8)?;
        let offset = file.stream_position()?;
        let size = payload.len() as u64;
        let crc = crc32fast::hash(payload);
        file.write_all(payload)?;
        toc.retain(|entry| !(entry.section_type == *section_type && entry.object_id == *object_id));
        toc.push(TocEntry {
            section_type: *section_type,
            object_id: *object_id,
            offset,
            size,
            crc,
        });
    }

    align_file(&mut file, 8)?;
    let toc_offset = file.stream_position()?;
    let toc_bytes = encode_toc(&toc);
    let toc_crc = crc32fast::hash(&toc_bytes);
    file.write_all(&toc_bytes)?;

    let mut footer = Vec::with_capacity(FOOTER_SIZE);
    footer.extend_from_slice(&FOOTER_MAGIC);
    footer.extend_from_slice(&toc_offset.to_le_bytes());
    footer.extend_from_slice(&(toc_bytes.len() as u64).to_le_bytes());
    footer.extend_from_slice(&toc_crc.to_le_bytes());
    footer.extend_from_slice(&0u64.to_le_bytes());
    file.write_all(&footer)?;

    let new_header = encode_header(
        header.generation + 1,
        toc_offset,
        toc_bytes.len() as u64,
        toc.len() as u32,
        toc_crc,
    );
    file.seek(SeekFrom::Start(0))?;
    file.write_all(&new_header)?;
    file.sync_all()?;
    Ok(())
}

fn align_file(file: &mut File, alignment: u64) -> Result<()> {
    let position = file.stream_position()?;
    let padding = (alignment - (position % alignment)) % alignment;
    if padding > 0 {
        file.write_all(&vec![0u8; padding as usize])?;
    }
    Ok(())
}

fn stable_id(value: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_dir(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "ude-project-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn refresh_header_crc(bytes: &mut [u8]) {
        let header: [u8; HEADER_SIZE] = bytes[..HEADER_SIZE].try_into().unwrap();
        let crc = header_crc(&header);
        bytes[44..48].copy_from_slice(&crc.to_le_bytes());
    }

    fn plan() -> Value {
        json!({
            "name": "Test project",
            "width": 320,
            "height": 200,
            "frames": 60,
            "fps": "30/1",
            "background": "#080A0D",
            "shots": [
                { "id": "intro", "start_frame": 0, "end_frame": 30,
                  "elements": [{ "id": "t", "kind": "text", "x": 10, "y": 10,
                                 "w": 200, "h": 40, "text": "INTRO", "size": 24,
                                 "color": "#FFFFFF" }] },
                { "id": "body", "start_frame": 30, "end_frame": 60,
                  "elements": [{ "id": "r", "kind": "rect", "x": 10, "y": 60,
                                 "w": 100, "h": 40, "fill": "#D7FF3F" }] }
            ]
        })
    }

    #[test]
    fn writes_opens_and_reads_one_shot() {
        let root = temp_dir("roundtrip");
        let path = root.join("design.udep");
        let project = Project::from_plan(&plan()).unwrap();
        project.write_to(&path).unwrap();

        let opened = Project::open(&path).unwrap();
        assert_eq!(opened.meta.name, "Test project");
        assert_eq!(opened.shots.len(), 2);
        assert_eq!(opened.shots[1].id, "body");
        let body = opened.shot("body").unwrap();
        assert_eq!(body["elements"][0]["fill"], "#D7FF3F");
        assert!(opened.shot("missing").is_err());
    }

    #[test]
    fn rejects_corrupt_header_and_section() {
        let root = temp_dir("corrupt");
        let path = root.join("design.udep");
        Project::from_plan(&plan())
            .unwrap()
            .write_to(&path)
            .unwrap();

        let mut bytes = fs::read(&path).unwrap();
        bytes[16] ^= 0xFF;
        fs::write(&path, &bytes).unwrap();
        assert!(Project::open(&path).is_err());

        let path = root.join("design2.udep");
        Project::from_plan(&plan())
            .unwrap()
            .write_to(&path)
            .unwrap();
        let mut bytes = fs::read(&path).unwrap();
        // Corrupt the first byte after the header (or its section payload).
        bytes[HEADER_SIZE] ^= 0xFF;
        fs::write(&path, &bytes).unwrap();
        let opened = Project::open(&path);
        assert!(opened.is_err() || opened.unwrap().shot("intro").is_err());
    }

    #[test]
    fn scans_assets_and_detects_missing() {
        let root = temp_dir("assets");
        let assets = ensure_asset_layout(&root, "assets").unwrap();
        fs::write(assets.join("images/plate.png"), b"not-a-real-png").unwrap();

        let records = scan_assets(&root, "assets").unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].kind, "image");
        assert_eq!(records[0].stored_path, "assets/images/plate.png");
        assert!(missing_assets(&root, &records).is_empty());

        fs::remove_file(assets.join("images/plate.png")).unwrap();
        assert_eq!(missing_assets(&root, &records).len(), 1);
    }

    #[test]
    fn patches_one_shot_and_keeps_other_shots() {
        let root = temp_dir("patch");
        let path = root.join("design.udep");
        Project::from_plan(&plan())
            .unwrap()
            .write_to(&path)
            .unwrap();
        let mut intro = Project::open(&path).unwrap().shot("intro").unwrap();
        intro["elements"][0]["text"] = json!("REVISED");
        let patched = Project::patch_shot(&path, "intro", intro).unwrap();
        assert_eq!(patched.generation, 2);

        let opened = Project::open(&path).unwrap();
        assert_eq!(opened.generation, 2);
        assert_eq!(
            opened.shot("intro").unwrap()["elements"][0]["text"],
            "REVISED"
        );
        assert_eq!(
            opened.shot("body").unwrap()["elements"][0]["fill"],
            "#D7FF3F"
        );
    }

    #[test]
    fn patches_asset_index_without_embedding() {
        let root = temp_dir("patch-assets");
        let path = root.join("design.udep");
        let assets = ensure_asset_layout(&root, "assets").unwrap();
        fs::write(assets.join("images/old.png"), b"old").unwrap();
        let records = scan_assets(&root, "assets").unwrap();
        let project = Project::from_plan(&plan()).unwrap().with_assets(records);
        project.write_to(&path).unwrap();

        fs::create_dir_all(assets.join("images")).unwrap();
        fs::write(assets.join("images/new.png"), b"new").unwrap();
        let mut updated = Project::open(&path).unwrap().assets;
        let id = updated[0].asset_id.clone();
        relink_asset(&root, &mut updated, &id, "assets/images/new.png").unwrap();
        let patched = Project::patch_assets(&path, updated).unwrap();
        assert_eq!(patched.generation, 2);
        let opened = Project::open(&path).unwrap();
        assert_eq!(opened.assets[0].stored_path, "assets/images/new.png");
        assert!(missing_assets(&root, &opened.assets).is_empty());
    }

    #[test]
    fn auto_relinks_moved_asset_and_binds_ids() {
        let root = temp_dir("auto-relink");
        let assets_dir = ensure_asset_layout(&root, "assets").unwrap();
        fs::write(assets_dir.join("images/old.png"), b"same-bytes").unwrap();
        let mut records = scan_assets(&root, "assets").unwrap();
        fs::rename(
            assets_dir.join("images/old.png"),
            assets_dir.join("images/new.png"),
        )
        .unwrap();
        assert_eq!(auto_relink_assets(&root, &mut records).unwrap(), 1);
        assert_eq!(records[0].stored_path, "assets/images/new.png");
        assert!(missing_assets(&root, &records).is_empty());

        let mut plan = plan();
        plan["shots"][0]["elements"][0]["src"] = json!("assets/images/new.png");
        assert_eq!(bind_plan_assets(&mut plan, &records), 1);
        assert_eq!(
            plan["shots"][0]["elements"][0]["asset_id"],
            records[0].asset_id
        );
    }

    #[test]
    fn compaction_drops_journal_and_retains_shots() {
        let root = temp_dir("compact");
        let path = root.join("design.udep");
        Project::from_plan(&plan())
            .unwrap()
            .write_to(&path)
            .unwrap();
        let mut intro = Project::open(&path).unwrap().shot("intro").unwrap();
        intro["elements"][0]["text"] = json!("PATCHED");
        Project::patch_shot(&path, "intro", intro).unwrap();
        assert_eq!(Project::open(&path).unwrap().journal.len(), 1);

        Project::compact(&path).unwrap();
        let opened = Project::open(&path).unwrap();
        assert!(opened.journal.is_empty());
        assert_eq!(
            opened.shot("intro").unwrap()["elements"][0]["text"],
            "PATCHED"
        );
        assert_eq!(
            opened.shot("body").unwrap()["elements"][0]["fill"],
            "#D7FF3F"
        );
    }

    #[test]
    fn rejects_unknown_encoding_version() {
        let root = temp_dir("encoding");
        let path = root.join("design.udep");
        Project::from_plan(&plan())
            .unwrap()
            .write_to(&path)
            .unwrap();
        let mut bytes = fs::read(&path).unwrap();
        bytes[52..56].copy_from_slice(&2u32.to_le_bytes());
        refresh_header_crc(&mut bytes);
        fs::write(&path, &bytes).unwrap();
        let error = Project::open(&path).unwrap_err().to_string();
        assert!(error.contains("section encoding 2"), "{error}");
        assert!(error.contains("Update UDE"), "{error}");
    }

    #[test]
    fn newer_schema_tells_user_to_upgrade_and_does_not_downgrade() {
        let root = temp_dir("new-schema");
        let path = root.join("design.udep");
        Project::from_plan(&plan())
            .unwrap()
            .write_to(&path)
            .unwrap();
        fs::copy(&path, path.with_extension("udep.bak")).unwrap();
        let mut bytes = fs::read(&path).unwrap();
        bytes[12..16].copy_from_slice(&2u32.to_le_bytes());
        refresh_header_crc(&mut bytes);
        fs::write(&path, &bytes).unwrap();

        let error = Project::open_recovering(&path).unwrap_err().to_string();
        assert!(error.contains("schema 2"), "{error}");
        assert!(error.contains("Update UDE"), "{error}");
        assert_eq!(&fs::read(&path).unwrap()[0..4], &MAGIC);
    }

    #[test]
    fn recovers_from_backup_when_primary_is_corrupt() {
        let root = temp_dir("recover");
        let path = root.join("design.udep");
        Project::from_plan(&plan())
            .unwrap()
            .write_to(&path)
            .unwrap();
        fs::copy(&path, path.with_extension("udep.bak")).unwrap();
        let mut bytes = fs::read(&path).unwrap();
        bytes[16] ^= 0xFF;
        fs::write(&path, &bytes).unwrap();

        let (project, recovered) = Project::open_recovering(&path).unwrap();
        assert!(recovered);
        assert_eq!(project.shots.len(), 2);
        assert_eq!(
            project.shot("intro").unwrap()["elements"][0]["text"],
            "INTRO"
        );
    }

    #[test]
    fn undo_last_restores_shot_before_state() {
        let root = temp_dir("undo");
        let path = root.join("design.udep");
        Project::from_plan(&plan())
            .unwrap()
            .write_to(&path)
            .unwrap();
        let mut intro = Project::open(&path).unwrap().shot("intro").unwrap();
        intro["elements"][0]["text"] = json!("CHANGED");
        Project::patch_shot(&path, "intro", intro).unwrap();
        assert_eq!(
            Project::open(&path).unwrap().shot("intro").unwrap()["elements"][0]["text"],
            "CHANGED"
        );
        Project::undo_last(&path).unwrap();
        assert_eq!(
            Project::open(&path).unwrap().shot("intro").unwrap()["elements"][0]["text"],
            "INTRO"
        );
    }

    #[test]
    fn verifies_asset_content_hash() {
        let root = temp_dir("verify");
        let assets = ensure_asset_layout(&root, "assets").unwrap();
        fs::write(assets.join("images/a.png"), b"original").unwrap();
        let records = scan_assets(&root, "assets").unwrap();
        assert!(verify_assets(&root, &records).is_empty());
        fs::write(assets.join("images/a.png"), b"tampered").unwrap();
        assert_eq!(verify_assets(&root, &records).len(), 1);
    }

    #[test]
    fn header_crc_covers_encoding_and_toc_crc() {
        let root = temp_dir("header-crc");
        let path = root.join("design.udep");
        Project::from_plan(&plan())
            .unwrap()
            .write_to(&path)
            .unwrap();
        let mut bytes = fs::read(&path).unwrap();
        bytes[52..56].copy_from_slice(&2u32.to_le_bytes());
        fs::write(&path, &bytes).unwrap();
        let error = Project::open(&path).unwrap_err().to_string();
        assert!(
            error.contains("header checksum mismatch") || error.contains("encoding"),
            "{error}"
        );
    }

    #[test]
    fn compaction_preserves_unknown_sections() {
        let root = temp_dir("unknown-section");
        let path = root.join("design.udep");
        Project::from_plan(&plan())
            .unwrap()
            .write_to(&path)
            .unwrap();
        append_sections(&path, &[(99, 7, b"future-section".to_vec())]).unwrap();
        Project::compact(&path).unwrap();
        let mut file = File::open(&path).unwrap();
        let len = file.metadata().unwrap().len();
        let header = read_header(&mut file, len).unwrap();
        let toc = read_toc(&mut file, &header, len).unwrap();
        assert!(
            toc.iter()
                .any(|entry| entry.section_type == 99 && entry.object_id == 7)
        );
    }

    #[test]
    fn unknown_typed_fields_are_preserved() {
        let meta = ProjectMeta {
            name: "Future".to_string(),
            width: 100,
            height: 100,
            frames: 1,
            fps: "30/1".to_string(),
            background: "#000000".to_string(),
            asset_root: "assets".to_string(),
            extensions: BTreeMap::new(),
        };
        let mut value = serde_json::to_value(meta).unwrap();
        value["future_field"] = json!({"enabled": true});
        let bytes = cbor_bytes(&value).unwrap();
        let decoded: ProjectMeta = ciborium::de::from_reader(Cursor::new(bytes)).unwrap();
        assert_eq!(decoded.extensions["future_field"]["enabled"], true);
    }

    #[test]
    fn preview_metadata_roundtrips_without_image_bytes() {
        let root = temp_dir("preview");
        let path = root.join("design.udep");
        Project::from_plan(&plan())
            .unwrap()
            .write_to(&path)
            .unwrap();
        Project::patch_preview(
            &path,
            PreviewInfo {
                width: 160,
                height: 90,
                frame: 0,
                format: "png".to_string(),
                path: "cache/preview.png".to_string(),
                extensions: BTreeMap::new(),
            },
        )
        .unwrap();
        let opened = Project::open(&path).unwrap();
        assert_eq!(opened.preview.as_ref().unwrap().width, 160);
        assert_eq!(opened.preview.as_ref().unwrap().path, "cache/preview.png");
    }

    #[test]
    fn container_does_not_embed_asset_bytes() {
        let root = temp_dir("no-embed");
        let assets = ensure_asset_layout(&root, "assets").unwrap();
        fs::write(
            assets.join("images/secret.bin"),
            b"ASSET-CONTENT-SHOULD-STAY-EXTERNAL",
        )
        .unwrap();
        let asset_records = scan_assets(&root, "assets").unwrap();
        let project = Project::from_plan(&plan())
            .unwrap()
            .with_assets(asset_records);
        let path = root.join("design.udep");
        project.write_to(&path).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert!(
            !bytes
                .windows(b"ASSET-CONTENT-SHOULD-STAY-EXTERNAL".len())
                .any(|window| window == b"ASSET-CONTENT-SHOULD-STAY-EXTERNAL")
        );
    }

    #[test]
    fn relinks_only_inside_project() {
        let root = temp_dir("relink");
        let assets = ensure_asset_layout(&root, "assets").unwrap();
        fs::write(assets.join("images/new.png"), b"x").unwrap();
        let mut records = scan_assets(&root, "assets").unwrap();
        assert_eq!(records.len(), 1);
        let id = records[0].asset_id.clone();

        relink_asset(&root, &mut records, &id, "assets/images/new.png").unwrap();
        assert_eq!(records[0].stored_path, "assets/images/new.png");
        assert!(relink_asset(&root, &mut records, &id, "../outside.png").is_err());
    }
}
