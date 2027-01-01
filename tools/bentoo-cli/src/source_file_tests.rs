// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Original source-file rigs over a bounded, authenticated read-only snapshot.
//! No Node, filesystem writes from scripts, or rewritten original assertions.
#[path = "source_file_tests/migration12_css.rs"]
mod css_hooks;
mod directories;
#[path = "source_file_tests/migration14_caps.rs"]
mod migration14_caps;
#[path = "source_file_tests/migration14_paths.rs"]
mod migration14_paths;
#[path = "source_file_tests/migration16_assertions.rs"]
mod migration16_assertions;
#[path = "source_file_tests/migration17_bytes.rs"]
mod migration17_bytes;
#[path = "source_file_tests/migration18_observer.rs"]
mod migration18_observer;
#[path = "source_file_tests/migration19_relay.rs"]
mod migration19_relay;
#[path = "source_file_tests/migration43_buffer.rs"]
mod migration43_buffer;
#[path = "source_file_tests/migration57_grants.rs"]
mod migration57_grants;
#[path = "source_file_tests/migration58_guarded.rs"]
mod migration58_guarded;
#[path = "source_file_tests/migration58_hash.rs"]
mod migration58_hash;
#[path = "source_file_tests/migration59_docindex_hash.rs"]
mod migration59_docindex_hash;
#[path = "source_file_tests/migration60_seal_buffer.rs"]
mod migration60_seal_buffer;
#[path = "source_file_tests/migration64_gate1_crypto.rs"]
mod migration64_gate1_crypto;
#[path = "source_file_tests/migration64_roster_crypto.rs"]
mod migration64_roster_crypto;
#[path = "source_file_tests/migration67_i18n.rs"]
mod migration67_i18n;
mod migration73_people;
mod migration74_disk;
mod registry;
mod snapshot;
#[cfg(test)]
mod tests;
#[path = "source_file_tests/migration20_hooks.rs"]
mod ts_hooks;

use crate::{browser::Browser, deps, frontend, script_tests};
use registry::Rig;
#[cfg(test)]
use registry::RIGS;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use snapshot::{host_path, Snapshot};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
pub fn available_sources() -> Vec<String> {
    registry::all()
        .map(|rig| format!("scripts/test-{}.{}", rig.name, rig.extension))
        .collect()
}
/// The reviewed source-file rigs that run with the Node event-loop profile.
#[cfg(test)]
pub(crate) fn event_loop_profiles() -> Vec<(&'static str, Option<u64>)> {
    registry::all()
        .map(|rig| (rig.name, registry::event_loop(rig)))
        .filter(|(_, idle_ms)| idle_ms.is_some())
        .collect()
}
pub fn native_invocation(args: &[&str]) -> bool {
    matches!(args, ["--all"])
        || matches!(args,["--test",name] if registry::all().any(|rig|rig.name==*name))
}
fn approval(source: &str, pin: &str) -> io::Result<()> {
    if hash(source.replace("\r\n", "\n")) != pin {
        return Err(invalid("complete approved original source changed; review its body before updating the fixed source-file rig pin"));
    }
    Ok(())
}
fn entry_path(rig: &Rig) -> String {
    format!("scripts/test-{}.{}", rig.name, rig.extension)
}
fn manifest(rig: &Rig) -> Vec<String> {
    std::iter::once(entry_path(rig))
        .chain(rig.reads.iter().map(|p| p.to_string()))
        .chain(registry::optional_reads(rig).iter().map(|p| p.to_string()))
        .chain(rig.modules.iter().map(|(p, _)| p.to_string()))
        .chain((registry::ts_hooks(rig)).then(|| ts_hooks::HOOK.to_string()))
        .collect()
}
/// The exact tracked stylesheet listing the css-balance rig would obtain from
/// `git ls-files *.css` at the canonical root, with the same reviewed segment
/// filter the original rig applies to its result.
fn tracked_css(root: &Path) -> io::Result<Vec<String>> {
    let program = std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into());
    let output = Command::new(program)
        .arg("-C")
        .arg(host_path(root))
        .args(["ls-files", "--", "*.css"])
        .stdin(std::process::Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(invalid(
            "css-balance rig cannot list its reviewed tracked stylesheets",
        ));
    }
    let text = std::str::from_utf8(&output.stdout).map_err(invalid)?;
    Ok(text
        .split('\n')
        .filter(|f| {
            !f.is_empty() && !f.split('/').any(|seg| {
                matches!(seg, "node_modules" | "dist" | "dist-single" | "vendor")
            })
        })
        .map(String::from)
        .collect())
}
struct Capability {
    key: String,
    bootstrap: String,
    table: Value,
    context: Option<Value>,
    path_resolve: bool,
    versions_unicode: Option<&'static str>,
}
impl Capability {
    fn new(table: Value) -> io::Result<Self> {
        let key = script_tests::terminal_registration_token()?;
        let bootstrap = include_str!("source_file_tests/audit.js")
            .replace("__TOKEN__", &serde_json::to_string(&key).map_err(invalid)?);
        Ok(Self {
            key,
            bootstrap,
            table,
            context: None,
            path_resolve: false,
            versions_unicode: None,
        })
    }
    fn adapter(
        &self,
        windows: bool,
        binary_fs: bool,
        temp_fs: bool,
        temp_modules: &Value,
    ) -> io::Result<String> {
        let encoded_key =
            serde_json::to_string(&serde_json::to_string(&self.key).map_err(invalid)?)
                .map_err(invalid)?;
        let table = serde_json::to_string(&self.table).map_err(invalid)?;
        let context = serde_json::to_string(&self.context).map_err(invalid)?;
        let temp_modules = serde_json::to_string(temp_modules).map_err(invalid)?;
        // One pass over the authored template. Inserted source bytes and root
        // names may themselves contain marker text and must never be rescanned.
        let markers = regex::Regex::new(
            "__WINDOWS__|__BINARY_FS__|__TEMP_FS__|__TEMP_MODULES__|__PATH_RESOLVE__|__KEY_JSON__|__TABLE__|__CWD__",
        )
        .map_err(invalid)?;
        Ok(markers
            .replace_all(
                include_str!("source_file_tests/adapter.js"),
                |capture: &regex::Captures<'_>| match &capture[0] {
                    "__WINDOWS__" => {
                        if windows {
                            "true".into()
                        } else {
                            "false".into()
                        }
                    }
                    "__PATH_RESOLVE__" => {
                        if self.path_resolve {
                            "true".into()
                        } else {
                            "false".into()
                        }
                    }
                    "__BINARY_FS__" => {
                        if binary_fs {
                            "true".into()
                        } else {
                            "false".into()
                        }
                    }
                    "__TEMP_FS__" => {
                        if temp_fs {
                            "true".into()
                        } else {
                            "false".into()
                        }
                    }
                    "__TEMP_MODULES__" => temp_modules.clone(),
                    "__KEY_JSON__" => encoded_key.clone(),
                    "__TABLE__" => table.clone(),
                    "__CWD__" => context.clone(),
                    _ => unreachable!(),
                },
            )
            .into_owned())
    }
    fn with_cwd(mut self, root: &Path) -> io::Result<Self> {
        let text = host_path(root)
            .to_str()
            .ok_or_else(|| invalid("non-UTF8 source CWD"))?
            .to_string();
        self.context = Some(json!({"root":text,"sha256":hash(text.as_bytes()),"bytes":text.len()}));
        Ok(self)
    }
}
fn write(
    stage: &Path,
    name: &str,
    content: &str,
    allowed: &mut BTreeMap<PathBuf, String>,
) -> io::Result<PathBuf> {
    let path = stage.join(name);
    fs::create_dir_all(
        path.parent()
            .ok_or_else(|| invalid("missing stage parent"))?,
    )?;
    fs::write(&path, content)?;
    allowed.insert(path.canonicalize()?, hash(content));
    Ok(path)
}
fn native_output(command: &mut Command, context: &str) -> io::Result<()> {
    let output = command
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .output()?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(invalid(format!(
            "{context}: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok(())
}
#[allow(clippy::too_many_arguments)]
fn transform(
    esbuild: &Path,
    stage: &Path,
    snapshot: &Snapshot,
    name: &str,
    source: &str,
    allowed: &mut BTreeMap<PathBuf, String>,
    cwd: bool,
    argv_freeze: bool,
    fake_idb: bool,
    offline_fetch_stub: bool,
    log_level: &str,
) -> io::Result<PathBuf> {
    let input = stage.join(if name.ends_with(".ts") {
        "transform-input.ts"
    } else {
        "transform-input.mjs"
    });
    fs::write(&input, source)?;
    let output = stage.join(name);
    fs::create_dir_all(
        output
            .parent()
            .ok_or_else(|| invalid("missing transformed source parent"))?,
    )?;
    let definition = format!(
        "--define:import.meta.url={}",
        serde_json::to_string(&snapshot.file_url(name)?).map_err(invalid)?
    );
    let filename = host_path(&snapshot.root).join(name);
    let dirname = filename
        .parent()
        .ok_or_else(|| invalid("original module parent"))?;
    let filename = filename
        .to_str()
        .ok_or_else(|| invalid("non-UTF8 original module filename"))?
        .to_string();
    let dirname = dirname
        .to_str()
        .ok_or_else(|| invalid("non-UTF8 original module dirname"))?
        .to_string();
    #[cfg(windows)]
    let (filename, dirname) = (filename.replace('/', "\\"), dirname.replace('/', "\\"));
    // A single nonbundled input keeps no compiler-discovered source reads.
    // The original URL is an AST definition; comments/strings are untouched.
    let mut command = Command::new(esbuild);
    command
        .current_dir(stage)
        .arg(input)
        .arg("--format=esm")
        .arg("--target=chrome120")
        .arg(format!("--log-level={log_level}"))
        .arg(definition)
        .arg(format!(
            "--define:import.meta.filename={}",
            serde_json::to_string(&filename).map_err(invalid)?
        ))
        .arg(format!(
            "--define:import.meta.dirname={}",
            serde_json::to_string(&dirname).map_err(invalid)?
        ))
        .arg(format!("--outfile={}", output.display()));
    if cwd {
        command
            .arg("--define:process.cwd=__bentooOriginalCwd")
            .arg(format!(
                "--inject:{}",
                stage.join("capabilities/cwd-inject.mjs").display()
            ));
    }
    if argv_freeze {
        command.arg("--define:process.argv=[]");
    }
    if offline_fetch_stub {
        command.arg("--define:fetch=globalThis.__bentooFetchStub");
    }
    if fake_idb {
        // The worker's real IndexedDB is a legacy-unforgeable binding, so the
        // reviewed in-memory shape cannot shadow the global. The original
        // rigs' bare `indexedDB`/`IDBKeyRange` identifiers are bound to the
        // reviewed stand-ins at bundle time instead.
        command
            .arg("--define:indexedDB=__bentooFakeIndexedDB")
            .arg("--define:IDBKeyRange=__bentooFakeIDBKeyRange");
    }
    native_output(&mut command, "native per-module source transform")?;
    allowed.insert(output.canonicalize()?, hash(fs::read(&output)?));
    Ok(output)
}
#[cfg(test)]
fn bundle(
    esbuild: &Path,
    stage: &Path,
    entry: &Path,
    allowed: &BTreeMap<PathBuf, String>,
) -> io::Result<String> {
    bundle_configured(esbuild, stage, entry, allowed, None, None)
}
#[cfg(test)]
fn bundle_configured(
    esbuild: &Path,
    stage: &Path,
    entry: &Path,
    allowed: &BTreeMap<PathBuf, String>,
    css: Option<&css_hooks::Contract>,
    assertions: Option<&migration16_assertions::Contract>,
) -> io::Result<String> {
    bundle_with_hooks(
        esbuild,
        stage,
        entry,
        allowed,
        BundleHooks {
            css,
            assertions,
            ts: None,
            assert_default: false,
            buffer_module: false,
            webcrypto: false,
            empty_css: false,
            formbox_hash: false,
            docindex_hash: false,
            gate1_crypto: false,
            roster_crypto: false,
            zlib_inert: false,
            temp_fs: false,
            jsdom_absent: false,
            fake_idb_module: false,
            tab_query_copies: false,
            bound_idb_global: false,
            guarded_browser: false,
            log_level: "warning",
        },
    )
}
/// The reviewed optional bundle contracts, admitted per rig by the registry.
struct BundleHooks<'a> {
    css: Option<&'a css_hooks::Contract>,
    assertions: Option<&'a migration16_assertions::Contract>,
    ts: Option<&'a ts_hooks::Contract>,
    assert_default: bool,
    buffer_module: bool,
    webcrypto: bool,
    empty_css: bool,
    formbox_hash: bool,
    docindex_hash: bool,
    gate1_crypto: bool,
    roster_crypto: bool,
    zlib_inert: bool,
    temp_fs: bool,
    jsdom_absent: bool,
    fake_idb_module: bool,
    tab_query_copies: bool,
    bound_idb_global: bool,
    guarded_browser: bool,
    log_level: &'a str,
}
fn bundle_with_hooks(
    esbuild: &Path,
    stage: &Path,
    entry: &Path,
    allowed: &BTreeMap<PathBuf, String>,
    hooks: BundleHooks<'_>,
) -> io::Result<String> {
    let BundleHooks {
        css,
        assertions,
        ts,
        assert_default,
        buffer_module,
        webcrypto,
        empty_css,
        formbox_hash,
        docindex_hash,
        gate1_crypto,
        roster_crypto,
        zlib_inert,
        temp_fs,
        jsdom_absent,
        fake_idb_module,
        tab_query_copies,
        bound_idb_global,
        guarded_browser,
        log_level,
    } = hooks;
    let output = stage.join("bundle.js");
    let meta = stage.join("bundle-meta.json");
    let mut command = Command::new(esbuild);
    command
        .current_dir(stage)
        .arg(entry)
        .args([
            "--bundle",
            "--format=esm",
            "--platform=browser",
            "--target=chrome120",
        ])
        .arg(format!("--log-level={log_level}"))
        .arg(format!("--outfile={}", output.display()))
        .arg(format!("--metafile={}", meta.display()));
    for alias in ["fs", "path", "url"] {
        let own;
        let module: &str = if guarded_browser && alias == "url" {
            "capabilities/guarded-url.mjs"
        } else {
            own = format!("capabilities/{alias}.mjs");
            &own
        };
        command.arg(format!(
            "--alias:node:{alias}={}",
            stage.join(module).display()
        ));
    }
    if guarded_browser {
        command.arg(format!(
            "--alias:node:fs/promises={}",
            stage.join("capabilities/guarded-fsp.mjs").display()
        ));
    }
    if zlib_inert {
        command.arg(format!(
            "--alias:node:zlib={}",
            stage.join("capabilities/zlib.mjs").display()
        ));
    }
    if temp_fs {
        command.arg(format!(
            "--alias:node:os={}",
            stage.join("capabilities/os.mjs").display()
        ));
    }
    if jsdom_absent {
        command.arg(format!(
            "--alias:jsdom={}",
            stage.join("capabilities/jsdom-absent.mjs").display()
        ));
    }
    if buffer_module {
        command.arg(format!(
            "--alias:node:buffer={}",
            stage.join("capabilities/buffer.mjs").display()
        ));
    }
    if webcrypto || formbox_hash || docindex_hash || gate1_crypto || roster_crypto {
        command.arg(format!(
            "--alias:node:crypto={}",
            stage.join("capabilities/crypto.mjs").display()
        ));
    }
    if css.is_some() || empty_css {
        command.arg("--loader:.css=empty");
    }
    if bound_idb_global {
        // The worker's real IndexedDB cannot be shadowed reliably for every
        // reader, so the shipped blobs module's and the reviewed rig's bare
        // `indexedDB` identifiers are bound to the in-memory shape at bundle
        // time; the shape is exposed through the trusted bootstrap below.
        command.arg("--define:indexedDB=__bentooFakeIndexedDB");
    }
    if css.is_some() || ts.is_some() || fake_idb_module {
        command.arg(format!(
            "--alias:node:module={}",
            stage.join("capabilities/module.mjs").display()
        ));
    }
    if let Some(assertions) = assertions {
        command.arg(format!(
            "--alias:node:assert/strict={}",
            stage.join(assertions.alias()).display()
        ));
    } else if assert_default {
        // The reviewed default-import assertion bridge: the complete original
        // shim already behind the script-rig contract, mapped for rigs whose
        // only Node assertion surface is this import.
        command
            .arg(format!(
                "--alias:node:assert={}",
                stage.join("capabilities/assert.ts").display()
            ))
            .arg(format!(
                "--alias:node:assert/strict={}",
                stage.join("capabilities/assert-strict.ts").display()
            ));
    }
    command.arg(format!(
        "--alias:__bentoo_source_cwd_core={}",
        stage.join("capabilities/core.mjs").display()
    ));
    native_output(
        &mut command,
        "native source-file rig bundle (unknown imports are blocked)",
    )?;
    let metadata: Value = serde_json::from_slice(&fs::read(meta)?).map_err(invalid)?;
    validate_inputs(&metadata, stage, allowed, tab_query_copies)?;
    if let Some(css) = css {
        css.graph(&metadata, stage)?;
    }
    fs::read_to_string(output)
}
fn validate_inputs(
    meta: &Value,
    stage: &Path,
    allowed: &BTreeMap<PathBuf, String>,
    tab_query_copies: bool,
) -> io::Result<()> {
    let inputs = meta["inputs"]
        .as_object()
        .filter(|m| !m.is_empty())
        .ok_or_else(|| invalid("missing source-file module graph"))?;
    let outputs = meta["outputs"]
        .as_object()
        .filter(|m| m.len() == 1)
        .ok_or_else(|| invalid("source-file rig must have one output"))?;
    for output in outputs.values() {
        if output["imports"].as_array().is_none_or(|v| !v.is_empty())
            || output["exports"].as_array().is_none_or(|v| !v.is_empty())
        {
            return Err(invalid(
                "source-file rig has unresolved imports/entry exports",
            ));
        }
    }
    let canonical = stage.canonicalize()?;
    for name in inputs.keys() {
        // A reviewed `?tab=N` copy resolves to the real file it queries; any
        // other input name is taken verbatim and must exist as written.
        let path_name = match name.rsplit_once('?') {
            Some((file, query))
                if tab_query_copies
                    && query
                        .strip_prefix("tab=")
                        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())) =>
            {
                file
            }
            _ => name,
        };
        let path = stage.join(path_name).canonicalize()?;
        if !path.starts_with(&canonical)
            || allowed
                .get(&path)
                .is_none_or(|expected| hash(fs::read(&path).unwrap_or_default()) != *expected)
        {
            return Err(invalid(format!(
                "unowned/changed source-file bundle input: {name}"
            )));
        }
    }
    Ok(())
}
#[cfg(test)]
fn validate_audits(
    result: &Value,
    snapshot: &Snapshot,
    reads: &[&str],
    missing: &[&str],
) -> io::Result<()> {
    validate_audits_for(
        result,
        snapshot,
        &ReadContract {
            required: reads,
            allowed: reads,
            missing,
            missing_directories: &[],
            rules: &[],
            context: None,
            context_required: false,
            observed_helper: None,
            temp_fs: false,
            stat_missing: false,
        },
    )
}
struct ReadContract<'a> {
    required: &'a [&'a str],
    allowed: &'a [&'a str],
    missing: &'a [&'a str],
    missing_directories: &'a [&'a str],
    rules: &'a [directories::Rule],
    context: Option<&'a Value>,
    context_required: bool,
    observed_helper: Option<script_tests::ObservedHelper>,
    temp_fs: bool,
    stat_missing: bool,
}
#[cfg(test)]
fn validate_audits_for(
    result: &Value,
    snapshot: &Snapshot,
    contract: &ReadContract<'_>,
) -> io::Result<()> {
    validate_audits_with_css(result, snapshot, contract, None)
}
#[cfg(test)]
fn validate_audits_with_css(
    result: &Value,
    snapshot: &Snapshot,
    contract: &ReadContract<'_>,
    css: Option<&css_hooks::Contract>,
) -> io::Result<()> {
    validate_audits_all(result, snapshot, contract, css, None)
}
fn validate_audits_all(
    result: &Value,
    snapshot: &Snapshot,
    contract: &ReadContract<'_>,
    css: Option<&css_hooks::Contract>,
    ts: Option<&ts_hooks::Contract>,
) -> io::Result<()> {
    let ReadContract {
        required,
        allowed,
        missing,
        missing_directories,
        rules,
        context,
        context_required,
        observed_helper,
        temp_fs,
        stat_missing,
    } = contract;
    let empty_contract = required.is_empty()
        && allowed.is_empty()
        && missing.is_empty()
        && missing_directories.is_empty()
        && rules.is_empty()
        && context.is_none()
        && !*context_required
        && observed_helper.is_none()
        && !*temp_fs
        && !*stat_missing
        && css.is_none()
        && ts.is_none();
    if css.is_some() && ts.is_some() {
        return Err(invalid(
            "CSS-only and TypeScript resolve hooks have no combined contract",
        ));
    }
    if css.is_some() && observed_helper.is_some() {
        return Err(invalid(
            "CSS hooks and observed helpers have no combined contract",
        ));
    }
    let events = result["fileAudits"]
        .as_array()
        .filter(|v| !v.is_empty() || empty_contract)
        .ok_or_else(|| invalid("missing authenticated source-file read evidence"))?;
    let mut seen = BTreeSet::new();
    let mut seen_directories = BTreeSet::new();
    let mut seen_stat_only = BTreeSet::new();
    // The offline policy rig classifies every entry of each discovered app
    // source tree with statSync before reading only the `.ts` files. Entries
    // outside the read extension are admitted for stat alone, with exact byte
    // and hash evidence from the same captured snapshot.
    let mut stat_only: BTreeMap<String, (String, usize)> = BTreeMap::new();
    if *stat_missing {
        for (name, directory) in &snapshot.directories {
            if *name == "." || !directories::contains_dir(rules, name) {
                continue;
            }
            for entry in &directory.entries {
                if entry.kind != "file" {
                    continue;
                }
                let rel = format!("{name}/{}", entry.name);
                if allowed.contains(&rel.as_str()) || missing.contains(&rel.as_str()) {
                    continue;
                }
                if let Some(input) = snapshot.files.get(&rel) {
                    stat_only.insert(rel, (input.sha256.clone(), input.bytes));
                }
            }
        }
    }
    let mut saw_cwd = false;
    let mut helper_consumed = false;
    let mut helper_finalized = false;
    let mut css_registered = false;
    let mut ts_registrations = 0usize;
    // The reviewed virtual temp filesystem, replayed from the audited
    // operations themselves: every temp-readdir listing is re-derived from the
    // preceding temp-mkdir/temp-write/temp-rm events and compared exactly.
    let mut temp_dirs: BTreeMap<String, Vec<(String, bool)>> = BTreeMap::new();
    for (at, event) in events.iter().enumerate() {
        if event["op"] == "ts-hook-registered" {
            let ts = ts.ok_or_else(|| invalid("unapproved TypeScript resolve-hook audit"))?;
            if ts_registrations >= ts.max_registrations {
                return Err(invalid("repeated TypeScript resolve-hook registration"));
            }
            ts.audit(event, ts_registrations)?;
            ts_registrations += 1;
            continue;
        }
        if event["op"] == "css-hook-registered" {
            let css = css.ok_or_else(|| invalid("unapproved CSS-only hook audit"))?;
            if css_registered {
                return Err(invalid("repeated CSS hook registration"));
            }
            css.audit(event, at)?;
            css_registered = true;
            continue;
        }
        if matches!(
            event["op"].as_str(),
            Some("helper-consumed" | "helper-finalized")
        ) {
            if *observed_helper != Some(script_tests::ObservedHelper::Ok)
                || event["seq"].as_u64() != Some(at as u64 + 1)
                || event["kind"] != "source-file-audit"
                || event["path"] != "@observed/ok"
                || event["helper"] != "ok"
                || event.as_object().is_none_or(|object| object.len() != 6)
            {
                return Err(invalid("unapproved or forged observed-helper audit"));
            }
            if event["op"] == "helper-consumed" {
                if at != 0 || helper_consumed || helper_finalized || event["count"] != 0 {
                    return Err(invalid(
                        "observed helper was not consumed exactly once before its original body",
                    ));
                }
                helper_consumed = true;
            } else {
                let count = event["count"]
                    .as_u64()
                    .filter(|count| *count > 0 && *count <= 10000);
                if !helper_consumed
                    || helper_finalized
                    || at + 1 != events.len()
                    || count.is_none()
                    || count != result["results"][0]["checks"].as_u64()
                {
                    return Err(invalid("observed helper final getter evidence is missing, repeated or differs from actual terminal checks"));
                }
                helper_finalized = true;
            }
            continue;
        }
        let path = event["path"]
            .as_str()
            .ok_or_else(|| invalid("source-file operation denied or invalid audit path"))?;
        if event["op"] == "cwd" {
            let expected = context.ok_or_else(|| invalid("unapproved source CWD capability"))?;
            if event["seq"].as_u64() != Some(at as u64 + 1)
                || path != "."
                || event["sha256"] != expected["sha256"]
                || event["bytes"] != expected["bytes"]
                || event.get("capability").is_some()
            {
                return Err(invalid(
                    "source CWD context evidence differs from actual canonical root",
                ));
            }
            saw_cwd = true;
            continue;
        }
        if matches!(
            event["op"].as_str(),
            Some(
                "temp-mkdir"
                    | "temp-write"
                    | "temp-rm"
                    | "temp-readdir"
                    | "temp-mkdt"
                    | "temp-realpath"
                    | "temp-module"
                    | "temp-kernel-href"
            )
        ) {
            if !*temp_fs {
                return Err(invalid("unapproved temp filesystem audit"));
            }
            if event["seq"].as_u64() != Some(at as u64 + 1) || event.get("capability").is_some() {
                return Err(invalid("invalid temp filesystem audit shape"));
            }
            if event["op"] == "temp-kernel-href" {
                // The reviewed rig turns real kernel paths into file URLs it
                // embeds in the mutant text; the tree replay is not involved.
                continue;
            }
            let rel = event["path"]
                .as_str()
                .filter(|rel| {
                    !rel.is_empty()
                        && !rel.starts_with('/')
                        && !rel.contains('\\')
                        && rel
                            .split('/')
                            .all(|part| !part.is_empty() && part != "." && part != "..")
                })
                .map(String::from)
                .ok_or_else(|| invalid("invalid temp filesystem path"))?;
            let (parent, name) = match rel.rsplit_once('/') {
                Some((parent, name)) => (parent.to_string(), name.to_string()),
                None => (String::new(), rel.clone()),
            };
            match event["op"].as_str() {
                Some("temp-mkdir" | "temp-mkdt") => {
                    let mut walked = String::new();
                    for part in rel.split('/') {
                        if !walked.is_empty() {
                            walked.push('/');
                        }
                        walked.push_str(part);
                        temp_dirs.entry(walked.clone()).or_default();
                    }
                    let kids = temp_dirs.entry(parent).or_default();
                    if !kids.iter().any(|(kid, _)| kid == &name) {
                        kids.push((name, true));
                    }
                }
                Some("temp-write") => {
                    let hex = event["hex"]
                        .as_str()
                        .ok_or_else(|| invalid("missing temp write content"))?;
                    if hex.len() % 2 != 0 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                        return Err(invalid("invalid temp write content encoding"));
                    }
                    let bytes = hex.len() / 2;
                    if bytes > 98304 || event["bytes"].as_u64() != Some(bytes as u64) {
                        return Err(invalid("temp write byte evidence drift"));
                    }
                    if !parent.is_empty() && !temp_dirs.contains_key(&parent) {
                        return Err(invalid("temp write into a missing directory"));
                    }
                    let kids = temp_dirs.entry(parent).or_default();
                    match kids.iter_mut().find(|(kid, _)| kid == &name) {
                        Some((_, is_dir)) if *is_dir => {
                            return Err(invalid("temp write over a directory"));
                        }
                        Some(_) => {}
                        None => kids.push((name, false)),
                    }
                }
                Some("temp-rm") => {
                    let prefix = format!("{rel}/");
                    temp_dirs.retain(|key, _| key != &rel && !key.starts_with(&prefix));
                    if let Some(kids) = temp_dirs.get_mut(&parent) {
                        kids.retain(|(kid, _)| kid != &name);
                    }
                }
                Some("temp-realpath" | "temp-module") => {
                    if event["op"] == "temp-realpath" {
                        if !temp_dirs.contains_key(&rel) {
                            return Err(invalid("temp realpath of a missing virtual directory"));
                        }
                    } else {
                        let kids = match temp_dirs.get(&parent) {
                            Some(kids) => kids,
                            None => {
                                return Err(invalid("temp module serve outside the virtual tree"));
                            }
                        };
                        if !kids.iter().any(|(kid, is_dir)| kid == &name && !is_dir) {
                            return Err(invalid("temp module serve before its write"));
                        }
                    }
                }
                _ => {
                    let kids = temp_dirs
                        .get(&rel)
                        .ok_or_else(|| invalid("temp readdir of a missing virtual directory"))?;
                    let names = event["names"]
                        .as_array()
                        .ok_or_else(|| invalid("missing temp directory listing"))?;
                    let kinds = event["kinds"]
                        .as_array()
                        .ok_or_else(|| invalid("missing temp directory kinds"))?;
                    if event["count"].as_u64() != Some(kids.len() as u64)
                        || event["with_file_types"] != json!(true)
                        || names.len() != kids.len()
                        || kinds.len() != kids.len()
                        || names.iter().zip(kids.iter()).zip(kinds.iter()).any(
                            |((name, (kid, is_dir)), kind)| {
                                name.as_str() != Some(kid.as_str())
                                    || (kind.as_str() == Some("directory")) != *is_dir
                                    || (kind.as_str() != Some("file")
                                        && kind.as_str() != Some("directory"))
                            },
                        )
                    {
                        return Err(invalid(
                            "temp directory listing differs from the replayed virtual tree",
                        ));
                    }
                }
            }
            continue;
        }
        if matches!(
            event["op"].as_str(),
            Some("readdir" | "exists-directory" | "stat-directory")
        ) {
            let directory = snapshot
                .directories
                .get(path)
                .filter(|_| directories::contains_dir(rules, path))
                .ok_or_else(|| invalid("unapproved actual directory audit"))?;
            if event["seq"].as_u64() != Some(at as u64 + 1)
                || event["sha256"] != directory.sha256
                || event["count"].as_u64() != Some(directory.entries.len() as u64)
                || event["order_mode"] != directory.order_mode
                || (event["op"] == "readdir" && !event["with_file_types"].is_boolean())
                || event.get("capability").is_some()
            {
                return Err(invalid("invalid directory marker/order/type evidence"));
            }
            if event["op"] == "readdir" {
                seen_directories.insert(path);
            }
            continue;
        }
        if missing_directories.contains(&path) {
            if event["seq"].as_u64() != Some(at as u64 + 1)
                || event["op"] != "readdir-missing"
                || event["missing"] != true
                || event["sha256"] != Value::Null
                || event["bytes"] != 0
                || event.get("capability").is_some()
            {
                return Err(invalid("invalid declared-missing directory evidence"));
            }
            seen.insert(path);
            continue;
        }
        if let Some((sha256, bytes)) = stat_only.get(path) {
            if event["seq"].as_u64() != Some(at as u64 + 1)
                || event["op"] != "stat"
                || event["sha256"] != *sha256
                || event["bytes"].as_u64() != Some(*bytes as u64)
                || event.get("capability").is_some()
            {
                return Err(invalid("invalid stat-only directory entry evidence"));
            }
            seen_stat_only.insert(path);
            continue;
        }
        if event["op"] == "stat-missing" {
            if !*stat_missing
                || !registry::offline_stat_missing_probes().contains(&path)
                || event["seq"].as_u64() != Some(at as u64 + 1)
                || event["missing"] != true
                || event["sha256"] != Value::Null
                || event["bytes"] != 0
                || event.get("capability").is_some()
                || snapshot.directories.contains_key(path)
                || !path.ends_with("/src")
                || !snapshot.directories.get(".").is_some_and(|root| {
                    let parent = path.trim_end_matches("/src");
                    root.entries.iter().any(|e| e.name == parent)
                })
            {
                return Err(invalid("invalid offline missing-probe stat evidence"));
            }
            seen.insert(path);
            continue;
        }
        if missing.contains(&path) {
            if !snapshot.is_missing(path)
                || event["seq"].as_u64() != Some(at as u64 + 1)
                || event["missing"] != true
                || event["sha256"] != Value::Null
                || event["bytes"] != 0
                || !matches!(event["op"].as_str(), Some("read-missing" | "exists"))
                || event.get("capability").is_some()
            {
                return Err(invalid("invalid declared-missing source-file evidence"));
            }
            seen.insert(path);
            continue;
        }
        let source = snapshot
            .files
            .get(path)
            .filter(|_| allowed.contains(&path))
            .ok_or_else(|| invalid("unapproved source-file read evidence"))?;
        if event["seq"].as_u64() != Some(at as u64 + 1)
            || event["sha256"] != source.sha256
            || event["bytes"].as_u64() != Some(source.bytes as u64)
            || !matches!(event["op"].as_str(), Some("read" | "exists" | "stat"))
            || (event["op"] == "exists" && event["missing"] != false)
            || event.get("capability").is_some()
        {
            return Err(invalid("invalid authenticated source-file read evidence"));
        }
        seen.insert(path);
    }
    if ts.is_some_and(|ts| ts_registrations != ts.max_registrations) {
        return Err(invalid(
            "original rig did not register its exact reviewed TypeScript resolve hook count",
        ));
    }
    if css.is_some() && !css_registered {
        return Err(invalid(
            "original rig did not register its reviewed CSS-only hook",
        ));
    }
    if observed_helper.is_some() && (!helper_consumed || !helper_finalized) {
        return Err(invalid(
            "observed original helper has no complete authenticated consume/final-getter proof",
        ));
    }
    if required
        .iter()
        .chain(missing.iter())
        .any(|path| !seen.contains(path))
    {
        return Err(invalid(
            "original source-file rig did not exercise every reviewed input",
        ));
    }
    if seen_stat_only.len() != stat_only.len()
        || (*stat_missing
            && registry::offline_stat_missing_probes()
                .iter()
                .any(|probe| !seen.contains(probe)))
    {
        return Err(invalid(
            "original offline policy rig did not stat every reviewed directory entry and missing probe",
        ));
    }
    if rules
        .iter()
        .any(|rule| !seen_directories.contains(rule.path))
    {
        return Err(invalid(
            "original rig did not exercise each reviewed directory scope",
        ));
    }
    if *context_required && !saw_cwd {
        return Err(invalid(
            "original rig did not exercise its reviewed CWD context",
        ));
    }
    Ok(())
}
fn execute(
    browser: &Browser,
    esbuild: &Path,
    snapshot: &Snapshot,
    rig: &Rig,
    css_balance_files: Option<&[String]>,
) -> io::Result<Value> {
    let stage = frontend::Stage::new()?;
    let source_name = entry_path(rig);
    let source = snapshot.text(&source_name)?;
    approval(source, rig.pin)?;
    let adapted_source = registry::entry_adaptation(rig, source);
    let source = adapted_source.as_ref();
    let token = rig
        .terminal
        .then(script_tests::terminal_registration_token)
        .transpose()?;
    let guarded = registry::guarded_exit_branches(rig);
    if rig.terminal
        && !migration19_relay::is_relay(rig)
        && (source.matches("process.exit(").count() != 1 + guarded.map_or(0, |(n, _)| n)
            || guarded.is_some_and(|(n, markers)| {
                source.matches("process.exit(0)").count() != n
                    || !markers.iter().all(|marker| source.contains(marker))
            })
            || !source
                .trim_end()
                .ends_with(registry::final_exit_suffix(rig)))
    {
        return Err(invalid("approved final source-file exit shape changed"));
    }
    let benign_warning = registry::benign_esbuild_warning(rig);
    if benign_warning
        && !source.contains("ok(fieldContext(emptyDoc()).cell?.('Q3!Revenue') === null ?? true,")
    {
        return Err(invalid(
            "exact reviewed esbuild warning line changed; re-review before narrowing diagnostics",
        ));
    }
    let missing = registry::declared_missing(rig);
    let rules = registry::directory_rules(rig);
    let css_allowed: Vec<&str> = css_balance_files
        .map(|files| files.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let allowed_reads = snapshot
        .files
        .keys()
        .filter(|path| {
            rig.reads.contains(&path.as_str())
                || registry::optional_reads(rig).contains(&path.as_str())
                || directories::allows(rules, path)
                || css_allowed.contains(&path.as_str())
        })
        .map(String::as_str)
        .collect::<Vec<_>>();
    let cwd = registry::cwd_context(rig);
    let default_namespace = registry::default_fs_namespace(rig);
    let utf8_buffer = registry::utf8_buffer(rig);
    let assert_module = registry::assert_module(rig);
    let binary_reads = registry::binary_reads(rig);
    let byte_buffer = registry::byte_buffer(rig);
    if byte_buffer && (utf8_buffer || (assert_module && !registry::combined_buffer_assert(rig))) {
        return Err(invalid(
            "UTF-8 buffer and assertion bridges have no combined buffer profile",
        ));
    }
    if !binary_reads.is_empty() && binary_reads.iter().any(|path| !rig.reads.contains(path)) {
        return Err(invalid("binary read outside the reviewed read set"));
    }
    let css = css_hooks::Contract::capture(snapshot, rig)?;
    let ts = ts_hooks::Contract::capture(snapshot, rig)?;
    let catalogs = migration67_i18n::Contract::capture(snapshot, rig)?;
    let people_contract = migration73_people::Contract::capture(rig, snapshot, esbuild)?;
    let disk_contract = migration74_disk::Contract::capture(rig, snapshot, esbuild)?;
    let mut temp_modules = serde_json::Map::new();
    for map in [
        people_contract.as_ref().map(|c| c.modules_json()),
        disk_contract.as_ref().map(|c| c.modules_json()),
    ] {
        if let Some(Value::Object(entries)) = map {
            for (key, value) in entries {
                if temp_modules.contains_key(key) {
                    return Err(invalid("duplicate temp module"));
                }
                temp_modules.insert(key.clone(), value.clone());
            }
        }
    }
    let temp_modules = Value::Object(temp_modules);
    if css.is_some() && ts.is_some() {
        return Err(invalid(
            "CSS-only and TypeScript resolve hooks have no combined contract",
        ));
    }
    let empty_css =
        css.is_some() || registry::ts_css_loader(rig) || registry::spaces_css_loader(rig);
    let fake_idb = registry::fake_idb_helper(rig);
    let missing_directories = registry::declared_missing_directories(rig);
    let mut table = snapshot.table_with_binary(&allowed_reads, missing, rules, binary_reads)?;
    if registry::offline_stat_missing(rig) {
        let root_dir = snapshot
            .directories
            .get(".")
            .ok_or_else(|| invalid("offline policy rig has no root directory snapshot"))?;
        for name in registry::offline_stat_missing_probes() {
            let (parent, child) = name
                .rsplit_once('/')
                .ok_or_else(|| invalid("invalid offline missing probe"))?;
            if child != "src"
                || !root_dir.entries.iter().any(|e| e.name == parent)
                || snapshot.directories.contains_key(*name)
            {
                return Err(invalid("offline missing probe is not absent from snapshot"));
            }
            let path = host_path(&snapshot.root)
                .join(name)
                .to_string_lossy()
                .into_owned();
            table
                .as_object_mut()
                .ok_or_else(|| invalid("source-file table is not a record"))?
                .insert(path, json!({"path":name,"missing":true}));
        }
    }
    for name in missing_directories {
        if snapshot.files.contains_key(*name) || snapshot.directories.contains_key(*name) {
            return Err(invalid(
                "declared missing directory is present in the snapshot",
            ));
        }
        let path = host_path(&snapshot.root)
            .join(name)
            .to_string_lossy()
            .into_owned();
        table
            .as_object_mut()
            .ok_or_else(|| invalid("source-file table is not a record"))?
            .insert(path, json!({"path":name,"missing_directory":true}));
    }
    let mut capability = Capability::new(table)?;
    capability.path_resolve = registry::path_resolve(rig);
    capability.versions_unicode = registry::versions_unicode(rig);
    if registry::node_self_origin(rig) {
        capability.bootstrap.push_str(
            "Object.defineProperty(globalThis,'self',{value:{origin:'null'},writable:true,configurable:true});\n",
        );
    }
    if registry::offline_stat_missing(rig) {
        // The reviewed rig stubs platform globals BEFORE importing net.ts.
        // DedicatedWorkerGlobalScope exposes `fetch` and `WebSocket` as
        // read-only prototype accessors, so promote each stubbed binding to
        // a writable own property with its original value first.
        capability.bootstrap.push_str(
            "for (const key of ['WebSocket','document','addEventListener','localStorage']) { Object.defineProperty(globalThis, key, {value:globalThis[key], writable:true, configurable:true}); }\n",
        );
    }
    if registry::home_inspector(rig) {
        // The reviewed rig built its function with new Function, which the
        // worker's CSP refuses; the same function text is imported as a blob
        // module instead. Only this reviewed rig sees the binding.
        capability.bootstrap.push_str(
            "globalThis.__bentooInspectorRun = async (script) => (await import(URL.createObjectURL(new Blob(['export default function(indexedDB, localStorage, __bentoInspect) {\\n' + script + '\\n}'], { type: 'text/javascript' })))).default;\n",
        );
    }
    if registry::fake_idb_factory(rig) {
        // The worker's real IndexedDB cannot be shadowed; the reviewed rig's
        // bare `indexedDB` reads (bundled to this binding) and its fresh
        // profiles both resolve to the reviewed in-memory shape.
        capability.bootstrap.push_str(
            "Object.defineProperty(globalThis,'__bentooFakeIndexedDB',{value:globalThis.__bentooIndexedDBShim,writable:false,configurable:false});\n",
        );
    }
    if let Some(files) = css_balance_files {
        // The reviewed rig derives its root from its entry URL and its
        // stylesheet listing from `git ls-files`; the worker receives the
        // canonical root and the exact reviewed listing from the driver,
        // whose snapshot reads are audited against the same paths.
        let root_text = host_path(&snapshot.root).to_string_lossy().into_owned();
        let listing = format!("{}\n", files.join("\n"));
        capability.bootstrap.push_str(&format!(
            "Object.defineProperty(globalThis,'__bentooRoot',{{value:{root},writable:false,configurable:false}});\nObject.defineProperty(globalThis,'__bentooCssList',{{value:{listing},writable:false,configurable:false}});\n",
            root = serde_json::to_string(&root_text).map_err(invalid)?,
            listing = serde_json::to_string(&listing).map_err(invalid)?,
        ));
    }
    let assertions = migration16_assertions::Contract::capture(rig, source, &capability.key)?;
    let signature_bytes = migration17_bytes::Contract::capture(rig, snapshot, &capability.key)?;
    let byte_contract = migration43_buffer::Contract::capture(rig, snapshot, &capability.key)?;
    let grants_contract = migration57_grants::Contract::capture(rig, snapshot, &capability.key)?;
    let hash_contract = migration58_hash::Contract::capture(rig, snapshot, &capability.key)?;
    let docindex_contract =
        migration59_docindex_hash::Contract::capture(rig, snapshot, &capability.key)?;
    let seal_contract = migration60_seal_buffer::Contract::capture(rig, snapshot, &capability.key)?;
    let gate1_contract =
        migration64_gate1_crypto::Contract::capture(rig, snapshot, &capability.key)?;
    let roster_contract =
        migration64_roster_crypto::Contract::capture(rig, snapshot, &capability.key)?;
    if (gate1_contract.is_some() || roster_contract.is_some())
        && (seal_contract.is_some()
            || byte_contract.is_some()
            || grants_contract.is_some()
            || hash_contract.is_some()
            || docindex_contract.is_some()
            || signature_bytes.is_some()
            || assertions.is_some()
            || registry::webcrypto(rig))
    {
        return Err(invalid(
            "gate1/roster crypto profiles have no combined byte or assertion contract",
        ));
    }
    if seal_contract.is_some()
        && (byte_contract.is_some()
            || grants_contract.is_some()
            || hash_contract.is_some()
            || docindex_contract.is_some()
            || gate1_contract.is_some()
            || roster_contract.is_some()
            || signature_bytes.is_some()
            || assertions.is_some())
    {
        return Err(invalid(
            "form-seal lenient Buffer profile has no combined byte or assertion contract",
        ));
    }
    let guarded_browser = registry::guarded_browser_branch(rig);
    if guarded_browser {
        migration58_guarded::audit(rig, snapshot)?;
        if !assert_module
            || hash_contract.is_some()
            || (byte_contract.is_some() && !registry::combined_buffer_assert(rig))
        {
            return Err(invalid(
                "guarded browser branch has no combined byte or hash profile",
            ));
        }
    }
    if hash_contract.is_some()
        && (byte_contract.is_some()
            || grants_contract.is_some()
            || docindex_contract.is_some()
            || signature_bytes.is_some()
            || assertions.is_some()
            || registry::webcrypto(rig))
    {
        return Err(invalid(
            "form-box SHA-256 profile has no combined byte or assertion contract",
        ));
    }
    if docindex_contract.is_some()
        && (hash_contract.is_some()
            || byte_contract.is_some()
            || grants_contract.is_some()
            || signature_bytes.is_some()
            || assertions.is_some()
            || registry::webcrypto(rig))
    {
        return Err(invalid(
            "doc-index SHA-256 profile has no combined byte or assertion contract",
        ));
    }
    if byte_contract.is_some() && (signature_bytes.is_some() || assertions.is_some()) {
        return Err(invalid(
            "signature-byte and assertion profiles have no combined buffer contract",
        ));
    }
    if grants_contract.is_some()
        && (byte_contract.is_some()
            || signature_bytes.is_some()
            || assertions.is_some()
            || utf8_buffer)
    {
        return Err(invalid(
            "mail-grants Buffer profile has no combined byte or assertion contract",
        ));
    }
    if let Some(contract) = &grants_contract {
        capability.bootstrap.push_str(contract.bootstrap());
    }
    if let Some(contract) = &hash_contract {
        capability.bootstrap.push_str(contract.bootstrap());
    }
    if let Some(contract) = &docindex_contract {
        capability.bootstrap.push_str(contract.bootstrap());
    }
    if let Some(contract) = &seal_contract {
        capability.bootstrap.push_str(contract.bootstrap());
    }
    if let Some(contract) = &gate1_contract {
        capability.bootstrap.push_str(contract.bootstrap());
    }
    if let Some(contract) = &roster_contract {
        capability.bootstrap.push_str(contract.bootstrap());
    }
    let const_helper = migration18_observer::Contract::capture(rig, source, &capability.key)?;
    let relay = migration19_relay::Contract::capture(rig, snapshot, &capability.key)?;
    if let Some(byte_contract) = &byte_contract {
        capability.bootstrap.push_str(&byte_contract.bootstrap);
    }
    if let Some(relay) = &relay {
        capability.bootstrap.push_str(&relay.bootstrap);
    }
    if let Some(helper) = &const_helper {
        capability.bootstrap.push_str(&helper.bootstrap);
    }
    if let Some(bytes) = &signature_bytes {
        capability.bootstrap.push_str(&bytes.bootstrap);
    }
    if cwd {
        capability = capability.with_cwd(&snapshot.root)?;
    }
    let mut allowed = BTreeMap::new();
    if let Some(assertions) = &assertions {
        assertions.prepare(&stage.path, &mut allowed)?;
    }
    write(
        &stage.path,
        "capabilities/core.mjs",
        &migration14_caps::core(
            migration14_paths::core(
                capability.adapter(
                    cfg!(windows),
                    registry::binary_fs(rig),
                    registry::temp_fs(rig),
                    &temp_modules,
                )?,
                snapshot,
                rig,
            )?,
            default_namespace,
        ),
        &mut allowed,
    )?;
    if cwd {
        write(
            &stage.path,
            "capabilities/cwd-inject.mjs",
            "export { originalCwd as __bentooOriginalCwd } from '__bentoo_source_cwd_core';",
            &mut allowed,
        )?;
    }
    for (name, exports) in [
        ("fs", migration14_caps::fs_exports_for(rig)),
        (
            "path",
            if registry::offline_stat_missing(rig) {
                "join, dirname, relative"
            } else if capability.path_resolve {
                "join, dirname, resolve"
            } else {
                "join, dirname"
            },
        ),
        ("url", "fileURLToPath"),
    ] {
        write(
            &stage.path,
            &format!("capabilities/{name}.mjs"),
            &format!("export {{ {exports} }} from './core.mjs';"),
            &mut allowed,
        )?;
    }
    if fake_idb {
        // The finite companion to FAKE_IDB_MODULE: only the reviewed marker can
        // be turned into a blob module exporting the in-memory IndexedDB shape.
        write(
            &stage.path,
            "capabilities/url.mjs",
            "export { fileURLToPath } from './core.mjs';\nexport function pathToFileURL(value) {\n  if (arguments.length !== 1 || value !== '__bentoo_fake_indexeddb__') throw new Error('unapproved pathToFileURL');\n  return new URL(URL.createObjectURL(new Blob(['export const indexedDB=globalThis.__bentooIndexedDBShim;'], {type:'text/javascript'})));\n}\n",
            &mut allowed,
        )?;
        if registry::fake_idb_factory(rig) {
            // The reviewed blobcache rig builds a fresh profile with
            // `new IDBFactory()`; each construction resets the same reviewed
            // in-memory shape and hands back that shape itself.
            write(
                &stage.path,
                "capabilities/url.mjs",
                "export { fileURLToPath } from './core.mjs';\nexport function pathToFileURL(value) {\n  if (arguments.length !== 1 || value !== '__bentoo_fake_indexeddb__') throw new Error('unapproved pathToFileURL');\n  return new URL(URL.createObjectURL(new Blob(['export const indexedDB=globalThis.__bentooIndexedDBShim;export const IDBFactory=class{constructor(){globalThis.__bentooIndexedDBShim.__reset();return globalThis.__bentooIndexedDBShim}}'], {type:'text/javascript'})));\n}\n",
                &mut allowed,
            )?;
        }
    }
    if registry::apphash_hash(rig) {
        // The payload module imports pathToFileURL for its reviewed pack()
        // branch, which the hashed path never calls: the binding is admitted
        // but refused, while fileURLToPath stays the audited real one.
        write(
            &stage.path,
            "capabilities/url.mjs",
            "export { fileURLToPath } from './core.mjs';\nexport function pathToFileURL() { throw new Error('unapproved pathToFileURL'); }\n",
            &mut allowed,
        )?;
        write(
            &stage.path,
            "capabilities/zlib.mjs",
            "// The reviewed payload module imports zlib inflate/deflate for its\n// unpack/pack branches, both dead on the hashed path; the bindings are\n// admitted only so the pinned original bundles, and refuse when called.\nexport function inflateRawSync() { throw new Error('unapproved inflateRawSync'); }\nexport function deflateRawSync() { throw new Error('unapproved deflateRawSync'); }\n",
            &mut allowed,
        )?;
    }
    if registry::temp_fs(rig) {
        // The reviewed rig takes its fixture root from node:os.tmpdir(), which
        // the worker does not carry; the capability binds the audited virtual
        // marker directory instead. Mutant rigs import their temp copies
        // through pathToFileURL, which the core temp surface serves.
        write(
            &stage.path,
            "capabilities/os.mjs",
            "export { tmpdir } from './core.mjs';",
            &mut allowed,
        )?;
        write(
            &stage.path,
            "capabilities/url.mjs",
            "export { fileURLToPath, pathToFileURL } from './core.mjs';",
            &mut allowed,
        )?;
    }
    if registry::type_font_jsdom(rig) {
        // The reviewed rig treats an unavailable jsdom as an expected skip.
        // Aliasing the bare specifier to an empty module reproduces Node's
        // missing-package import failure path without installing jsdom.
        write(
            &stage.path,
            "capabilities/jsdom-absent.mjs",
            "export {};\n",
            &mut allowed,
        )?;
    }
    if registry::fake_idb_global(rig) {
        // The reviewed global bridge: the adapted entry's swapped first import
        // binds the in-memory IndexedDB shape and the single `only` key range
        // the original rigs construct, replacing the worker's real origin-bound
        // IndexedDB for this one rig only.
        write(
            &stage.path,
            "capabilities/fake-idb.mjs",
            "globalThis.__bentooFakeIndexedDB = globalThis.__bentooIndexedDBShim;\nglobalThis.__bentooFakeIDBKeyRange = {\n  only(value) {\n    if (arguments.length !== 1) throw new Error('IDBKeyRange.only takes exactly one argument');\n    return { __bentooOnly: value };\n  },\n};\nexport {};\n",
            &mut allowed,
        )?;
    }
    if byte_buffer {
        write(
            &stage.path,
            "capabilities/buffer.mjs",
            "export const Buffer = globalThis.Buffer;\n",
            &mut allowed,
        )?;
    }
    if assert_module {
        if assertions.is_some() {
            return Err(invalid(
                "assertion counting contract and default assertion bridge have no combined profile",
            ));
        }
        let mut strict_assert = String::from(include_str!("script_tests/assert.ts"));
        if registry::assert_accessors(rig) {
            const GUARD: &str = "for (const key of ks) if (!own.call(d[key as keyof typeof d], 'value')) unsupported('enumerable accessors require the native Node comparator')";
            const READ: &str = "da[key as keyof typeof da].value, db[key as keyof typeof db].value";
            if !strict_assert.contains(GUARD) || !strict_assert.contains(READ) {
                return Err(invalid("reviewed assertion accessor capability drift"));
            }
            strict_assert = strict_assert
                .replace(GUARD, "void ks")
                .replace(READ, "Reflect.get(a, key), Reflect.get(b, key)");
        }
        if registry::assert_throws(rig) {
            const API: &str = "function api(strictMode: boolean) {";
            const METHODS: &str = "const methods = { ok,";
            // Node's `assert.throws(fn[, error][, message])`: a constructor is
            // an instanceof check, any other function a validator that must
            // return truthily, and a RegExp is tested against the string of
            // the thrown value. Nothing else is approximated.
            const THROWS: &str = "export function throws(fn: () => unknown, error?: unknown, message?: unknown): void {\n  __bentooCountAssert()\n  if (typeof fn !== 'function') unsupported('throws requires a function')\n  let actual: unknown, thrown = false\n  try { fn() } catch (e) { actual = e; thrown = true }\n  if (!thrown) failure(undefined, error, 'throws', message)\n  if (error === undefined || error === null) return\n  if (typeof error === 'function') {\n    if (error.prototype !== undefined) {\n      if (!(actual instanceof error)) failure(actual, error, 'throws', message)\n      return\n    }\n    if (!error(actual)) failure(actual, error, 'throws', message)\n    return\n  }\n  if (error instanceof RegExp) {\n    if (!error.test(String(actual))) failure(actual, error, 'throws', message)\n    return\n  }\n  unsupported('throws: only a constructor, validator or RegExp is supported')\n}\n";
            if !strict_assert.contains(API) || !strict_assert.contains(METHODS) {
                return Err(invalid("reviewed assertion throws capability drift"));
            }
            strict_assert = strict_assert
                .replace(API, &format!("{THROWS}{API}"))
                .replace(METHODS, "const methods = { ok, throws,");
        }
        write(
            &stage.path,
            "capabilities/assert.ts",
            &strict_assert,
            &mut allowed,
        )?;
        write(
            &stage.path,
            "capabilities/assert-strict.ts",
            include_str!("script_tests/assert-strict.ts"),
            &mut allowed,
        )?;
    }
    if let Some(css) = &css {
        write(
            &stage.path,
            "capabilities/module.mjs",
            &css.module(&capability.key, registry::resolve_css_hook(rig))?,
            &mut allowed,
        )?;
    } else if let Some(ts) = &ts {
        write(
            &stage.path,
            "capabilities/module.mjs",
            &ts.module(&capability.key, fake_idb)?,
            &mut allowed,
        )?;
    } else if registry::fake_idb_factory(rig) {
        write(
            &stage.path,
            "capabilities/module.mjs",
            ts_hooks::fake_idb_module(),
            &mut allowed,
        )?;
    }
    if let Some(contract) = &catalogs {
        write(
            &stage.path,
            "capabilities/i18n-catalogs.mjs",
            &contract.module()?,
            &mut allowed,
        )?;
    }
    if guarded_browser {
        write(
            &stage.path,
            "capabilities/guarded-fsp.mjs",
            "export function mkdir(){}\nexport function writeFile(){}\n",
            &mut allowed,
        )?;
        write(
            &stage.path,
            "capabilities/guarded-url.mjs",
            "export function fileURLToPath(){}\n",
            &mut allowed,
        )?;
    }
    if hash_contract.is_some() {
        write(
            &stage.path,
            "capabilities/crypto.mjs",
            "const native = globalThis.__bentooFormBoxCrypto;\nif (!native) throw new Error('form-box hash bootstrap missing');\nexport const { createHash, webcrypto } = native;\n",
            &mut allowed,
        )?;
    } else if docindex_contract.is_some() {
        write(
            &stage.path,
            "capabilities/crypto.mjs",
            "const native = globalThis.__bentooDocIndexCrypto;\nif (!native) throw new Error('doc-index hash bootstrap missing');\nexport const { createHash } = native;\n",
            &mut allowed,
        )?;
    } else if gate1_contract.is_some() {
        write(
            &stage.path,
            "capabilities/crypto.mjs",
            "const native = globalThis.__bentooGate1Crypto;\nif (!native) throw new Error('gate1 ECDSA bootstrap missing');\nexport const { createPublicKey, verify } = native;\n",
            &mut allowed,
        )?;
    } else if roster_contract.is_some() {
        write(
            &stage.path,
            "capabilities/crypto.mjs",
            "const native = globalThis.__bentooRosterCrypto;\nif (!native) throw new Error('roster SHA-256 bootstrap missing');\nexport const { createHash } = native;\n",
            &mut allowed,
        )?;
    } else if registry::webcrypto(rig) {
        write(
            &stage.path,
            "capabilities/crypto.mjs",
            "const native = globalThis.crypto;\nif (!native || !native.subtle) throw new Error('browser WebCrypto unavailable');\nexport const webcrypto = native;\n",
            &mut allowed,
        )?;
    }
    for (name, pin) in rig.modules {
        let content = snapshot.text(name)?;
        approval(content, pin)?;
        let relay_content;
        let content = if let Some(relay) = &relay {
            relay_content = relay.module(name, content)?;
            relay_content.as_str()
        } else {
            content
        };
        if empty_css && name.ends_with(".css") {
            write(&stage.path, name, content, &mut allowed)?;
        } else {
            transform(
                esbuild,
                &stage.path,
                snapshot,
                name,
                content,
                &mut allowed,
                cwd,
                registry::argv_freeze(rig),
                registry::fake_idb_global(rig),
                registry::offline_stat_missing(rig),
                if benign_warning { "error" } else { "warning" },
            )?;
        }
    }
    let observed_helper = registry::observed_helper(rig);
    let entry_source = if let Some(relay) = &relay {
        if assertions.is_some()
            || signature_bytes.is_some()
            || const_helper.is_some()
            || observed_helper.is_some()
            || css.is_some()
            || registry::named_counter_profile(rig).is_some()
        {
            return Err(invalid(
                "relay observation has no combined capability profile",
            ));
        }
        relay.entry(source, token.as_deref())?
    } else if let Some(helper) = &const_helper {
        if assertions.is_some()
            || signature_bytes.is_some()
            || observed_helper.is_some()
            || css.is_some()
            || registry::named_counter_profile(rig).is_some()
        {
            return Err(invalid(
                "source const-helper has no combined capability profile",
            ));
        }
        helper.entry(source, token.as_deref())?
    } else if let Some(assertions) = &assertions {
        if observed_helper.is_some() || css.is_some() || token.is_some() {
            return Err(invalid(
                "assertion profile has no combined helper/CSS/terminal contract",
            ));
        }
        capability.bootstrap.push_str(&assertions.bootstrap);
        assertions.entry(source)?
    } else if let Some(helper) = observed_helper {
        let observed = script_tests::source_entry_observed(
            source,
            token
                .as_deref()
                .ok_or_else(|| invalid("observed helpers require approved terminal exit"))?,
            helper,
            &capability.key,
        )?;
        capability.bootstrap.push_str(&observed.trusted_bootstrap);
        observed.source
    } else if registry::strict_assert_counter(rig) {
        script_tests::source_entry_with_assert_counter(source)?
    } else if registry::assert_only_completion(rig) {
        script_tests::source_entry_with_assert_only(source)?
    } else if let Some(profile) = registry::named_counter_profile(rig) {
        script_tests::source_entry_with_named_counters(source, profile, token.as_deref())?
    } else if let Some((checks, bad)) = registry::counter_names(rig) {
        script_tests::source_entry_with_counter_names(source, checks, bad, token.as_deref())?
    } else {
        script_tests::source_entry(source, true, token.as_deref())?
    };
    let entry = transform(
        esbuild,
        &stage.path,
        snapshot,
        &source_name,
        &entry_source,
        &mut allowed,
        cwd,
        registry::argv_freeze(rig),
        registry::fake_idb_global(rig),
        registry::offline_stat_missing(rig),
        if benign_warning { "error" } else { "warning" },
    )?;
    let bundled = bundle_with_hooks(
        esbuild,
        &stage.path,
        &entry,
        &allowed,
        BundleHooks {
            css: css.as_ref(),
            assertions: assertions.as_ref(),
            ts: ts.as_ref(),
            assert_default: assert_module,
            buffer_module: byte_buffer,
            webcrypto: registry::webcrypto(rig),
            empty_css,
            formbox_hash: hash_contract.is_some(),
            docindex_hash: docindex_contract.is_some(),
            gate1_crypto: gate1_contract.is_some(),
            roster_crypto: roster_contract.is_some(),
            zlib_inert: registry::apphash_hash(rig),
            temp_fs: registry::temp_fs(rig),
            jsdom_absent: registry::type_font_jsdom(rig),
            fake_idb_module: registry::fake_idb_factory(rig),
            tab_query_copies: registry::tab_query_copies(rig),
            bound_idb_global: registry::fake_idb_factory(rig),
            guarded_browser,
            log_level: if benign_warning { "error" } else { "warning" },
        },
    )?;
    let audit = script_tests::WorkerAudit {
        terminal_token: token.as_deref(),
        trusted_bootstrap: &capability.bootstrap,
        audit_token: Some(&capability.key),
    };
    let (result, verdict) = script_tests::execute_worker_with_source_profile(
        browser,
        &stage.path,
        &bundled,
        rig.minimum,
        utf8_buffer,
        "UTC",
        {
            let execution = script_tests::WorkerExecution::source(
                audit,
                registry::event_loop(rig),
                registry::audit_bytes_limit(rig),
                capability.versions_unicode,
            );
            let execution = if registry::mutable_timezone(rig) {
                execution.with_mutable_timezone()
            } else {
                execution
            };
            if registry::fetch_replaceable(rig) {
                execution.with_fetch_replaceable()
            } else {
                execution
            }
        },
    )?;
    let error = verdict
        .and_then(|_| {
            let reads_only;
            let audit_result = if let Some(contract) = &relay {
                reads_only = contract.validate(&result)?;
                &reads_only
            } else if let Some(contract) = &const_helper {
                reads_only = contract.validate(&result)?;
                &reads_only
            } else if let Some(contract) = &assertions {
                reads_only = contract.validate(&result)?;
                &reads_only
            } else if let Some(contract) = &signature_bytes {
                reads_only = contract.validate(&result)?;
                &reads_only
            } else if let Some(contract) = &byte_contract {
                reads_only = contract.validate(&result)?;
                &reads_only
            } else if let Some(contract) = &grants_contract {
                reads_only = contract.validate(&result)?;
                &reads_only
            } else if let Some(contract) = &hash_contract {
                reads_only = contract.validate(&result)?;
                &reads_only
            } else if let Some(contract) = &docindex_contract {
                reads_only = contract.validate(&result)?;
                &reads_only
            } else if let Some(contract) = &seal_contract {
                reads_only = contract.validate(&result)?;
                &reads_only
            } else if let Some(contract) = &gate1_contract {
                reads_only = contract.validate(&result)?;
                &reads_only
            } else if let Some(contract) = &roster_contract {
                reads_only = contract.validate(&result)?;
                &reads_only
            } else if let Some(contract) = &people_contract {
                contract.validate(&result)?;
                &result
            } else if let Some(contract) = &disk_contract {
                contract.validate(&result)?;
                &result
            } else {
                &result
            };
            validate_audits_all(
                audit_result,
                snapshot,
                &ReadContract {
                    required: if registry::css_balance(rig) {
                        css_allowed.as_slice()
                    } else {
                        rig.reads
                    },
                    allowed: &allowed_reads,
                    missing,
                    missing_directories,
                    rules,
                    context: capability.context.as_ref(),
                    context_required: registry::cwd_required(rig),
                    observed_helper,
                    temp_fs: registry::temp_fs(rig),
                    stat_missing: registry::offline_stat_missing(rig),
                },
                css.as_ref(),
                ts.as_ref(),
            )
        })
        .err()
        .map(|e| e.to_string());
    let canonical_stage = stage.path.canonicalize()?;
    Ok(
        json!({"test":rig.name,"source":source_name,"source_sha256":snapshot.files[&source_name].sha256,"normalized_approval_sha256":rig.pin,"source_adjustment":registry::source_adjustment(rig),"original_assertions":result["results"][0]["checks"],"timezone":"UTC","terminal_success_exit":rig.terminal,"counter_contract":registry::counter_contract(rig),"assertion_profile":assertions.as_ref().map(|c|json!({"id":c.name(),"source_call_sites":c.call_sites})),"assert_module":assert_module,"enumerable_accessor_assertions":registry::assert_accessors(rig),"throws_assertions":registry::assert_throws(rig),"signature_bytes":signature_bytes.as_ref().map(migration17_bytes::Contract::evidence),"byte_buffer":byte_contract.as_ref().map(migration43_buffer::Contract::evidence),"grants_buffer":grants_contract.as_ref().map(|_|migration57_grants::Contract::evidence()),"formbox_hash":hash_contract.as_ref().map(|_| if registry::apphash_hash(rig) { migration58_hash::Contract::apphash_evidence() } else { migration58_hash::Contract::evidence() }),"docindex_hash":docindex_contract.as_ref().map(|_|migration59_docindex_hash::Contract::evidence()),"seal_buffer":seal_contract.as_ref().map(|_|migration60_seal_buffer::Contract::evidence()),"gate1_crypto":gate1_contract.as_ref().map(|_|migration64_gate1_crypto::Contract::evidence()),"roster_crypto":roster_contract.as_ref().map(|_|migration64_roster_crypto::Contract::evidence()),"guarded_browser_branch":guarded_browser.then(migration58_guarded::evidence),"benign_esbuild_warning":benign_warning,"type_i18n_catalogs":catalogs.as_ref().map(migration67_i18n::Contract::evidence),"argv_freeze":registry::argv_freeze(rig),"source_helper_observer":const_helper.as_ref().map(migration18_observer::Contract::evidence),"relay_helper_observer":relay.as_ref().map(migration19_relay::Contract::evidence),"utf8_buffer":utf8_buffer,"inputs":snapshot.files,"directory_inputs":snapshot.directories,"declared_missing_inputs":missing,"declared_missing_directories":missing_directories,"transformed_inputs":allowed.iter().map(|(p,h)|(p.strip_prefix(&canonical_stage).unwrap_or(p).to_string_lossy().into_owned(),h)).collect::<BTreeMap<_,_>>(),"result":result,"error":error}),
    )
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    let mut root = default_root.to_path_buf();
    let mut root_seen = false;
    let mut choice = None;
    let mut at = 1;
    while at < args.len() {
        match args[at].as_str() {
            "--root" => {
                if root_seen {
                    return Err(invalid("repeated --root"));
                }
                root_seen = true;
                root = args
                    .get(at + 1)
                    .filter(|p| !p.starts_with('-'))
                    .ok_or_else(|| invalid("--root requires a path"))?
                    .into();
                at += 2;
            }
            "--test" => {
                if choice.is_some() {
                    return Err(invalid("choose exactly one --test, --all or --list"));
                }
                let value = args
                    .get(at + 1)
                    .filter(|p| !p.starts_with('-'))
                    .ok_or_else(|| invalid("--test requires a name"))?;
                choice = Some(value.clone());
                at += 2;
            }
            "--all" | "--list" => {
                if choice.replace(args[at].clone()).is_some() {
                    return Err(invalid("choose exactly one --test, --all or --list"));
                }
                at += 1;
            }
            flag => return Err(invalid(format!("unknown test-source-files option {flag}"))),
        }
    }
    if choice.as_deref() == Some("--list") {
        for rig in registry::all() {
            println!("{}", rig.name);
        }
        return Ok(());
    }
    let choice =
        choice.ok_or_else(|| invalid("test-source-files requires --all or --test NAME"))?;
    let selected = registry::all()
        .filter(|rig| choice == "--all" || choice == rig.name)
        .collect::<Vec<_>>();
    if selected.is_empty() {
        return Err(invalid(
            "unsupported source-file rig; unported tests remain blocked",
        ));
    }
    for rig in &selected {
        for key in registry::ambient_keys(rig) {
            if std::env::var_os(key).is_some() {
                return Err(invalid(format!("source-file rig {} refuses inherited {key}; only its reviewed default fixture is supported", rig.name)));
            }
        }
    }
    let root = crate::canonical_root(root)?;
    let rules = selected
        .iter()
        .flat_map(|rig| registry::directory_rules(rig).iter().copied())
        .collect::<Vec<_>>();
    let css_balance_files = if selected.iter().any(|rig| registry::css_balance(rig)) {
        tracked_css(&root)?
    } else {
        vec![]
    };
    let snapshot = Snapshot::capture_with_rules(
        &root,
        selected
            .iter()
            .flat_map(|rig| manifest(rig))
            .chain(css_balance_files.iter().cloned()),
        selected.iter().flat_map(|rig| {
            registry::declared_missing(rig)
                .iter()
                .map(|path| path.to_string())
        }),
        &rules,
        selected
            .iter()
            .any(|rig| registry::offline_stat_missing(rig)),
    )?;
    for rig in &selected {
        approval(snapshot.text(&entry_path(rig))?, rig.pin)?;
        for (name, pin) in rig.modules {
            approval(snapshot.text(name)?, pin)?;
        }
    }
    let tools = deps::prepare(&root)?;
    let browser = Browser::launch()?;
    let mut results = vec![];
    let mut errors = vec![];
    for rig in selected {
        match execute(
            &browser,
            &tools.esbuild,
            &snapshot,
            rig,
            if registry::css_balance(rig) {
                Some(&css_balance_files)
            } else {
                None
            },
        ) {
            Ok(report) => {
                if let Some(error) = report["error"].as_str() {
                    eprintln!(
                        "{}: FAILED: {error}\n{}",
                        rig.name, report["result"]["results"][0]["logs"]
                    );
                    errors.push(json!({"test":rig.name,"error":error}));
                } else {
                    println!(
                        "{}: passed ({} original assertions)",
                        rig.name, report["original_assertions"]
                    );
                }
                results.push(report);
            }
            Err(error) => {
                eprintln!("{}: FAILED: {error}", rig.name);
                errors.push(json!({"test":rig.name,"error":error.to_string()}));
            }
        }
    }
    snapshot.verify()?;
    let path = root.join("tools/bentoo-cli/.cache/source-file-test-report.json");
    fs::write(&path,serde_json::to_vec_pretty(&json!({"driver":"rust-bounded-source-files-chrome-worker","passed":errors.is_empty(),"source_inputs":snapshot.files,"directory_inputs":snapshot.directories,"tests":results,"errors":errors})).map_err(invalid)?)?;
    if !errors.is_empty() {
        return Err(invalid(format!(
            "original source-file rig failed; evidence {}",
            host_path(&path).display()
        )));
    }
    Ok(())
}
