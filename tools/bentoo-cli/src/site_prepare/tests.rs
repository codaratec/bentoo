// SPDX-License-Identifier: MIT
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use std::{
    fs::{File, FileTimes},
    process::Command,
    time::{Duration, UNIX_EPOCH},
};
pub(super) fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
pub(super) fn write(root: &Path, key: &str, bytes: impl AsRef<[u8]>) {
    let target = tree::path(root, key).unwrap();
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, bytes).unwrap();
}
pub(super) fn stamp(path: &Path, seconds: u64, nanos: u32) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::new(seconds, nanos)))
        .unwrap();
}
fn signing_key() -> Value {
    let private = [7u8; 32];
    let signing = p256::ecdsa::SigningKey::from_slice(&private).unwrap();
    let point = signing.verifying_key().to_encoded_point(false);
    let public = json!({"kty":"EC","crv":"P-256","x":URL_SAFE_NO_PAD.encode(point.x().unwrap()),"y":URL_SAFE_NO_PAD.encode(point.y().unwrap())});
    let mut secret = public.clone();
    secret["d"] = json!(URL_SAFE_NO_PAD.encode(private));
    json!({"public":public,"private":secret})
}
pub(super) struct Fixture {
    pub owned: crate::deck_assets::Stage,
    pub staged: PathBuf,
    pub published: PathBuf,
    pub public_key: PathBuf,
    pub key: Value,
}
impl Fixture {
    pub fn new() -> Self {
        let owned =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        Self::in_owned(owned)
    }
    fn in_owned(owned: crate::deck_assets::Stage) -> Self {
        let staged = owned.path.join("staged");
        let published = owned.path.join("published");
        fs::create_dir(&staged).unwrap();
        fs::create_dir(&published).unwrap();
        let output = Command::new(std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into()))
            .current_dir(&published)
            .args([
                "-c",
                "core.hooksPath=",
                "-c",
                "init.defaultBranch=main",
                "init",
                "--template=",
                "--quiet",
                ".",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        write(&staged, "index.html", b"new index body");
        write(&published, "index.html", b"old index body");
        stamp(&staged.join("index.html"), 200, 0);
        stamp(&published.join("index.html"), 100, 0);
        write(
            &published,
            ".git/native-sentinel",
            b"input metadata must stay untouched",
        );
        let key = signing_key();
        let public_key = owned.path.join("throwaway-public.json");
        fs::write(&public_key, serde_json::to_vec(&key["public"]).unwrap()).unwrap();
        Self {
            owned,
            staged,
            published,
            public_key,
            key,
        }
    }
    pub fn options(&self, label: &str) -> Options {
        Options {
            staged: self.staged.clone(),
            published: self.published.clone(),
            workspace: Some(format!(
                "test-{label}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            )),
            app: None,
            gallery: false,
            allow_deletions: false,
            allow_release_downgrade: false,
            public_key: Some(self.public_key.clone()),
        }
    }
    pub(super) fn manifest(&self, source: bool, app: &str, version: Value) {
        write(
            if source {
                &self.staged
            } else {
                &self.published
            },
            &format!("releases/{app}/manifest.json"),
            serde_json::to_vec(
                &json!({"payload":serde_json::to_string(&json!({"version":version})).unwrap()}),
            )
            .unwrap(),
        );
    }
    pub(super) fn pack_index(&self) {
        let name = "bento-slides-1.0.0-en.pack.json";
        let pack = br#"{"app":"slides","lang":"en","label":"English","strings":{"Hello":"Hello"}}"#;
        write(&self.staged, &format!("releases/slides/packs/{name}"), pack);
        let payload = json!({"app":"bento-slides","packs":[{"lang":"en","url":format!("packs/{name}"),"sha256":hash(pack)}]});
        let envelope = crate::release_artifacts::sign_payload_key_json(
            &crate::release_artifacts::payload_json(&payload).unwrap(),
            &self.key,
        )
        .unwrap();
        write(&self.staged, "releases/slides/packs.json", envelope);
    }
}
pub(super) fn shell(payload: &str, document: &str) -> String {
    format!("<script id=\"bento-doc\" type=\"application/bento+json\">{document}</script><script type=\"bento/deflate-b64\">{payload}</script>")
}
#[test]
fn site_prepare_complete_local_tree_host_files_and_input_git_are_retained() {
    let fixture = Fixture::new();
    let before = tree::Tree::capture(&fixture.staged).unwrap();
    let published = tree::Tree::capture(&fixture.published).unwrap();
    let head = fs::read(fixture.published.join(".git").join("HEAD")).unwrap();
    write(
        &fixture.published,
        ".git/hooks/pre-commit",
        b"must never execute a published input hook",
    );
    let options = fixture.options("complete");
    let report = prepare(&root(), &options).unwrap();
    assert!(!report.release_eligible && !report.publishes);
    assert_eq!(report.gates.app, "slides");
    assert!(report.workspace.is_dir());
    assert!(report.diff.is_file());
    assert_eq!(
        read(&report.mirror.join("index.html"), 1 << 20).unwrap(),
        b"new index body"
    );
    for name in crate::site_host::HOST_FILES {
        assert!(report.prepared.join(name).is_file());
        assert!(report.mirror.join(name).is_file());
    }
    assert!(!report.mirror.join(".git").exists());
    assert!(!report.prepared.join(".git").exists());
    assert_eq!(
        fs::read(tree::path(&fixture.published, ".git/HEAD").unwrap()).unwrap(),
        head
    );
    assert_eq!(
        fs::read(tree::path(&fixture.published, ".git/native-sentinel").unwrap()).unwrap(),
        b"input metadata must stay untouched"
    );
    before.verify().unwrap();
    published.verify().unwrap();
    let duplicate = prepare(&root(), &options).unwrap_err();
    assert_eq!(duplicate.exit_code, 2);
    assert_eq!(
        read(&report.mirror.join("index.html"), 1 << 20).unwrap(),
        b"new index body"
    );
}
#[test]
fn site_prepare_quick_check_keeps_old_bytes_and_reports_hidden_hash_difference() {
    let fixture = Fixture::new();
    write(&fixture.staged, "index.html", b"aaaa");
    write(&fixture.published, "index.html", b"bbbb");
    stamp(&fixture.staged.join("index.html"), 100, 123_000_000);
    stamp(&fixture.published.join("index.html"), 100, 456_000_000);
    let report = prepare(&root(), &fixture.options("quickcheck")).unwrap();
    assert!(report
        .quick_check_hidden_differences
        .contains(&"index.html".into()));
    assert_eq!(
        read(&report.mirror.join("index.html"), 4096).unwrap(),
        b"bbbb"
    );
    let change = report
        .changes
        .iter()
        .find(|c| c.path == "index.html")
        .unwrap();
    assert_eq!(change.action, "quick-check-skip");
    assert_ne!(change.source_sha256, change.mirror_sha256);
    assert_eq!(change.published_sha256, change.mirror_sha256);
    assert_eq!(
        change.mirror_metadata.as_ref().unwrap().modified_nanos,
        456_000_000
    );
}
#[test]
fn site_prepare_all_channels_marker_and_deletion_refusals_match_safe_order() {
    let fixture = Fixture::new();
    fixture.manifest(true, "dash", json!("1.0.0"));
    fixture.manifest(false, "dash", json!("2.0.0"));
    let mut options = fixture.options("downgrade");
    assert_eq!(prepare(&root(), &options).unwrap_err().exit_code, 1);
    options.allow_release_downgrade = true;
    assert_eq!(
        prepare(&root(), &options)
            .unwrap()
            .gates
            .channels
            .iter()
            .find(|c| c.app == "dash")
            .unwrap()
            .comparison,
        Some(-1)
    );
    let fixture = Fixture::new();
    write(
        &fixture.staged,
        gates::MARKER,
        br#"{"app":"spaces","version":"1.0.0"}"#,
    );
    assert_eq!(
        prepare(&root(), &fixture.options("missing-marker-manifest"))
            .unwrap_err()
            .exit_code,
        1
    );
    let fixture = Fixture::new();
    write(
        &fixture.published,
        "releases/spaces/manifest.json",
        b"old channel",
    );
    write(
        &fixture.published,
        "guestbook.bento.html",
        b"published guestbook is protected",
    );
    let mut options = fixture.options("deletions");
    assert_eq!(prepare(&root(), &options).unwrap_err().exit_code, 1);
    options.allow_deletions = true;
    let report = prepare(&root(), &options).unwrap();
    assert_eq!(report.legacy_deletions.len(), 1);
    assert!(report
        .mirror_deletions
        .contains(&"releases/spaces/manifest.json".into()));
    assert!(report.preserved.contains(&"guestbook.bento.html".into()));
    assert_eq!(
        read(&report.mirror.join("guestbook.bento.html"), 4096).unwrap(),
        b"published guestbook is protected"
    );
    let fixture = Fixture::new();
    let mut options = fixture.options("bad-app");
    options.app = Some("constructor".into());
    assert_eq!(prepare(&root(), &options).unwrap_err().exit_code, 1);
}
#[test]
fn site_prepare_real_signed_pack_and_runtime_consistency_gates_fail_closed() {
    let fixture = Fixture::new();
    fixture.pack_index();
    let report = prepare(&root(), &fixture.options("packs")).unwrap();
    assert_eq!(
        report.gates.pack_index.as_ref().unwrap()["packs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    write(
        &fixture.staged,
        "releases/slides/packs/bento-slides-1.0.0-en.pack.json",
        b"changed after signing",
    );
    assert_eq!(
        prepare(&root(), &fixture.options("tampered-pack"))
            .unwrap_err()
            .exit_code,
        1
    );
    let fixture = Fixture::new();
    write(
        &fixture.staged,
        "releases/slides/packs/unindexed.pack.json",
        b"{}",
    );
    assert_eq!(
        prepare(&root(), &fixture.options("no-pack-index"))
            .unwrap_err()
            .exit_code,
        1
    );
    let fixture = Fixture::new();
    write(
        &fixture.staged,
        "releases/slides/Bento_Slides.bento.html",
        shell("PAYLOAD", "{}"),
    );
    write(
        &fixture.staged,
        "gallery/one.bento.html",
        shell("PAYLOAD", "{\"other\":1}"),
    );
    let report = prepare(&root(), &fixture.options("same-runtime")).unwrap();
    assert_eq!(report.gates.compared_decks, vec!["gallery/one.bento.html"]);
    write(&fixture.staged, "404.bento.html", shell("STALE", "{}"));
    assert_eq!(
        prepare(&root(), &fixture.options("stale-runtime"))
            .unwrap_err()
            .exit_code,
        1
    );
    write(
        &fixture.staged,
        "releases/slides/Bento_Slides.bento.html",
        b"no runtime",
    );
    assert_eq!(
        prepare(&root(), &fixture.options("no-runtime"))
            .unwrap_err()
            .exit_code,
        1
    );
}
#[test]
fn site_prepare_version_and_apphash_keep_original_non_semver_rules() {
    for (a, b, want) in [
        (json!("1.0"), json!("1.0.0"), 0),
        (json!("1.bad.3"), json!("1.2.2"), 1),
        (json!("1.0x10"), json!("1.15"), 1),
        (
            json!("1.0x100000000000000000000000000000000000000000"),
            json!("1.2"),
            1,
        ),
        (json!("1.Infinity.3"), json!("1.Infinity.2"), 1),
        (json!(true), json!({}), 0),
    ] {
        assert_eq!(gates::compare_versions(&a, &b), want);
    }
    assert_eq!(
        gates::app_hash(shell("A", "{}").as_bytes()),
        gates::app_hash(shell("A", "{\"different\":true}").as_bytes())
    );
    assert!(gates::app_hash(b"no payload").is_none());
    let b86 = shell("A", "{}").replace("bento/deflate-b64", "bento/deflate-b86");
    assert_eq!(
        gates::app_hash(b86.as_bytes()),
        gates::app_hash(shell("A", "{}").as_bytes())
    );
}
#[test]
fn site_prepare_snapshot_and_path_hardening_do_not_create_a_publishable_tree() {
    let fixture = Fixture::new();
    let snapshot = tree::Tree::capture(&fixture.staged).unwrap();
    write(&fixture.staged, "new.html", b"new source member");
    assert!(snapshot.verify().is_err());
    let fixture = Fixture::new();
    let mut options = fixture.options("overlap");
    options.published = fixture.staged.clone();
    assert_eq!(prepare(&root(), &options).unwrap_err().exit_code, 1);
    let fixture = Fixture::new();
    let external = fixture.owned.path.join("external.html");
    fs::write(&external, b"never copy link bytes").unwrap();
    let alias = fixture.staged.join("alias.html");
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(&external, &alias).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&external, &alias).unwrap();
    assert!(prepare(&root(), &fixture.options("link")).is_err());
}
#[test]
fn site_prepare_nested_rsync_exclusion_and_git_attributes_are_explicit() {
    let fixture = Fixture::new();
    write(
        &fixture.published,
        "nested/.bento-release.json",
        b"old nested marker is protected by rsync component exclusion",
    );
    let attributes = b"*.html diff=must-not-run filter=must-not-run\n";
    write(&fixture.staged, ".gitattributes", attributes);
    write(&fixture.published, ".gitattributes", attributes);
    let config = tree::path(&fixture.published, ".git/config").unwrap();
    let mut bytes = fs::read(&config).unwrap();
    bytes.extend_from_slice(b"\n[diff \"must-not-run\"]\n command = site-prepare-driver-must-not-execute\n textconv = site-prepare-converter-must-not-execute\n[filter \"must-not-run\"]\n clean = site-prepare-filter-must-not-execute\n");
    fs::write(&config, &bytes).unwrap();
    let mut options = fixture.options("nested-exclusion");
    assert_eq!(prepare(&root(), &options).unwrap_err().exit_code, 1);
    options.allow_deletions = true;
    let report = prepare(&root(), &options).unwrap();
    assert_eq!(report.legacy_deletions.len(), 1);
    assert!(report.mirror_deletions.is_empty());
    assert!(report
        .preserved
        .contains(&"nested/.bento-release.json".into()));
    assert_eq!(fs::read(&config).unwrap(), bytes);
    assert!(String::from_utf8_lossy(&fs::read(&report.diff).unwrap()).contains("index.html"));
}
#[cfg(windows)]
fn normal_windows_disk(path: &Path) -> PathBuf {
    use std::path::{Component, Prefix};
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        panic!("Windows fixture has no disk prefix")
    };
    let drive = match prefix.kind() {
        Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => drive,
        _ => panic!("Windows fixture must use a local disk"),
    };
    let mut normal = PathBuf::from(format!("{}:\\", drive as char));
    for component in components {
        match component {
            Component::RootDir => {}
            Component::Normal(name) => normal.push(name),
            _ => panic!("Windows fixture contains an unexpected component"),
        }
    }
    normal
}
#[test]
#[cfg(windows)]
fn site_prepare_overlap_uses_windows_identity_for_normal_verbatim_and_case_aliases() {
    let owned =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let child = owned.path.join("CaseGuardChild");
    let sibling = owned.path.join("sibling");
    fs::create_dir(&child).unwrap();
    fs::create_dir(&sibling).unwrap();
    let canonical = child.canonicalize().unwrap();
    let normal = normal_windows_disk(&canonical);
    let case_alias = PathBuf::from(normal.to_string_lossy().to_ascii_uppercase());
    // Prove this spelling actually resolves to the same OS object rather than
    // assuming case folding is a containment algorithm.
    assert_eq!(
        crate::deck_assets::directory_identity(&case_alias)
            .unwrap()
            .1,
        crate::deck_assets::directory_identity(&canonical)
            .unwrap()
            .1
    );
    assert!(overlap(&normal, &canonical).unwrap());
    assert!(overlap(&case_alias, &canonical).unwrap());
    assert!(overlap(&normal_windows_disk(&owned.path), &canonical).unwrap());
    assert!(overlap(&canonical, &normal.join("not-created").join("next")).unwrap());
    assert!(!overlap(&case_alias, &sibling).unwrap());
}
#[test]
fn site_prepare_cache_input_refuses_before_workspace_or_input_mutation() {
    let root = root();
    #[cfg(windows)]
    let root = normal_windows_disk(&root);
    let cache = tree::path(&root, "tools/bentoo-cli/.cache/site-prepare").unwrap();
    let cache_directory = crate::artifact_output::ensure_directory(&cache).unwrap();
    let fixture =
        Fixture::in_owned(crate::deck_assets::owned_stage(cache_directory.path()).unwrap());
    let before = tree::Tree::capture(&fixture.owned.path).unwrap();
    let head = tree::path(&fixture.published, ".git/HEAD").unwrap();
    let head_before = fs::read(&head).unwrap();
    let options = fixture.options("cache-alias-refusal");
    let output = cache.join(options.workspace.as_ref().unwrap());
    assert!(!output.exists());
    let error = prepare(&root, &options).unwrap_err();
    assert_eq!(error.exit_code, 1, "{error}");
    assert!(
        error
            .message
            .contains("owned preparation cache cannot overlap either input"),
        "{error}"
    );
    assert!(
        !output.exists(),
        "cache guard must refuse before publishing any named workspace"
    );
    before.verify().unwrap();
    assert_eq!(fs::read(head).unwrap(), head_before);
    fixture.owned.owned().unwrap();
    cache_directory.check().unwrap();
}
#[test]
#[ignore = "writes a fresh owned ignored-cache fixture for actual optimized CLI smoke; no production key or publication"]
fn emit_site_prepare_cli_fixture() {
    let root = root();
    let mut parent = root.clone();
    for part in ["tools", "bentoo-cli", ".cache", "site-prepare-fixtures"] {
        parent.push(part);
        if !parent.exists() {
            crate::guestbook::private_dir(&parent).unwrap();
        }
        crate::deck_assets::direct(&parent).unwrap();
    }
    let owned = crate::deck_assets::owned_stage(&parent).unwrap();
    let fixture = Fixture::in_owned(owned);
    fixture.pack_index();
    fixture.manifest(true, "slides", json!("1.0.0"));
    fixture.manifest(false, "slides", json!("0.9.0"));
    write(
        &fixture.staged,
        gates::MARKER,
        br#"{"app":"slides","version":"1.0.0"}"#,
    );
    let name = format!(
        "cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let output = parent.join(name);
    let result = json!({"staged":output.join("staged"),"published":output.join("published"),"public_key":output.join("throwaway-public.json"),"signing":"ephemeral test-only P256 in memory","production_key":false});
    fixture.owned.publish(&output).unwrap();
    println!("SITE_PREPARE_FIXTURE {}", result);
}
