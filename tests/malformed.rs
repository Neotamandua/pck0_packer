mod common;

use std::fs;

use common::{FixtureEntry, HEADER_SIZE, build_archive, set_u32};
use pck0_packer::{FilenameEncoding, verify_archive};
use tempfile::tempdir;

fn assert_verification_error(bytes: Vec<u8>, expected: &str) {
    let temp = tempdir().unwrap();
    let path = temp.path().join("input.package");
    fs::write(&path, bytes).unwrap();
    let report = verify_archive(&path, FilenameEncoding::utf8()).unwrap();
    assert!(!report.is_valid());
    assert!(
        report.errors.iter().any(|error| error.contains(expected)),
        "unexpected verification errors: {:?}",
        report.errors
    );
}

#[test]
fn verification_rejects_overlapping_payloads() {
    let first = FixtureEntry::new(b"a.bin", b"same");
    let second_record = HEADER_SIZE + 28 + first.name.len();
    let mut bytes = build_archive(&[first, FixtureEntry::new(b"b.bin", b"same")]);
    let first_offset = u32::from_le_bytes(bytes[21..25].try_into().unwrap());
    set_u32(&mut bytes, second_record + 2, first_offset);
    assert_verification_error(bytes, "overlaps");
}

#[test]
fn verification_rejects_recorded_size_mismatch() {
    let mut bytes = build_archive(&[FixtureEntry::new(b"a.bin", b"data")]);
    set_u32(&mut bytes, HEADER_SIZE + 10, 100);
    assert_verification_error(bytes, "size mismatch");
}

#[test]
fn verification_rejects_duplicate_paths() {
    let bytes = build_archive(&[
        FixtureEntry::new(b"same.bin", b"one"),
        FixtureEntry::new(b"same.bin", b"two"),
    ]);
    assert_verification_error(bytes, "duplicate path");
}

#[test]
fn verification_rejects_invalid_utf8_filename() {
    let bytes = build_archive(&[FixtureEntry::new([0xff], b"data")]);
    assert_verification_error(bytes, "not valid UTF-8");
}
