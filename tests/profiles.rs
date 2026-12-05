mod common;

use std::{fs, path::Path};

use common::{FixtureEntry, HEADER_SIZE, build_archive, set_u32};
use pck0_packer::{FilenameEncoding, PckArchive, Profile};
use serde_json::{Value, json};
use tempfile::tempdir;

fn example() -> Value {
    json!({
        "schema_version": 1, "id": "sample", "extensions": ["ARC"],
        "index_layout": {"flag_mask": 0xff0000u32, "key_id_mask": 0xffff},
        "index_variants": [
            {"flag": 0, "codec": "plain"},
            {"flag": 7, "codec": "xor-repeat", "keys_file": "keys.json"}
        ]
    })
}

fn write_json(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

#[test]
fn profile_loads_each_operation_and_decrypts_only_the_continuous_index() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("sample.json");
    let keys_path = dir.path().join("keys.json");
    write_json(&path, &example());
    write_json(&keys_path, &json!({"1234":"18f029"}));
    let profile = Profile::resolve(Path::new("sample"), dir.path()).unwrap();
    assert_eq!(profile.extensions, ["arc"]);

    let mut bytes = build_archive(&[
        FixtureEntry::new(b"first", b"alpha"),
        FixtureEntry::new(b"some/record\0outer", b"beta").with_patch_target_offset(12),
    ]);
    set_u32(&mut bytes, 6, 0x071234);
    let archive_path = dir.path().join("demo.arc");
    fs::write(&archive_path, &bytes).unwrap();
    let encoding = FilenameEncoding::utf8();
    let expected = PckArchive::open(&archive_path, encoding).unwrap();
    let table_end = expected.header.header_size as usize;
    for (i, b) in bytes[HEADER_SIZE..table_end].iter_mut().enumerate() {
        *b ^= [0x18, 0xf0, 0x29][i % 3];
    }
    fs::write(&archive_path, bytes).unwrap();
    let open = |p| PckArchive::open_with_profile(&archive_path, encoding, p);
    assert_eq!(open(&profile).unwrap(), expected);

    write_json(&keys_path, &json!({"abcd":"01"}));
    assert_eq!(open(&profile).unwrap(), expected);
    let reloaded = Profile::resolve(&path, Path::new("unused")).unwrap();
    assert!(
        open(&reloaded)
            .unwrap_err()
            .to_string()
            .contains("key ID 1234")
    );
    let unrecognized = reloaded.index_key(8 << 16).unwrap_err();
    assert!(unrecognized.to_string().contains("index flag 8"));
}

#[test]
fn validates_profiles_before_reading_any_archive() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("sample.json");
    let assert_invalid = |profile: &Value, message: &str| {
        write_json(&path, profile);
        let error = Profile::load(&path).unwrap_err().to_string();
        assert!(error.contains(message), "unexpected error: {error}");
    };
    let mut profile = example();
    profile["index_layout"]["key_id_mask"] = json!(0x00ff00f0);
    assert_invalid(&profile, "index masks");
    let mut profile = example();
    profile["index_variants"][1]["keys_file"] = json!("../escaped.json");
    assert_invalid(&profile, "unsafe");
    let mut profile = example();
    profile["index_variants"][1]["keys"] = json!({"aBcd":"1234"});
    let keys = dir.path().join("keys.json");
    write_json(&keys, &json!({"abcD":"98"}));
    assert_invalid(&profile, "duplicate index key ID abcd");
    fs::write(&keys, r#"{"1234":"98","1234":"42"}"#).unwrap();
    assert_invalid(&example(), "duplicate index key ID 1234");
    write_json(&keys, &json!({"1234":""}));
    assert_invalid(&example(), "hexadecimal byte pairs");
}

#[test]
fn an_explicit_profile_can_leave_the_header_opaque() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("profile.json");
    // UTF-8 JSON files saved by Windows PowerShell may carry a byte-order mark.
    fs::write(
        &path,
        b"\xef\xbb\xbf{\"schema_version\":1,\"id\":\"generic\",\"extensions\":[\"dat\"]}",
    )
    .unwrap();
    let profile = Profile::load(&path).unwrap();
    assert_eq!(profile.extensions, ["dat"]);
    assert!(profile.index_key(u32::MAX).unwrap().is_none());
    assert!(Profile::resolve(Path::new("profile"), dir.path()).is_err());
}

#[test]
fn bundled_index_data_recognizes_known_releases() {
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/profiles");
    let profile = Profile::resolve(Path::new("9yin"), &bundled).unwrap();
    assert!(profile.index_key(0xffff0000).unwrap().is_none());
    for id in [0x0120u32, 0x0620, 0x5fa5, 0xffb1] {
        assert!(
            !profile
                .index_key((id << 16) | 4)
                .unwrap()
                .unwrap()
                .is_empty()
        );
    }
    assert!(
        profile
            .index_key(0xface0004)
            .unwrap_err()
            .to_string()
            .contains("face")
    );
}
