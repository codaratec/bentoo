// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::*;
use p256::{
    ecdsa::{signature::Signer, SigningKey},
    elliptic_curve::rand_core::OsRng,
};
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    base: PathBuf,
    config: Config,
    key: SigningKey,
}
impl Fixture {
    fn new() -> Self {
        let base = std::env::temp_dir().join(format!(
            "bentoo-history-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&base).unwrap();
        let base = base.canonicalize().unwrap();
        let root = base.join("repo");
        let site = base.join("site");
        let bundled = base.join("bundle");
        for path in [
            root.join("scripts"),
            root.join("home/ios"),
            site.join("releases/slides"),
            bundled.clone(),
        ] {
            fs::create_dir_all(path).unwrap();
        }
        fs::write(root.join("scripts/apps.mjs"), "export const APPS = {slides:{appId:'bento-slides',dir:'slides',shell:'old.html'}, spaces:{appId:'bento-spaces',dir:'spaces'}}").unwrap();
        fs::write(site.join("releases/slides/manifest.json"), "{}").unwrap();
        // Throwaway process-local keys; only PUBLIC coordinates are ever saved.
        let key = SigningKey::random(&mut OsRng);
        let point = key.verifying_key().to_encoded_point(false);
        fs::write(root.join("home/ios/ReleaseKeys.swift"), format!("enum ReleaseKeys {{ private static let pinned: [(x:String,y:String)] = [(\"{}\",\"{}\"),] }}", URL_SAFE_NO_PAD.encode(point.x().unwrap()), URL_SAFE_NO_PAD.encode(point.y().unwrap()))).unwrap();
        Self {
            base,
            config: Config {
                root,
                site,
                bundled,
                test_key: None,
            },
            key,
        }
    }
    fn entry(version: &str) -> Value {
        json!({"version":version,"sha256":"a".repeat(64),"at":"2026-12-01T00:00:00Z","pins":{"v":1,"blocks":{"bento-rt":"b".repeat(64),"bento-rt-css":"c".repeat(64),"loader":"d".repeat(64),"remover":null},"scriptSrc":["sha256-public-test"]}})
    }
    fn envelope(&self, releases: Vec<Value>, app: &str) -> String {
        let payload = json!({"app":app,"v":1,"releases":releases}).to_string();
        Self::signed(&self.key, &payload)
    }
    fn signed(key: &SigningKey, payload: &str) -> String {
        let sig: Signature = key.sign(payload.as_bytes());
        json!({"payload":payload,"sig":STANDARD.encode(sig.to_bytes())}).to_string()
    }
    fn publish(&self, history: &str) {
        fs::write(
            self.config.site.join("releases/slides/history.json"),
            history,
        )
        .unwrap();
    }
    fn bundle(&self, history: &str) {
        fs::write(self.config.bundled.join("slides.json"), history).unwrap();
    }
    fn result(&self) -> Report {
        inspect(&self.config).unwrap()
    }
    fn good(&self) {
        let history = self.envelope(vec![Self::entry("1.0.0")], "bento-slides");
        self.publish(&history);
        self.bundle(&history);
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        assert!(self
            .base
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("bentoo-history-test-"));
        assert_eq!(
            self.base.parent().unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        fs::remove_dir_all(&self.base).unwrap();
    }
}
fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn verifies_real_bundled_history_with_the_actual_pinned_public_key() {
    let root = repo();
    let keys = pinned(&read(&root.join("home/ios/ReleaseKeys.swift")).unwrap()).unwrap();
    let history = open(
        &root.join("home/ios/release-history/slides.json"),
        "bento-slides",
        &keys,
    )
    .unwrap();
    assert!(!history["releases"].as_array().unwrap().is_empty());
}

#[test]
fn requires_a_published_and_bundled_current_signed_history() {
    let f = Fixture::new();
    assert!(f.result().errors[0].contains("no published release history for slides"));
    let first = f.envelope(vec![Fixture::entry("1.0.0")], "bento-slides");
    f.publish(&first);
    assert!(f.result().errors[0].contains("no bundled release history for slides"));
    f.bundle(&first);
    assert!(f.result().errors.is_empty());
    assert!(f.result().current[0].contains("current (1.0.0)"));
    let newer = f.envelope(
        vec![Fixture::entry("1.1.0"), Fixture::entry("1.0.0")],
        "bento-slides",
    );
    f.bundle(&newer);
    assert!(f.result().errors.is_empty());
    f.publish(&newer);
    f.bundle(&first);
    assert!(f.result().errors[0].contains("older than the published one"));
}

#[test]
fn refuses_changes_omissions_wrong_apps_and_non_p1363_signatures() {
    let f = Fixture::new();
    f.good();
    let entry = Fixture::entry("1.0.0");
    let mut changed = entry.clone();
    changed["sha256"] = json!("e".repeat(64));
    f.bundle(&f.envelope(vec![Fixture::entry("1.1.0"), changed], "bento-slides"));
    assert!(f.result().errors[0].contains("lacks or changes 1.0.0"));
    f.bundle(&f.envelope(vec![Fixture::entry("1.1.0")], "bento-slides"));
    assert!(f.result().errors[0].contains("lacks or changes 1.0.0"));
    for app in ["bento-dash", "slides"] {
        f.bundle(&f.envelope(vec![entry.clone()], app));
        assert!(f.result().errors[0].contains("not a v1 history for bento-slides"));
    }
    let other = SigningKey::random(&mut OsRng);
    let payload = json!({"app":"bento-slides","v":1,"releases":[entry]}).to_string();
    f.bundle(&Fixture::signed(&other, &payload));
    assert!(f.result().errors[0].contains("does not verify"));
    let signature: Signature = f.key.sign(payload.as_bytes());
    f.bundle(
        &json!({"payload":payload,"sig":STANDARD.encode(signature.to_der().as_bytes())})
            .to_string(),
    );
    assert!(f.result().errors[0].contains("does not verify"));
}

#[test]
fn verifies_exact_utf8_payload_bytes_and_rejects_tampering() {
    let f = Fixture::new();
    let mut entry = Fixture::entry("1.0.0");
    entry["note"] = json!("中文 مرحبا 🎌");
    let signed = f.envelope(vec![entry], "bento-slides");
    f.publish(&signed);
    f.bundle(&signed);
    assert!(f.result().errors.is_empty());
    let mut altered: Value = serde_json::from_str(&signed).unwrap();
    altered["payload"] = json!(altered["payload"]
        .as_str()
        .unwrap()
        .replace("中文", "different"));
    f.bundle(&altered.to_string());
    assert!(f.result().errors[0].contains("does not verify"));
    f.bundle(&Fixture::signed(&f.key, "not JSON"));
    assert!(f.result().errors[0].contains("payload that is not JSON"));
    f.bundle("{}");
    assert!(f.result().errors[0].contains("not a signed history"));
    f.bundle("broken");
    assert!(f.result().errors[0].contains("not JSON"));
}

#[test]
fn checks_entry_schema_uniqueness_newest_order_and_large_semver_without_overflow() {
    let f = Fixture::new();
    f.good();
    let duplicate = vec![Fixture::entry("1.0.0"), Fixture::entry("1.0.0")];
    f.bundle(&f.envelope(duplicate, "bento-slides"));
    assert!(f.result().errors[0].contains("appears twice"));
    f.bundle(&f.envelope(
        vec![Fixture::entry("1.0.0"), Fixture::entry("1.1.0")],
        "bento-slides",
    ));
    assert!(f.result().errors[0].contains("not newest-first"));
    for (field, value) in [
        ("version", json!("1.0")),
        ("sha256", json!("ABC")),
        ("at", json!(1)),
        ("pins", json!({"v":1,"blocks":null})),
    ] {
        let mut entry = Fixture::entry("1.0.0");
        entry[field] = value;
        f.bundle(&f.envelope(vec![entry], "bento-slides"));
        assert!(!f.result().errors.is_empty(), "accepted malformed {field}");
    }
    let large = format!("{}.0.0", "9".repeat(100));
    f.bundle(&f.envelope(
        vec![Fixture::entry(&large), Fixture::entry("1.0.0")],
        "bento-slides",
    ));
    assert!(f.result().errors.is_empty());
    assert!(cmp("2.0.0", "10.0.0").is_lt());
    assert!(cmp("01.0.0", "1.0.0").is_eq());
}

#[test]
fn derives_every_published_document_app_from_the_canonical_registry() {
    let f = Fixture::new();
    f.good();
    fs::create_dir_all(f.config.site.join("releases/spaces")).unwrap();
    fs::write(f.config.site.join("releases/spaces/manifest.json"), "{}").unwrap();
    assert!(f
        .result()
        .errors
        .iter()
        .any(|error| error.contains("no published release history for spaces")));
    let spaces = f.envelope(vec![Fixture::entry("0.1.0")], "bento-spaces");
    fs::write(f.config.site.join("releases/spaces/history.json"), &spaces).unwrap();
    fs::write(f.config.bundled.join("spaces.json"), &spaces).unwrap();
    assert_eq!(f.result().current.len(), 2);
    assert!(f.result().errors.is_empty());
    fs::create_dir_all(f.config.site.join("releases/home")).unwrap();
    fs::write(f.config.site.join("releases/home/manifest.json"), "{}").unwrap();
    assert!(
        f.result().errors.is_empty(),
        "host binary manifest is not a document app"
    );
    let real = registry(&read(&repo().join("scripts/apps.mjs")).unwrap()).unwrap();
    assert!(real.contains_key("slides"));
    for bad in [
        "export const APPS={...other}",
        "export const APPS={slides:{appId:'bento-slides',dir:compute()}}",
        "export const APPS={slides:{appId:'bento-slides',dir:'../escape'}}",
        "export const APPS={a:{appId:'bento-x',dir:'x'},b:{appId:'bento-x',dir:'x'}}",
        "export const APPS={a:{appId:'bento-x',dir:'x',packs:compute()}}",
        "export const APPS={a:{appId:'bento-x',dir:'x'}}; APPS.a.dir='other'",
    ] {
        assert!(registry(bad).is_err());
    }
}

#[test]
fn reads_only_active_swift_pins_and_supports_public_test_jwk_override() {
    let mut f = Fixture::new();
    f.good();
    let source = read(&f.config.root.join("home/ios/ReleaseKeys.swift")).unwrap();
    let other = SigningKey::random(&mut OsRng);
    let point = other.verifying_key().to_encoded_point(false);
    let retired = format!(
        "(\"{}\",\"{}\")",
        URL_SAFE_NO_PAD.encode(point.x().unwrap()),
        URL_SAFE_NO_PAD.encode(point.y().unwrap())
    );
    fs::write(f.config.root.join("home/ios/ReleaseKeys.swift"), format!("// {retired}\n/* nested /* {retired} */ retired */\n{source}\nlet retired = [{retired}]")).unwrap();
    assert_eq!(keys(&f.config).unwrap().len(), 1);
    assert!(f.result().errors.is_empty());
    let active = f.key.verifying_key().to_encoded_point(false);
    let key_path = f.base.join("public.json");
    let mut jwk = json!({"kty":"EC","crv":"P-256","x":URL_SAFE_NO_PAD.encode(active.x().unwrap()),"y":URL_SAFE_NO_PAD.encode(active.y().unwrap())});
    fs::write(&key_path, jwk.to_string()).unwrap();
    f.config.test_key = Some(key_path.clone());
    fs::write(
        f.config.root.join("home/ios/ReleaseKeys.swift"),
        "missing pinned keys",
    )
    .unwrap();
    assert!(
        f.result().errors.is_empty(),
        "test override replaces pinned keys only when explicitly configured"
    );
    jwk["d"] = json!("never read a private key");
    fs::write(&key_path, jwk.to_string()).unwrap();
    assert!(keys(&f.config).is_err());
}

#[test]
fn resolves_worktree_common_directory_and_all_existing_environment_overrides() {
    let f = Fixture::new();
    let main = f.base.join("main");
    let work = f.base.join("trees/work");
    let gitdir = main.join(".git/worktrees/work");
    fs::create_dir_all(&gitdir).unwrap();
    fs::create_dir_all(&work).unwrap();
    fs::write(work.join(".git"), format!("gitdir: {}\n", gitdir.display())).unwrap();
    fs::write(gitdir.join("commondir"), "../..\n").unwrap();
    assert_eq!(site_dir(&work), f.base.join("bento-site"));
    fs::create_dir_all(work.parent().unwrap().join("bento-site")).unwrap();
    assert_eq!(site_dir(&work), work.parent().unwrap().join("bento-site"));
    let values = BTreeMap::from([
        ("BENTO_SITE_DIR", f.config.site.clone()),
        ("BENTO_BUNDLED_HISTORY_DIR", f.config.bundled.clone()),
        ("BENTO_HISTORY_CHECK_KEY", f.base.join("public.json")),
    ]);
    let configured = Config::from_env(&f.config.root, |name| {
        values.get(name).map(|path| path.as_os_str().to_os_string())
    })
    .unwrap();
    assert_eq!(configured.site, f.config.site);
    assert_eq!(configured.bundled, f.config.bundled);
    assert_eq!(configured.test_key, Some(f.base.join("public.json")));
}

#[test]
fn public_debug_mode_warns_while_release_fails_closed_when_check_cannot_run() {
    let f = Fixture::new();
    let missing = f.base.join("no-such-root");
    assert!(check(&missing, true).is_ok());
    assert!(check(&missing, false).is_err());
}

#[test]
fn ios_prebuild_uses_locked_rust_checker_with_release_and_debug_modes() {
    let project = read(&repo().join("home/ios/project.yml")).unwrap();
    let script = project
        .split("preBuildScripts:")
        .nth(1)
        .unwrap()
        .split("    settings:")
        .next()
        .unwrap();
    assert!(script.contains("cargo run --locked --manifest-path"));
    assert!(script.contains("release-history --root"));
    assert!(script.contains("MODE=--warn") && script.contains("\"$CONFIGURATION\" = \"Release\""));
    assert!(!script.contains("command -v node") && !script.contains("node \""));
}
