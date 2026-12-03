// SPDX-License-Identifier: MIT
//! Real CLI processes with throwaway keys and independently verified signatures.
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use p256::ecdsa::{signature::Verifier, Signature, SigningKey};
use p256::elliptic_curve::rand_core::OsRng;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct Fixture {
    path: PathBuf,
    key: PathBuf,
    verify: p256::ecdsa::VerifyingKey,
}
impl Fixture {
    fn new() -> Self {
        let signing = SigningKey::random(&mut OsRng);
        let point = signing.verifying_key().to_encoded_point(false);
        let public = json!({"kty":"EC","crv":"P-256","x":URL_SAFE_NO_PAD.encode(point.x().unwrap()),"y":URL_SAFE_NO_PAD.encode(point.y().unwrap())});
        let mut private = public.clone();
        private["d"] = json!(URL_SAFE_NO_PAD.encode(signing.to_bytes()));
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "bentoo-home-cli-{}-{}",
            std::process::id(),
            URL_SAFE_NO_PAD.encode(point.x().unwrap())
        ));
        fs::create_dir(&path).unwrap();
        let key = path.join("throwaway-key.json");
        fs::write(&key, json!({"public":public,"private":private}).to_string()).unwrap();
        Self {
            path,
            key,
            verify: *signing.verifying_key(),
        }
    }
    fn command(&self, name: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bentoo"));
        command.args([name, "--root"]).arg(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .canonicalize()
                .unwrap(),
        );
        command
            .arg("--key")
            .arg(&self.key)
            .args(["--at", "2026-12-03T00:00:00.000Z"]);
        command
    }
    fn verify(&self, bytes: &[u8]) -> Value {
        let envelope: Value = serde_json::from_slice(bytes).unwrap();
        let payload = envelope["payload"].as_str().unwrap();
        let signature =
            Signature::from_slice(&STANDARD.decode(envelope["sig"].as_str().unwrap()).unwrap())
                .unwrap();
        self.verify.verify(payload.as_bytes(), &signature).unwrap();
        serde_json::from_str(payload).unwrap()
    }
    fn success(output: Output) -> Vec<u8> {
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!String::from_utf8_lossy(&output.stdout).contains("\"private\""));
        output.stdout
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let temp = std::env::temp_dir().canonicalize().unwrap();
        if self.path.is_absolute()
            && self.path.parent() == Some(temp.as_path())
            && self
                .path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("bentoo-home-cli-"))
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

#[test]
fn actual_status_cli_stdout_retained_update_exit_codes_and_key_protection() {
    let f = Fixture::new();
    let bytes = Fixture::success(
        f.command("sign-home-status")
            .arg("--first")
            .output()
            .unwrap(),
    );
    assert_eq!(f.verify(&bytes)["seq"], 1);
    let out = f.path.join("status.json");
    let backup = f.path.join("archive");
    let default_out = f.path.join("default-archive-status.json");
    let output = f
        .command("sign-home-status")
        .arg("--first")
        .arg("--out")
        .arg(&default_out)
        .arg("--json")
        .output()
        .unwrap();
    if output.status.success() {
        let receipt: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(receipt["artifact"]["mode"], "new-no-replace");
        f.verify(&fs::read(&default_out).unwrap());
    } else {
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("one volume"),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!default_out.exists());
        println!("actual cross-volume default archive refused before envelope creation");
    }
    let receipt: Value = serde_json::from_slice(&Fixture::success(
        f.command("sign-home-status")
            .arg("--first")
            .arg("--out")
            .arg(&out)
            .arg("--backup-dir")
            .arg(&backup)
            .arg("--json")
            .output()
            .unwrap(),
    ))
    .unwrap();
    assert_eq!(receipt["published"], false);
    let old = fs::read(&out).unwrap();
    let receipt: Value = serde_json::from_slice(&Fixture::success(
        f.command("sign-home-status")
            .arg("--from")
            .arg(&out)
            .arg("--out")
            .arg(&out)
            .arg("--backup-dir")
            .arg(&backup)
            .arg("--json")
            .output()
            .unwrap(),
    ))
    .unwrap();
    assert_eq!(f.verify(&fs::read(&out).unwrap())["seq"], 2);
    let archive = Path::new(receipt["artifact"]["archive"].as_str().unwrap());
    assert_eq!(fs::read(archive.join("old-reference")).unwrap(), old);
    #[cfg(windows)]
    assert_eq!(receipt["artifact"]["mode"], "windows-pinned-in-place");
    #[cfg(target_os = "linux")]
    assert_eq!(receipt["artifact"]["mode"], "linux-retaining-exchange");
    let before = fs::read(&f.key).unwrap();
    let refused = f
        .command("sign-home-status")
        .arg("--first")
        .arg("--out")
        .arg(&f.key)
        .arg("--backup-dir")
        .arg(&backup)
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(2));
    assert!(refused.stdout.is_empty());
    assert_eq!(fs::read(&f.key).unwrap(), before);
    assert!(!String::from_utf8_lossy(&refused.stderr).contains("\"private\""));
    let invalid = f
        .command("sign-home-status")
        .args(["--at", "2026-02-30T00:00:00.000Z"])
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2));
}

#[test]
fn actual_served_cli_preserves_frozen_type_and_content_addressed_scripts() {
    let f = Fixture::new();
    let build = f.path.join("build");
    for part in ["library", "frame"] {
        fs::create_dir_all(build.join(part)).unwrap();
    }
    fs::write(build.join("build.json"), json!({"dev":true,"libraryOrigin":"http://127.0.0.1:5310","frameOrigin":"http://localhost:5311","serviceWorkers":[]}).to_string()).unwrap();
    let script = "window.cliFixture=1";
    fs::write(
        build.join("library/index.html"),
        format!(
            "<!doctype html><title>fixture</title><script>{script}</scr{}>",
            "ipt"
        ),
    )
    .unwrap();
    fs::write(
        build.join("frame/frame.html"),
        "<!doctype html><title>frame</title>",
    )
    .unwrap();
    for part in ["library", "frame"] {
        fs::write(
            build.join(part).join("_headers"),
            "/*\n  Cache-Control: no-store\n",
        )
        .unwrap();
    }
    let out = f.path.join("public/served.json");
    let backup = f.path.join("archive");
    let mut command = f.command("sign-home-web-served");
    command
        .args(["--first", "--dev", "--build"])
        .arg(&build)
        .arg("--out")
        .arg(&out)
        .arg("--backup-dir")
        .arg(&backup)
        .arg("--json");
    let receipt: Value =
        serde_json::from_slice(&Fixture::success(command.output().unwrap())).unwrap();
    let payload = f.verify(&fs::read(&out).unwrap());
    assert_eq!(payload["type"], "bento/home-web/served");
    assert_eq!(payload["releases"].as_array().unwrap().len(), 1);
    let sidecars = receipt["scripts"]["created"].as_array().unwrap();
    assert_eq!(sidecars.len(), 1);
    assert_eq!(
        fs::read(sidecars[0].as_str().unwrap()).unwrap(),
        script.as_bytes()
    );
    let old = fs::read(&out).unwrap();
    let repeated = f
        .command("sign-home-web-served")
        .args(["--dev", "--build"])
        .arg(&build)
        .arg("--held")
        .arg(&out)
        .arg("--out")
        .arg(&out)
        .arg("--backup-dir")
        .arg(&backup)
        .arg("--json")
        .output()
        .unwrap();
    let receipt: Value = serde_json::from_slice(&Fixture::success(repeated)).unwrap();
    assert!(receipt["scripts"]["created"].as_array().unwrap().is_empty());
    assert_eq!(
        receipt["scripts"]["retained_identical"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        fs::read(Path::new(receipt["artifact"]["archive"].as_str().unwrap()).join("old-reference"))
            .unwrap(),
        old
    );
    f.verify(&fs::read(out).unwrap());
}
