//! Low-level `.udep` header, TOC, and section I/O.

use crate::*;

pub(crate) struct Header {
    pub(crate) schema_version: u32,
    pub(crate) generation: u64,
    pub(crate) toc_offset: u64,
    pub(crate) toc_size: u64,
    pub(crate) section_count: u32,
    toc_crc: u32,
}

/// Schema migration skeleton. Version 0 is the pre-asset_root layout; future
/// versions add one arm here and a fixture. The container format version and
/// payload encoding are separate axes and are not changed by this function.
pub(crate) fn migrate_project_schema(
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

pub(crate) fn header_crc(header: &[u8; HEADER_SIZE]) -> u32 {
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(&header[0..44]);
    // Cover toc_crc (48..52) and encoding (52..56); skip the CRC slot itself.
    hasher.update(&header[48..56]);
    hasher.finalize()
}

pub(crate) fn encode_header(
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

pub(crate) fn read_header(file: &mut File, file_len: u64) -> Result<Header> {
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

pub(crate) fn read_toc(file: &mut File, header: &Header, file_len: u64) -> Result<Vec<TocEntry>> {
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

pub(crate) fn read_section_value<T: for<'de> Deserialize<'de>>(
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

pub(crate) fn cbor_bytes<T: Serialize>(value: T) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    ciborium::ser::into_writer(&value, &mut bytes)
        .map_err(|error| ProjectError::Invalid(format!("cbor encode: {error}")))?;
    Ok(bytes)
}

pub(crate) fn encode_toc(entries: &[TocEntry]) -> Vec<u8> {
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
pub(crate) fn append_sections(path: &Path, sections: &[(u32, u64, Vec<u8>)]) -> Result<()> {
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

pub(crate) fn align_file(file: &mut File, alignment: u64) -> Result<()> {
    let position = file.stream_position()?;
    let padding = (alignment - (position % alignment)) % alignment;
    if padding > 0 {
        file.write_all(&vec![0u8; padding as usize])?;
    }
    Ok(())
}

pub(crate) fn stable_id(value: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
