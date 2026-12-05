mod common;

use std::io::Cursor;

use common::{FixtureEntry, build_archive};
use pck0_packer::{FilenameEncoding, read_archive, sanitize_archive_path};

#[test]
fn gbk_entry_size_counts_encoded_bytes() {
    let encoding = FilenameEncoding::gbk();
    let path = "res\\text\\language说明.txt";
    let raw = encoding.encode(path).unwrap();
    assert!(raw.len() > path.chars().count());
    let bytes = build_archive(&[FixtureEntry::new(raw.clone(), b"text")]);
    let archive = read_archive(&mut Cursor::new(bytes), encoding).unwrap();
    let entry = &archive.entries[0];
    assert_eq!(usize::from(entry.record_size), raw.len() + 28);
    assert_eq!(entry.source_path.decoded.as_deref(), Some(path));
}

#[test]
fn accepts_ascii_spaces_and_nested_paths() {
    for path in ["plain.txt", "folder with space\\file name.bin", "a/b/c.txt"] {
        assert!(sanitize_archive_path(path).is_ok(), "{path}");
    }
}

#[test]
fn rejects_traversal_and_platform_absolute_forms() {
    for path in [
        "..\\outside",
        "../../outside",
        "/absolute",
        "\\absolute",
        "C:\\absolute",
        "safe\\..\\outside",
        "safe//alias",
        "NUL.txt",
    ] {
        assert!(sanitize_archive_path(path).is_err(), "{path}");
    }
}
