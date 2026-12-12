// SPDX-License-Identifier: AGPL-3.0-only
// Native controls for server/directory/lever.mjs devvars; see its LICENSE.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::{
    elliptic_curve::{sec1::ToEncodedPoint, zeroize::Zeroizing},
    SecretKey,
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn fixture() -> crate::deck_assets::Stage {
    crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap()
}
fn options_in(path: &Path) -> Options {
    Options {
        out: path.join("local.vars"),
        key: path.join("drill.jwk"),
    }
}
fn vars(files: &keys::Files) -> BTreeMap<String, String> {
    String::from_utf8(files.vars.to_vec())
        .unwrap()
        .lines()
        .map(|line| {
            let (key, value) = line.split_once('=').unwrap();
            (
                key.into(),
                value
                    .strip_prefix('\'')
                    .and_then(|v| v.strip_suffix('\''))
                    .unwrap_or(value)
                    .into(),
            )
        })
        .collect()
}
fn decode(value: &str) -> Vec<u8> {
    URL_SAFE_NO_PAD.decode(value).unwrap()
}
fn jwk_secret(value: &Value) -> SecretKey {
    let secret = SecretKey::from_slice(&decode(value["d"].as_str().unwrap())).unwrap();
    let public = secret.public_key().to_encoded_point(false);
    assert_eq!(
        decode(value["x"].as_str().unwrap()),
        public.x().unwrap().as_slice()
    );
    assert_eq!(
        decode(value["y"].as_str().unwrap()),
        public.y().unwrap().as_slice()
    );
    secret
}

#[test]
fn directory_devvars_real_crypto_shape_and_freshness() {
    let first = keys::Material::fresh().unwrap().files().unwrap();
    let second = keys::Material::fresh().unwrap().files().unwrap();
    let fields = vars(&first);
    let other = vars(&second);
    assert_eq!(fields.len(), 10);
    assert_eq!(
        (
            fields["DEV"].as_str(),
            fields["MAILER"].as_str(),
            fields["DIR_KID"].as_str()
        ),
        ("1", "log", "dev-1")
    );
    assert_eq!(fields["MIN_COUNTERSIGN_AT"], "1767225600000");
    let drill: Value = serde_json::from_slice(&first.key).unwrap();
    let drill_key = jwk_secret(&drill);
    assert_eq!(
        decode(&fields["LEVER_PUBKEY"]),
        drill_key.public_key().to_encoded_point(false).as_bytes()
    );
    let directory: Value = serde_json::from_str(&fields["DIR_KEY_JWK"]).unwrap();
    let directory_key = jwk_secret(&directory);
    let public: Value = serde_json::from_str(&fields["DIR_PUBKEYS"]).unwrap();
    assert_eq!(public[0]["kid"], "dev-1");
    assert_eq!(
        decode(public[0]["pub"].as_str().unwrap()),
        directory_key
            .public_key()
            .to_encoded_point(false)
            .as_bytes()
    );
    assert_eq!(drill["key_ops"], serde_json::json!(["sign"]));
    assert_eq!(directory["ext"], true);
    assert_eq!(decode(&fields["CHALLENGE_KEY"]).len(), 32);
    let log: Value = serde_json::from_str(&fields["LOG_KEY_JWK"]).unwrap();
    let seed: [u8; 32] = decode(log["d"].as_str().unwrap()).try_into().unwrap();
    assert_eq!(
        decode(log["x"].as_str().unwrap()),
        ed25519_dalek::SigningKey::from_bytes(&seed)
            .verifying_key()
            .as_bytes()
    );
    SecretKey::from_slice(&decode(&fields["VRF_KEY"])).unwrap();
    for field in [
        "DIR_KEY_JWK",
        "DIR_PUBKEYS",
        "CHALLENGE_KEY",
        "LEVER_PUBKEY",
        "LOG_KEY_JWK",
        "VRF_KEY",
    ] {
        assert!(fields[field] != other[field], "freshness: {field}");
    }
    assert!(first.vars.ends_with(b"\n"));
    assert!(!first.key.ends_with(b"\n"));
    let names: Vec<_> = String::from_utf8(first.vars.to_vec())
        .unwrap()
        .lines()
        .map(|line| line.split_once('=').unwrap().0.to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "DEV",
            "MAILER",
            "DIR_KID",
            "DIR_KEY_JWK",
            "DIR_PUBKEYS",
            "CHALLENGE_KEY",
            "LEVER_PUBKEY",
            "MIN_COUNTERSIGN_AT",
            "LOG_KEY_JWK",
            "VRF_KEY"
        ]
    );
    assert_eq!(keys::quote("AZaz09_-"), "AZaz09_-");
    assert_eq!(keys::quote(""), "");
    assert_eq!(keys::quote("x y"), "'x y'");
}

#[test]
fn directory_devvars_original_no_overwrite_contract() {
    let owned = fixture();
    let options = options_in(&owned.path);
    let result = generate(&root(), &options).unwrap();
    assert_eq!(result.code, 0);
    assert!(result.message.contains("(test keys, local only)"));
    let before_key = fs::read(&options.key).unwrap();
    let before_vars = fs::read(&options.out).unwrap();
    let result = generate(&root(), &options).unwrap();
    assert_eq!(result.code, 2);
    assert!(result.message.contains(&format!(
        "{} and {}",
        options.key.display(),
        options.out.display()
    )));
    assert!(
        fs::read(&options.key).unwrap() == before_key,
        "existing key bytes changed"
    );
    assert!(
        fs::read(&options.out).unwrap() == before_vars,
        "existing vars bytes changed"
    );
    for (out, key) in [
        (options.out.clone(), owned.path.join("fresh-key")),
        (owned.path.join("fresh-vars"), options.key.clone()),
    ] {
        assert_eq!(
            generate(
                &root(),
                &Options {
                    out: out.clone(),
                    key: key.clone()
                }
            )
            .unwrap()
            .code,
            2
        );
        assert!(!(out == options.out && key.exists() && key != options.key));
        assert!(!(key == options.key && out.exists() && out != options.out));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in [&options.key, &options.out] {
            assert_eq!(
                fs::metadata(path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
    // Messages expose only destination paths, never generated credentials.
    assert!(!result.message.contains("\"d\""));
}

#[test]
fn directory_devvars_alias_and_late_collision_roll_back_only_owned_key() {
    let owned = fixture();
    let files = keys::Material::fresh().unwrap().files().unwrap();
    let same = owned.path.join("same");
    let result = output::write_pair(
        &Options {
            out: same.clone(),
            key: same.clone(),
        },
        &files,
        || Ok(()),
        |_| Ok(()),
    )
    .unwrap();
    assert_eq!(result.code, 2);
    assert!(!same.exists());
    #[cfg(windows)]
    {
        let result = output::write_pair(
            &Options {
                out: owned.path.join("ALIAS"),
                key: owned.path.join("alias"),
            },
            &files,
            || Ok(()),
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(result.code, 2);
        assert!(!owned.path.join("alias").exists());
    }
    for late_key in [false, true] {
        let stage = fixture();
        let options = options_in(&stage.path);
        let collision = if late_key { &options.key } else { &options.out };
        let result = output::write_pair(
            &options,
            &files,
            || Ok(()),
            |path| {
                if path == collision {
                    fs::write(path, b"existing sentinel")?;
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(result.code, 2);
        assert!(result.message.contains("it appeared while devvars ran"));
        assert_eq!(fs::read(collision).unwrap(), b"existing sentinel");
        assert!(!if late_key { &options.out } else { &options.key }.exists());
    }
}

#[test]
fn directory_devvars_errors_and_source_changes_remove_owned_orphan() {
    let owned = fixture();
    let files = keys::Material::fresh().unwrap().files().unwrap();
    let options = Options {
        key: owned.path.join("key"),
        out: owned.path.join("missing-parent/vars"),
    };
    assert!(output::write_pair(&options, &files, || Ok(()), |_| Ok(())).is_err());
    assert!(!options.key.exists());
    assert!(!options.out.exists());
    let options = options_in(&owned.path);
    let calls = AtomicUsize::new(0);
    assert!(output::write_pair(
        &options,
        &files,
        || {
            if calls.fetch_add(1, Ordering::SeqCst) == 1 {
                Err(invalid("source drift fixture"))
            } else {
                Ok(())
            }
        },
        |_| Ok(())
    )
    .is_err());
    assert!(!options.key.exists());
    assert!(!options.out.exists());
    let calls = AtomicUsize::new(0);
    assert!(output::write_pair(
        &options,
        &files,
        || {
            if calls.fetch_add(1, Ordering::SeqCst) == 2 {
                Err(invalid("post-write source drift fixture"))
            } else {
                Ok(())
            }
        },
        |_| Ok(())
    )
    .is_err());
    assert!(!options.key.exists());
    assert!(!options.out.exists());
}

#[test]
fn directory_devvars_both_finish_failures_keep_rollback_ownership() {
    let files = keys::Material::fresh().unwrap().files().unwrap();
    for fail_key in [false, true] {
        let owned = fixture();
        let options = options_in(&owned.path);
        let sentinel = owned.path.join("existing-sentinel");
        fs::write(&sentinel, b"not owned by devvars").unwrap();
        let failed = if fail_key { &options.key } else { &options.out };
        let result = output::write_pair_finish_fault(&options, &files, failed);
        assert!(result.is_err(), "both finish stages must propagate failure");
        assert!(result
            .err()
            .unwrap()
            .to_string()
            .contains("injected devvars finish failure"));
        assert!(!options.key.exists(), "owned drill key must be rolled back");
        assert!(!options.out.exists(), "owned vars must be rolled back");
        assert_eq!(fs::read(&sentinel).unwrap(), b"not owned by devvars");
    }
}

#[test]
fn directory_devvars_rejects_changed_complete_authority() {
    sources::capture(&root()).unwrap().verify().unwrap();
    let owned = fixture();
    for name in [
        "server/directory/lever.mjs",
        "server/directory/logkeys.mjs",
        "server/directory/src/vrf.js",
        "server/directory/src/rosterlog.js",
        "kernel/src/statements.ts",
    ] {
        let path = owned.path.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(root().join(name), &path).unwrap();
    }
    let snapshot = sources::capture(&owned.path).unwrap();
    let path = owned.path.join("server/directory/lever.mjs");
    let mut source = fs::read(&path).unwrap();
    source.extend_from_slice(b"\n// unreviewed algorithm change\n");
    fs::write(path, source).unwrap();
    assert!(snapshot.verify().is_err());
    assert!(sources::capture(&owned.path).is_err());
    fs::copy(
        root().join("server/directory/lever.mjs"),
        owned.path.join("server/directory/lever.mjs"),
    )
    .unwrap();
    let snapshot = sources::capture(&owned.path).unwrap();
    let path = owned.path.join("kernel/src/statements.ts");
    let source = fs::read_to_string(&path).unwrap();
    let changed = source.replace(
        "return btoa(s).replace",
        "return btoa(s + 'unreviewed').replace",
    );
    assert!(source != changed, "actual original b64uEnc boundary");
    fs::write(path, changed).unwrap();
    assert!(snapshot.verify().is_err());
    assert!(
        sources::capture(&owned.path).is_err(),
        "changed imported base64 encoder must be refused before minting/writing"
    );
}

#[test]
fn directory_devvars_cli_scope_is_explicit() {
    assert!(handles("directory-devvars"));
    assert!(!handles("directory-lever"));
    assert_eq!(options(&[]).err().unwrap().code, 2);
    for arguments in [["--out", "vars"], ["--drill", "true"], ["--key", "--out"]] {
        assert!(options(&arguments.map(String::from)).is_err());
    }
    let result = options(&["--out", "old", "--key", "key", "--out", "new"].map(String::from))
        .unwrap_or_else(|_| panic!("valid options refused"));
    assert_eq!(result.out, Path::new("new"));
    assert_eq!(result.key, Path::new("key"));
    // Fixed entropy is test-only and makes structural crypto failures explicit.
    let invalid_scalar = SecretKey::from_slice(&[0; 32]);
    assert!(invalid_scalar.is_err());
    let _: Zeroizing<[u8; 32]> = Zeroizing::new([1; 32]);
}
