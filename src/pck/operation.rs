use std::{
    collections::HashSet,
    fs::{self, File},
    io::BufReader,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use super::{
    FilenameEncoding, PckArchive,
    extract::{check_output_file, ensure_safe_parent, extract_one},
    path::destination,
    portable_path_key,
};
use crate::{
    Profile,
    analysis::LuaAnalyzer,
    error::{PckError, Result},
};
use serde::Serialize;
use walkdir::WalkDir;

#[derive(Clone, Debug, Default)]
pub struct ExtractionOptions {
    pub encoding: FilenameEncoding,
    pub profile: Profile,
    /// Zero selects a worker count based on the available hardware.
    pub jobs: usize,
    pub batch: bool,
    pub analysis_dir: Option<PathBuf>,
    pub assets_root: Option<PathBuf>,
    pub unluac: Option<PathBuf>,
    /// Entry indices to extract from a single archive; `None` extracts every entry.
    pub selection: Option<Vec<u32>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ExtractionProgress {
    pub archive: String,
    pub archive_number: usize,
    pub archive_count: usize,
    pub completed: u64,
    pub total: u64,
}

#[derive(Debug, Default, Serialize)]
pub struct OperationReport {
    pub archives: u64,
    pub files_extracted: u64,
    pub bytes_extracted: u64,
    pub files_analyzed: u64,
    pub errors: Vec<String>,
}

/// Canonicalize existing components before creating any output. This also handles a
/// missing output several levels below a junction or symlink.
fn location(path: &Path) -> Result<PathBuf> {
    if path.as_os_str().is_empty() {
        return Err(PckError::input("an output directory is required"));
    }
    let absolute = std::path::absolute(path)?;
    let mut existing = absolute.as_path();
    let mut missing = Vec::new();
    loop {
        match fs::canonicalize(existing) {
            Ok(mut resolved) => {
                for part in missing.into_iter().rev() {
                    resolved.push(part);
                }
                return Ok(resolved);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing.push(
                    existing
                        .file_name()
                        .ok_or_else(|| PckError::input("invalid output path"))?,
                );
                existing = existing
                    .parent()
                    .ok_or_else(|| PckError::input("invalid output parent"))?;
            }
            Err(error) => return Err(error.into()),
        }
    }
}

/// Ignores case on every platform, which also covers case-insensitive macOS volumes.
pub(super) fn overlaps(a: &Path, b: &Path) -> bool {
    let a = PathBuf::from(a.to_string_lossy().to_lowercase());
    let b = PathBuf::from(b.to_string_lossy().to_lowercase());
    a.starts_with(&b) || b.starts_with(&a)
}

struct PlanEntry {
    /// Position of the entry in the archive table.
    index: usize,
    raw: PathBuf,
    analyze: bool,
}

fn reserve(paths: &mut HashSet<String>, path: &Path) -> Result<()> {
    if !paths.insert(portable_path_key(path)) {
        return Err(PckError::UnsafePath(format!(
            "duplicate or case-colliding destination {}",
            path.display()
        )));
    }
    Ok(())
}

fn check_parents(paths: &HashSet<String>) -> Result<()> {
    for path in paths {
        if path
            .match_indices('/')
            .any(|(i, _)| paths.contains(&path[..i]))
        {
            return Err(PckError::UnsafePath(format!(
                "file/directory collision at {path}"
            )));
        }
    }
    Ok(())
}

fn plan(archive: &PckArchive, opt: &ExtractionOptions) -> Result<Vec<PlanEntry>> {
    let mut raw = HashSet::new();
    let mut derived = HashSet::new();
    let selected: Option<HashSet<u32>> =
        opt.selection.as_ref().map(|s| s.iter().copied().collect());
    if let Some(missing) = selected
        .iter()
        .flatten()
        .find(|&&i| i as usize >= archive.entries.len())
    {
        return Err(PckError::input(format!(
            "the selection names entry {missing}, but the archive has {} entries",
            archive.entries.len()
        )));
    }
    let mut plan = Vec::with_capacity(archive.entries.len());
    for (index, entry) in archive.entries.iter().enumerate() {
        if selected.as_ref().is_some_and(|s| !s.contains(&entry.index)) {
            continue;
        }
        let rel = destination(entry, opt.encoding, opt.profile.target_directories)?;
        reserve(&mut raw, &rel)?;
        let analyze = opt.analysis_dir.is_some()
            && opt.profile.lua.as_ref().is_some_and(|lua| {
                rel.extension()
                    .and_then(|v| v.to_str())
                    .is_some_and(|ext| lua.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext)))
            });
        if analyze {
            reserve(&mut derived, &rel)?;
            if opt.unluac.is_some() {
                reserve(&mut derived, &rel.with_added_extension("source.lua"))?;
            }
        }
        plan.push(PlanEntry {
            index,
            raw: rel,
            analyze,
        });
    }
    check_parents(&raw)?;
    check_parents(&derived)?;
    Ok(plan)
}

fn archive_output(root: &Path, relative: &Path) -> Result<PathBuf> {
    // The sentinel is never written. This checks every existing intermediate path
    // including the per-archive directory when running a batch.
    ensure_safe_parent(root, &relative.join(".root"))
}

struct ArchiveJob<'a> {
    path: &'a Path,
    raw_root: PathBuf,
    analysis_root: Option<PathBuf>,
    analyzer: Option<&'a LuaAnalyzer>,
    options: &'a ExtractionOptions,
}

impl ArchiveJob<'_> {
    fn run(
        &self,
        mut progress: ExtractionProgress,
        notify: &impl Fn(ExtractionProgress),
        report: &mut OperationReport,
    ) -> Result<()> {
        let archive =
            PckArchive::open_with_profile(self.path, self.options.encoding, &self.options.profile)?;
        let entries = plan(&archive, self.options)?;
        for entry in &entries {
            let raw = self.raw_root.join(&entry.raw);
            let derived = self
                .analysis_root
                .as_ref()
                .filter(|_| entry.analyze)
                .map(|p| p.join(&entry.raw));
            if overlaps(&raw, self.path)
                || derived.as_ref().is_some_and(|p| {
                    overlaps(p, self.path)
                        || self.options.unluac.is_some()
                            && overlaps(&p.with_added_extension("source.lua"), self.path)
                })
            {
                return Err(PckError::UnsafePath(
                    "an entry would overwrite the input archive".into(),
                ));
            }
        }
        progress.total = entries.len() as u64;
        notify(progress.clone());
        if entries.is_empty() {
            return Ok(());
        }
        let jobs = if self.options.jobs == 0 {
            thread::available_parallelism()
                .map_or(1, usize::from)
                .min(16)
        } else {
            self.options.jobs
        };
        let jobs = jobs.min(entries.len());
        let handles = (0..jobs)
            .map(|_| File::open(self.path).map(BufReader::new))
            .collect::<std::io::Result<Vec<_>>>()?;
        let next = AtomicUsize::new(0);
        thread::scope(|scope| {
            let (send, recv) = mpsc::sync_channel(jobs);
            for mut input in handles {
                let (entries, archive, next, send) = (&entries, &archive, &next, send.clone());
                scope.spawn(move || {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(task) = entries.get(index) else {
                            break;
                        };
                        let raw = extract_one(
                            &mut input,
                            &archive.entries[task.index],
                            &self.raw_root,
                            &task.raw,
                        );
                        let mut analysis = Ok(false);
                        if raw.is_ok()
                            && task.analyze
                            && let (Some(root), Some(analyzer)) =
                                (&self.analysis_root, self.analyzer)
                        {
                            analysis = (|| {
                                ensure_safe_parent(root, &task.raw)?;
                                let dest = root.join(&task.raw);
                                check_output_file(&dest)?;
                                if self.options.unluac.is_some() {
                                    check_output_file(&dest.with_added_extension("source.lua"))?;
                                }
                                analyzer.analyze_file(&self.raw_root.join(&task.raw), &dest)
                            })();
                        }
                        if send.send((index, raw, analysis)).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(send);
            let mut last_event = Instant::now();
            for (index, raw, analysis) in recv {
                match raw {
                    Ok(bytes) => {
                        report.files_extracted += 1;
                        report.bytes_extracted += bytes;
                    }
                    Err(error) => report.errors.push(format!(
                        "{} / {}: {error}",
                        progress.archive,
                        entries[index].raw.display()
                    )),
                }
                match analysis {
                    Ok(true) => report.files_analyzed += 1,
                    Err(error) => report.errors.push(format!(
                        "{} / {} (analysis): {error}",
                        progress.archive,
                        entries[index].raw.display()
                    )),
                    _ => (),
                }
                progress.completed += 1;
                if last_event.elapsed() >= Duration::from_millis(100)
                    || progress.completed == progress.total
                {
                    notify(progress.clone());
                    last_event = Instant::now();
                }
            }
        });
        Ok(())
    }
}

/// Run one operation using the caller's immutable snapshot of the selected profile.
pub fn run_extraction(
    input: &Path,
    output: &Path,
    options: &ExtractionOptions,
    progress: impl Fn(ExtractionProgress) + Sync,
) -> Result<OperationReport> {
    let input = fs::canonicalize(input)?;
    let metadata = fs::metadata(&input)?;
    if (options.batch && !metadata.is_dir()) || (!options.batch && !metadata.is_file()) {
        return Err(PckError::input(
            "batch input must be a directory and single-archive input must be a file",
        ));
    }
    if options.jobs > 64 {
        return Err(PckError::input(
            "worker limit must be between 0 (automatic) and 64",
        ));
    }
    if options.batch && options.selection.is_some() {
        return Err(PckError::input(
            "an entry selection applies to a single archive, not a batch",
        ));
    }
    if options.unluac.is_some() && options.analysis_dir.is_none() {
        return Err(PckError::input(
            "select an analysis directory to request decompilation",
        ));
    }
    let source = if options.batch {
        input.as_path()
    } else {
        input
            .parent()
            .ok_or_else(|| PckError::input("missing archive parent"))?
    };
    let assets = options
        .assets_root
        .as_deref()
        .map(fs::canonicalize)
        .transpose()?;
    if assets.as_ref().is_some_and(|root| !root.is_dir()) {
        return Err(PckError::input("the asset root must be a directory"));
    }
    let output = location(output)?;
    let sidecar = options.analysis_dir.as_deref().map(location).transpose()?;
    if sidecar.as_ref().is_some_and(|s| overlaps(&output, s)) {
        return Err(PckError::input(
            "analysis and raw extraction directories must be separate, non-nested locations",
        ));
    }
    let jar = options
        .unluac
        .as_deref()
        .map(fs::canonicalize)
        .transpose()?;
    for dir in std::iter::once(&output).chain(sidecar.iter()) {
        if options.batch && overlaps(source, dir)
            || assets.as_ref().is_some_and(|s| overlaps(s, dir))
        {
            return Err(PckError::input(
                "output must be outside the source installation",
            ));
        }
        if jar.as_ref().is_some_and(|j| overlaps(j, dir)) {
            return Err(PckError::input(
                "keep the unluac JAR outside the output folders",
            ));
        }
    }
    let analyzer = if sidecar.is_some() {
        let lua =
            options.profile.lua.as_ref().ok_or_else(|| {
                PckError::input("the selected profile does not declare Lua analysis")
            })?;
        Some(LuaAnalyzer::new(
            lua,
            assets.as_deref().unwrap_or(source),
            options.unluac.as_deref(),
        )?)
    } else {
        None
    };
    let mut report = OperationReport::default();
    let mut paths = Vec::new();
    if options.batch {
        for item in WalkDir::new(&input).follow_links(false) {
            match item {
                Ok(e)
                    if e.file_type().is_file()
                        && e.path()
                            .extension()
                            .and_then(|v| v.to_str())
                            .is_some_and(|ext| {
                                options
                                    .profile
                                    .extensions
                                    .iter()
                                    .any(|s| s.eq_ignore_ascii_case(ext))
                            }) =>
                {
                    paths.push(e.into_path())
                }
                Ok(_) => (),
                Err(e) => report.errors.push(e.to_string()),
            }
        }
        paths.sort();
        if paths.is_empty() {
            report.errors.push("no matching archives were found".into());
            return Ok(report);
        }
    } else {
        paths.push(input.clone());
    }
    fs::create_dir_all(&output)?;
    if let Some(dir) = &sidecar {
        fs::create_dir_all(dir)?;
    }
    let total = paths.len();
    let mut destinations = HashSet::new();
    if options.batch {
        for path in &paths {
            reserve(
                &mut destinations,
                path.strip_prefix(&input).expect("walk root"),
            )?;
        }
        check_parents(&destinations)?;
    }
    for (i, path) in paths.iter().enumerate() {
        let relative = if options.batch {
            path.strip_prefix(&input).expect("walk root")
        } else {
            Path::new("")
        };
        let event = ExtractionProgress {
            archive: path.display().to_string(),
            archive_number: i + 1,
            archive_count: total,
            completed: 0,
            total: 0,
        };
        let result = (|| {
            let job = ArchiveJob {
                path,
                raw_root: archive_output(&output, relative)?,
                analysis_root: sidecar
                    .as_deref()
                    .map(|dir| archive_output(dir, relative))
                    .transpose()?,
                analyzer: analyzer.as_ref(),
                options,
            };
            job.run(event, &progress, &mut report)
        })();
        report.archives += 1;
        if let Err(error) = result {
            if !options.batch {
                return Err(error);
            }
            report.errors.push(format!("{}: {error}", path.display()));
        }
    }
    Ok(report)
}
