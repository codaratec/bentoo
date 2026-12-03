// SPDX-License-Identifier: MIT
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::{ecdsa::SigningKey, elliptic_curve::rand_core::OsRng};
use std::process::Command;

fn root() -> PathBuf {
    crate::default_root().unwrap()
}
fn git(site: &Path, args: &[&str]) -> String {
    let out = Command::new(std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into()))
        .args(["-c", "commit.gpgsign=false", "-c", "core.hooksPath="])
        .arg("-C")
        .arg(site)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
struct Fixture {
    stage: crate::deck_assets::Stage,
    site: PathBuf,
    key: Value,
    public: Value,
}
impl Fixture {
    fn new() -> Self {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let site = stage.path.join("site");
        fs::create_dir(&site).unwrap();
        git(&site, &["init", "--quiet"]);
        git(&site, &["config", "user.name", "Fixture Author"]);
        git(&site, &["config", "user.email", "fixture@example.invalid"]);
        fs::write(site.join("README"), "local unsigned backfill fixture\n").unwrap();
        git(&site, &["add", "README"]);
        git(&site, &["commit", "--quiet", "-m", "initial fixture"]);
        let signing = SigningKey::random(&mut OsRng);
        let p = signing.verifying_key().to_encoded_point(false);
        let public = json!({"kty":"EC","crv":"P-256","x":URL_SAFE_NO_PAD.encode(p.x().unwrap()),"y":URL_SAFE_NO_PAD.encode(p.y().unwrap())});
        let mut private = public.clone();
        private["d"] = json!(URL_SAFE_NO_PAD.encode(signing.to_bytes()));
        let key = json!({"public":public,"private":private});
        Self {
            stage,
            site,
            key,
            public,
        }
    }
    fn options(&self) -> Options<'_> {
        Options {
            site: &self.site,
            dir: "slides",
            app: "bento-slides",
            reference: "HEAD",
            public_key: Some(&self.public),
        }
    }
    fn envelope(&self, payload: &Value) -> String {
        crate::release_artifacts::sign_payload_key_json(
            &crate::release_artifacts::payload_json(payload).unwrap(),
            &self.key,
        )
        .unwrap()
    }
    fn payload(&self, version: &str, shell: &[u8]) -> Value {
        json!({"app":"bento-slides","version":version,"sha256":sha(shell),"url":"https://bento.page/releases/slides/shell.bento.html","at":"2026-10-01T00:00:00.000Z"})
    }
    fn publish(&self, payload: &Value, shell: Option<&[u8]>) -> String {
        let dir = self.site.join("releases/slides");
        fs::create_dir_all(&dir).unwrap();
        if let Some(bytes) = shell {
            fs::write(dir.join("shell.bento.html"), bytes).unwrap();
        }
        fs::write(dir.join("manifest.json"), self.envelope(payload)).unwrap();
        git(&self.site, &["add", "--all"]);
        git(
            &self.site,
            &[
                "commit",
                "--quiet",
                "--allow-empty",
                "-m",
                "local publication fixture",
            ],
        );
        git(&self.site, &["rev-parse", "HEAD"]).trim().into()
    }
}
fn shell() -> Vec<u8> {
    const CLOSE: &str = concat!("</scr", "ipt>");
    format!("<!doctype html><script id=\"bento-doc\" type=\"application/bento+json\">{{\"docId\":\"kept\"}}{CLOSE}<script id=\"bento-rt\" type=\"bento/deflate-b86\">runtime{CLOSE}<script id=\"bento-rt-css\" type=\"bento/deflate-b86\">css{CLOSE}<script>start(){CLOSE}").into_bytes()
}
#[derive(Default)]
struct UnchangedSaver {
    calls: usize,
}
impl Saver for UnchangedSaver {
    fn saved(&mut self, b: &[u8]) -> io::Result<String> {
        self.calls += 1;
        Ok(String::from_utf8_lossy(b).into_owned())
    }
}

#[test]
fn full_git_history_verifies_same_commit_bytes_and_original_duplicate_rules() {
    let f = Fixture::new();
    let shell = shell();
    let first = f.payload("1.0.0", &shell);
    let first_commit = f.publish(&first, Some(&shell));
    // The first publication wins, before later same-version shell inspection.
    let mut resign = first.clone();
    resign["at"] = json!("2026-10-02T00:00:00.000Z");
    resign["sha256"] = json!("0".repeat(64));
    f.publish(&resign, Some(b"later changed body"));
    let mut wrong_app = f.payload("2.0.0", &shell);
    wrong_app["app"] = json!("other-app");
    f.publish(&wrong_app, Some(&shell));
    let mut missing = f.payload("3.0.0", &shell);
    missing["url"] = json!("https://bento.page/missing.bento.html");
    f.publish(&missing, None);
    let mut tampered = f.payload("4.0.0", &shell);
    tampered["sha256"] = json!("f".repeat(64));
    f.publish(&tampered, Some(&shell));
    let old = b"<!doctype html><p>old shell</p>";
    f.publish(&f.payload("old:detail", old), Some(old));
    // Preserve the original prefix behavior for previously unpinnable names.
    f.publish(&f.payload("old", &shell), Some(&shell));
    let second = f.payload("5.0.0", &shell);
    f.publish(&second, Some(&shell));
    let mut saver = UnchangedSaver::default();
    let got = collect(&root(), &f.options(), &mut saver).unwrap();
    assert_eq!(got.report.publications.len(), 8);
    assert_eq!(saver.calls, 2);
    assert_eq!(got.report.entries.len(), 2);
    assert_eq!(got.report.refused.len(), 3);
    assert_eq!(got.report.unpinnable.len(), 1);
    assert_eq!(got.report.entries[0]["at"], first["at"]);
    assert_eq!(got.report.publications[0].commit, first_commit);
    assert_eq!(got.report.entries[0]["sha256"], sha(shell));
    assert_eq!(got.report.publications[1].outcome, "duplicate");
    assert_eq!(got.report.publications[6].outcome, "duplicate");
    assert!(got
        .report
        .publications
        .iter()
        .filter_map(|r| r.manifest.as_ref())
        .all(|b| b.bytes > 0 && b.oid.len() >= 40));
    assert!(!got.report.published && !got.report.release_eligible && got.report.unsigned);
    got.verify().unwrap();
}

#[test]
fn signature_failures_deleted_manifests_and_empty_history_are_not_success_entries() {
    let f = Fixture::new();
    let mut saver = UnchangedSaver::default();
    let empty = collect(&root(), &f.options(), &mut saver).unwrap();
    assert!(empty.report.publications.is_empty());
    let bytes = shell();
    let payload = f.payload("1", &bytes);
    f.publish(&payload, Some(&bytes));
    let mut bad: Value = serde_json::from_str(&f.envelope(&payload)).unwrap();
    bad["payload"] = json!("{}");
    fs::write(
        f.site.join("releases/slides/manifest.json"),
        bad.to_string(),
    )
    .unwrap();
    git(&f.site, &["add", "--all"]);
    git(
        &f.site,
        &["commit", "--quiet", "-m", "bad signature fixture"],
    );
    git(&f.site, &["rm", "--quiet", "releases/slides/manifest.json"]);
    git(
        &f.site,
        &["commit", "--quiet", "-m", "deleted manifest fixture"],
    );
    let got = collect(&root(), &f.options(), &mut saver).unwrap();
    assert_eq!(got.report.publications.len(), 3);
    assert_eq!(got.report.entries.len(), 1);
    assert_eq!(got.report.refused.len(), 2);
    assert!(got
        .report
        .refused
        .iter()
        .all(|s| s.contains("manifest signature")));
    assert_eq!(saver.calls, 1);
    let invalid = json!({"kty":"EC","crv":"P-256","x":"bad","y":"bad"});
    assert!(collect(
        &root(),
        &Options {
            public_key: Some(&invalid),
            ..f.options()
        },
        &mut saver
    )
    .is_err());
    let mut private = f.public.clone();
    private["d"] = json!("not a public-only key");
    assert!(collect(
        &root(),
        &Options {
            public_key: Some(&private),
            ..f.options()
        },
        &mut saver
    )
    .is_err());
}

#[test]
fn changed_history_shallow_repositories_admin_outputs_and_nonregular_blobs_refuse() {
    let f = Fixture::new();
    let bytes = shell();
    let initial = f.publish(&f.payload("1", &bytes), Some(&bytes));
    let got = collect(&root(), &f.options(), &mut UnchangedSaver::default()).unwrap();
    assert!(got.destination(&f.site.join(".git/config")).is_err());
    assert!(got
        .destination(&f.stage.path.join("public/entries.json"))
        .is_ok());
    git(
        &f.site,
        &[
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "changed ref fixture",
        ],
    );
    assert!(got
        .verify()
        .unwrap_err()
        .to_string()
        .contains("revision changed"));
    let pinned = Options {
        reference: &initial,
        ..f.options()
    };
    assert!(collect(&root(), &pinned, &mut UnchangedSaver::default()).is_ok());
    let head = git(&f.site, &["rev-parse", "HEAD"]);
    fs::write(f.site.join(".git/shallow"), head).unwrap();
    assert!(
        collect(&root(), &f.options(), &mut UnchangedSaver::default())
            .unwrap_err()
            .to_string()
            .contains("shallow")
    );
    let other = Fixture::new();
    other.publish(&other.payload("1", &bytes), Some(&bytes));
    let object = git(
        &other.site,
        &["rev-parse", "HEAD:releases/slides/manifest.json"],
    );
    let cacheinfo = format!("120000,{},releases/slides/manifest.json", object.trim());
    git(&other.site, &["update-index", "--cacheinfo", &cacheinfo]);
    git(
        &other.site,
        &["commit", "--quiet", "-m", "nonregular Git mode fixture"],
    );
    assert!(
        collect(&root(), &other.options(), &mut UnchangedSaver::default())
            .unwrap_err()
            .to_string()
            .contains("regular Git blob")
    );
}

#[test]
fn original_authority_drift_and_failed_real_save_never_emit_partial_proof() {
    struct Failed;
    impl Saver for Failed {
        fn saved(&mut self, _: &[u8]) -> io::Result<String> {
            Err(invalid("actual save failed fixture"))
        }
    }
    let f = Fixture::new();
    let bytes = shell();
    f.publish(&f.payload("1", &bytes), Some(&bytes));
    assert!(collect(&root(), &f.options(), &mut Failed)
        .unwrap_err()
        .to_string()
        .contains("save failed"));
    let fake_root = f.stage.path.join("root");
    for (path, _) in AUTHORITIES {
        let target = fake_root.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(root().join(path), target).unwrap();
    }
    fs::write(
        fake_root.join(AUTHORITIES[0].0),
        "mutated original collector",
    )
    .unwrap();
    assert!(
        collect(&fake_root, &f.options(), &mut UnchangedSaver::default())
            .unwrap_err()
            .to_string()
            .contains("original backfill authority changed")
    );
    for bad in ["", "../slides", "/slides", "slides//x", "slides\\x", "x:y"] {
        assert!(relative(bad).is_err(), "{bad}");
    }
    for args in [
        vec!["history-backfill"],
        vec!["history-backfill", "--site"],
        vec!["history-backfill", "--unknown", "x"],
    ] {
        assert_eq!(
            run(
                &args.into_iter().map(String::from).collect::<Vec<_>>(),
                &root()
            )
            .unwrap_err()
            .exit_code,
            2
        );
    }
}

#[test]
fn outside_hardlink_to_git_head_is_refused_without_reading_or_overwriting_admin_bytes() {
    let f = Fixture::new();
    let old = b"<!doctype html><p>pre-compression fixture</p>";
    f.publish(&f.payload("old", old), Some(old));
    let head = f.site.join(".git/HEAD");
    let before = fs::read(&head).unwrap();
    let out = f.stage.path.join("looks-like-public-output.json");
    fs::hard_link(&head, &out).unwrap();
    let key = f.stage.path.join("public-key.json");
    fs::write(&key, f.public.to_string()).unwrap();
    let backup = f.stage.path.join("must-not-create-archive");
    let args = vec![
        "history-backfill".into(),
        "--site".into(),
        f.site.to_str().unwrap().into(),
        "--dir".into(),
        "slides".into(),
        "--app".into(),
        "bento-slides".into(),
        "--out".into(),
        out.to_str().unwrap().into(),
        "--public-key".into(),
        key.to_str().unwrap().into(),
        "--backup-dir".into(),
        backup.to_str().unwrap().into(),
    ];
    let error = run(&args, &root()).unwrap_err();
    assert_eq!(error.exit_code, 1);
    assert!(error.message.contains("hard link"), "{}", error.message);
    assert_eq!(fs::read(head).unwrap(), before);
    assert_eq!(fs::read(out).unwrap(), before);
    assert!(!backup.exists());
}

#[test]
fn partial_clone_missing_manifest_is_not_implicitly_fetched() {
    let f = Fixture::new();
    let bytes = shell();
    f.publish(&f.payload("1", &bytes), Some(&bytes));
    git(&f.site, &["config", "uploadpack.allowFilter", "true"]);
    let partial = f.stage.path.join("partial");
    let url = reqwest::Url::from_directory_path(&f.site).unwrap();
    git(
        &f.stage.path,
        &[
            "clone",
            "--quiet",
            "--filter=blob:none",
            "--no-checkout",
            url.as_str(),
            "partial",
        ],
    );
    git(
        &partial,
        &["--no-lazy-fetch", "rev-parse", "--verify", "HEAD"],
    );
    let object = git(
        &f.site,
        &["rev-parse", "HEAD:releases/slides/manifest.json"],
    );
    let exists = || {
        Command::new(std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into()))
            .args(["--no-lazy-fetch", "-C"])
            .arg(&partial)
            .args(["cat-file", "-e", object.trim()])
            .env("GIT_NO_LAZY_FETCH", "1")
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(!exists(), "the fixture must really lack the filtered blob");
    let options = Options {
        site: &partial,
        ..f.options()
    };
    assert!(collect(&root(), &options, &mut UnchangedSaver::default()).is_err());
    assert!(!exists(), "the collector hydrated a missing Git object");
}

#[test]
fn actual_cli_writes_unsigned_entries_and_retains_prior_output_without_browser_for_old_shells() {
    let f = Fixture::new();
    let old = b"<!doctype html><p>pre-compression fixture</p>";
    f.publish(&f.payload("old", old), Some(old));
    let key = f.stage.path.join("public-key.json");
    fs::write(&key, f.public.to_string()).unwrap();
    let out = f.stage.path.join("unsigned.json");
    fs::write(&out, b"previous public output").unwrap();
    let backup = f.stage.path.join("archive");
    let args = vec![
        "history-backfill".into(),
        "--site".into(),
        f.site.to_str().unwrap().into(),
        "--dir".into(),
        "slides".into(),
        "--app".into(),
        "bento-slides".into(),
        "--out".into(),
        out.to_str().unwrap().into(),
        "--public-key".into(),
        key.to_str().unwrap().into(),
        "--backup-dir".into(),
        backup.to_str().unwrap().into(),
        "--json".into(),
    ];
    run(&args, &root()).unwrap();
    assert_eq!(fs::read(&out).unwrap(), b"[]\n");
    let generation = fs::read_dir(backup)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.is_dir())
        .unwrap();
    assert_eq!(
        fs::read(generation.join("old-reference")).unwrap(),
        b"previous public output"
    );
}

#[test]
#[ignore = "requires native Chrome; actual historical signed shell Ctrl+S with same-commit Git provenance"]
fn actual_historic_shell_save_matches_independently_signed_release_pins() {
    let f = Fixture::new();
    let corpus = root().join("home/fixtures/gate1/real/slides-1.2.10");
    let bytes = fs::read(corpus.join("Bento_Slides.bento.html")).unwrap();
    let p = f.payload("1.2.10", &bytes);
    f.publish(&p, Some(&bytes));
    let mut resigned = p.clone();
    resigned["at"] = json!("2026-10-02T00:00:00.000Z");
    f.publish(&resigned, None);
    let mut saver = BrowserSaver::new().unwrap();
    let got = collect(&root(), &f.options(), &mut saver).unwrap();
    assert_eq!(got.report.entries.len(), 1);
    assert_eq!(saver.next, 1);
    assert_eq!(got.report.entries[0]["sha256"], sha(&bytes));
    let public: Value =
        serde_json::from_slice(&fs::read(corpus.join("release-public-key.json")).unwrap()).unwrap();
    let recorded = crate::release_artifacts::verify_envelope(
        &fs::read_to_string(corpus.join("history.json")).unwrap(),
        &public,
    )
    .unwrap();
    let expected = recorded["releases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["version"] == "1.2.10")
        .unwrap();
    assert_eq!(got.report.entries[0]["pins"], expected["pins"]);
    got.verify().unwrap();
}
