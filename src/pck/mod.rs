mod compression;
mod encoding;
mod entry;
mod extract;
mod header;
mod operation;
mod path;
mod reader;
mod verify;
mod writer;

pub use encoding::FilenameEncoding;
pub use entry::{PckEntry, PckPath, PckTimestamp};
pub use extract::{ExtractReport, extract_archive};
pub use header::{ARCHIVE_HEADER_SIZE, PCK0_MAGIC, PckHeader};
pub use operation::{ExtractionOptions, ExtractionProgress, OperationReport, run_extraction};
pub use path::sanitize_archive_path;
pub use reader::{PckArchive, read_archive};
pub use verify::{VerificationReport, verify_archive, verify_archive_with_profile};
pub use writer::{
    ArchiveTemplate, PackOptions, pack_directory, pack_directory_with_profile, repack_directory,
    repack_directory_with_profile,
};

pub(crate) use compression::decompress_entry;
pub use compression::{EntryBytes, read_entry};
pub(crate) use path::portable_path_key;

fn xor_index(bytes: &mut [u8], key: &[u8], position: u64) {
    let start = (position % key.len() as u64) as usize;
    for (byte, mask) in bytes
        .iter_mut()
        .zip(key[start..].iter().chain(key.iter().cycle()))
    {
        *byte ^= mask;
    }
}
