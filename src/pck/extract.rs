use std::{
    fs::{self, File},
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
};

use serde::Serialize;
use tempfile::NamedTempFile;

use crate::error::{PckError, Result};

use super::{FilenameEncoding, decompress_entry};

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct ExtractReport {
    pub files_extracted: u32,
    pub bytes_extracted: u64,
}

pub fn extract_archive(
    archive_path: impl AsRef<Path>,
    output_directory: impl AsRef<Path>,
    encoding: FilenameEncoding,
) -> Result<ExtractReport> {
    let path = fs::canonicalize(archive_path)?;
    let archive = super::PckArchive::open(&path, encoding)?;
    fs::create_dir_all(&output_directory)?;
    let root = fs::canonicalize(output_directory)?;
    let mut input = BufReader::new(File::open(&path)?);
    let mut report = ExtractReport::default();
    let mut targets = std::collections::HashSet::new();
    for entry in &archive.entries {
        let relative = super::path::destination(entry, encoding, false)?;
        if !targets.insert(super::portable_path_key(&relative)) {
            return Err(PckError::UnsafePath(format!(
                "duplicate or case-colliding archive path {}",
                relative.display()
            )));
        }
        if super::operation::overlaps(&root.join(&relative), &path) {
            return Err(PckError::UnsafePath(
                "an entry would overwrite the input archive".into(),
            ));
        }
        report.bytes_extracted += extract_one(&mut input, entry, &root, &relative)?;
        report.files_extracted += 1;
    }
    Ok(report)
}

pub(super) fn extract_one(
    input: &mut BufReader<File>,
    entry: &super::PckEntry,
    root: &Path,
    relative: &Path,
) -> Result<u64> {
    let parent = ensure_safe_parent(root, relative)?;
    let target = root.join(relative);
    check_output_file(&target)?;
    let mut temporary = NamedTempFile::new_in(&parent)?;
    let mut output = BufWriter::new(temporary.as_file_mut());
    let actual = decompress_entry(input, entry, &mut output)?;
    output.flush()?;
    drop(output);
    temporary
        .persist(target)
        .map_err(|error| PckError::Io(error.error))?;
    Ok(actual)
}

pub(super) fn check_output_file(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() || meta.file_type().is_symlink() => {
            Err(PckError::UnsafePath(path.display().to_string()))
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

pub(super) fn ensure_safe_parent(root: &Path, relative: &Path) -> Result<PathBuf> {
    let mut current = root.to_path_buf();
    if let Some(parent) = relative.parent() {
        for component in parent.components() {
            current.push(component.as_os_str());
            match fs::symlink_metadata(&current) {
                Ok(metadata) => {
                    if metadata.file_type().is_symlink() || !metadata.is_dir() {
                        return Err(PckError::UnsafePath(relative.display().to_string()));
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    match fs::create_dir(&current) {
                        Ok(()) => (),
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                            let metadata = fs::symlink_metadata(&current)?;
                            if !metadata.is_dir() || metadata.file_type().is_symlink() {
                                return Err(PckError::UnsafePath(relative.display().to_string()));
                            }
                        }
                        Err(e) => return Err(e.into()),
                    }
                }
                Err(error) => return Err(error.into()),
            }

            let canonical = fs::canonicalize(&current)?;
            if !canonical.starts_with(root) {
                return Err(PckError::UnsafePath(relative.display().to_string()));
            }
        }
    }
    Ok(current)
}
