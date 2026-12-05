//! Declarative archive profiles. Loading takes a fresh snapshot of the profile
//! and its referenced key tables for the duration of one operation.
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Deserializer, de::DeserializeOwned};

use crate::{PckError, Result, sanitize_archive_path};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    schema_version: u32,
    pub id: String,
    pub extensions: Vec<String>,
    #[serde(default)]
    pub target_directories: bool,
    index_layout: Option<IndexLayout>,
    #[serde(default)]
    index_variants: Vec<IndexVariant>,
    pub lua: Option<LuaProfile>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            id: "generic".into(),
            extensions: vec!["package".into(), "patch".into()],
            target_directories: false,
            index_layout: None,
            index_variants: Vec::new(),
            lua: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LuaProfile {
    pub codec: LuaCodec,
    pub extensions: Vec<String>,
    #[serde(default)]
    pub executable_candidates: Vec<PathBuf>,
    pub key_hex: Option<String>,
    pub key_marker: Option<String>,
    pub key_length: Option<usize>,
    pub fallback_min_length: Option<usize>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub enum LuaCodec {
    #[serde(rename = "lua51-field-xor")]
    Lua51FieldXor,
}

type KeyTable = BTreeMap<u16, Vec<u8>>;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IndexLayout {
    flag_mask: u32,
    key_id_mask: u32,
}

impl IndexLayout {
    fn validate(self) -> Result<()> {
        let valid = |mask: u32| {
            mask != 0
                && mask.count_ones() <= 16
                && (mask >> mask.trailing_zeros()) == (1 << mask.count_ones()) - 1
        };
        if !valid(self.flag_mask)
            || !valid(self.key_id_mask)
            || self.flag_mask & self.key_id_mask != 0
        {
            return Err(PckError::input(
                "index masks must be disjoint, contiguous bit fields of 1–16 bits",
            ));
        }
        Ok(())
    }

    fn decode(self, word: u32) -> (u16, u16) {
        let field = |mask: u32| {
            ((word & mask)
                .checked_shr(mask.trailing_zeros())
                .unwrap_or_default()) as u16
        };
        (field(self.flag_mask), field(self.key_id_mask))
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IndexVariant {
    flag: u16,
    codec: IndexCodec,
    #[serde(default, deserialize_with = "deserialize_keys")]
    keys: KeyTable,
    keys_file: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum IndexCodec {
    Plain,
    XorRepeat,
}

const SCHEMA_VERSION: u32 = 1;

impl Profile {
    /// Read only the identity for a bundled profile picker. Companion key maps
    /// and unrelated JSON files in the same directory have no profile identity.
    pub fn bundled_id(path: &Path) -> Option<String> {
        #[derive(Deserialize)]
        struct Identity {
            id: String,
            schema_version: u32,
        }
        if path.extension()?.to_str()? != "json" {
            return None;
        }
        let identity: Identity = read_json(path).ok()?;
        (identity.schema_version == SCHEMA_VERSION && path.file_stem()?.to_str()? == identity.id)
            .then_some(identity.id)
    }

    /// Bare IDs resolve in the supplied resource directory. File selectors
    /// (including relative `./profile.json`) are always read as given.
    pub fn resolve(selector: &Path, bundled: &Path) -> Result<Self> {
        if let Some(id) = selector.to_str().filter(|value| valid_id(value)) {
            let profile = Self::load(&bundled.join(format!("{id}.json")))?;
            if profile.id != id {
                return Err(PckError::input(format!(
                    "profile {id:?} declares a different id {:?}",
                    profile.id
                )));
            }
            return Ok(profile);
        }
        Self::load(selector)
    }

    pub fn load(path: &Path) -> Result<Self> {
        let mut profile: Self = read_json(path)?;
        if profile.schema_version != SCHEMA_VERSION {
            return Err(PckError::input(format!(
                "unsupported profile schema_version {} in {}",
                profile.schema_version,
                path.display()
            )));
        }
        if !valid_id(&profile.id) {
            return Err(PckError::input(
                "invalid profile id (use ASCII letters, digits, hyphens, or underscores)",
            ));
        }
        normalize_extensions(&mut profile.extensions)?;
        match (profile.index_layout, profile.index_variants.is_empty()) {
            (None, true) => (),
            (Some(layout), false) => layout.validate()?,
            _ => {
                return Err(PckError::input(
                    "supply both index_layout and nonempty index_variants, or omit both",
                ));
            }
        }
        let mut seen = HashSet::new();
        for variant in &mut profile.index_variants {
            if !seen.insert(variant.flag) {
                return Err(PckError::input(format!(
                    "duplicate index flag {}",
                    variant.flag
                )));
            }
            if variant.codec == IndexCodec::Plain
                && (!variant.keys.is_empty() || variant.keys_file.is_some())
            {
                return Err(PckError::input(
                    "plain index codec cannot accept a key table",
                ));
            }
            if let Some(relative) = &variant.keys_file {
                let relative = relative_profile_path(relative)?;
                let parent = path.parent().unwrap_or(Path::new("."));
                let extra: ExternalKeys = read_json(&parent.join(relative))?;
                for (id, key) in extra.0 {
                    if variant.keys.insert(id, key).is_some() {
                        return Err(PckError::input(format!("duplicate index key ID {id:04x}")));
                    }
                }
            }
        }
        if let Some(lua) = &mut profile.lua {
            normalize_extensions(&mut lua.extensions)?;
            for candidate in &mut lua.executable_candidates {
                *candidate = relative_profile_path(candidate)?;
            }
            if let Some(key) = &lua.key_hex {
                decode_hex(key)?;
            }
            if let Some(marker) = &lua.key_marker
                && (marker.is_empty() || !marker.bytes().all(|b| (0x20..=0x7e).contains(&b)))
            {
                return Err(PckError::input(
                    "key_marker must be nonempty printable ASCII",
                ));
            }
            if lua.key_length == Some(0) || lua.fallback_min_length == Some(0) {
                return Err(PckError::input("Lua key lengths must be greater than zero"));
            }
        }
        Ok(profile)
    }

    /// Decode the variant and key ID in the header word with the selected
    /// profile's masks. With no layout, the reserved word remains opaque.
    pub fn index_key(&self, header_word: u32) -> Result<Option<&[u8]>> {
        let Some(layout) = self.index_layout else {
            return Ok(None);
        };
        let (flag, id) = layout.decode(header_word);
        let variant = self
            .index_variants
            .iter()
            .find(|v| v.flag == flag)
            .ok_or_else(|| {
                PckError::format(format!(
                    "profile {:?} does not recognize index flag {flag}",
                    self.id
                ))
            })?;
        match variant.codec {
            IndexCodec::Plain => Ok(None),
            IndexCodec::XorRepeat => variant
                .keys
                .get(&id)
                .map(|key| Some(key.as_slice()))
                .ok_or_else(|| {
                    PckError::format(format!(
                        "profile {:?} has no key for index flag {flag}, key ID {id:04x}",
                        self.id
                    ))
                }),
        }
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn normalize_extensions(items: &mut [String]) -> Result<()> {
    if items.is_empty() {
        return Err(PckError::input(
            "profile extensions must contain at least one suffix",
        ));
    }
    for extension in items {
        if !valid_id(extension) {
            return Err(PckError::input(format!(
                "invalid filename extension {extension:?}"
            )));
        }
        extension.make_ascii_lowercase();
    }
    Ok(())
}

fn relative_profile_path(path: &Path) -> Result<PathBuf> {
    let path = path
        .to_str()
        .ok_or_else(|| PckError::input("non-Unicode profile path"))?;
    sanitize_archive_path(path)
        .map_err(|_| PckError::input(format!("unsafe relative profile path {path:?}")))
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    const LIMIT: u64 = 4 * 1024 * 1024;
    let file = File::open(path)
        .map_err(|error| PckError::input(format!("cannot open {}: {error}", path.display())))?;
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(PckError::input(format!(
            "{} exceeds the 4 MiB profile file limit",
            path.display()
        )));
    }
    let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    serde_json::from_slice(json).map_err(|error| {
        PckError::input(format!(
            "invalid JSON configuration in {}: {error}",
            path.display()
        ))
    })
}

#[derive(Deserialize)]
#[serde(transparent)]
struct ExternalKeys(#[serde(deserialize_with = "deserialize_keys")] KeyTable);

fn deserialize_keys<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<KeyTable, D::Error> {
    use serde::de::Error;
    struct KeysVisitor;
    impl<'de> serde::de::Visitor<'de> for KeysVisitor {
        type Value = KeyTable;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a mapping from four-digit hex IDs to hex keys")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> std::result::Result<KeyTable, A::Error> {
            let mut keys = KeyTable::new();
            while let Some((id, encoded)) = map.next_entry::<String, String>()? {
                if id.len() != 4 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(A::Error::custom("index key ID must be four hex digits"));
                }
                let id = u16::from_str_radix(&id, 16).map_err(A::Error::custom)?;
                if keys
                    .insert(id, decode_hex(&encoded).map_err(A::Error::custom)?)
                    .is_some()
                {
                    return Err(A::Error::custom(format!("duplicate index key ID {id:04x}")));
                }
            }
            Ok(keys)
        }
    }
    deserializer.deserialize_map(KeysVisitor)
}

pub fn decode_hex(encoded: &str) -> Result<Vec<u8>> {
    if encoded.is_empty()
        || !encoded.len().is_multiple_of(2)
        || !encoded.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(PckError::input(
            "key must consist of nonempty hexadecimal byte pairs",
        ));
    }
    (0..encoded.len())
        .step_by(2)
        .map(|pos| {
            u8::from_str_radix(&encoded[pos..pos + 2], 16)
                .map_err(|_| PckError::input("invalid hex key"))
        })
        .collect()
}
