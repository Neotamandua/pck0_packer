use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};

use flate2::bufread::ZlibDecoder;

use crate::error::{PckError, Result};

use super::PckEntry;

pub(crate) fn decompress_entry<R: Read + Seek, W: Write>(
    reader: &mut R,
    entry: &PckEntry,
    output: &mut W,
) -> Result<u64> {
    reader.seek(SeekFrom::Start(u64::from(entry.offset)))?;
    let compressed = reader.take(u64::from(entry.compressed_size));
    let buffered = BufReader::new(compressed);
    let mut decoder = ZlibDecoder::new(buffered);
    let output_limit = u64::from(entry.uncompressed_size)
        .checked_add(1)
        .ok_or_else(|| PckError::format("uncompressed size limit overflows"))?;

    let actual = {
        let mut limited = decoder.by_ref().take(output_limit);
        io::copy(&mut limited, output).map_err(|error| PckError::Compression {
            path: entry.display_path(),
            message: error.to_string(),
        })?
    };

    if actual != u64::from(entry.uncompressed_size) {
        return Err(PckError::SizeMismatch {
            path: entry.display_path(),
            expected: u64::from(entry.uncompressed_size),
            actual,
        });
    }

    let consumed = decoder.total_in();
    if consumed != u64::from(entry.compressed_size) {
        return Err(PckError::Compression {
            path: entry.display_path(),
            message: format!(
                "zlib stream consumed {consumed} of {} stored bytes",
                entry.compressed_size
            ),
        });
    }

    Ok(actual)
}

/// Decompressed bytes of one entry. Entries larger than `limit` return only their
/// first `limit` bytes, unchecked against the recorded size, with `truncated` set.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EntryBytes {
    pub data: Vec<u8>,
    pub truncated: bool,
}

pub fn read_entry<R: Read + Seek>(
    reader: &mut R,
    entry: &PckEntry,
    limit: u64,
) -> Result<EntryBytes> {
    if u64::from(entry.uncompressed_size) <= limit {
        let mut data = Vec::with_capacity(entry.uncompressed_size as usize);
        decompress_entry(reader, entry, &mut data)?;
        return Ok(EntryBytes {
            data,
            truncated: false,
        });
    }
    reader.seek(SeekFrom::Start(u64::from(entry.offset)))?;
    let compressed = reader.take(u64::from(entry.compressed_size));
    let mut data = Vec::new();
    ZlibDecoder::new(BufReader::new(compressed))
        .take(limit)
        .read_to_end(&mut data)
        .map_err(|error| PckError::Compression {
            path: entry.display_path(),
            message: error.to_string(),
        })?;
    Ok(EntryBytes {
        data,
        truncated: true,
    })
}
