use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::BufReader,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
};

use pck0_packer::{
    ExtractionOptions, FilenameEncoding, OperationReport, PackOptions, PckArchive, PckEntry,
    Profile, Result as PckResult, analysis::LuaAnalyzer, pack_directory_with_profile,
    profile::LuaProfile, read_entry as read_pck_entry, repack_directory_with_profile,
    run_extraction, verify_archive_with_profile,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, Webview, ipc::JavaScriptChannelId};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveSummary {
    path: String,
    file_count: u32,
    archive_size: u64,
    compressed_payload: u64,
    uncompressed_payload: u64,
    filename_encoding: String,
    marker: u16,
    patch_entries: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryRow {
    index: u32,
    path: String,
    decoded: bool,
    raw_name_hex: String,
    patch_target_path: Option<String>,
    patch_target_offset: u16,
    offset: u32,
    size: u32,
    packed_size: u32,
    unknown: u32,
    timestamp: String,
}

impl From<&PckEntry> for EntryRow {
    fn from(entry: &PckEntry) -> Self {
        let timestamp = entry
            .timestamp
            .components()
            .map(|(year, month, day, hour, minute, second)| {
                format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
            })
            .unwrap_or_else(|| "Uninterpreted".to_owned());

        Self {
            index: entry.index,
            path: entry.display_path(),
            decoded: entry.source_path.decoded.is_some(),
            raw_name_hex: entry.raw_name_hex(),
            patch_target_path: entry.patch_target_path.as_ref().map(|path| path.display()),
            patch_target_offset: entry.patch_target_offset,
            offset: entry.offset,
            size: entry.uncompressed_size,
            packed_size: entry.compressed_size,
            unknown: entry.unknown,
            timestamp,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderRow {
    name: String,
    /// Archive folder path, segments joined with `/`.
    path: String,
    /// Files anywhere below this folder.
    files: u32,
    has_subfolders: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderPage {
    /// Direct subfolders, sorted by name. Empty while a filter is active.
    folders: Vec<FolderRow>,
    items: Vec<EntryRow>,
    /// Files matching the folder (direct files) or the filter (recursive).
    filtered: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationMessage {
    severity: &'static str,
    text: String,
    /// The entry a message names ("… entry 12 …"), when it names one.
    entry: Option<u32>,
    path: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationOutcome {
    valid: bool,
    entries_checked: u32,
    entries_decompressed: u32,
    error_count: usize,
    warning_count: usize,
    /// Errors first, at most `MAX_REPORTED_MESSAGES` of each severity.
    messages: Vec<VerificationMessage>,
}

/// Messages beyond this many per category are summarized by the counts only.
const MAX_REPORTED_MESSAGES: usize = 200;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractionDefaults {
    /// Extraction folder under Documents\PCK0 Workbench\<archive name>.
    suggested_output: Option<String>,
    /// Nearest ancestor of the archive that holds a profile key executable.
    assets_root: Option<String>,
    /// Bundled profile whose executables were found, if it differs from the active one.
    suggested_profile: Option<String>,
    profile_has_lua: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryPreview {
    /// "text", "lua" or "binary".
    kind: &'static str,
    text: Option<String>,
    /// Readable strings: decoded Lua constants or printable runs of a binary.
    strings: Vec<String>,
    /// Hex dump of the first `HEX_PREVIEW_BYTES` bytes.
    hex: String,
    size: u32,
    truncated: bool,
    lua_decoded: bool,
    /// Why Lua strings are missing, for the UI to word: "too_large",
    /// "decode_failed", "key_failed", "no_lua_profile" or "no_key_source".
    note: Option<&'static str>,
    /// Error text for "decode_failed" and "key_failed".
    note_detail: Option<String>,
}

/// How many folders above the archive are searched for game executables.
const ASSET_SEARCH_DEPTH: usize = 4;
/// Largest entry read in full for a preview.
const PREVIEW_LIMIT: u64 = 1024 * 1024;
const HEX_PREVIEW_BYTES: usize = 4096;
const MAX_PREVIEW_STRINGS: usize = 2000;

/// Lua analyzers by key folder and profile, so a key executable is scanned once per session.
#[derive(Clone, Default)]
pub struct PreviewCache(Arc<Mutex<HashMap<AnalyzerKey, Arc<LuaAnalyzer>>>>);

/// Key folder and profile selector.
type AnalyzerKey = (PathBuf, String);

#[derive(Clone, Copy, Debug)]
enum SortKey {
    Index,
    Path,
    Size,
    Packed,
    Offset,
    Ratio,
    Modified,
}

impl SortKey {
    fn parse(value: Option<&str>) -> Result<Self, String> {
        Ok(match value.unwrap_or("index") {
            "index" => Self::Index,
            "path" => Self::Path,
            "size" => Self::Size,
            "packed" => Self::Packed,
            "offset" => Self::Offset,
            "ratio" => Self::Ratio,
            "modified" => Self::Modified,
            other => return Err(format!("unknown sort column {other:?}")),
        })
    }

    fn compare(self, a: &PckEntry, b: &PckEntry) -> Ordering {
        let ratio = |e: &PckEntry| {
            if e.uncompressed_size == 0 {
                1.0
            } else {
                f64::from(e.compressed_size) / f64::from(e.uncompressed_size)
            }
        };
        let primary = match self {
            Self::Index => Ordering::Equal,
            Self::Path => a
                .display_path()
                .to_lowercase()
                .cmp(&b.display_path().to_lowercase()),
            Self::Size => a.uncompressed_size.cmp(&b.uncompressed_size),
            Self::Packed => a.compressed_size.cmp(&b.compressed_size),
            Self::Offset => a.offset.cmp(&b.offset),
            Self::Ratio => ratio(a).total_cmp(&ratio(b)),
            Self::Modified => a.timestamp.raw.cmp(&b.timestamp.raw),
        };
        primary.then(a.index.cmp(&b.index))
    }
}

/// Split an archive path on either separator, dropping empty segments.
fn segments(path: &str) -> Vec<&str> {
    path.split(['\\', '/']).filter(|s| !s.is_empty()).collect()
}

/// Whether a path lies below a folder. Names match case-insensitively, as folders are grouped.
fn is_below(segs: &[&str], prefix: &[&str]) -> bool {
    segs.len() > prefix.len()
        && segs
            .iter()
            .zip(prefix)
            .all(|(a, b)| a.to_lowercase() == b.to_lowercase())
}

/// Entry indices at or below an archive folder.
fn folder_selection(archive: &PckArchive, folder: &str) -> Vec<u32> {
    let prefix = segments(folder);
    archive
        .entries
        .iter()
        .filter(|e| is_below(&segments(&e.display_path()), &prefix))
        .map(|e| e.index)
        .collect()
}

fn bundled_profiles(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("docs/profiles"))
}

#[tauri::command]
pub fn list_profiles(app: AppHandle) -> Result<Vec<String>, String> {
    let path = bundled_profiles(&app)?;
    let dir = match fs::read_dir(path) {
        Ok(dir) => dir,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err.to_string()),
    };
    let mut names = Vec::new();
    for file in dir {
        let path = file.map_err(|e| e.to_string())?.path();
        if let Some(id) = Profile::bundled_id(&path) {
            names.push(id);
        }
    }
    names.sort();
    Ok(names)
}

#[tauri::command]
pub async fn inspect_archive(
    app: AppHandle,
    path: String,
    encoding: String,
    profile: Option<String>,
) -> Result<ArchiveSummary, String> {
    run_with_profile(app, encoding, profile, move |encoding, profile| {
        let archive = PckArchive::open_with_profile(&path, encoding, &profile)?;
        Ok(ArchiveSummary {
            path,
            file_count: archive.header.file_count,
            archive_size: archive.archive_size,
            compressed_payload: archive.compressed_payload_size(),
            uncompressed_payload: archive.uncompressed_payload_size(),
            filename_encoding: archive.filename_encoding.clone(),
            marker: archive.header.marker,
            patch_entries: archive
                .entries
                .iter()
                .filter(|e| e.patch_target_path.is_some())
                .count() as u32,
        })
    })
    .await
}

/// One folder of the archive: its subfolders and a sorted page of its files.
/// A filter searches every file below the folder instead.
#[tauri::command]
#[allow(
    clippy::too_many_arguments,
    reason = "IPC exposes named listing options to the desktop client"
)]
pub async fn list_folder(
    app: AppHandle,
    path: String,
    encoding: String,
    profile: Option<String>,
    folder: String,
    query: String,
    offset: u32,
    limit: u32,
    sort: Option<String>,
    descending: Option<bool>,
) -> Result<FolderPage, String> {
    let key = SortKey::parse(sort.as_deref())?;
    let descending = descending.unwrap_or(false);
    run_with_profile(app, encoding, profile, move |encoding, profile| {
        let archive = PckArchive::open_with_profile(path, encoding, &profile)?;
        let prefix = segments(&folder);
        let query = query.trim().to_lowercase();
        let mut subfolders: BTreeMap<String, (String, u32, bool)> = BTreeMap::new();
        let mut files: Vec<&PckEntry> = Vec::new();
        for entry in &archive.entries {
            let display = entry.display_path();
            let segs = segments(&display);
            if !is_below(&segs, &prefix) {
                continue;
            }
            let rest = &segs[prefix.len()..];
            if !query.is_empty() {
                if rest.join("/").to_lowercase().contains(&query) {
                    files.push(entry);
                }
            } else if rest.len() == 1 {
                files.push(entry);
            } else {
                let slot = subfolders
                    .entry(rest[0].to_lowercase())
                    .or_insert_with(|| (rest[0].to_owned(), 0, false));
                slot.1 += 1;
                slot.2 |= rest.len() > 2;
            }
        }
        files.sort_by(|a, b| {
            let order = key.compare(a, b);
            if descending { order.reverse() } else { order }
        });
        let folders = subfolders
            .into_values()
            .map(|(name, count, has_subfolders)| {
                let mut full = prefix.clone();
                full.push(&name);
                let path = full.join("/");
                FolderRow {
                    name,
                    path,
                    files: count,
                    has_subfolders,
                }
            })
            .collect();
        let limit = limit.clamp(1, 500) as usize;
        Ok(FolderPage {
            folders,
            filtered: files.len() as u32,
            items: files
                .iter()
                .skip(offset as usize)
                .take(limit)
                .map(|e| EntryRow::from(*e))
                .collect(),
        })
    })
    .await
}

#[tauri::command]
pub async fn get_entry(
    app: AppHandle,
    path: String,
    encoding: String,
    profile: Option<String>,
    index: u32,
) -> Result<EntryRow, String> {
    run_with_profile(app, encoding, profile, move |encoding, profile| {
        let archive = PckArchive::open_with_profile(path, encoding, &profile)?;
        archive
            .entries
            .get(index as usize)
            .map(EntryRow::from)
            .ok_or_else(|| pck0_packer::PckError::InvalidInput(format!("no entry {index}")))
    })
    .await
}

/// Read one entry for the preview pane: text, decoded Lua strings or a hex dump.
#[tauri::command]
pub async fn read_entry(
    app: AppHandle,
    cache: State<'_, PreviewCache>,
    path: String,
    encoding: String,
    profile: Option<String>,
    index: u32,
) -> Result<EntryPreview, String> {
    let cache = cache.inner().clone();
    let selector = profile.clone().unwrap_or_default();
    run_with_profile(app, encoding, profile, move |encoding, profile| {
        let archive = PckArchive::open_with_profile(&path, encoding, &profile)?;
        let entry = archive
            .entries
            .get(index as usize)
            .ok_or_else(|| pck0_packer::PckError::InvalidInput(format!("no entry {index}")))?;
        let mut file = BufReader::new(File::open(&path)?);
        let bytes = read_pck_entry(&mut file, entry, PREVIEW_LIMIT)?;
        let mut data = bytes.data;
        let hex = hex_dump(&data[..data.len().min(HEX_PREVIEW_BYTES)]);
        let mut preview = EntryPreview {
            kind: "binary",
            text: None,
            strings: Vec::new(),
            hex,
            size: entry.uncompressed_size,
            truncated: bytes.truncated,
            lua_decoded: false,
            note: None,
            note_detail: None,
        };
        if data.starts_with(b"\x1bLua") {
            preview.kind = "lua";
            let analyzer = profile.lua.as_ref().and_then(|lua| {
                let start = Path::new(&path).parent()?;
                let root = if lua.key_hex.is_some() {
                    start.to_owned()
                } else {
                    locate_key_source(start, std::slice::from_ref(&profile))?.0
                };
                Some(lua_analyzer(&cache, root, &selector, lua))
            });
            match analyzer {
                _ if bytes.truncated => preview.note = Some("too_large"),
                Some(Ok(analyzer)) => match analyzer.decode_chunk(&mut data) {
                    Ok(_) => preview.lua_decoded = true,
                    Err(e) => {
                        // The analyzer reports key problems as invalid input, bad chunks as format errors.
                        let key = matches!(e, pck0_packer::PckError::InvalidInput(_));
                        preview.note = Some(if key { "key_failed" } else { "decode_failed" });
                        preview.note_detail = Some(e.to_string());
                    }
                },
                Some(Err(e)) => {
                    preview.note = Some("key_failed");
                    preview.note_detail = Some(e.to_string());
                }
                None if profile.lua.is_none() => preview.note = Some("no_lua_profile"),
                None => preview.note = Some("no_key_source"),
            }
            if preview.lua_decoded {
                preview.strings = printable_strings(&data, encoding);
            }
        } else if let Some(text) = as_text(&data, encoding) {
            preview.kind = "text";
            preview.text = Some(text);
        } else {
            preview.strings = printable_strings(&data, encoding);
        }
        Ok(preview)
    })
    .await
}

fn lua_analyzer(
    cache: &PreviewCache,
    root: PathBuf,
    selector: &str,
    lua: &LuaProfile,
) -> PckResult<Arc<LuaAnalyzer>> {
    let mut map = cache.0.lock().expect("preview cache lock");
    let key = (root, selector.to_owned());
    if let Some(found) = map.get(&key) {
        return Ok(found.clone());
    }
    let analyzer = Arc::new(LuaAnalyzer::new(lua, &key.0, None)?);
    map.insert(key, analyzer.clone());
    Ok(analyzer)
}

/// Text when the data has no NUL bytes and decodes as UTF-8 or the archive encoding.
fn as_text(data: &[u8], encoding: FilenameEncoding) -> Option<String> {
    if data.is_empty() || data.contains(&0) {
        return None;
    }
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    std::str::from_utf8(data)
        .ok()
        .map(str::to_owned)
        .or_else(|| encoding.decode(data))
}

/// Runs of at least four readable characters, as `strings` would print them.
fn printable_strings(data: &[u8], encoding: FilenameEncoding) -> Vec<String> {
    data.split(|&b| b < 0x20 && b != b'\t')
        .filter(|run| run.len() >= 4)
        .filter_map(|run| {
            std::str::from_utf8(run)
                .ok()
                .map(str::to_owned)
                .or_else(|| encoding.decode(run))
        })
        .filter(|s| {
            let readable = s
                .chars()
                .filter(|c| {
                    c.is_alphanumeric() || c.is_whitespace() || "_./:-()[]{}%,'\"=".contains(*c)
                })
                .count();
            readable * 10 >= s.chars().count() * 8
        })
        .take(MAX_PREVIEW_STRINGS)
        .collect()
}

fn hex_dump(data: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for (row, chunk) in data.chunks(16).enumerate() {
        let _ = write!(out, "{:08X}  ", row * 16);
        for i in 0..16 {
            match chunk.get(i) {
                Some(b) => {
                    let _ = write!(out, "{b:02X} ");
                }
                None => out.push_str("   "),
            }
            if i == 7 {
                out.push(' ');
            }
        }
        out.push(' ');
        out.extend(chunk.iter().map(|&b| {
            if (0x20..0x7f).contains(&b) {
                b as char
            } else {
                '.'
            }
        }));
        out.push('\n');
    }
    out
}

/// The entry number a verification message names, as in "before entry 12 payload".
fn named_entry(message: &str) -> Option<u32> {
    let rest = &message[message.find("entry ")? + 6..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

#[tauri::command]
pub async fn verify_archive(
    app: AppHandle,
    path: String,
    encoding: String,
    profile: Option<String>,
) -> Result<VerificationOutcome, String> {
    run_with_profile(app, encoding, profile, move |encoding, profile| {
        let report = verify_archive_with_profile(&path, encoding, &profile)?;
        // Paths make the messages navigable; an unreadable table leaves them out.
        let paths: Vec<String> = PckArchive::open_with_profile(&path, encoding, &profile)
            .map(|a| a.entries.iter().map(PckEntry::display_path).collect())
            .unwrap_or_default();
        let message = |severity: &'static str, text: String| {
            let entry = named_entry(&text);
            VerificationMessage {
                severity,
                path: entry.and_then(|i| paths.get(i as usize).cloned()),
                entry,
                text,
            }
        };
        let valid = report.is_valid();
        let (error_count, warning_count) = (report.errors.len(), report.warnings.len());
        let messages = report
            .errors
            .into_iter()
            .take(MAX_REPORTED_MESSAGES)
            .map(|t| message("error", t))
            .chain(
                report
                    .warnings
                    .into_iter()
                    .take(MAX_REPORTED_MESSAGES)
                    .map(|t| message("warning", t)),
            )
            .collect();
        Ok(VerificationOutcome {
            valid,
            entries_checked: report.entries_checked,
            entries_decompressed: report.entries_decompressed,
            error_count,
            warning_count,
            messages,
        })
    })
    .await
}

/// Suggest an extraction folder, the Lua key folder and a matching profile.
#[tauri::command]
pub async fn extraction_defaults(
    app: AppHandle,
    path: String,
    profile: Option<String>,
) -> Result<ExtractionDefaults, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let input = PathBuf::from(path.trim());
        let bundled = bundled_profiles(&app)?;
        let selector = profile
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let active = match &selector {
            Some(value) => Profile::resolve(Path::new(value), &bundled).ok(),
            None => None,
        };
        let profile_has_lua = active.as_ref().is_some_and(|p| p.lua.is_some());

        let start = if input.is_dir() {
            Some(input.as_path())
        } else {
            input.parent()
        };
        let mut assets_root = None;
        let mut suggested_profile = None;
        if let Some(start) = start {
            // The active profile wins; otherwise any bundled profile whose key
            // executable sits next to (or above) the archive is suggested.
            let mut candidates: Vec<Profile> = active.iter().cloned().collect();
            for id in list_profiles(app.clone()).unwrap_or_default() {
                if active.as_ref().is_some_and(|p| p.id == id) {
                    continue;
                }
                if let Ok(found) = Profile::resolve(Path::new(&id), &bundled) {
                    candidates.push(found);
                }
            }
            if let Some((folder, found)) = locate_key_source(start, &candidates) {
                assets_root = Some(folder.display().to_string());
                if active.as_ref().is_none_or(|p| p.id != found.id) {
                    suggested_profile = Some(found.id.clone());
                }
            }
        }

        let name = input
            .file_stem()
            .or_else(|| input.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty());
        let suggested_output = match (app.path().document_dir(), name) {
            (Ok(documents), Some(name)) => Some(
                documents
                    .join("PCK0 Workbench")
                    .join(name)
                    .display()
                    .to_string(),
            ),
            _ => None,
        };
        Ok(ExtractionDefaults {
            suggested_output,
            assets_root,
            suggested_profile,
            profile_has_lua,
        })
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Find the nearest folder at or above `start` that holds one of a profile's
/// Lua key executables. Profiles are tried in order, so the first one wins.
fn locate_key_source<'a>(
    start: &Path,
    candidates: &'a [Profile],
) -> Option<(PathBuf, &'a Profile)> {
    candidates.iter().find_map(|candidate| {
        let lua = candidate.lua.as_ref()?;
        start
            .ancestors()
            .take(ASSET_SEARCH_DEPTH + 1)
            .find(|folder| {
                lua.executable_candidates
                    .iter()
                    .any(|exe| folder.join(exe).is_file())
            })
            .map(|folder| (folder.to_path_buf(), candidate))
    })
}

/// Open an existing folder in the system file manager.
#[tauri::command]
pub fn reveal_path(path: String) -> Result<(), String> {
    let folder = PathBuf::from(path.trim());
    if !folder.is_dir() {
        return Err(format!("{} is not an existing folder", folder.display()));
    }
    #[cfg(target_os = "windows")]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let program = "xdg-open";
    // Explorer reports a non-zero exit status even on success, so only a
    // failure to start the file manager is treated as an error.
    Command::new(program)
        .arg(&folder)
        .spawn()
        .map(drop)
        .map_err(|e| format!("could not open the file manager: {e}"))
}

/// Extract an archive, a folder of it (`folder`), chosen entries (`selection`),
/// or every archive below a folder (`batch`).
#[tauri::command]
#[allow(
    clippy::too_many_arguments,
    reason = "IPC exposes named extraction options to the desktop client"
)]
pub async fn extract_archive(
    app: AppHandle,
    webview: Webview,
    path: PathBuf,
    output_directory: PathBuf,
    encoding: String,
    profile: Option<String>,
    batch: Option<bool>,
    jobs: Option<usize>,
    analysis_dir: Option<PathBuf>,
    assets_root: Option<PathBuf>,
    unluac: Option<PathBuf>,
    selection: Option<Vec<u32>>,
    folder: Option<String>,
    progress: Option<JavaScriptChannelId>,
) -> Result<OperationReport, String> {
    let progress = progress.map(|id| id.channel_on(webview));
    run_with_profile(app, encoding, profile, move |encoding, profile| {
        let selection = match folder.filter(|f| !segments(f).is_empty()) {
            Some(folder) => Some(folder_selection(
                &PckArchive::open_with_profile(&path, encoding, &profile)?,
                &folder,
            )),
            None => selection,
        };
        let options = ExtractionOptions {
            encoding,
            profile,
            jobs: jobs.unwrap_or(0),
            batch: batch.unwrap_or(false),
            analysis_dir,
            assets_root,
            unluac,
            selection,
        };
        run_extraction(&path, &output_directory, &options, |event| {
            if let Some(channel) = &progress {
                let _ = channel.send(event);
            }
        })
    })
    .await
}

#[tauri::command]
pub async fn pack_directory(
    app: AppHandle,
    input_directory: String,
    output_path: String,
    encoding: String,
    deterministic: bool,
    profile: Option<String>,
) -> Result<u32, String> {
    Ok(
        run_with_profile(app, encoding, profile, move |encoding, profile| {
            let options = PackOptions {
                encoding,
                deterministic,
                ..PackOptions::default()
            };
            pack_directory_with_profile(input_directory, output_path, options, &profile)
        })
        .await?
        .header
        .file_count,
    )
}

#[tauri::command]
pub async fn repack_directory(
    app: AppHandle,
    original_path: String,
    input_directory: String,
    output_path: String,
    encoding: String,
    deterministic: bool,
    profile: Option<String>,
) -> Result<u32, String> {
    Ok(
        run_with_profile(app, encoding, profile, move |encoding, profile| {
            repack_directory_with_profile(
                original_path,
                input_directory,
                output_path,
                encoding,
                deterministic,
                &profile,
            )
        })
        .await?
        .header
        .file_count,
    )
}

async fn run_with_profile<T, F>(
    app: AppHandle,
    encoding: String,
    selector: Option<String>,
    operation: F,
) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(FilenameEncoding, Profile) -> PckResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let encoding = FilenameEncoding::for_label(&encoding).map_err(|e| e.to_string())?;
        let profile = match selector.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(value) => Profile::resolve(Path::new(value), &bundled_profiles(&app)?)
                .map_err(|e| e.to_string())?,
            None => Profile::default(),
        };
        operation(encoding, profile).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("background archive task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nine_yin() -> Profile {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/profiles/9yin.json");
        Profile::load(&path).expect("bundled 9yin profile")
    }

    #[test]
    fn key_source_is_found_above_the_archive_folder() {
        let root = std::env::temp_dir().join(format!("pck0-key-source-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let res = root.join("client").join("res");
        fs::create_dir_all(&res).unwrap();
        fs::create_dir_all(root.join("client").join("bin64")).unwrap();
        fs::write(root.join("client").join("bin64").join("fxgame.exe"), b"MZ").unwrap();

        let profiles = [Profile::default(), nine_yin()];
        let (folder, found) = locate_key_source(&res, &profiles).expect("key source");
        assert_eq!(folder, root.join("client"));
        assert_eq!(found.id, "9yin");

        // Nothing is suggested for a folder outside any installation.
        let elsewhere = root.join("loose");
        fs::create_dir_all(&elsewhere).unwrap();
        assert!(locate_key_source(&elsewhere, &profiles).is_none());
        // Profiles without a Lua codec never match.
        assert!(locate_key_source(&res, &[Profile::default()]).is_none());

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn sort_column_names_are_validated() {
        assert!(SortKey::parse(Some("modified")).is_ok());
        assert!(SortKey::parse(None).is_ok());
        assert!(SortKey::parse(Some("name")).is_err());
    }

    #[test]
    fn paths_split_on_both_separators() {
        assert_eq!(segments(r"lua64\form/a.lua"), ["lua64", "form", "a.lua"]);
        assert!(segments("").is_empty());
    }

    #[test]
    fn verification_messages_name_their_entry() {
        assert_eq!(
            named_entry("82 unreferenced bytes before entry 0 payload"),
            Some(0)
        );
        assert_eq!(named_entry("entry 2224 overlaps"), Some(2224));
        assert_eq!(named_entry("header is short"), None);
    }

    #[test]
    fn previews_tell_text_from_binary() {
        let gbk = FilenameEncoding::gbk();
        assert_eq!(as_text(b"\xEF\xBB\xBFhello", gbk).as_deref(), Some("hello"));
        assert_eq!(as_text(b"a\0b", gbk), None);
        assert_eq!(
            printable_strings(b"\x01\x02form_main\x00ab\x00init_value", gbk),
            ["form_main", "init_value"]
        );
        assert!(hex_dump(b"Lua!").starts_with("00000000  4C 75 61 21"));
    }
}
