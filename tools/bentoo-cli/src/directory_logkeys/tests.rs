// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
#[path = "oracle.rs"]
mod oracle;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::{
    elliptic_curve::{sec1::ToEncodedPoint, zeroize::Zeroizing},
    SecretKey,
};
use serde_json::Value;
use std::fs;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn bytes(value: &str) -> Vec<u8> {
    URL_SAFE_NO_PAD.decode(value).unwrap()
}
fn vector() -> keys::Material {
    // RFC8032 section7.1 test1, publicly documented fixture (never real keys).
    let seed = hex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60");
    let mut scalar = [0; 32];
    scalar[31] = 1;
    keys::Material {
        seed: Zeroizing::new(seed.try_into().unwrap()),
        vrf: SecretKey::from_slice(&scalar).unwrap(),
    }
}
fn hex(value: &str) -> Vec<u8> {
    value
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}
#[test]
fn logkeys_known_ed25519_signed_note_and_p256_public_math_are_exact() {
    let output = vector().output(DEFAULT_NAME).unwrap();
    assert_eq!(
        output.vkey,
        "id.bento.page/roster-log/v1+619d64dc+AddamAGCsQq31Uv+08lkBzoO4XLz2qYjJa8CGmj3B1Ea"
    );
    assert_eq!(
        bytes(&output.vrf_public),
        hex("036b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296")
    );
    let secret: Value = serde_json::from_slice(&output.secrets).unwrap();
    assert_eq!(secret.as_object().unwrap().len(), 2);
    let jwk: Value = serde_json::from_str(secret["LOG_KEY_JWK"].as_str().unwrap()).unwrap();
    assert_eq!(jwk["kty"], "OKP");
    assert_eq!(jwk["crv"], "Ed25519");
    assert_eq!(jwk.as_object().unwrap().len(), 4);
    assert_eq!(
        bytes(jwk["x"].as_str().unwrap()),
        hex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")
    );
    assert!(output.secrets.ends_with(b"\n"));
    assert_eq!(
        String::from_utf8(output.secrets.to_vec()).unwrap(),
        format!(
            "{{\n  \"LOG_KEY_JWK\": {},\n  \"VRF_KEY\": {}\n}}\n",
            serde_json::to_string(secret["LOG_KEY_JWK"].as_str().unwrap()).unwrap(),
            serde_json::to_string(secret["VRF_KEY"].as_str().unwrap()).unwrap()
        )
    );
}
#[test]
fn logkeys_parser_preserves_first_occurrence_and_default_name_semantics() {
    let parse = |args: &[&str]| options(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    for argv in [
        vec![],
        vec!["other", "--out", "x"],
        vec!["keygen"],
        vec!["keygen", "--out"],
        vec!["keygen", "--out", "--name", "x"],
        vec!["keygen", "--out", "x", "unknown"],
        vec!["keygen", "--out", "x", "--name", "line\nbreak"],
    ] {
        assert!(parse(&argv).is_err());
    }
    for name in [
        "",
        "unicode 名称+space",
        "--name",
        "id.bento.page/roster-log/v1",
    ] {
        let value = match parse(&["keygen", "--out", "x", "--name", name]) {
            Ok(v) => v,
            Err(_) => panic!("reviewed public name refused"),
        };
        assert_eq!(value.name, name);
    }
    let value = match parse(&[
        "keygen", "--out", "first", "--out", "second", "--name", "one", "--name", "two",
    ]) {
        Ok(v) => v,
        Err(_) => panic!("original duplicate contract"),
    };
    assert_eq!(value.out, PathBuf::from("first"));
    assert_eq!(value.name, "one");
    let value = match parse(&["keygen", "--out", "x", "--name"]) {
        Ok(v) => v,
        Err(_) => panic!("missing final name uses default"),
    };
    assert_eq!(value.name, DEFAULT_NAME);
    let value = match parse(&["keygen", "--name", "--out", "x"]) {
        Ok(v) => v,
        Err(_) => panic!("original overlapping values"),
    };
    assert_eq!(value.name, "--out");
    assert_eq!(value.out, PathBuf::from("x"));
}
#[test]
fn logkeys_fresh_output_is_private_no_overwrite_and_never_prints_secrets() {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let out = stage.path.join("fixture-logkeys.json");
    let options = Options {
        out: out.clone(),
        name: "日志+public 名称".into(),
    };
    let result = generate(&root(), &options).unwrap();
    assert_eq!(result.code, 0);
    let first = fs::read(&out).unwrap();
    let secret: Value = serde_json::from_slice(&first).unwrap();
    let jwk: Value = serde_json::from_str(secret["LOG_KEY_JWK"].as_str().unwrap()).unwrap();
    for private in [
        jwk["d"].as_str().unwrap(),
        secret["VRF_KEY"].as_str().unwrap(),
    ] {
        assert!(!result.message.contains(private));
    }
    assert!(result.message.contains("log vkey: 日志+public 名称+"));
    let seed: [u8; 32] = bytes(jwk["d"].as_str().unwrap()).try_into().unwrap();
    let signing = ed25519_dalek::SigningKey::from_bytes(&seed);
    assert_eq!(
        bytes(jwk["x"].as_str().unwrap()),
        signing.verifying_key().to_bytes()
    );
    let vrf = SecretKey::from_slice(&bytes(secret["VRF_KEY"].as_str().unwrap())).unwrap();
    assert!(result
        .message
        .ends_with(&URL_SAFE_NO_PAD.encode(vrf.public_key().to_encoded_point(true).as_bytes())));
    assert_eq!(generate(&root(), &options).unwrap().code, 1);
    assert_eq!(fs::read(&out).unwrap(), first);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&out).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let directory = Options {
        out: stage.path.clone(),
        name: DEFAULT_NAME.into(),
    };
    assert_eq!(generate(&root(), &directory).unwrap().code, 1);
    let missing = Options {
        out: stage.path.join("missing-parent/keys"),
        name: DEFAULT_NAME.into(),
    };
    assert_eq!(generate(&root(), &missing).unwrap().code, 1);
}
#[test]
fn logkeys_source_drift_before_finish_removes_only_its_owned_secret() {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let fixture = stage.path.join("source");
    for relative in [
        "server/directory/logkeys.mjs",
        "server/directory/src/vrf.js",
        "server/directory/src/rosterlog.js",
        "kernel/src/statements.ts",
    ] {
        let path = fixture.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, fs::read(root().join(relative)).unwrap()).unwrap();
    }
    let out = stage.path.join("rolled-back.json");
    let options = Options {
        out: out.clone(),
        name: DEFAULT_NAME.into(),
    };
    let changed = fixture.join("server/directory/logkeys.mjs");
    assert!(generate_with(&fixture, &options, || fs::write(
        &changed,
        "changed authority"
    ))
    .is_err());
    assert!(!out.exists());
    assert!(sources::capture(&fixture).is_err());
    let sentinel = stage.path.join("sentinel");
    fs::write(&sentinel, b"existing sentinel bytes").unwrap();
    let alias = stage.path.join("hardlink.json");
    fs::hard_link(&sentinel, &alias).unwrap();
    assert_eq!(
        generate(
            &root(),
            &Options {
                out: alias,
                name: DEFAULT_NAME.into()
            }
        )
        .unwrap()
        .code,
        1
    );
    assert_eq!(fs::read(&sentinel).unwrap(), b"existing sentinel bytes");
}
