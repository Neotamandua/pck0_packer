#![allow(dead_code)]

use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use flate2::{Compression, write::ZlibEncoder};
use pck0_packer::{FilenameEncoding, PackOptions};
use walkdir::WalkDir;

pub const HEADER_SIZE: usize = 19;

pub struct FixtureEntry {
    pub name: Vec<u8>,
    pub data: Vec<u8>,
    pub patch_target_offset: u16,
}

impl FixtureEntry {
    pub fn new(name: impl Into<Vec<u8>>, data: impl Into<Vec<u8>>) -> Self {
        Self {
            name: name.into(),
            data: data.into(),
            patch_target_offset: 0,
        }
    }

    pub fn with_patch_target_offset(mut self, offset: u16) -> Self {
        self.patch_target_offset = offset;
        self
    }
}

pub fn build_archive(entries: &[FixtureEntry]) -> Vec<u8> {
    let payloads = entries
        .iter()
        .map(|entry| {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&entry.data).unwrap();
            encoder.finish().unwrap()
        })
        .collect::<Vec<_>>();

    let header_size = HEADER_SIZE
        + entries
            .iter()
            .map(|entry| 28 + entry.name.len())
            .sum::<usize>();
    let mut next_offset = header_size;
    let mut archive = Vec::new();
    archive.extend_from_slice(b"PCK0");
    archive.extend_from_slice(&15_u16.to_le_bytes());
    archive.extend_from_slice(&0_u32.to_le_bytes());
    archive.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    archive.extend_from_slice(&(header_size as u32).to_le_bytes());
    archive.push(0);

    for (entry, payload) in entries.iter().zip(&payloads) {
        archive.extend_from_slice(&((entry.name.len() + 28) as u16).to_le_bytes());
        archive.extend_from_slice(&(next_offset as u32).to_le_bytes());
        archive.extend_from_slice(&0_u32.to_le_bytes());
        archive.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
        archive.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        archive.extend_from_slice(&[0xd0, 0x07, 1, 1, 0, 0, 0]);
        archive.extend_from_slice(&entry.patch_target_offset.to_le_bytes());
        archive.extend_from_slice(&entry.name);
        archive.push(0);
        next_offset += payload.len();
    }
    for payload in payloads {
        archive.extend_from_slice(&payload);
    }
    archive
}

pub fn write_fixture(path: &Path, entries: &[FixtureEntry]) {
    fs::write(path, build_archive(entries)).unwrap();
}

pub fn set_u16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

pub fn set_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

pub fn deterministic_options(encoding: FilenameEncoding) -> PackOptions {
    PackOptions {
        encoding,
        deterministic: true,
        ..PackOptions::default()
    }
}

pub fn assert_same_tree(left: &Path, right: &Path) {
    assert_eq!(directory_contents(left), directory_contents(right));
}

fn directory_contents(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut contents = BTreeMap::new();
    for item in WalkDir::new(root) {
        let item = item.unwrap();
        if !item.file_type().is_file() {
            continue;
        }
        let relative = item.path().strip_prefix(root).unwrap();
        contents.insert(relative.to_path_buf(), fs::read(item.path()).unwrap());
    }
    contents
}
