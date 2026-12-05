//! Optional analysis of Lua 5.1 binary chunks. The archive payload stays untouched.
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
};

use tempfile::NamedTempFile;

use crate::{
    PckError, Result,
    profile::{LuaProfile, decode_hex},
};

const LUA_MAGIC: &[u8] = b"\x1bLua";
const MAX_CHUNK: u64 = 128 * 1024 * 1024;
const MAX_KEY_SOURCE: u64 = 256 * 1024 * 1024;

pub struct LuaAnalyzer {
    profile: LuaProfile,
    assets_root: PathBuf,
    jar: Option<PathBuf>,
    key: OnceLock<std::result::Result<Vec<u8>, String>>,
}

impl LuaAnalyzer {
    /// Share one analyzer across extraction workers; each operation gets a fresh profile and key.
    pub fn new(profile: &LuaProfile, assets_root: &Path, unluac: Option<&Path>) -> Result<Self> {
        let jar = unluac.map(fs::canonicalize).transpose()?;
        if jar.as_ref().is_some_and(|path| !path.is_file()) {
            return Err(PckError::input("the decompiler JAR must be a file"));
        }
        Ok(Self {
            profile: profile.clone(),
            assets_root: assets_root.to_path_buf(),
            jar,
            key: OnceLock::new(),
        })
    }

    /// Decode a Lua 5.1 chunk in place. Returns false, leaving the data untouched,
    /// when it is not a Lua binary chunk; plaintext chunks are returned as they are.
    pub fn decode_chunk(&self, chunk: &mut [u8]) -> Result<bool> {
        if !chunk.starts_with(LUA_MAGIC) {
            return Ok(false);
        }
        if walk_chunk(chunk, &[]).is_err() {
            // Header fields are always clear. Diagnose an unsupported ABI before looking for a key.
            Layout::read(chunk)?;
            let key = self
                .key
                .get_or_init(|| self.read_key().map_err(|e| e.to_string()));
            let key = key.as_ref().map_err(PckError::input)?;
            walk_chunk(chunk, key).map_err(|e| {
                PckError::format(format!(
                    "Lua field decoding failed ({e}); check the key and input"
                ))
            })?;
        }
        Ok(true)
    }

    /// Return false for a non-bytecode member. The caller owns output-root containment.
    pub fn analyze_file(&self, raw: &Path, destination: &Path) -> Result<bool> {
        let mut file = File::open(raw)?;
        let mut magic = Vec::new();
        (&mut file).take(4).read_to_end(&mut magic)?;
        if magic != LUA_MAGIC {
            return Ok(false);
        }
        file.take(MAX_CHUNK - 3).read_to_end(&mut magic)?;
        if magic.len() as u64 > MAX_CHUNK {
            return Err(PckError::input("Lua chunk exceeds the analysis size limit"));
        }
        let mut chunk = magic;
        self.decode_chunk(&mut chunk)?;

        let parent = destination
            .parent()
            .ok_or_else(|| PckError::input("missing analysis directory"))?;
        let mut decoded = NamedTempFile::new_in(parent)?;
        decoded.write_all(&chunk)?;
        decoded.persist(destination).map_err(|e| e.error)?;
        if let Some(jar) = &self.jar {
            let output = NamedTempFile::new_in(parent)?;
            let diagnostics = NamedTempFile::new_in(parent)?;
            // Some Windows Java launchers reject a canonical \\?\ path in the
            // -jar position. Resolve its filename from the explicit JAR's directory.
            let status = Command::new("java")
                .current_dir(jar.parent().expect("canonical JAR directory"))
                .arg("-jar")
                .arg(jar.file_name().expect("canonical JAR filename"))
                .arg(fs::canonicalize(destination)?)
                .stdin(Stdio::null())
                .stdout(output.reopen()?)
                .stderr(diagnostics.reopen()?)
                .status()
                .map_err(|e| {
                    PckError::input(format!(
                        "could not start Java for unluac ({e}); decoded bytecode was saved"
                    ))
                })?;
            if !status.success() || output.as_file().metadata()?.len() == 0 {
                let mut message = Vec::new();
                diagnostics.as_file().take(2048).read_to_end(&mut message)?;
                return Err(PckError::format(format!(
                    "unluac produced no usable source ({status}); decoded bytecode was saved. {}",
                    String::from_utf8_lossy(&message).trim()
                )));
            }
            let mut path = OsString::from(destination);
            path.push(".source.lua");
            output.persist(path).map_err(|e| e.error)?;
        }
        Ok(true)
    }

    fn read_key(&self) -> Result<Vec<u8>> {
        if let Some(key) = &self.profile.key_hex {
            let bytes = decode_hex(key)?;
            if bytes.is_empty() {
                return Err(PckError::input("the Lua field key is empty"));
            }
            return Ok(bytes);
        }
        let root = fs::canonicalize(&self.assets_root)?;
        let mut longest = Vec::new();
        for candidate in &self.profile.executable_candidates {
            let file = match fs::canonicalize(root.join(candidate)) {
                Ok(file) => file,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            if !file.starts_with(&root) || !file.is_file() {
                return Err(PckError::input(
                    "invalid Lua key source under the assets root",
                ));
            }
            let mut data = Vec::new();
            File::open(file)?
                .take(MAX_KEY_SOURCE + 1)
                .read_to_end(&mut data)?;
            if data.len() as u64 > MAX_KEY_SOURCE {
                return Err(PckError::input(
                    "Lua key source exceeds the scan size limit",
                ));
            }
            for run in data.split(|b| !(0x20..=0x7e).contains(b)) {
                if self.profile.key_length.is_some_and(|n| n != run.len()) {
                    continue;
                }
                if self
                    .profile
                    .key_marker
                    .as_ref()
                    .is_some_and(|m| run.starts_with(m.as_bytes()))
                {
                    return Ok(run.to_vec());
                }
                if self
                    .profile
                    .fallback_min_length
                    .is_some_and(|n| run.len() >= n)
                    && run.len() > longest.len()
                {
                    longest = run.to_vec();
                }
            }
        }
        if longest.is_empty() {
            Err(PckError::input(
                "no matching Lua field key found; check the profile and assets root",
            ))
        } else {
            Ok(longest)
        }
    }
}

#[derive(Clone, Copy)]
struct Layout {
    little_endian: bool,
    int: usize,
    size_t: usize,
    instruction: usize,
    number: usize,
}

impl Layout {
    fn read(data: &[u8]) -> Result<Self> {
        if data.get(..6) != Some(b"\x1bLua\x51\0") || data.len() < 12 {
            return Err(PckError::format("expected a standard Lua 5.1 chunk header"));
        }
        if data[6] > 1
            || !matches!(data[7], 4 | 8)
            || !matches!(data[8], 4 | 8)
            || data[9] != 4
            || !matches!(data[10], 4 | 8)
            || data[11] > 1
        {
            return Err(PckError::format("unsupported Lua 5.1 ABI"));
        }
        Ok(Self {
            little_endian: data[6] == 1,
            int: usize::from(data[7]),
            size_t: usize::from(data[8]),
            instruction: usize::from(data[9]),
            number: usize::from(data[10]),
        })
    }
}

fn walk_chunk(data: &mut [u8], key: &[u8]) -> Result<()> {
    let layout = Layout::read(data)?;
    let mut reader = Chunk {
        data,
        key,
        at: 12,
        layout,
    };
    reader.prototype(0)?;
    if reader.at != reader.data.len() {
        return Err(PckError::format("trailing bytes in Lua chunk"));
    }
    Ok(())
}

struct Chunk<'a> {
    data: &'a mut [u8],
    key: &'a [u8],
    at: usize,
    layout: Layout,
}

impl Chunk<'_> {
    // Each serialized field restarts its key stream. Arrays are serialized as one field.
    fn field(&mut self, len: usize) -> Result<&[u8]> {
        let end = self
            .at
            .checked_add(len)
            .filter(|&end| end <= self.data.len())
            .ok_or_else(|| PckError::format("truncated Lua field"))?;
        let bytes = &mut self.data[self.at..end];
        self.at = end;
        for (byte, key) in bytes.iter_mut().zip(self.key.iter().cycle()) {
            *byte ^= key;
        }
        Ok(bytes)
    }

    fn integer(&mut self, width: usize) -> Result<usize> {
        let little = self.layout.little_endian;
        let bytes = self.field(width)?;
        let mut raw = [0; 8];
        let n = if little {
            raw[..width].copy_from_slice(bytes);
            u64::from_le_bytes(raw)
        } else {
            raw[8 - width..].copy_from_slice(bytes);
            u64::from_be_bytes(raw)
        };
        usize::try_from(n).map_err(|_| PckError::format("oversized Lua integer"))
    }

    fn count(&mut self) -> Result<usize> {
        let n = self.integer(self.layout.int)?;
        if n > self.data.len() - self.at {
            return Err(PckError::format("Lua count exceeds remaining payload"));
        }
        Ok(n)
    }

    fn string(&mut self) -> Result<()> {
        let len = self.integer(self.layout.size_t)?;
        if len != 0 && self.field(len)?.last() != Some(&0) {
            return Err(PckError::format("unterminated Lua string"));
        }
        Ok(())
    }

    fn vector(&mut self, width: usize) -> Result<()> {
        let bytes = self
            .count()?
            .checked_mul(width)
            .ok_or_else(|| PckError::format("oversized Lua array"))?;
        self.field(bytes)?;
        Ok(())
    }

    fn prototype(&mut self, depth: usize) -> Result<()> {
        if depth >= 128 {
            return Err(PckError::format(
                "Lua function nesting exceeds analysis limit",
            ));
        }
        self.string()?;
        self.field(self.layout.int)?; // first source line
        self.field(self.layout.int)?; // last source line
        self.field(1)?; // upvalue count
        let parameters = self.integer(1)?;
        let vararg = self.integer(1)?;
        let stack = self.integer(1)?;
        if !(1..=250).contains(&stack) || parameters > stack || vararg > 7 {
            return Err(PckError::format("invalid Lua function frame"));
        }
        self.vector(self.layout.instruction)?;
        for _ in 0..self.count()? {
            match self.integer(1)? {
                0 => (),
                1 if self.integer(1)? <= 1 => (),
                3 => {
                    self.field(self.layout.number)?;
                }
                4 => self.string()?,
                _ => return Err(PckError::format("invalid Lua constant")),
            }
        }
        for _ in 0..self.count()? {
            self.prototype(depth + 1)?;
        }
        self.vector(self.layout.int)?; // debug source lines
        for _ in 0..self.count()? {
            self.string()?;
            self.field(self.layout.int)?;
            self.field(self.layout.int)?;
        }
        for _ in 0..self.count()? {
            self.string()?;
        }
        Ok(())
    }
}
