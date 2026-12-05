use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

use serde::Serialize;

use crate::{
    error::{PckError, Result},
    profile::Profile,
};

use super::{
    ARCHIVE_HEADER_SIZE, FilenameEncoding, PCK0_MAGIC, PckEntry, PckHeader, PckPath, PckTimestamp,
};

const ENTRY_FIXED_SIZE_WITH_TERMINATOR: u16 = 28;
const MAX_ENTRY_COUNT: u32 = 1_000_000;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PckArchive {
    pub header: PckHeader,
    pub entries: Vec<PckEntry>,
    pub archive_size: u64,
    pub filename_encoding: String,
}

impl PckArchive {
    pub fn open(path: impl AsRef<Path>, encoding: FilenameEncoding) -> Result<Self> {
        let file = File::open(path)?;
        let mut reader = BufReader::new(file);
        read_archive(&mut reader, encoding)
    }

    pub fn open_with_profile(
        path: impl AsRef<Path>,
        encoding: FilenameEncoding,
        profile: &Profile,
    ) -> Result<Self> {
        let mut reader = BufReader::new(File::open(path)?);
        read_archive_inner(&mut reader, encoding, Some(profile))
    }

    pub fn compressed_payload_size(&self) -> u64 {
        self.entries
            .iter()
            .map(|entry| u64::from(entry.compressed_size))
            .sum()
    }

    pub fn uncompressed_payload_size(&self) -> u64 {
        self.entries
            .iter()
            .map(|entry| u64::from(entry.uncompressed_size))
            .sum()
    }
}

pub fn read_archive<R: Read + Seek>(
    reader: &mut R,
    encoding: FilenameEncoding,
) -> Result<PckArchive> {
    read_archive_inner(reader, encoding, None)
}

fn read_archive_inner<R: Read + Seek>(
    reader: &mut R,
    encoding: FilenameEncoding,
    profile: Option<&Profile>,
) -> Result<PckArchive> {
    let archive_size = reader.seek(SeekFrom::End(0))?;
    reader.seek(SeekFrom::Start(0))?;

    if archive_size < u64::from(ARCHIVE_HEADER_SIZE) {
        return Err(PckError::format(format!(
            "truncated PCK0 header: expected at least {ARCHIVE_HEADER_SIZE} bytes, got {archive_size}"
        )));
    }

    let magic = read_array::<4, _>(reader, "archive magic")?;
    if magic != PCK0_MAGIC {
        return Err(PckError::format("invalid PCK0 magic"));
    }

    let marker = read_u16(reader, "archive marker")?;
    let unknown = read_u32(reader, "archive unknown field")?;
    let file_count = read_u32(reader, "file count")?;
    let header_size = read_u32(reader, "header size")?;
    let reserved = read_u8(reader, "archive reserved byte")?;

    if header_size < ARCHIVE_HEADER_SIZE {
        return Err(PckError::format(format!(
            "invalid header size {header_size}: smaller than {ARCHIVE_HEADER_SIZE}"
        )));
    }
    if u64::from(header_size) > archive_size {
        return Err(PckError::format(format!(
            "header size {header_size} exceeds archive size {archive_size}"
        )));
    }

    let minimum_table_size = u64::from(ARCHIVE_HEADER_SIZE)
        .checked_add(
            u64::from(file_count)
                .checked_mul(u64::from(ENTRY_FIXED_SIZE_WITH_TERMINATOR))
                .ok_or_else(|| PckError::format("entry table size overflows"))?,
        )
        .ok_or_else(|| PckError::format("entry table size overflows"))?;
    if minimum_table_size > u64::from(header_size) {
        return Err(PckError::format(format!(
            "file count {file_count} cannot fit in header size {header_size}"
        )));
    }
    if file_count > MAX_ENTRY_COUNT {
        return Err(PckError::format(format!(
            "file count {file_count} exceeds the defensive limit of {MAX_ENTRY_COUNT}"
        )));
    }

    let capacity = usize::try_from(file_count)
        .map_err(|_| PckError::format("file count is too large for this platform"))?;
    let mut entries = Vec::with_capacity(capacity.min(65_536));

    let table_size = u64::from(header_size - ARCHIVE_HEADER_SIZE);
    let key = profile.map(|p| p.index_key(unknown)).transpose()?.flatten();
    let mut table = IndexReader {
        input: reader.take(table_size),
        consumed: 0,
        key,
    };
    for index in 0..file_count {
        let table_offset = table.absolute_offset();
        let record_size = read_u16(&mut table, &format!("entry {index} size"))?;
        if record_size < ENTRY_FIXED_SIZE_WITH_TERMINATOR {
            return Err(PckError::format(format!(
                "entry {index} has invalid record size {record_size}"
            )));
        }

        let record_end = table_offset
            .checked_add(u64::from(record_size))
            .ok_or_else(|| PckError::format(format!("entry {index} size overflows")))?;
        if record_end > u64::from(header_size) {
            return Err(PckError::format(format!(
                "entry {index} extends beyond the entry table"
            )));
        }

        let offset = read_u32(&mut table, &format!("entry {index} payload offset"))?;
        let entry_unknown = read_u32(&mut table, &format!("entry {index} unknown field"))?;
        let uncompressed_size = read_u32(&mut table, &format!("entry {index} uncompressed size"))?;
        let compressed_size = read_u32(&mut table, &format!("entry {index} compressed size"))?;
        let timestamp = PckTimestamp {
            raw: read_array::<7, _>(&mut table, &format!("entry {index} timestamp"))?,
        };
        let patch_target_offset =
            read_u16(&mut table, &format!("entry {index} patch target offset"))?;

        let name_length = usize::from(record_size - ENTRY_FIXED_SIZE_WITH_TERMINATOR);
        let mut raw_name = vec![0_u8; name_length];
        read_exact(
            &mut table,
            &mut raw_name,
            &format!("entry {index} filename"),
        )?;
        let terminator = read_u8(&mut table, &format!("entry {index} terminator"))?;
        if terminator != 0 {
            return Err(PckError::format(format!(
                "entry {index} filename is not NUL terminated"
            )));
        }

        let payload_end = u64::from(offset)
            .checked_add(u64::from(compressed_size))
            .ok_or_else(|| PckError::format(format!("entry {index} payload range overflows")))?;
        if u64::from(offset) < u64::from(header_size) {
            return Err(PckError::format(format!(
                "entry {index} payload starts inside the entry table"
            )));
        }
        if payload_end > archive_size {
            return Err(PckError::format(format!(
                "entry {index} points outside archive: range {offset}..{payload_end}, archive size {archive_size}"
            )));
        }

        let (source_raw, patch_raw) = split_paths(&raw_name, patch_target_offset, index)?;
        let source_path = PckPath {
            decoded: encoding.decode(&source_raw),
            raw: source_raw,
        };
        let patch_target_path = patch_raw.map(|raw| PckPath {
            decoded: encoding.decode(&raw),
            raw,
        });

        entries.push(PckEntry {
            index,
            table_offset,
            record_size,
            source_path,
            patch_target_path,
            patch_target_offset,
            raw_name,
            offset,
            unknown: entry_unknown,
            uncompressed_size,
            compressed_size,
            timestamp,
        });
    }

    let table_end = table.absolute_offset();
    if table_end != u64::from(header_size) {
        return Err(PckError::format(format!(
            "entry table ends at {table_end}, but header declares {header_size}"
        )));
    }

    Ok(PckArchive {
        header: PckHeader {
            magic,
            marker,
            unknown,
            file_count,
            header_size,
            reserved,
        },
        entries,
        archive_size,
        filename_encoding: encoding.name().to_owned(),
    })
}

/// Keep the key phase across records while streaming only the bounded index.
struct IndexReader<'a, R> {
    input: std::io::Take<R>,
    consumed: u64,
    key: Option<&'a [u8]>,
}

impl<R> IndexReader<'_, R> {
    fn absolute_offset(&self) -> u64 {
        u64::from(ARCHIVE_HEADER_SIZE) + self.consumed
    }
}

impl<R: Read> Read for IndexReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = self.input.read(buf)?;
        if let Some(key) = self.key {
            super::xor_index(&mut buf[..count], key, self.consumed);
        }
        self.consumed += count as u64;
        Ok(count)
    }
}

fn split_paths(
    raw_name: &[u8],
    patch_target_offset: u16,
    index: u32,
) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
    if raw_name.is_empty() {
        return Err(PckError::format(format!(
            "entry {index} has an empty source path"
        )));
    }

    if patch_target_offset == 0 {
        if raw_name.contains(&0) {
            return Err(PckError::format(format!(
                "entry {index} has an embedded NUL but no patch target offset"
            )));
        }
        return Ok((raw_name.to_vec(), None));
    }

    let target = usize::from(patch_target_offset);
    if target >= raw_name.len() {
        return Err(PckError::format(format!(
            "entry {index} patch target offset {patch_target_offset} is outside its filename region"
        )));
    }
    if raw_name[target - 1] != 0 {
        return Err(PckError::format(format!(
            "entry {index} patch target offset {patch_target_offset} does not follow a NUL separator"
        )));
    }

    let source = &raw_name[..target - 1];
    let patch_target = &raw_name[target..];
    if source.is_empty() || patch_target.is_empty() {
        return Err(PckError::format(format!(
            "entry {index} has an empty source or patch target path"
        )));
    }
    if source.contains(&0) || patch_target.contains(&0) {
        return Err(PckError::format(format!(
            "entry {index} has more than two NUL-separated paths"
        )));
    }

    Ok((source.to_vec(), Some(patch_target.to_vec())))
}

fn read_exact(reader: &mut impl Read, buffer: &mut [u8], field: &str) -> Result<()> {
    reader.read_exact(buffer).map_err(|error| {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            PckError::format(format!("truncated {field}"))
        } else {
            PckError::Io(error)
        }
    })
}

fn read_array<const N: usize, R: Read>(reader: &mut R, field: &str) -> Result<[u8; N]> {
    let mut bytes = [0_u8; N];
    read_exact(reader, &mut bytes, field)?;
    Ok(bytes)
}

fn read_u8(reader: &mut impl Read, field: &str) -> Result<u8> {
    Ok(read_array::<1, _>(reader, field)?[0])
}

fn read_u16(reader: &mut impl Read, field: &str) -> Result<u16> {
    Ok(u16::from_le_bytes(read_array::<2, _>(reader, field)?))
}

fn read_u32(reader: &mut impl Read, field: &str) -> Result<u32> {
    Ok(u32::from_le_bytes(read_array::<4, _>(reader, field)?))
}
