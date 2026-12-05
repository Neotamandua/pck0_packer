use std::{
    error::Error,
    io::{self, IsTerminal},
    path::PathBuf,
    process::ExitCode,
};

use clap::{Parser, Subcommand};
use pck0_packer::{
    ExtractionOptions, FilenameEncoding, PackOptions, PckArchive, Profile,
    pack_directory_with_profile, repack_directory_with_profile, run_extraction,
    verify_archive_with_profile,
};
use serde::Serialize;

type CliResult = Result<(), Box<dyn Error>>;

#[derive(Debug, Parser)]
#[command(
    name = "pcktool",
    version,
    about = "Inspect, extract, create, repack, and verify PCK0 archives"
)]
struct Cli {
    #[arg(long, global = true, default_value = "gbk")]
    encoding: String,
    /// Runtime profile ID or path to a profile JSON file.
    #[arg(long, global = true)]
    profile: Option<PathBuf>,
    /// Directory for profile IDs (defaults to docs/profiles beside the executable).
    #[arg(long, global = true)]
    profile_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Print archive-level metadata and payload totals.
    Info { archive: PathBuf },
    /// List files stored in an archive.
    List {
        archive: PathBuf,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        filter: Option<String>,
    },
    /// Extract an archive while rejecting unsafe stored paths.
    Extract {
        archive: PathBuf,
        output_directory: PathBuf,
        /// Search the input directory recursively for archives.
        #[arg(long)]
        batch: bool,
        /// Extraction workers, 1–64. Zero selects an automatic limit.
        #[arg(long, default_value_t = 0)]
        jobs: usize,
        /// Write decoded analysis copies to a separate directory.
        #[arg(long)]
        analysis_dir: Option<PathBuf>,
        /// Installation directory containing the profile's key sources.
        #[arg(long)]
        assets_root: Option<PathBuf>,
        /// Also decompile analysis copies with this local unluac JAR.
        #[arg(long, requires = "analysis_dir")]
        unluac: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Create a compact PCK0 archive from a directory.
    Pack {
        input_directory: PathBuf,
        archive: PathBuf,
        /// Use a fixed timestamp and stable ordering for reproducible output.
        #[arg(long)]
        deterministic: bool,
    },
    /// Rebuild using compatible header and entry metadata from an original archive.
    Repack {
        original_archive: PathBuf,
        input_directory: PathBuf,
        archive: PathBuf,
        /// Use fixed timestamps for newly added files; original files keep their metadata.
        #[arg(long)]
        deterministic: bool,
    },
    /// Validate structure, paths, ranges, and every compressed payload.
    Verify {
        archive: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Serialize)]
struct JsonEntry<'a> {
    index: u32,
    path: String,
    decoded_path: Option<&'a str>,
    raw_name_hex: String,
    patch_target_path: Option<String>,
    patch_target_offset: u16,
    offset: u32,
    size: u32,
    packed_size: u32,
    unknown: u32,
    timestamp_raw: [u8; 7],
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> CliResult {
    let cli = Cli::parse();
    let encoding = FilenameEncoding::for_label(&cli.encoding)?;
    let profile = if let Some(selector) = cli.profile {
        let bundled = match cli.profile_dir {
            Some(dir) => dir,
            None => std::env::current_exe()?
                .with_file_name("docs")
                .join("profiles"),
        };
        Profile::resolve(&selector, &bundled)?
    } else {
        Profile::default()
    };

    match cli.command {
        Command::Info { archive } => info(archive, encoding, &profile),
        Command::List {
            archive,
            json,
            filter,
        } => list(archive, encoding, json, filter, &profile),
        Command::Extract {
            archive,
            output_directory,
            batch,
            jobs,
            analysis_dir,
            assets_root,
            unluac,
            json,
        } => extract(
            archive,
            output_directory,
            ExtractionOptions {
                encoding,
                profile,
                jobs,
                batch,
                analysis_dir,
                assets_root,
                unluac,
                selection: None,
            },
            json,
        ),
        Command::Pack {
            input_directory,
            archive,
            deterministic,
        } => pack(input_directory, archive, encoding, deterministic, &profile),
        Command::Repack {
            original_archive,
            input_directory,
            archive,
            deterministic,
        } => repack(
            original_archive,
            input_directory,
            archive,
            encoding,
            deterministic,
            &profile,
        ),
        Command::Verify { archive, json } => verify(archive, encoding, json, &profile),
    }
}

fn info(path: PathBuf, encoding: FilenameEncoding, profile: &Profile) -> CliResult {
    let archive = PckArchive::open_with_profile(path, encoding, profile)?;
    let undecodable = archive
        .entries
        .iter()
        .filter(|entry| entry.source_path.decoded.is_none())
        .count();
    let patch_entries = archive
        .entries
        .iter()
        .filter(|entry| entry.patch_target_path.is_some())
        .count();

    println!("Format: PCK0");
    println!("Files: {}", archive.header.file_count);
    println!("Header size: {}", archive.header.header_size);
    println!("Archive size: {}", archive.archive_size);
    println!("Compressed payload: {}", archive.compressed_payload_size());
    println!(
        "Uncompressed payload: {}",
        archive.uncompressed_payload_size()
    );
    println!("Filename encoding: {}", archive.filename_encoding);
    println!("Undecodable filenames: {undecodable}");
    println!("Entries with patch target: {patch_entries}");
    println!("Header marker: {}", archive.header.marker);
    println!("Header unknown: {}", archive.header.unknown);
    println!("Header reserved byte: {}", archive.header.reserved);
    Ok(())
}

fn list(
    path: PathBuf,
    encoding: FilenameEncoding,
    json: bool,
    filter: Option<String>,
    profile: &Profile,
) -> CliResult {
    let archive = PckArchive::open_with_profile(path, encoding, profile)?;
    let filter = filter.map(|value| value.to_lowercase());
    let entries = archive
        .entries
        .iter()
        .filter(|entry| {
            filter
                .as_ref()
                .is_none_or(|filter| entry.display_path().to_lowercase().contains(filter))
        })
        .collect::<Vec<_>>();

    if json {
        let output = entries
            .into_iter()
            .map(|entry| JsonEntry {
                index: entry.index,
                path: entry.display_path(),
                decoded_path: entry.source_path.decoded.as_deref(),
                raw_name_hex: entry.raw_name_hex(),
                patch_target_path: entry.patch_target_path.as_ref().map(|path| path.display()),
                patch_target_offset: entry.patch_target_offset,
                offset: entry.offset,
                size: entry.uncompressed_size,
                packed_size: entry.compressed_size,
                unknown: entry.unknown,
                timestamp_raw: entry.timestamp.raw,
            })
            .collect::<Vec<_>>();
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!(
            "{:<60} {:>12} {:>12} {:>12}",
            "PATH", "SIZE", "PACKED", "OFFSET"
        );
        for entry in entries {
            println!(
                "{:<60} {:>12} {:>12} {:>12}",
                entry.display_path(),
                entry.uncompressed_size,
                entry.compressed_size,
                entry.offset
            );
        }
    }
    Ok(())
}

fn extract(
    archive: PathBuf,
    output_directory: PathBuf,
    options: ExtractionOptions,
    json: bool,
) -> CliResult {
    let progress = !json && io::stderr().is_terminal();
    let report = run_extraction(&archive, &output_directory, &options, |event| {
        if progress {
            eprint!(
                "\r[{}/{}] {}: {}/{}     ",
                event.archive_number,
                event.archive_count,
                event.archive,
                event.completed,
                event.total
            );
        }
    })?;
    if progress {
        eprintln!();
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Extracted {} files ({} bytes) to {}",
            report.files_extracted,
            report.bytes_extracted,
            output_directory.display()
        );
        if options.batch || options.analysis_dir.is_some() {
            println!(
                "Archives processed: {}. Analysis copies: {}.",
                report.archives, report.files_analyzed
            );
        }
        for error in &report.errors {
            eprintln!("error: {error}");
        }
    }
    if !report.errors.is_empty() {
        return Err(io::Error::other(format!(
            "extraction completed with {} error(s)",
            report.errors.len()
        ))
        .into());
    }
    Ok(())
}

fn pack(
    input_directory: PathBuf,
    archive: PathBuf,
    encoding: FilenameEncoding,
    deterministic: bool,
    profile: &Profile,
) -> CliResult {
    let packed = pack_directory_with_profile(
        input_directory,
        &archive,
        PackOptions {
            encoding,
            deterministic,
            ..PackOptions::default()
        },
        profile,
    )?;
    println!(
        "Packed {} files into {} ({} bytes)",
        packed.header.file_count,
        archive.display(),
        packed.archive_size
    );
    Ok(())
}

fn repack(
    original_archive: PathBuf,
    input_directory: PathBuf,
    archive: PathBuf,
    encoding: FilenameEncoding,
    deterministic: bool,
    profile: &Profile,
) -> CliResult {
    let packed = repack_directory_with_profile(
        original_archive,
        input_directory,
        &archive,
        encoding,
        deterministic,
        profile,
    )?;
    println!(
        "Repacked {} files into {} ({} bytes)",
        packed.header.file_count,
        archive.display(),
        packed.archive_size
    );
    Ok(())
}

fn verify(
    archive: PathBuf,
    encoding: FilenameEncoding,
    json: bool,
    profile: &Profile,
) -> CliResult {
    let report = verify_archive_with_profile(archive, encoding, profile)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("Entries checked: {}", report.entries_checked);
        println!("Payloads decompressed: {}", report.entries_decompressed);
        for warning in &report.warnings {
            eprintln!("warning: {warning}");
        }
        for error in &report.errors {
            eprintln!("error: {error}");
        }
        if report.is_valid() {
            println!("Verification: OK");
        }
    }
    if !report.is_valid() {
        return Err(io::Error::other(format!(
            "verification failed with {} error(s)",
            report.errors.len()
        ))
        .into());
    }
    Ok(())
}
