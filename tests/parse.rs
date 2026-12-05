mod common;

use std::io::Cursor;

use common::{FixtureEntry, build_archive, set_u16, set_u32};
use pck0_packer::{FilenameEncoding, PckArchive, Result, read_archive};

fn parse(bytes: Vec<u8>) -> Result<PckArchive> {
    read_archive(&mut Cursor::new(bytes), FilenameEncoding::utf8())
}

fn assert_parse_error(bytes: Vec<u8>, expected: &str) {
    let error = parse(bytes).unwrap_err().to_string();
    assert!(error.contains(expected), "unexpected parse error: {error}");
}

#[test]
fn parses_valid_synthetic_pck0() {
    let bytes = build_archive(&[
        FixtureEntry::new(b"res\\a.txt", b"alpha"),
        FixtureEntry::new(b"res\\empty.bin", b""),
    ]);
    let archive = parse(bytes).unwrap();
    assert_eq!(archive.header.file_count, 2);
    assert_eq!(
        archive.entries[0].source_path.decoded.as_deref(),
        Some("res\\a.txt")
    );
    assert_eq!(archive.entries[1].uncompressed_size, 0);
}

#[test]
fn rejects_invalid_magic() {
    let mut bytes = build_archive(&[FixtureEntry::new(b"a", b"b")]);
    bytes[0] = b'X';
    assert_parse_error(bytes, "invalid PCK0 magic");
}

#[test]
fn rejects_truncated_header() {
    assert_parse_error(b"PCK0".to_vec(), "truncated PCK0 header");
}

#[test]
fn rejects_truncated_entry_table() {
    let mut bytes = build_archive(&[FixtureEntry::new(b"abc", b"data")]);
    bytes.truncate(30);
    let error = parse(bytes).unwrap_err().to_string();
    assert!(error.contains("header size") || error.contains("truncated"));
}

#[test]
fn rejects_entry_outside_archive() {
    let mut bytes = build_archive(&[FixtureEntry::new(b"abc", b"data")]);
    set_u32(&mut bytes, 21, u32::MAX);
    assert_parse_error(bytes, "outside archive");
}

#[test]
fn rejects_invalid_record_size() {
    let mut bytes = build_archive(&[FixtureEntry::new(b"abc", b"data")]);
    set_u16(&mut bytes, 19, 27);
    assert_parse_error(bytes, "invalid record size");
}

#[test]
fn models_patch_target_as_a_second_path() {
    let entry = FixtureEntry::new(b"packed\\file.bin\0res\\target.bin", b"data")
        .with_patch_target_offset(16);
    let bytes = build_archive(&[entry]);
    let archive = parse(bytes).unwrap();
    let entry = &archive.entries[0];
    assert_eq!(
        entry.source_path.decoded.as_deref(),
        Some("packed\\file.bin")
    );
    let target = entry.patch_target_path.as_ref().unwrap();
    assert_eq!(target.decoded.as_deref(), Some("res\\target.bin"));
    assert_eq!(entry.patch_target_offset, 16);
}

#[test]
fn rejects_patch_target_offset_outside_name_region() {
    let entry = FixtureEntry::new(b"source\0target", b"data").with_patch_target_offset(100);
    assert_parse_error(build_archive(&[entry]), "outside its filename region");
}

#[test]
fn rejects_patch_target_offset_without_separator() {
    let entry = FixtureEntry::new(b"source\0target", b"data").with_patch_target_offset(3);
    assert_parse_error(build_archive(&[entry]), "does not follow a NUL separator");
}

#[test]
fn rejects_untracked_embedded_nul() {
    let bytes = build_archive(&[FixtureEntry::new(b"source\0target", b"data")]);
    assert_parse_error(bytes, "no patch target offset");
}

#[test]
fn preserves_undecodable_filename_bytes() {
    let bytes = build_archive(&[FixtureEntry::new([0xff, b'.', b'x'], b"data")]);
    let archive = parse(bytes).unwrap();
    assert_eq!(archive.entries[0].source_path.raw, vec![0xff, b'.', b'x']);
    assert!(archive.entries[0].source_path.decoded.is_none());
}
