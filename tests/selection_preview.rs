mod common;

use std::fs::{self, File};

use common::{FixtureEntry, write_fixture};
use pck0_packer::{ExtractionOptions, FilenameEncoding, PckArchive, read_entry, run_extraction};
use tempfile::tempdir;

fn fixture(dir: &std::path::Path) -> std::path::PathBuf {
    let archive = dir.join("sample.package");
    write_fixture(
        &archive,
        &[
            FixtureEntry::new(b"ui/a.txt", b"first file"),
            FixtureEntry::new(b"ui/b.txt", b"second file"),
            FixtureEntry::new(b"readme.txt", b"third file"),
        ],
    );
    archive
}

#[test]
fn a_selection_extracts_only_the_chosen_entries() {
    let tmp = tempdir().unwrap();
    let archive = fixture(tmp.path());
    let output = tmp.path().join("out");
    let options = ExtractionOptions {
        selection: Some(vec![1, 2]),
        ..Default::default()
    };
    let report = run_extraction(&archive, &output, &options, |_| {}).unwrap();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.files_extracted, 2);
    assert!(!output.join("ui/a.txt").exists());
    assert_eq!(fs::read(output.join("ui/b.txt")).unwrap(), b"second file");
    assert_eq!(fs::read(output.join("readme.txt")).unwrap(), b"third file");
}

#[test]
fn a_selection_outside_the_archive_or_in_a_batch_is_rejected() {
    let tmp = tempdir().unwrap();
    let archive = fixture(tmp.path());
    let out_of_range = ExtractionOptions {
        selection: Some(vec![7]),
        ..Default::default()
    };
    let error = run_extraction(&archive, &tmp.path().join("a"), &out_of_range, |_| {}).unwrap_err();
    assert!(error.to_string().contains("entry 7"), "{error}");

    let batch = ExtractionOptions {
        batch: true,
        selection: Some(vec![0]),
        ..Default::default()
    };
    let folder = tmp.path().join("archives");
    fs::create_dir(&folder).unwrap();
    let error = run_extraction(&folder, &tmp.path().join("b"), &batch, |_| {}).unwrap_err();
    assert!(error.to_string().contains("single archive"), "{error}");
}

#[test]
fn reads_whole_entries_and_truncates_large_ones() {
    let tmp = tempdir().unwrap();
    let archive_path = fixture(tmp.path());
    let archive = PckArchive::open(&archive_path, FilenameEncoding::utf8()).unwrap();
    let mut file = File::open(&archive_path).unwrap();

    let whole = read_entry(&mut file, &archive.entries[1], 1024).unwrap();
    assert_eq!(whole.data, b"second file");
    assert!(!whole.truncated);

    let start = read_entry(&mut file, &archive.entries[1], 6).unwrap();
    assert_eq!(start.data, b"second");
    assert!(start.truncated);
}
