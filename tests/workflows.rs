mod common;

use std::{fs, path::Path, sync::Mutex};

use common::{FixtureEntry, build_archive, set_u32, write_fixture};
use pck0_packer::{
    ExtractionOptions, FilenameEncoding, PckArchive, PckError, Profile, extract_archive,
    repack_directory_with_profile, run_extraction, verify_archive_with_profile,
};
use tempfile::tempdir;

fn routed(root: &Path) -> ExtractionOptions {
    let path = root.join("profile.json");
    fs::write(
        &path,
        r#"{"schema_version":1,"id":"toy","extensions":["arc"],"target_directories":true}"#,
    )
    .unwrap();
    ExtractionOptions {
        profile: Profile::load(&path).unwrap(),
        jobs: 3,
        ..Default::default()
    }
}

fn targeted(inner: &str, target: &str, payload: &[u8]) -> FixtureEntry {
    FixtureEntry::new(format!("{inner}\0{target}"), payload)
        .with_patch_target_offset((inner.len() + 1) as u16)
}

#[test]
fn repacked_encrypted_index_decodes_independently_across_records() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let profile = root.join("keyed.json");
    fs::write(
        &profile,
        r#"{"schema_version":1,"id":"keyed","extensions":["arc"],
        "index_layout":{"flag_mask":65535,"key_id_mask":4294901760},
        "index_variants":[{"flag":9,"codec":"xor-repeat","keys":{"0001":"215472"}}]}"#,
    )
    .unwrap();
    let options = ExtractionOptions {
        profile: Profile::load(&profile).unwrap(),
        ..Default::default()
    };
    let apply_mask = |bytes: &mut [u8]| {
        let end = u32::from_le_bytes(bytes[14..18].try_into().unwrap()) as usize;
        for (i, b) in bytes[19..end].iter_mut().enumerate() {
            *b ^= [0x21, 0x54, 0x72][i % 3];
        }
    };
    let archive = root.join("example.arc");
    let raw = root.join("raw");
    let encrypted = root.join("rebuilt.arc");
    let mut bytes = build_archive(&[
        FixtureEntry::new(b"first", b"old"),
        FixtureEntry::new(b"second", b"keep"),
    ]);
    set_u32(&mut bytes, 6, 0x10009);
    apply_mask(&mut bytes);
    fs::write(&archive, bytes).unwrap();
    assert!(
        run_extraction(&archive, &raw, &options, |_| {})
            .unwrap()
            .errors
            .is_empty()
    );
    fs::write(raw.join("first"), b"edited").unwrap();
    repack_directory_with_profile(
        &archive,
        &raw,
        &encrypted,
        options.encoding,
        true,
        &options.profile,
    )
    .unwrap();
    assert!(
        verify_archive_with_profile(&encrypted, options.encoding, &options.profile)
            .unwrap()
            .is_valid()
    );
    let mut rebuilt = fs::read(encrypted).unwrap();
    assert_eq!(
        u32::from_le_bytes(rebuilt[6..10].try_into().unwrap()),
        0x10009
    );
    apply_mask(&mut rebuilt);
    let plain = root.join("plain.arc");
    fs::write(&plain, rebuilt).unwrap();
    let check = root.join("check");
    extract_archive(plain, &check, options.encoding).unwrap();
    assert_eq!(fs::read(check.join("first")).unwrap(), b"edited");
    assert_eq!(fs::read(check.join("second")).unwrap(), b"keep");
}

#[test]
fn targeted_and_loose_entries_share_extraction_verification_and_repack_rules() {
    let tmp = tempdir().unwrap();
    let opt = routed(tmp.path());
    let source = tmp.path().join("patch.arc");
    let raw = tmp.path().join("raw");
    write_fixture(
        &source,
        &[
            targeted("inner", "first.pkg", b"one"),
            targeted("inner", "second.pkg", b"two"),
            FixtureEntry::new(b"loose", b"three"),
        ],
    );
    assert!(
        verify_archive_with_profile(&source, opt.encoding, &opt.profile)
            .unwrap()
            .is_valid()
    );
    let report = run_extraction(&source, &raw, &opt, |_| {}).unwrap();
    assert_eq!(report.files_extracted, 3);
    assert!(report.errors.is_empty());
    assert_eq!(fs::read(raw.join("second.pkg/inner")).unwrap(), b"two");
    assert_eq!(fs::read(raw.join("loose")).unwrap(), b"three");
    fs::write(raw.join("first.pkg/inner"), b"edit").unwrap();
    let rebuilt = tmp.path().join("rebuilt.arc");
    let before = PckArchive::open(&source, opt.encoding).unwrap();
    let after =
        repack_directory_with_profile(&source, &raw, &rebuilt, opt.encoding, true, &opt.profile)
            .unwrap();
    for entry in &before.entries {
        assert!(
            after.entries.iter().any(|e| e.raw_name == entry.raw_name
                && e.patch_target_offset == entry.patch_target_offset)
        );
    }
    let output = tmp.path().join("again");
    assert!(
        run_extraction(&rebuilt, &output, &opt, |_| {})
            .unwrap()
            .errors
            .is_empty()
    );
    assert_eq!(fs::read(output.join("first.pkg/inner")).unwrap(), b"edit");
    for collision in [
        FixtureEntry::new(b"FIRST.PKG/inner", b"x"),
        FixtureEntry::new(b"FIRST.PKG", b"x"),
        targeted("file", "../escape", b"x"),
    ] {
        write_fixture(
            &source,
            &[targeted("inner", "first.pkg", b"one"), collision],
        );
        assert!(
            !verify_archive_with_profile(&source, opt.encoding, &opt.profile)
                .unwrap()
                .is_valid()
        );
        assert!(run_extraction(&source, &tmp.path().join("bad"), &opt, |_| {}).is_err());
        assert!(!tmp.path().join("bad/first.pkg/inner").exists());
    }
}

#[test]
fn batch_continues_after_corrupt_archives_and_payloads_and_protects_source() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("install");
    fs::create_dir_all(root.join("nested")).unwrap();
    let output = tmp.path().join("out");
    let mut opt = routed(tmp.path());
    opt.batch = true;
    fs::write(root.join("broken.arc"), b"bad archive").unwrap();
    fs::write(root.join("ignored.other"), b"unrelated").unwrap();
    let mut bytes = build_archive(&[
        FixtureEntry::new(b"bad", b"x"),
        FixtureEntry::new(b"good", b"ok"),
    ]);
    set_u32(&mut bytes, 19 + 10, 100);
    fs::write(root.join("nested/one.ARC"), bytes).unwrap();
    write_fixture(&root.join("two.arc"), &[FixtureEntry::new(b"good", b"ok2")]);
    assert!(run_extraction(&root, &root.join("out"), &opt, |_| {}).is_err());
    assert!(!root.join("out").exists());
    let events = Mutex::new(Vec::new());
    let report = run_extraction(&root, &output, &opt, |e| events.lock().unwrap().push(e)).unwrap();
    assert_eq!(
        (
            report.archives,
            report.files_extracted,
            report.bytes_extracted,
            report.errors.len()
        ),
        (3, 2, 5, 2)
    );
    assert!(
        events
            .into_inner()
            .unwrap()
            .iter()
            .any(|e| e.completed == 2 && e.total == 2)
    );
    assert_eq!(fs::read(output.join("nested/one.ARC/good")).unwrap(), b"ok");
    assert!(!output.join("nested/one.ARC/bad").exists());
    assert_eq!(fs::read(output.join("two.arc/good")).unwrap(), b"ok2");
    opt.jobs = 65;
    assert!(run_extraction(&root, &output, &opt, |_| {}).is_err());
}

#[test]
fn legacy_single_extraction_preserves_typed_errors_and_stops_at_corruption() {
    let tmp = tempdir().unwrap();
    let source = tmp.path().join("bad.arc");
    let output = tmp.path().join("raw");
    let mut bytes = build_archive(&[
        FixtureEntry::new(b"bad", b"x"),
        FixtureEntry::new(b"later", b"unused"),
    ]);
    set_u32(&mut bytes, 19 + 10, 3);
    fs::write(&source, bytes).unwrap();
    assert!(matches!(
        extract_archive(&source, &output, FilenameEncoding::utf8()),
        Err(PckError::SizeMismatch { .. })
    ));
    assert!(!output.join("later").exists());
}

#[test]
fn single_extraction_checks_asset_root_and_sidecar_overlaps_before_writes() {
    let tmp = tempdir().unwrap();
    let install = tmp.path().join("install");
    fs::create_dir(&install).unwrap();
    let source = install.join("sample.arc");
    write_fixture(&source, &[FixtureEntry::new(b"member", b"data")]);
    let raw = tmp.path().join("raw");
    let mut opt = routed(tmp.path());
    opt.assets_root = Some(install.clone());
    assert!(run_extraction(&source, &install.join("raw"), &opt, |_| {}).is_err());
    opt.analysis_dir = Some(install.join("sidecars"));
    assert!(run_extraction(&source, &raw, &opt, |_| {}).is_err());
    opt.analysis_dir = Some(raw.join("sidecars"));
    assert!(run_extraction(&source, &raw, &opt, |_| {}).is_err());
    assert!(!raw.exists());
    assert!(!install.join("sidecars").exists());
    assert!(!install.join("raw").exists());
}
