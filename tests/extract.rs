mod common;

use std::fs;

use common::{FixtureEntry, write_fixture};
use pck0_packer::{FilenameEncoding, extract_archive};
use tempfile::tempdir;

#[test]
fn extracts_empty_small_and_large_files() {
    let temp = tempdir().unwrap();
    let archive = temp.path().join("input.package");
    let output = temp.path().join("output");
    let large = (0..2_000_000_u32)
        .map(|value| (value % 251) as u8)
        .collect::<Vec<_>>();
    write_fixture(
        &archive,
        &[
            FixtureEntry::new(b"empty.bin", b""),
            FixtureEntry::new(b"nested\\small.txt", b"hello"),
            FixtureEntry::new(b"nested/large.bin", large.clone()),
        ],
    );

    let report = extract_archive(&archive, &output, FilenameEncoding::utf8()).unwrap();
    assert_eq!(report.files_extracted, 3);
    assert!(fs::read(output.join("empty.bin")).unwrap().is_empty());
    assert_eq!(fs::read(output.join("nested/small.txt")).unwrap(), b"hello");
    assert_eq!(fs::read(output.join("nested/large.bin")).unwrap(), large);
}

#[test]
fn rejects_traversal_without_writing_outside_root() {
    let temp = tempdir().unwrap();
    let archive = temp.path().join("traversal.package");
    let output = temp.path().join("output");
    write_fixture(&archive, &[FixtureEntry::new(b"..\\escaped.txt", b"bad")]);

    let error = extract_archive(&archive, &output, FilenameEncoding::utf8()).unwrap_err();
    assert!(error.to_string().contains("escape output directory"));
    assert!(!temp.path().join("escaped.txt").exists());
}

#[test]
fn rejects_windows_and_unix_absolute_paths() {
    for path in [
        b"C:\\outside.txt".as_slice(),
        b"/outside.txt",
        b"\\\\server\\share",
    ] {
        let temp = tempdir().unwrap();
        let archive = temp.path().join("absolute.package");
        write_fixture(&archive, &[FixtureEntry::new(path, b"bad")]);
        let error = extract_archive(
            &archive,
            temp.path().join("output"),
            FilenameEncoding::utf8(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("escape output directory"));
    }
}
