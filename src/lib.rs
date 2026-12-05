//! Reusable reader and writer for PCK0 archives.
//!
//! The format code deliberately uses explicit byte-level serialization. It does
//! not deserialize on-disk data into layout-dependent Rust structs.

pub mod analysis;
pub mod error;
pub mod pck;
pub mod profile;
pub use profile::Profile;

pub use error::{PckError, Result};
pub use pck::{
    ArchiveTemplate, ExtractReport, FilenameEncoding, PackOptions, PckArchive, PckEntry, PckHeader,
    PckPath, VerificationReport, extract_archive, pack_directory, read_archive, repack_directory,
    sanitize_archive_path, verify_archive,
};
pub use pck::{
    EntryBytes, ExtractionOptions, ExtractionProgress, OperationReport,
    pack_directory_with_profile, read_entry, repack_directory_with_profile, run_extraction,
    verify_archive_with_profile,
};
