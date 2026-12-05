use std::fmt::Write as _;

use serde::Serialize;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PckPath {
    #[serde(skip)]
    pub raw: Vec<u8>,
    pub decoded: Option<String>,
}

impl PckPath {
    pub fn display(&self) -> String {
        self.decoded
            .clone()
            .unwrap_or_else(|| format!("<bytes:{}>", bytes_to_hex(&self.raw)))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct PckTimestamp {
    pub raw: [u8; 7],
}

impl PckTimestamp {
    pub const DETERMINISTIC: Self = Self {
        // 2000-01-01 00:00:00.
        raw: [0xd0, 0x07, 1, 1, 0, 0, 0],
    };

    pub fn components(&self) -> Option<(u16, u8, u8, u8, u8, u8)> {
        let year = u16::from_le_bytes([self.raw[0], self.raw[1]]);
        let month = self.raw[2];
        let day = self.raw[3];
        let hour = self.raw[4];
        let minute = self.raw[5];
        let second = self.raw[6];
        if (1..=12).contains(&month)
            && (1..=31).contains(&day)
            && hour <= 23
            && minute <= 59
            && second <= 59
        {
            Some((year, month, day, hour, minute, second))
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PckEntry {
    pub index: u32,
    pub table_offset: u64,
    pub record_size: u16,
    pub source_path: PckPath,
    pub patch_target_path: Option<PckPath>,
    pub patch_target_offset: u16,
    #[serde(skip)]
    pub raw_name: Vec<u8>,
    pub offset: u32,
    pub unknown: u32,
    pub uncompressed_size: u32,
    pub compressed_size: u32,
    pub timestamp: PckTimestamp,
}

impl PckEntry {
    pub fn display_path(&self) -> String {
        self.source_path.display()
    }

    pub fn payload_end(&self) -> u64 {
        u64::from(self.offset) + u64::from(self.compressed_size)
    }

    pub fn raw_name_hex(&self) -> String {
        bytes_to_hex(&self.raw_name)
    }
}

pub(crate) fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let _ = write!(&mut output, "{byte:02X}");
    }
    output
}
