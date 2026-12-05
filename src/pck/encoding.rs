use encoding_rs::Encoding;

use crate::error::{PckError, Result};

use super::entry::bytes_to_hex;

#[derive(Clone, Copy, Debug)]
pub struct FilenameEncoding {
    encoding: &'static Encoding,
}

impl FilenameEncoding {
    pub fn for_label(label: &str) -> Result<Self> {
        let encoding = Encoding::for_label(label.trim().as_bytes()).ok_or_else(|| {
            PckError::input(format!(
                "unsupported filename encoding {label:?}; try gbk, utf-8, big5, or windows-1254"
            ))
        })?;
        Ok(Self { encoding })
    }

    pub fn gbk() -> Self {
        Self {
            encoding: encoding_rs::GBK,
        }
    }

    pub fn utf8() -> Self {
        Self {
            encoding: encoding_rs::UTF_8,
        }
    }

    pub fn name(self) -> &'static str {
        self.encoding.name()
    }

    pub fn decode(self, raw: &[u8]) -> Option<String> {
        self.encoding
            .decode_without_bom_handling_and_without_replacement(raw)
            .map(|value| value.into_owned())
    }

    pub fn decode_required(self, raw: &[u8]) -> Result<String> {
        self.decode(raw).ok_or_else(|| PckError::FilenameDecoding {
            encoding: self.name().to_owned(),
            raw: bytes_to_hex(raw),
        })
    }

    pub fn encode(self, path: &str) -> Result<Vec<u8>> {
        let (encoded, _, had_errors) = self.encoding.encode(path);
        if had_errors {
            return Err(PckError::FilenameEncoding {
                encoding: self.name().to_owned(),
                path: path.to_owned(),
            });
        }
        Ok(encoded.into_owned())
    }
}

impl Default for FilenameEncoding {
    fn default() -> Self {
        Self::gbk()
    }
}
