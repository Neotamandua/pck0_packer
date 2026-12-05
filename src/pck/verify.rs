use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, sink},
    path::Path,
};

use serde::Serialize;

use crate::{Profile, error::Result};

use super::{FilenameEncoding, PckArchive, decompress_entry, path::destination, portable_path_key};

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct VerificationReport {
    pub entries_checked: u32,
    pub entries_decompressed: u32,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl VerificationReport {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

pub fn verify_archive(
    archive_path: impl AsRef<Path>,
    encoding: FilenameEncoding,
) -> Result<VerificationReport> {
    verify_archive_with_profile(archive_path, encoding, &Profile::default())
}

pub fn verify_archive_with_profile(
    archive_path: impl AsRef<Path>,
    encoding: FilenameEncoding,
    profile: &Profile,
) -> Result<VerificationReport> {
    let archive_path = archive_path.as_ref();
    let archive = PckArchive::open_with_profile(archive_path, encoding, profile)?;
    let mut input = BufReader::new(File::open(archive_path)?);
    let mut report = VerificationReport {
        entries_checked: archive.header.file_count,
        ..VerificationReport::default()
    };

    let mut raw_paths = HashMap::<Vec<u8>, u32>::new();
    let mut portable_paths = HashMap::<String, u32>::new();

    for entry in &archive.entries {
        if let Some(previous) = raw_paths.insert(entry.raw_name.clone(), entry.index) {
            report.errors.push(format!(
                "duplicate path in entries {previous} and {}: {}",
                entry.index,
                entry.display_path()
            ));
        }

        match destination(entry, encoding, profile.target_directories) {
            Ok(path) => {
                let key = portable_path_key(&path);
                if let Some(previous) = portable_paths.insert(key, entry.index) {
                    report.errors.push(format!(
                        "portable path collision in entries {previous} and {}: {}",
                        entry.index,
                        path.display()
                    ));
                }
            }
            Err(crate::PckError::FilenameDecoding { encoding, raw }) => {
                report.errors.push(format!(
                    "entry {} filename is not valid {encoding}: {raw}",
                    entry.index
                ))
            }
            Err(error) => report.errors.push(error.to_string()),
        }

        match decompress_entry(&mut input, entry, &mut sink()) {
            Ok(_) => report.entries_decompressed += 1,
            Err(error) => report.errors.push(error.to_string()),
        }
    }

    for path in portable_paths.keys() {
        if let Some(parent) = path
            .match_indices('/')
            .map(|(i, _)| &path[..i])
            .find(|parent| portable_paths.contains_key(*parent))
        {
            report
                .errors
                .push(format!("file/directory collision: {parent} and {path}"));
        }
    }
    inspect_payload_layout(&archive, &mut report);
    Ok(report)
}

fn inspect_payload_layout(archive: &PckArchive, report: &mut VerificationReport) {
    let mut ranges = archive
        .entries
        .iter()
        .filter(|entry| entry.compressed_size != 0)
        .map(|entry| (u64::from(entry.offset), entry.payload_end(), entry.index))
        .collect::<Vec<_>>();
    ranges.sort_unstable();

    let mut cursor = u64::from(archive.header.header_size);
    for (start, end, index) in ranges {
        if start < cursor {
            report.errors.push(format!(
                "entry {index} payload overlaps a preceding payload at offset {start}"
            ));
        } else if start > cursor {
            report.warnings.push(format!(
                "{} unreferenced bytes before entry {index} payload",
                start - cursor
            ));
        }
        cursor = cursor.max(end);
    }

    if cursor < archive.archive_size {
        report.warnings.push(format!(
            "{} unreferenced trailing bytes",
            archive.archive_size - cursor
        ));
    }
}
