mod common;

use std::fs;

use common::{assert_same_tree, deterministic_options};
use pck0_packer::{
    FilenameEncoding, PckArchive, extract_archive, pack_directory, repack_directory, verify_archive,
};
use tempfile::tempdir;

#[test]
fn directory_pack_extract_round_trip_preserves_paths_and_contents() {
    let temp = tempdir().unwrap();
    let input = temp.path().join("input");
    let extracted = temp.path().join("extracted");
    let archive = temp.path().join("roundtrip.package");
    fs::create_dir_all(input.join("nested folder")).unwrap();
    fs::write(input.join("empty.bin"), []).unwrap();
    fs::write(input.join("hello.txt"), b"hello PCK0\n").unwrap();
    let binary = (0..=255).collect::<Vec<u8>>();
    fs::write(input.join("nested folder/binary.dat"), binary).unwrap();
    fs::write(input.join("nested folder/说明.txt"), "中文文件名").unwrap();

    let options = deterministic_options(FilenameEncoding::gbk());
    let packed = pack_directory(&input, &archive, options).unwrap();
    assert_eq!(packed.header.file_count, 4);
    let verification = verify_archive(&archive, FilenameEncoding::gbk()).unwrap();
    assert!(verification.is_valid(), "{:?}", verification.errors);

    extract_archive(&archive, &extracted, FilenameEncoding::gbk()).unwrap();
    assert_same_tree(&input, &extracted);
}

#[test]
fn deterministic_pack_is_byte_for_byte_reproducible() {
    let temp = tempdir().unwrap();
    let input = temp.path().join("input");
    fs::create_dir(&input).unwrap();
    fs::write(input.join("a.txt"), b"same bytes").unwrap();
    let first = temp.path().join("first.package");
    let second = temp.path().join("second.package");
    let options = deterministic_options(FilenameEncoding::utf8());
    pack_directory(&input, &first, options).unwrap();
    pack_directory(&input, &second, options).unwrap();
    assert_eq!(fs::read(first).unwrap(), fs::read(second).unwrap());
}

#[test]
fn empty_directory_produces_a_header_only_archive() {
    let temp = tempdir().unwrap();
    let input = temp.path().join("input");
    fs::create_dir(&input).unwrap();
    let archive = temp.path().join("empty.package");
    let packed = pack_directory(
        &input,
        &archive,
        deterministic_options(FilenameEncoding::utf8()),
    )
    .unwrap();
    assert!(packed.entries.is_empty());
    assert_eq!(packed.archive_size, 19);
    assert!(
        verify_archive(&archive, FilenameEncoding::utf8())
            .unwrap()
            .is_valid()
    );
}

#[test]
fn repack_preserves_original_entry_metadata() {
    let temp = tempdir().unwrap();
    let input = temp.path().join("input");
    let extracted = temp.path().join("extracted");
    fs::create_dir(&input).unwrap();
    fs::write(input.join("a.txt"), b"one").unwrap();
    let original_path = temp.path().join("original.package");
    let rebuilt_path = temp.path().join("rebuilt.package");
    pack_directory(
        &input,
        &original_path,
        deterministic_options(FilenameEncoding::utf8()),
    )
    .unwrap();
    extract_archive(&original_path, &extracted, FilenameEncoding::utf8()).unwrap();
    fs::write(extracted.join("a.txt"), b"modified").unwrap();
    repack_directory(
        &original_path,
        &extracted,
        &rebuilt_path,
        FilenameEncoding::utf8(),
        false,
    )
    .unwrap();

    let original = PckArchive::open(&original_path, FilenameEncoding::utf8()).unwrap();
    let rebuilt = PckArchive::open(&rebuilt_path, FilenameEncoding::utf8()).unwrap();
    let (original, rebuilt) = (&original.entries[0], &rebuilt.entries[0]);
    assert_eq!(original.raw_name, rebuilt.raw_name);
    assert_eq!(original.timestamp, rebuilt.timestamp);
    assert_eq!(original.patch_target_offset, rebuilt.patch_target_offset);
    assert_eq!(original.unknown, rebuilt.unknown);
}
