// SPDX-License-Identifier: MIT
//! Local publish-site --dry preparation. Every generated tree is a fresh owned
//! cache output; input site/publication trees and their Git metadata stay read-only.
#[path = "site_prepare/gates.rs"]
mod gates;
#[path = "site_prepare/git_diff.rs"]
mod git_diff;
#[path = "site_prepare/mirror.rs"]
mod mirror;
#[cfg(test)]
#[path = "site_prepare/oracle.rs"]
mod oracle;
#[cfg(test)]
#[path = "site_prepare/rsync_oracle.rs"]
mod rsync_oracle;
#[cfg(test)]
#[path = "site_prepare/tests.rs"]
mod tests;
#[path = "site_prepare/tree.rs"]
mod tree;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(Debug)]
pub struct Error {
    pub exit_code: u8,
    pub message: String,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self {
            exit_code: 2,
            message: error.to_string(),
        }
    }
}
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn refusal(message: impl std::fmt::Display) -> Error {
    Error {
        exit_code: 1,
        message: message.to_string(),
    }
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    crate::home_web_serve::read_verified_file(path, limit)?
        .ok_or_else(|| invalid(format!("site input missing: {}", path.display())))
}
#[derive(Clone)]
pub struct Options {
    pub staged: PathBuf,
    pub published: PathBuf,
    pub workspace: Option<String>,
    pub app: Option<String>,
    pub gallery: bool,
    pub allow_deletions: bool,
    pub allow_release_downgrade: bool,
    pub public_key: Option<PathBuf>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub format: u8,
    pub command: &'static str,
    pub release_eligible: bool,
    pub publishes: bool,
    pub original_mode: &'static str,
    pub workspace: PathBuf,
    pub prepared: PathBuf,
    pub published_copy: PathBuf,
    pub mirror: PathBuf,
    pub diff: PathBuf,
    pub staged_input: PathBuf,
    pub published_input: PathBuf,
    pub published_git_marker_only: bool,
    pub path_semantics: &'static str,
    pub rsync_recipe: Vec<String>,
    pub metadata_profile: &'static str,
    pub gates: gates::Gates,
    pub excluded: Vec<String>,
    pub legacy_deletions: Vec<String>,
    pub superseded_packs: Vec<String>,
    pub deletion_groups: Vec<(String, usize)>,
    pub mirror_deletions: Vec<String>,
    pub preserved: Vec<String>,
    pub quick_check_hidden_differences: Vec<String>,
    pub changes: Vec<mirror::Change>,
    pub mirror_files: Vec<crate::site_inventory::FileEntry>,
    pub prepared_files: Vec<crate::site_inventory::FileEntry>,
    pub prepared_directories: BTreeMap<String, tree::Metadata>,
    pub mirror_directories: BTreeMap<String, tree::Metadata>,
    pub public_key_sha256: String,
    pub inputs: Vec<crate::home_signing::InputReceipt>,
    pub gallery_workspace: Option<PathBuf>,
    pub diff_sha256: String,
    pub hardening: &'static [&'static str],
}
fn cache(
    root: &Path,
    name: Option<&str>,
) -> io::Result<(
    crate::deck_assets::Stage,
    PathBuf,
    crate::native_file_ops::HeldDirectory,
)> {
    let name = name.map(str::to_string).unwrap_or_else(|| {
        format!(
            "local-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        )
    });
    if name.is_empty()
        || name.len() > 100
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        || !name.as_bytes()[0].is_ascii_alphanumeric()
    {
        return Err(invalid("site workspace must be a fresh safe local name"));
    }
    let parent = tree::path(root, "tools/bentoo-cli/.cache/site-prepare")?;
    // Create through the shared held-directory primitive. In particular, pin
    // each new Windows child before applying its private ACL.
    let held = crate::artifact_output::ensure_directory(&parent)?;
    let output = parent.join(name);
    match fs::symlink_metadata(&output) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
        Ok(_) => {
            return Err(invalid(
                "site workspace already exists; choose a fresh name",
            ))
        }
    }
    held.check()?;
    Ok((crate::deck_assets::owned_stage(held.path())?, output, held))
}
fn anchor(
    root: &Path,
    options: &Options,
    inputs: &mut crate::home_signing::InputSnapshot,
) -> io::Result<Value> {
    let key = if let Some(path) = &options.public_key {
        inputs.json(path, 64 << 10)?
    } else {
        inputs.public_anchor(root)?
    };
    if !key.is_object()
        || key["kty"] != "EC"
        || key["crv"] != "P-256"
        || key.as_object().unwrap().keys().any(|k| {
            !matches!(
                k.as_str(),
                "kty" | "crv" | "x" | "y" | "ext" | "key_ops" | "use" | "kid" | "alg"
            )
        })
    {
        return Err(invalid(
            "site preparation accepts only a public EC P-256 trust anchor",
        ));
    }
    Ok(key)
}
fn overlap(a: &Path, b: &Path) -> io::Result<bool> {
    // Windows normal/verbatim spellings, case aliases and existing filesystem
    // aliases must be resolved by OS identity, not Path component equality.
    Ok(crate::home_release::within(a, b)? || crate::home_release::within(b, a)?)
}
pub fn prepare(root: &Path, options: &Options) -> Result<Report, Error> {
    let root = crate::native_file_ops::normalized_file_path(root)?;
    crate::deck_assets::check_recipe(&root)?;
    let mut inputs = gates::authorities(&root)?;
    let source = tree::Tree::capture(&options.staged)?;
    let published = tree::Tree::capture(&options.published)?;
    if overlap(&source.snapshot.root, &published.snapshot.root)? {
        return Err(refusal(
            "staged and published inputs must be disjoint read-only trees",
        ));
    }
    if !source.has("index.html") {
        return Err(refusal("no assembled site index.html"));
    }
    let git = published.snapshot.root.join(".git");
    let metadata =
        fs::symlink_metadata(&git).map_err(|_| refusal("published input has no .git marker"))?;
    if metadata.file_type().is_symlink() || (!metadata.is_dir() && !metadata.is_file()) {
        return Err(refusal(
            "published Git marker is not a direct file/directory",
        ));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(refusal("published Git marker is a reparse point"));
        }
    }
    gates::select_app(&source, options)?;
    let public = anchor(&root, options, &mut inputs)?;
    let template_root = tree::path(&root, "site-src/host")?;
    let templates = tree::Tree::capture(&template_root)?;
    let cache_root = tree::path(&root, "tools/bentoo-cli/.cache/site-prepare")?;
    if overlap(&cache_root, &source.snapshot.root)?
        || overlap(&cache_root, &published.snapshot.root)?
    {
        return Err(refusal(
            "owned preparation cache cannot overlap either input",
        ));
    }
    let (stage, workspace, cache_directory) = cache(&root, options.workspace.as_deref())?;
    stage.owned()?;
    let prepared_path = stage.path.join("prepared");
    source.copy(&prepared_path)?;
    published.copy(&stage.path.join("published"))?;
    let gallery_workspace = if options.gallery {
        let report = crate::deck_assets::build(
            &root,
            &crate::deck_assets::Options {
                workspace: None,
                kind: crate::deck_assets::Kind::Gallery,
                shell: Some(tree::path(
                    &root,
                    "slides/dist-single/Bento_Slides.bento.html",
                )?),
            },
        )?;
        let dir = prepared_path.join("gallery");
        if !dir.exists() {
            fs::create_dir(&dir)?;
        }
        for file in crate::deck_assets::GALLERY_FILES {
            let bytes = read(&report.workspace.join(file), 64 << 20)?;
            let target = dir.join(file);
            crate::deck_assets::direct(&dir)?;
            // This is a fresh private copied tree; overwriting a generated
            // gallery entry cannot modify either of the input snapshots.
            fs::write(target, bytes)?;
        }
        Some(report.workspace)
    } else {
        None
    };
    let gate_result = {
        let before_host = tree::Tree::capture(&prepared_path)?;
        gates::validate(&before_host, &published, options, &public)?
    };
    let controls = stage.path.join("control-root");
    fs::create_dir(&controls)?;
    fs::create_dir(controls.join("site-src"))?;
    templates.copy(&controls.join("site-src").join("host"))?;
    crate::site_host::stage_host_files(&prepared_path, &controls)
        .map_err(|e| refusal(format!("host routing gate: {e}")))?;
    // The reused atomic host writer's fresh file mode must not silently replace
    // Node writeFile(existing)'s mode or copyFile(template)'s source mode.
    {
        let generated = tree::Tree::capture(&prepared_path)?;
        for name in crate::site_host::HOST_FILES {
            let source_meta = if matches!(name, "wrangler.toml" | ".assetsignore") {
                templates.files.get(name).map(|v| &v.1)
            } else {
                source.files.get(name).map(|v| &v.1)
            };
            if let Some(source_meta) = source_meta {
                let mut next = generated.files[name].1.clone();
                next.readonly = source_meta.readonly;
                next.unix_mode = source_meta.unix_mode;
                next.unix_uid = source_meta.unix_uid;
                next.unix_gid = source_meta.unix_gid;
                tree::apply_metadata(&prepared_path.join(name), &next, false)?;
            }
        }
    }
    let prepared = tree::Tree::capture(&prepared_path)?;
    let mut excluded = vec![".git".into(), gates::MARKER.into()];
    if !prepared.has("guestbook.bento.html") {
        excluded.push("guestbook.bento.html".into());
    }
    let published_paths = published.legacy_paths();
    let staged_paths = prepared.legacy_paths();
    let superseded = crate::site_inventory::superseded_packs(&published_paths, &staged_paths);
    let legacy_deletions =
        crate::site_inventory::planned_deletions(&published_paths, &staged_paths, &excluded)
            .into_iter()
            .filter(|p| !superseded.contains(p))
            .collect::<Vec<_>>();
    if !legacy_deletions.is_empty() && !options.allow_deletions {
        return Err(refusal(format!(
            "preparation would delete {} published files; explicit --allow-deletions is required",
            legacy_deletions.len()
        )));
    }
    let deletion_groups = crate::site_inventory::group_deletions(&legacy_deletions);
    let replay = mirror::plan(&prepared, &published, &excluded)?;
    replay.materialize(&prepared, &published, &stage.path.join("mirror"))?;
    let diff = git_diff::diff(&stage.path)?;
    tree::write_new(&stage.path.join("diff.patch"), &diff)?;
    let mirror = tree::Tree::capture(&stage.path.join("mirror"))?;
    for (key, selected) in &replay.files {
        if mirror
            .files
            .get(key)
            .is_none_or(|v| v.0.sha256 != selected.sha256 || v.1 != selected.metadata)
        {
            return Err(
                invalid("materialized mirror differs from its exact replay evidence").into(),
            );
        }
    }
    if mirror.files.len() != replay.files.len() {
        return Err(invalid("materialized mirror has an unplanned file").into());
    }
    let mut rsync_recipe = vec!["-a".into(), "--delete".into()];
    for pattern in &excluded {
        rsync_recipe.extend(["--exclude".into(), pattern.clone()]);
    }
    rsync_recipe.extend([
        "-n".into(),
        "-v".into(),
        "--itemize-changes".into(),
        "STAGED/".into(),
        "PUBLISHED/".into(),
    ]);
    let report=Report{format:1,command:"site-prepare",release_eligible:false,publishes:false,original_mode:"publish-site.mjs --dry only; no online publisher or release certificate",workspace:workspace.clone(),prepared:workspace.join("prepared"),published_copy:workspace.join("published"),mirror:workspace.join("mirror"),diff:workspace.join("diff.patch"),staged_input:source.snapshot.root.clone(),published_input:published.snapshot.root.clone(),published_git_marker_only:true,path_semantics:if cfg!(windows){"legacy Windows inventory backslashes; actual mirror paths use forward slashes"}else{"legacy Linux forward-slash inventory and mirror paths"},rsync_recipe,metadata_profile:"default rsync -a file/directory quick check: integer-second mtime + size; no ACL/xattr/hardlink/device replay; foreign owners and special mode bits refused",gates:gate_result,excluded,legacy_deletions,superseded_packs:superseded,deletion_groups,mirror_deletions:replay.deleted,preserved:replay.preserved,quick_check_hidden_differences:replay.hidden_differences,changes:replay.changes,mirror_files:mirror.snapshot.files.clone(),prepared_files:prepared.snapshot.files.clone(),prepared_directories:prepared.directories.clone(),mirror_directories:mirror.directories.clone(),public_key_sha256:hash(crate::release_artifacts::payload_json(&public)?),inputs:inputs.receipts(),gallery_workspace,diff_sha256:hash(&diff),hardening:&["no input writes or input Git operations","fresh owned local output only","no symbolic/reparse links, special filesystem objects or foreign owner/group replay","no external Git drivers, filters, hooks, network or signing","strict native pack path/language/duplicate budgets","no release/push/account/guestbook-daemon operations"]};
    source.verify()?;
    published.verify()?;
    templates.verify()?;
    prepared.verify()?;
    mirror.verify()?;
    inputs.verify()?;
    stage.owned()?;
    tree::write_new(
        &stage.path.join("plan.json"),
        &serde_json::to_vec_pretty(&report).map_err(invalid)?,
    )?;
    tree::write_new(
        &stage.path.join(".bentoo-site-prepare.json"),
        br#"{"format":"bentoo/site-prepare-workspace/1","publishes":false}"#,
    )?;
    cache_directory.check()?;
    stage.publish(&workspace)?;
    cache_directory.check()?;
    Ok(report)
}
pub fn handles(command: &str) -> bool {
    matches!(command, "site-prepare" | "site-publish-plan")
}
pub fn run(args: &[String], default_root: &Path) -> Result<(), Error> {
    if args.first().is_none_or(|c| !handles(c)) {
        return Err(invalid("expected site-prepare command").into());
    }
    let mut root = default_root.to_path_buf();
    let mut values = BTreeMap::new();
    let mut flags = std::collections::BTreeSet::new();
    let mut i = 1;
    while i < args.len() {
        let flag = args[i].as_str();
        if matches!(
            flag,
            "--json" | "--gallery" | "--allow-deletions" | "--allow-release-downgrade"
        ) {
            if !flags.insert(flag.to_string()) {
                return Err(invalid("repeated site preparation flag").into());
            }
        } else if matches!(
            flag,
            "--root" | "--staged" | "--published" | "--workspace" | "--app" | "--public-key"
        ) {
            i += 1;
            let value = args
                .get(i)
                .filter(|v| !v.is_empty() && !v.starts_with("--"))
                .ok_or_else(|| invalid(format!("{flag} needs a value")))?;
            if values.insert(flag.to_string(), value.clone()).is_some() {
                return Err(invalid("repeated site preparation option").into());
            }
        } else {
            return Err(invalid(format!("unknown site preparation option: {flag}")).into());
        }
        i += 1;
    }
    if let Some(selected) = values.get("--root") {
        root = PathBuf::from(selected);
    }
    let resolve = |value: &str| -> io::Result<PathBuf> {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            Ok(path)
        } else {
            Ok(std::env::current_dir()?.join(path))
        }
    };
    let required = |flag: &str| -> io::Result<PathBuf> {
        resolve(
            values
                .get(flag)
                .ok_or_else(|| invalid(format!("site preparation requires {flag} DIRECTORY")))?,
        )
    };
    let options = Options {
        staged: required("--staged")?,
        published: required("--published")?,
        workspace: values.get("--workspace").cloned(),
        app: values.get("--app").cloned(),
        gallery: flags.contains("--gallery"),
        allow_deletions: flags.contains("--allow-deletions"),
        allow_release_downgrade: flags.contains("--allow-release-downgrade"),
        public_key: values.get("--public-key").map(|p| resolve(p)).transpose()?,
    };
    let result = prepare(&root, &options);
    if flags.contains("--json") {
        match &result {
            Ok(report) => println!("{}", serde_json::to_string_pretty(report).map_err(invalid)?),
            Err(error) => println!(
                "{}",
                json!({"ok":false,"exit":error.exit_code,"error":error.message,"release_eligible":false,"publishes":false})
            ),
        }
    }
    let report = result?;
    if !flags.contains("--json") {
        println!("local site preparation: {}", report.workspace.display());
        println!("  app {}, {} mirror files, {} original deletion-gate removals, {} quick-check hidden differences",report.gates.app,report.mirror_files.len(),report.legacy_deletions.len(),report.quick_check_hidden_differences.len());
        println!(
            "  no publication; review {} and {}",
            report.diff.display(),
            report.workspace.join("plan.json").display()
        );
    }
    Ok(())
}
