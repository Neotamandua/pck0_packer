use std::{fs, path::Path};

use pck0_packer::{
    analysis::LuaAnalyzer,
    profile::{LuaCodec, LuaProfile},
};

// Independently serialize a tiny 5.1 function with a real instruction and a string constant.
fn chunk(size_t: u8, key: &[u8]) -> Vec<u8> {
    let mut out = vec![27, b'L', b'u', b'a', 0x51, 0, 1, 4, size_t, 4, 8, 0];
    let mut field = |data: &[u8]| {
        out.extend(data.iter().enumerate().map(|(i, b)| {
            if key.is_empty() {
                *b
            } else {
                *b ^ key[i % key.len()]
            }
        }));
    };
    field(&5u64.to_le_bytes()[..usize::from(size_t)]);
    field(b"demo\0");
    field(&0i32.to_le_bytes());
    field(&0i32.to_le_bytes());
    for frame_field in [0, 0, 2, 2] {
        field(&[frame_field]);
    }
    field(&1i32.to_le_bytes());
    field(&0x0080_001eu32.to_le_bytes()); // RETURN
    field(&1i32.to_le_bytes());
    field(&[4]);
    field(&4u64.to_le_bytes()[..usize::from(size_t)]);
    field(b"abc\0");
    for count in [0i32, 1, 1, 0, 0] {
        field(&count.to_le_bytes()); // children, line count, first line, locals, upvalue names
    }
    out
}

fn profile() -> LuaProfile {
    LuaProfile {
        codec: LuaCodec::Lua51FieldXor,
        extensions: vec!["lua".into()],
        executable_candidates: vec!["client.data".into()],
        key_hex: None,
        key_marker: Some("example".into()),
        key_length: None,
        fallback_min_length: None,
    }
}

#[test]
fn decodes_both_abis_and_keeps_raw_payload() {
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("input");
    let decoded = dir.path().join("output");
    let key = b"example-source-key";
    fs::write(
        dir.path().join("client.data"),
        [b"\0other\0" as &[u8], key, b"\0"].concat(),
    )
    .unwrap();
    let analyzer = LuaAnalyzer::new(&profile(), dir.path(), None).unwrap();
    for width in [4, 8] {
        let encoded = chunk(width, key);
        fs::write(&raw, &encoded).unwrap();
        assert!(analyzer.analyze_file(&raw, &decoded).unwrap());
        assert_eq!(fs::read(&raw).unwrap(), encoded);
        assert_eq!(fs::read(&decoded).unwrap(), chunk(width, &[]));
    }
}

#[test]
fn standard_plaintext_unknown_and_malformed_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("input");
    let decoded = dir.path().join("output");
    let analyzer = LuaAnalyzer::new(&profile(), dir.path(), None).unwrap();
    fs::write(&raw, "return 3").unwrap();
    assert!(!analyzer.analyze_file(&raw, &decoded).unwrap());
    assert!(!decoded.exists());
    let good = chunk(4, &[]);
    fs::write(&raw, &good).unwrap();
    assert!(analyzer.analyze_file(&raw, &decoded).unwrap());
    assert_eq!(good, fs::read(&decoded).unwrap());
    fs::write(&raw, b"\x1bLua\x54").unwrap();
    assert!(analyzer.analyze_file(&raw, &decoded).is_err());
    fs::write(&raw, chunk(4, b"unavailable key")).unwrap();
    assert!(analyzer.analyze_file(&raw, &decoded).is_err());
    fs::write(&raw, &good[..good.len() - 3]).unwrap();
    assert!(analyzer.analyze_file(&raw, &decoded).is_err());
    assert_eq!(fs::read(&decoded).unwrap(), good);
}

#[test]
fn a_profile_can_supply_its_own_field_key() {
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("input");
    let decoded = dir.path().join("output");
    let mut spec = profile();
    spec.key_hex = Some("6e6577".into());
    fs::write(&raw, chunk(8, b"new")).unwrap();
    let analyzer = LuaAnalyzer::new(&spec, Path::new("unused"), None).unwrap();
    assert!(analyzer.analyze_file(&raw, &decoded).unwrap());
    assert_eq!(fs::read(&decoded).unwrap(), chunk(8, &[]));
}

#[test]
fn an_unavailable_decompiler_preserves_decoded_bytecode() {
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("input");
    let decoded = dir.path().join("output.lua");
    let jar = dir.path().join("invalid.jar");
    fs::write(&jar, "an invalid JAR fixture").unwrap();
    fs::write(&raw, chunk(4, &[])).unwrap();
    let analyzer = LuaAnalyzer::new(&profile(), dir.path(), Some(&jar)).unwrap();
    let err = analyzer.analyze_file(&raw, &decoded).unwrap_err();
    assert!(err.to_string().contains("decoded bytecode was saved"));
    assert_eq!(fs::read(decoded).unwrap(), chunk(4, &[]));
    assert!(!dir.path().join("output.lua.source.lua").exists());
}

#[test]
fn decodes_a_chunk_in_memory_and_skips_other_data() {
    let dir = tempfile::tempdir().unwrap();
    let key = b"example-source-key";
    fs::write(
        dir.path().join("client.data"),
        [b"\0other\0" as &[u8], key, b"\0"].concat(),
    )
    .unwrap();
    let analyzer = LuaAnalyzer::new(&profile(), dir.path(), None).unwrap();
    let mut encoded = chunk(4, key);
    assert!(analyzer.decode_chunk(&mut encoded).unwrap());
    assert_eq!(encoded, chunk(4, &[]));
    let mut text = b"print('plain')".to_vec();
    assert!(!analyzer.decode_chunk(&mut text).unwrap());
    assert_eq!(text, b"print('plain')");
}
