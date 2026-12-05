use std::{
    collections::HashMap,
    fs::{self, File, Metadata},
    io::{self, BufReader, BufWriter, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use flate2::{Compression, write::ZlibEncoder};
use tempfile::NamedTempFile;
use time::OffsetDateTime;
use walkdir::WalkDir;

use crate::Profile;
use crate::error::{PckError, Result};

use super::{
    ARCHIVE_HEADER_SIZE, FilenameEncoding, PCK0_MAGIC, PckArchive, PckEntry, PckHeader,
    PckTimestamp,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ArchiveTemplate {
    pub marker: u16,
    pub unknown: u32,
    pub reserved: u8,
}

impl Default for ArchiveTemplate {
    fn default() -> Self {
        Self {
            marker: 15,
            unknown: 0,
            reserved: 0,
        }
    }
}

impl From<&PckHeader> for ArchiveTemplate {
    fn from(header: &PckHeader) -> Self {
        Self {
            marker: header.marker,
            unknown: header.unknown,
            reserved: header.reserved,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PackOptions {
    pub encoding: FilenameEncoding,
    pub deterministic: bool,
    pub archive_template: ArchiveTemplate,
}

#[derive(Debug)]
struct SourceEntry {
    disk_path: PathBuf,
    archive_path: String,
    raw_name: Vec<u8>,
    unknown: u32,
    uncompressed_size: u32,
    timestamp: PckTimestamp,
    patch_target_offset: u16,
}

pub fn pack_directory(
    input_directory: impl AsRef<Path>,
    archive_path: impl AsRef<Path>,
    options: PackOptions,
) -> Result<PckArchive> {
    pack_directory_with_profile(input_directory, archive_path, options, &Profile::default())
}

/// Pack writes a plain index, so a profile that keys this header's index is refused.
pub fn pack_directory_with_profile(
    input_directory: impl AsRef<Path>,
    archive_path: impl AsRef<Path>,
    options: PackOptions,
    profile: &Profile,
) -> Result<PckArchive> {
    if profile
        .index_key(options.archive_template.unknown)?
        .is_some()
    {
        return Err(PckError::input(
            "pack creates a plain index; use an original archive with repack for a keyed index",
        ));
    }
    pack_directory_inner(
        input_directory.as_ref(),
        archive_path.as_ref(),
        options,
        &HashMap::new(),
        profile,
    )
}

pub fn repack_directory(
    original_archive: impl AsRef<Path>,
    input_directory: impl AsRef<Path>,
    archive_path: impl AsRef<Path>,
    encoding: FilenameEncoding,
    deterministic: bool,
) -> Result<PckArchive> {
    repack_directory_with_profile(
        original_archive,
        input_directory,
        archive_path,
        encoding,
        deterministic,
        &Profile::default(),
    )
}

pub fn repack_directory_with_profile(
    original_archive: impl AsRef<Path>,
    input_directory: impl AsRef<Path>,
    archive_path: impl AsRef<Path>,
    encoding: FilenameEncoding,
    deterministic: bool,
    profile: &Profile,
) -> Result<PckArchive> {
    let original = PckArchive::open_with_profile(original_archive, encoding, profile)?;
    let mut preserved = HashMap::with_capacity(original.entries.len());
    for entry in &original.entries {
        let relative = super::path::destination(entry, encoding, profile.target_directories)?;
        let key = normalize_key(&relative_archive_path(&relative)?);
        if preserved.insert(key, entry).is_some() {
            return Err(PckError::input(format!(
                "ambiguous template path: {}",
                relative.display()
            )));
        }
    }

    let options = PackOptions {
        encoding,
        deterministic,
        archive_template: ArchiveTemplate::from(&original.header),
    };
    pack_directory_inner(
        input_directory.as_ref(),
        archive_path.as_ref(),
        options,
        &preserved,
        profile,
    )
}

fn pack_directory_inner(
    input_directory: &Path,
    archive_path: &Path,
    options: PackOptions,
    preserved: &HashMap<String, &PckEntry>,
    profile: &Profile,
) -> Result<PckArchive> {
    if !input_directory.is_dir() {
        return Err(PckError::input(format!(
            "input directory does not exist: {}",
            input_directory.display()
        )));
    }

    let input_root = fs::canonicalize(input_directory)?;
    let archive_parent = archive_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(archive_parent)?;
    let archive_parent = fs::canonicalize(archive_parent)?;
    let archive_name = archive_path.file_name().ok_or_else(|| {
        PckError::input(format!(
            "invalid output archive path: {}",
            archive_path.display()
        ))
    })?;
    let absolute_archive_path = archive_parent.join(archive_name);
    if absolute_archive_path.starts_with(&input_root) {
        return Err(PckError::input(
            "output archive must be outside the input directory",
        ));
    }

    let mut entries = collect_entries(&input_root, options, preserved)?;
    entries.sort_by(|left, right| {
        normalize_key(&left.archive_path)
            .cmp(&normalize_key(&right.archive_path))
            .then_with(|| left.raw_name.cmp(&right.raw_name))
    });

    let key = profile.index_key(options.archive_template.unknown)?;
    let temporary = write_archive(
        &absolute_archive_path,
        &entries,
        options.archive_template,
        key,
    )?;
    let archive = PckArchive::open_with_profile(temporary.path(), options.encoding, profile)?;
    temporary
        .persist(&absolute_archive_path)
        .map_err(|error| PckError::Io(error.error))?;
    Ok(archive)
}

fn collect_entries(
    input_root: &Path,
    options: PackOptions,
    preserved: &HashMap<String, &PckEntry>,
) -> Result<Vec<SourceEntry>> {
    let mut entries = Vec::new();
    for item in WalkDir::new(input_root).min_depth(1).follow_links(false) {
        let item = item.map_err(|error| {
            PckError::input(format!("cannot enumerate input directory: {error}"))
        })?;
        if item.file_type().is_symlink() {
            return Err(PckError::input(format!(
                "symbolic links are not packed: {}",
                item.path().display()
            )));
        }
        if item.file_type().is_dir() {
            continue;
        }
        if !item.file_type().is_file() {
            return Err(PckError::input(format!(
                "unsupported filesystem entry: {}",
                item.path().display()
            )));
        }

        let relative = item.path().strip_prefix(input_root).map_err(|_| {
            PckError::input(format!(
                "file escaped input root: {}",
                item.path().display()
            ))
        })?;
        let archive_path = relative_archive_path(relative)?;
        let metadata = item.metadata().map_err(|error| {
            PckError::input(format!(
                "cannot read metadata for {}: {error}",
                item.path().display()
            ))
        })?;
        let uncompressed_size = u32::try_from(metadata.len()).map_err(|_| {
            PckError::input(format!(
                "file exceeds PCK0's 32-bit size limit: {}",
                item.path().display()
            ))
        })?;

        let preserved_entry = preserved.get(&normalize_key(&archive_path));
        let (raw_name, unknown, timestamp, patch_target_offset) =
            if let Some(existing) = preserved_entry {
                (
                    existing.raw_name.clone(),
                    existing.unknown,
                    existing.timestamp,
                    existing.patch_target_offset,
                )
            } else {
                let raw_name = options.encoding.encode(&archive_path)?;
                if raw_name.contains(&0) {
                    return Err(PckError::input(format!(
                        "filename contains a NUL byte: {archive_path}"
                    )));
                }
                (
                    raw_name,
                    0,
                    timestamp_for_metadata(&metadata, options.deterministic),
                    0,
                )
            };

        if raw_name.len() > usize::from(u16::MAX) - 28 {
            return Err(PckError::input(format!(
                "encoded archive path is too long: {archive_path}"
            )));
        }

        entries.push(SourceEntry {
            disk_path: item.path().to_path_buf(),
            archive_path,
            raw_name,
            unknown,
            uncompressed_size,
            timestamp,
            patch_target_offset,
        });
    }
    Ok(entries)
}

fn write_archive(
    archive_path: &Path,
    entries: &[SourceEntry],
    template: ArchiveTemplate,
    index_key: Option<&[u8]>,
) -> Result<NamedTempFile> {
    let file_count = u32::try_from(entries.len())
        .map_err(|_| PckError::input("too many files for PCK0's 32-bit file count"))?;
    let header_size = entries
        .iter()
        .try_fold(ARCHIVE_HEADER_SIZE, |total, entry| {
            total.checked_add((entry.raw_name.len() + 28) as u32)
        })
        .ok_or_else(|| PckError::input("entry table exceeds PCK0's 32-bit header limit"))?;

    let parent = archive_path.parent().unwrap_or_else(|| Path::new("."));
    let mut temporary = NamedTempFile::new_in(parent)?;
    {
        let mut output = BufWriter::new(temporary.as_file_mut());
        // Leave room for the table; write it once payload sizes are known.
        output.seek(SeekFrom::Start(u64::from(header_size)))?;

        let mut payloads = Vec::with_capacity(entries.len());
        for entry in entries {
            let offset_u64 = output.stream_position()?;
            let offset = u32::try_from(offset_u64)
                .map_err(|_| PckError::input("archive exceeds PCK0's 32-bit offset limit"))?;
            let input = File::open(&entry.disk_path)?;
            let mut input = BufReader::new(input);
            let copied = {
                let mut encoder = ZlibEncoder::new(&mut output, Compression::default());
                let copied = io::copy(&mut input, &mut encoder)?;
                encoder.finish()?;
                copied
            };
            if copied != u64::from(entry.uncompressed_size) {
                return Err(PckError::input(format!(
                    "file changed while packing: {}",
                    entry.disk_path.display()
                )));
            }
            let end = output.stream_position()?;
            let compressed_size = u32::try_from(end - offset_u64).map_err(|_| {
                PckError::input(format!(
                    "compressed file exceeds PCK0's 32-bit size limit: {}",
                    entry.disk_path.display()
                ))
            })?;
            payloads.push((offset, compressed_size));
        }

        output.seek(SeekFrom::Start(0))?;
        output.write_all(&PCK0_MAGIC)?;
        write_u16(&mut output, template.marker)?;
        write_u32(&mut output, template.unknown)?;
        write_u32(&mut output, file_count)?;
        write_u32(&mut output, header_size)?;
        output.write_all(&[template.reserved])?;

        let mut record = Vec::new();
        let mut index_offset = 0;
        for (entry, (offset, compressed_size)) in entries.iter().zip(payloads) {
            let record_size = (entry.raw_name.len() + 28) as u16;
            record.clear();
            record.extend_from_slice(&record_size.to_le_bytes());
            record.extend_from_slice(&offset.to_le_bytes());
            record.extend_from_slice(&entry.unknown.to_le_bytes());
            record.extend_from_slice(&entry.uncompressed_size.to_le_bytes());
            record.extend_from_slice(&compressed_size.to_le_bytes());
            record.extend_from_slice(&entry.timestamp.raw);
            record.extend_from_slice(&entry.patch_target_offset.to_le_bytes());
            record.extend_from_slice(&entry.raw_name);
            record.push(0);
            if let Some(key) = index_key {
                super::xor_index(&mut record, key, index_offset);
            }
            output.write_all(&record)?;
            index_offset += u64::from(record_size);
        }

        let table_end = output.stream_position()?;
        if table_end != u64::from(header_size) {
            return Err(PckError::format(format!(
                "internal writer error: table ended at {table_end}, expected {header_size}"
            )));
        }

        output.flush()?;
    }
    Ok(temporary)
}

fn relative_archive_path(path: &Path) -> Result<String> {
    let value = path.to_str().ok_or_else(|| {
        PckError::input(format!(
            "filesystem path is not valid Unicode: {}",
            path.display()
        ))
    })?;
    if value.is_empty() {
        return Err(PckError::input("empty relative input path"));
    }
    Ok(value.replace(std::path::MAIN_SEPARATOR, "\\"))
}

fn normalize_key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

fn timestamp_for_metadata(metadata: &Metadata, deterministic: bool) -> PckTimestamp {
    if deterministic {
        return PckTimestamp::DETERMINISTIC;
    }

    metadata
        .modified()
        .ok()
        .map(OffsetDateTime::from)
        .and_then(|date| {
            let year = u16::try_from(date.year()).ok()?;
            let mut raw = [0_u8; 7];
            raw[..2].copy_from_slice(&year.to_le_bytes());
            raw[2] = date.month() as u8;
            raw[3] = date.day();
            raw[4] = date.hour();
            raw[5] = date.minute();
            raw[6] = date.second();
            Some(PckTimestamp { raw })
        })
        .unwrap_or(PckTimestamp::DETERMINISTIC)
}

fn write_u16(writer: &mut impl Write, value: u16) -> Result<()> {
    writer.write_all(&value.to_le_bytes())?;
    Ok(())
}

fn write_u32(writer: &mut impl Write, value: u32) -> Result<()> {
    writer.write_all(&value.to_le_bytes())?;
    Ok(())
}
