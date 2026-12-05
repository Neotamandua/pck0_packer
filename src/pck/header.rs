use serde::Serialize;

pub const PCK0_MAGIC: [u8; 4] = *b"PCK0";
pub const ARCHIVE_HEADER_SIZE: u32 = 19;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PckHeader {
    pub magic: [u8; 4],
    pub marker: u16,
    pub unknown: u32,
    pub file_count: u32,
    pub header_size: u32,
    pub reserved: u8,
}

impl PckHeader {
    pub fn standard(file_count: u32, header_size: u32) -> Self {
        Self {
            magic: PCK0_MAGIC,
            marker: 15,
            unknown: 0,
            file_count,
            header_size,
            reserved: 0,
        }
    }
}
