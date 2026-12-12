// SPDX-License-Identifier: MIT
//! Small synthetic archives exercise the same admission and cache verifier.
//! No synthetic fixture is executed or credited as a real workerd runtime.
use super::*;
use flate2::{write::GzEncoder, Compression};
use serde_json::json;
use std::{fs, io::Write};
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn selected() -> Profile {
    serde_json::from_str::<Lock>(LOCK)
        .unwrap()
        .packages
        .into_iter()
        .find(|p| p.platform == platform().unwrap())
        .unwrap()
}
fn fixture() -> crate::deck_assets::Stage {
    let owned =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    fs::create_dir_all(owned.path.join("tools/bentoo-cli")).unwrap();
    fs::write(
        owned.path.join("tools/bentoo-cli/worker-tools.lock.json"),
        LOCK,
    )
    .unwrap();
    owned
}
fn native(profile: &Profile) -> Vec<u8> {
    let mut bytes = vec![0; 256];
    if profile.os == "win32" {
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60..64].copy_from_slice(&128u32.to_le_bytes());
        bytes[128..132].copy_from_slice(b"PE\0\0");
        bytes[132..134].copy_from_slice(&0x8664u16.to_le_bytes());
        bytes[152..154].copy_from_slice(&0x20bu16.to_le_bytes());
    } else {
        bytes[..6].copy_from_slice(b"\x7fELF\x02\x01");
        bytes[18..20]
            .copy_from_slice(&(if profile.cpu == "x64" { 62u16 } else { 183u16 }).to_le_bytes());
    }
    bytes
}
fn members(profile: &Profile) -> Vec<(String, Vec<u8>, u8, u32)> {
    vec![(format!("package/{}",profile.executable),native(profile),b'0',0o644),("package/package.json".into(),serde_json::to_vec(&json!({"name":profile.name,"version":VERSION,"os":[profile.os],"cpu":[profile.cpu],"license":"Apache-2.0","engines":{"node":">=16"}})).unwrap(),b'0',0o644),("package/README.md".into(),b"Public native workerd fixture; never executed.\n".to_vec(),b'0',0o644)]
}
fn compress(bytes: &[u8]) -> Vec<u8> {
    let mut gzip = GzEncoder::new(vec![], Compression::fast());
    gzip.write_all(bytes).unwrap();
    gzip.finish().unwrap()
}
fn tar(rows: &[(String, Vec<u8>, u8, u32)]) -> Vec<u8> {
    let mut out = tar::Builder::new(vec![]);
    for (name, bytes, kind, mode) in rows {
        let mut header = tar::Header::new_ustar();
        header.set_size(bytes.len() as u64);
        header.set_mode(*mode);
        header.set_entry_type(tar::EntryType::new(*kind));
        let raw = header.as_mut_bytes();
        assert!(name.len() < 100);
        raw[..100].fill(0);
        raw[..name.len()].copy_from_slice(name.as_bytes());
        header.set_cksum();
        out.append(&header, bytes.as_slice()).unwrap();
    }
    out.finish().unwrap();
    out.into_inner().unwrap()
}
fn archive(profile: &mut Profile, rows: &[(String, Vec<u8>, u8, u32)]) -> Vec<u8> {
    let bytes = compress(&tar(rows));
    profile.unpacked_size = rows.iter().map(|(_, b, _, _)| b.len() as u64).sum();
    profile.integrity = format!("sha512-{}", STANDARD.encode(Sha512::digest(&bytes)));
    bytes
}
fn receipt_fixture() -> (crate::deck_assets::Stage, Profile, PathBuf, ToolReceipt) {
    let owned = fixture();
    let mut profile = selected();
    let rows = members(&profile);
    let bytes = archive(&mut profile, &rows);
    let lock = lock(&owned.path).unwrap();
    let parent = crate::artifact_output::ensure_directory(&owned.path.join("tool-cache")).unwrap();
    let destination = parent.path().join("synthetic-bundle");
    cache::install(&owned.path, &parent, &destination, &profile, &lock, &bytes).unwrap();
    let receipt = cache::verify(&destination, &profile, &lock).unwrap();
    (owned, profile, destination, receipt)
}
fn footprint(path: &Path) -> BTreeMap<String, (bool, String)> {
    fn walk(root: &Path, path: &Path, out: &mut BTreeMap<String, (bool, String)>) {
        for e in fs::read_dir(path).unwrap() {
            let e = e.unwrap();
            let p = e.path();
            let metadata = fs::symlink_metadata(&p).unwrap();
            let name = p.strip_prefix(root).unwrap().to_string_lossy().into_owned();
            if metadata.is_dir() {
                out.insert(name, (true, String::new()));
                walk(root, &p, out)
            } else {
                out.insert(name, (false, hash(fs::read(p).unwrap())));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(path, path, &mut out);
    out
}

#[test]
fn workerd_lock_has_only_reviewed_native_platforms_not_node_umbrella() {
    let lock = lock(&root()).unwrap();
    assert_eq!(lock.packages.len(), 5);
    assert_eq!(lock.version, VERSION);
    for p in &lock.packages {
        assert!(p.name.starts_with("@cloudflare/workerd-"));
        assert!(p
            .url
            .starts_with("https://registry.npmjs.org/@cloudflare/workerd-"));
        assert!(p.unpacked_size < FILE_LIMIT);
        assert_eq!(p.admitted, p.os != "darwin");
        assert_eq!(
            STANDARD
                .decode(p.integrity.strip_prefix("sha512-").unwrap())
                .unwrap()
                .len(),
            64
        );
    }
    assert_eq!(ARCHIVE_LIMIT, 128 * 1024 * 1024);
    assert_eq!(FILE_LIMIT, 192 * 1024 * 1024);
    let deps = fs::read_to_string(root().join("tools/bentoo-cli/src/deps.rs")).unwrap();
    assert!(
        deps.contains("const FILE_LIMIT: u64 = 96 * 1024 * 1024;"),
        "original browser package limit remains unchanged"
    );
}
#[test]
fn workerd_sri_exact_members_modes_and_platform_metadata_are_independent() {
    let mut profile = selected();
    let rows = members(&profile);
    let bytes = archive(&mut profile, &rows);
    let manifest = archive::inspect(&bytes, &profile, None).unwrap();
    assert_eq!(manifest.len(), 3);
    assert_eq!(manifest[&profile.executable].sha256, hash(native(&profile)));
    let mut wrong = bytes.clone();
    wrong[12] ^= 1;
    assert!(archive::inspect(&wrong, &profile, None).is_err());
    for mutation in [
        "unknown",
        "duplicate",
        "link",
        "parent",
        "postinstall",
        "architecture",
        "setuid",
    ] {
        let mut p = selected();
        let mut rows = members(&p);
        match mutation {
            "unknown" => rows.push(("package/extra".into(), vec![1], b'0', 0o644)),
            "duplicate" => rows.push(rows[1].clone()),
            "link" => rows[0].2 = b'2',
            "parent" => rows[0].0 = "package/../outside".into(),
            "postinstall" => {
                let mut j: serde_json::Value = serde_json::from_slice(&rows[1].1).unwrap();
                j["scripts"] = json!({"postinstall":"node install.js"});
                rows[1].1 = serde_json::to_vec(&j).unwrap()
            }
            "architecture" => rows[0].1 = b"#!/usr/bin/env node\n".to_vec(),
            "setuid" => rows[0].3 = 0o4755,
            _ => unreachable!(),
        }
        let bytes = archive(&mut p, &rows);
        assert!(archive::inspect(&bytes, &p, None).is_err(), "{mutation}");
    }
}
#[test]
fn workerd_gzip_tar_tails_and_native_member_size_are_bounded() {
    let mut p = selected();
    let rows = members(&p);
    let normal = tar(&rows);
    let mut trailing = normal.clone();
    trailing.extend_from_slice(b"hidden nonzero tail");
    let bytes = compress(&trailing);
    p.unpacked_size = rows.iter().map(|r| r.1.len() as u64).sum();
    p.integrity = format!("sha512-{}", STANDARD.encode(Sha512::digest(&bytes)));
    assert!(archive::inspect(&bytes, &p, None).is_err());
    let mut bytes = compress(&normal);
    bytes.extend_from_slice(&compress(b"second gzip member"));
    p.integrity = format!("sha512-{}", STANDARD.encode(Sha512::digest(&bytes)));
    assert!(archive::inspect(&bytes, &p, None).is_err());
    let mut huge = normal;
    let mut header = tar::Header::new_ustar();
    header.as_mut_bytes().copy_from_slice(&huge[..512]);
    header.set_size(FILE_LIMIT + 1);
    header.set_cksum();
    huge[..512].copy_from_slice(header.as_bytes());
    let bytes = compress(&huge);
    p.integrity = format!("sha512-{}", STANDARD.encode(Sha512::digest(&bytes)));
    p.unpacked_size = FILE_LIMIT + 1 + 4096;
    assert!(archive::inspect(&bytes, &p, None).is_err());
}
#[test]
fn workerd_cache_derives_expected_exe_from_archive_and_refuses_every_tamper() {
    for mutation in ["exe", "archive", "receipt", "extra", "hardlink"] {
        let (owned, p, path, proof) = receipt_fixture();
        assert_eq!(proof.executable_sha256, hash(native(&p)));
        match mutation {
            "exe" => fs::write(path.join(&p.executable), b"different installed bytes").unwrap(),
            "archive" => fs::write(path.join(SOURCE), b"not the locked archive").unwrap(),
            "receipt" => fs::write(path.join(RECEIPT), b"{}").unwrap(),
            "extra" => fs::write(path.join("unreviewed"), b"extra").unwrap(),
            "hardlink" => {
                let external = owned.path.join("alias");
                fs::hard_link(path.join("README.md"), external).unwrap()
            }
            _ => unreachable!(),
        }
        let before = footprint(&path);
        assert!(
            cache::verify(&path, &p, &lock(&owned.path).unwrap()).is_err(),
            "{mutation}"
        );
        assert_eq!(
            before,
            footprint(&path),
            "verification is read-only even for bad caches"
        );
    }
}
#[test]
fn workerd_readonly_missing_and_bad_cache_never_create_repair_or_delete() {
    let owned = fixture();
    let before = footprint(&owned.path);
    let error = match prepare(&owned.path, false) {
        Err(e) => e,
        Ok(_) => panic!("missing real tool unexpectedly passed"),
    };
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert_eq!(before, footprint(&owned.path));
    assert!(!owned.path.join("tools/bentoo-cli/.cache").exists());
    let p = selected();
    let target = owned.path.join(format!(
        "tools/bentoo-cli/.cache/worker-tools/workerd-{VERSION}-{}",
        p.platform
    ));
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("sentinel"), b"unknown existing bytes").unwrap();
    let before = footprint(&owned.path);
    for install in [false, true] {
        assert!(prepare(&owned.path, install).is_err());
        assert_eq!(before, footprint(&owned.path));
    }
    fs::write(
        owned.path.join("tools/bentoo-cli/worker-tools.lock.json"),
        format!("{LOCK} "),
    )
    .unwrap();
    let before = footprint(&owned.path);
    assert!(prepare(&owned.path, false).is_err());
    assert_eq!(before, footprint(&owned.path));
}
#[test]
#[ignore = "downloads/verifies the actual official native workerd package; never executes Node or a package hook"]
fn workerd_real_profile_archive_and_installed_image_match() {
    let tool = prepare(&root(), true).unwrap();
    tool.verify().unwrap();
    assert_eq!(tool.version, VERSION);
    assert_eq!(tool.receipt.files.len(), 3);
    assert_eq!(tool.expected_exe_sha256, tool.receipt.executable_sha256);
    assert!(tool.receipt.archive_bytes < ARCHIVE_LIMIT as u64);
    #[cfg(windows)]
    assert_eq!(
        tool.expected_exe_sha256,
        "1836c48d04a7f24ba991f28ad0e7658cd847ca1aa2d91a35556540d9db9170e3"
    );
    println!("native workerd source SRI/exact three members/native image/installed hashes verified: {} {}",tool.receipt.package,tool.version);
}
#[test]
fn workerd_explicit_archive_wrong_sri_never_creates_a_cache_or_changes_input() {
    let owned = fixture();
    let input = owned.path.join("explicit-not-official.tgz");
    fs::write(&input, b"not the fixed official SRI archive").unwrap();
    let before = footprint(&owned.path);
    let error = match prepare_from_archive(&owned.path, &input) {
        Err(error) => error,
        Ok(_) => panic!("unlocked local data must not become an executable"),
    };
    assert!(
        error.to_string().contains("fixed SRI"),
        "unexpected refusal: {error}"
    );
    assert_eq!(before, footprint(&owned.path));
    assert!(!owned.path.join("tools/bentoo-cli/.cache").exists());
    let missing = owned.path.join("absent.tgz");
    let error = match prepare_from_archive(&owned.path, &missing) {
        Err(error) => error,
        Ok(_) => panic!("missing archive must not fall back to network"),
    };
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert_eq!(before, footprint(&owned.path));
}
#[test]
fn workerd_local_archive_exact_member_and_native_checks_are_read_only() {
    let owned = fixture();
    let input = owned.path.join("synthetic-structural-only.tgz");
    for mutation in [
        "valid structural fixture",
        "unknown member",
        "node text instead of image",
    ] {
        let mut profile = selected();
        let mut rows = members(&profile);
        match mutation {
            "unknown member" => rows.push(("package/unknown".into(), vec![1], b'0', 0o644)),
            "node text instead of image" => rows[0].1 = b"#!/usr/bin/env node\n".to_vec(),
            _ => {}
        }
        let bytes = archive(&mut profile, &rows);
        fs::write(&input, &bytes).unwrap();
        let before = footprint(&owned.path);
        let result = local_archive(&input, &profile);
        if mutation == "valid structural fixture" {
            assert_eq!(result.unwrap(), bytes);
        } else {
            assert!(result.is_err(), "{mutation}");
        }
        assert_eq!(
            before,
            footprint(&owned.path),
            "archive data inspection must never extract/write"
        );
    }
    // A synthetic profile exists only in this unit fixture. The public API
    // always uses the compiled immutable profile and never executes this data.
    assert!(!owned.path.join("tools/bentoo-cli/.cache").exists());
}
#[test]
fn workerd_explicit_archive_cannot_repair_or_adopt_an_existing_bad_cache() {
    let owned = fixture();
    let profile = selected();
    let destination = owned.path.join(format!(
        "tools/bentoo-cli/.cache/worker-tools/workerd-{VERSION}-{}",
        profile.platform
    ));
    fs::create_dir_all(&destination).unwrap();
    fs::write(
        destination.join("sentinel"),
        b"must not replace or remove unknown existing cache",
    )
    .unwrap();
    let input = owned.path.join("untrusted-local.tgz");
    fs::write(&input, b"not an archive").unwrap();
    let before = footprint(&owned.path);
    for archive in [&input, &owned.path.join("not-even-opened.tgz")] {
        let error = match prepare_from_archive(&owned.path, archive) {
            Err(error) => error,
            Ok(_) => panic!("existing bad cache must remain refused"),
        };
        assert!(
            error.to_string().contains("unknown/duplicate entry"),
            "bad-cache verification must precede local archive admission: {error}"
        );
        assert_eq!(before, footprint(&owned.path));
    }
}
