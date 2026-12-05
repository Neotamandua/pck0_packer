mod common;

use std::{fs, path::PathBuf};

use common::{assert_same_tree, deterministic_options};
use pck0_packer::{FilenameEncoding, extract_archive, pack_directory, verify_archive};
use tempfile::tempdir;

const BLOB: [u8; 32] = [
    0x93, 0x5f, 0xa2, 0x16, 0x70, 0x0c, 0x4d, 0xe9, 0x51, 0xb8, 0x77, 0x2a, 0xcd, 0x08, 0x61, 0xf4,
    0x3e, 0x99, 0x05, 0xbc, 0x68, 0x12, 0xdf, 0x47, 0xa8, 0x31, 0x7d, 0xe0, 0x5a, 0xc3, 0x24, 0x8e,
];

#[test]
fn synthetic_archive_extract_pack_extract_round_trip() {
    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/synthetic.package");
    let temp = tempdir().unwrap();
    let first = temp.path().join("first");
    let rebuilt = temp.path().join("rebuilt.package");
    let second = temp.path().join("second");

    let report = verify_archive(&fixture, FilenameEncoding::utf8()).unwrap();
    assert!(report.is_valid(), "{:?}", report.errors);
    extract_archive(&fixture, &first, FilenameEncoding::utf8()).unwrap();
    assert_eq!(
        fs::read(first.join("readme.txt")).unwrap(),
        b"Synthetic PCK0 fixture.\n"
    );
    assert_eq!(
        fs::read(first.join("notes/example.txt")).unwrap(),
        b"Pack, extract, and verify.\n"
    );
    assert_eq!(fs::read(first.join("data/blob.bin")).unwrap(), BLOB);

    pack_directory(
        &first,
        &rebuilt,
        deterministic_options(FilenameEncoding::utf8()),
    )
    .unwrap();
    extract_archive(&rebuilt, &second, FilenameEncoding::utf8()).unwrap();
    assert_same_tree(&first, &second);
}
