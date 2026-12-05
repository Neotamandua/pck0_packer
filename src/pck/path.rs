use std::path::{Path, PathBuf};

use super::{FilenameEncoding, PckEntry};
use crate::error::{PckError, Result};

/// Determine the on-disk identity once for both verification and extraction.
pub(crate) fn destination(
    entry: &PckEntry,
    encoding: FilenameEncoding,
    routed: bool,
) -> Result<PathBuf> {
    let decode = |name: &super::PckPath| -> Result<PathBuf> {
        let value = name
            .decoded
            .as_deref()
            .ok_or_else(|| PckError::FilenameDecoding {
                encoding: encoding.name().into(),
                raw: super::entry::bytes_to_hex(&name.raw),
            })?;
        sanitize_archive_path(value)
    };
    let source = decode(&entry.source_path)?;
    if let Some(target) = &entry.patch_target_path {
        let target = decode(target)?;
        if routed {
            return Ok(target.join(source));
        }
    }
    Ok(source)
}

/// Empty, rooted, drive and dot paths all fail the per-component checks.
pub fn sanitize_archive_path(path: &str) -> Result<PathBuf> {
    let mut safe = PathBuf::new();
    for component in path.split(['/', '\\']) {
        if component.is_empty()
            || component.contains(':')
            || component.ends_with('.')
            || component.ends_with(' ')
            || is_windows_device_name(component)
        {
            return Err(PckError::UnsafePath(path.to_owned()));
        }
        safe.push(component);
    }
    Ok(safe)
}

pub(crate) fn portable_path_key(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
        .collect::<Vec<_>>()
        .join("/")
}

fn is_windows_device_name(component: &str) -> bool {
    let stem = component
        .split_once('.')
        .map_or(component, |(before_dot, _)| before_dot)
        .to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem.strip_prefix("COM").is_some_and(|number| {
            matches!(number, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
        })
        || stem.strip_prefix("LPT").is_some_and(|number| {
            matches!(number, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
        })
}
