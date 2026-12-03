// SPDX-License-Identifier: MIT
//! Native read-only verification of served site bytes and signed update hops.
#[path = "site_verify/algorithms.rs"]
mod algorithms;
#[path = "site_verify/http.rs"]
mod http;
#[cfg(test)]
#[path = "site_verify/oracle.rs"]
mod oracle;
#[cfg(test)]
#[path = "site_verify/tests.rs"]
mod tests;
#[path = "site_verify/update.rs"]
mod update;
use crate::{home_web_serve::read_verified_file, site_inventory::Snapshot};
pub use algorithms::{compare_responses, release_jwk, url_plan};
pub use http::{Fetcher, HttpFetcher, Response};
pub(crate) fn validate_public_key(key: &serde_json::Value) -> std::io::Result<()> {
    update::validate_key(key).map(|_| ())
}
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::Mutex,
};
pub const SOURCE: &str = "scripts/verify-site.mjs";
const SOURCE_PIN: &str = "19d86cba6ed9d9ad38ddd4d47bdc9a45c15cfc5c16d0af8047d3dbc290429dbe";
const MAX_FILE: u64 = 128 * 1024 * 1024;
fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}
fn sha(b: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(b.as_ref()))
}
fn utf16_sort(v: &mut [String]) {
    v.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()))
}
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
fn js_text(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(x)) => x.to_string(),
        Some(Value::String(x)) => x.clone(),
        Some(Value::Number(x)) => ryu_js::Buffer::new()
            .format(x.as_f64().unwrap_or(0.0))
            .into(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| {
                if v.is_null() {
                    String::new()
                } else {
                    js_text(Some(v))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}
pub fn check_authority(root: &Path) -> io::Result<String> {
    let b = read_verified_file(&root.join(SOURCE), 256 * 1024)?
        .ok_or_else(|| invalid("original site verifier missing"))?;
    let s = std::str::from_utf8(&b).map_err(invalid)?;
    if sha(s.replace("\r\n", "\n")) != SOURCE_PIN {
        return Err(invalid(
            "complete original site verifier changed; review before updating its source approval",
        ));
    }
    Ok(sha(b))
}
#[derive(Clone)]
pub struct Options {
    pub tree: PathBuf,
    pub base: String,
    pub candidate: Option<String>,
    pub preview: bool,
    pub allow: Vec<String>,
    pub concurrency: usize,
    pub public_key: Option<Value>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observed {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub sha: String,
    #[serde(rename = "cfCache")]
    pub cf_cache: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub read_only: bool,
    pub release_eligible: bool,
    pub authority: &'static str,
    pub authority_sha256: String,
    pub tree: PathBuf,
    pub base: String,
    pub candidate: Option<String>,
    pub verification_key: &'static str,
    pub public_key_sha256: String,
    pub files: usize,
    pub checked: usize,
    pub failures: Vec<String>,
    pub accepted: Vec<String>,
    pub expected: Vec<String>,
    pub notes: Vec<String>,
}
fn parse_base(raw: &str) -> io::Result<String> {
    let s = raw.trim_end_matches('/');
    let u = reqwest::Url::parse(s).map_err(invalid)?;
    if !matches!(u.scheme(), "http" | "https")
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return Err(invalid(
            "site origins require HTTP(S), no credentials, query or fragment",
        ));
    }
    Ok(s.into())
}
struct Tree {
    snapshot: Snapshot,
    files: Vec<String>,
    hashes: BTreeMap<String, String>,
    json: BTreeMap<String, Value>,
}
impl Tree {
    fn capture(path: &Path) -> io::Result<Self> {
        let absolute = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()?.join(path)
        };
        let snapshot = Snapshot::capture(&absolute)?;
        let mut files = vec![];
        let mut hashes = BTreeMap::new();
        let mut json = BTreeMap::new();
        for f in &snapshot.files {
            if f.bytes > MAX_FILE {
                return Err(invalid(
                    "site verification file exceeds 128 MiB body budget",
                ));
            }
            let name = f.path.replace('\\', "/");
            if hashes.insert(name.clone(), f.sha256.clone()).is_some() {
                return Err(invalid(
                    "site file names collide after original slash normalization",
                ));
            }
            if !cfg!(windows) && f.path.contains('\\') {
                return Err(invalid(
                    "nonportable backslash site file name is unsupported",
                ));
            }
            if name.starts_with("releases/") && name.ends_with(".json") && !name.contains("/packs/")
            {
                let bytes = read_verified_file(&snapshot.root.join(&f.path), MAX_FILE)?
                    .ok_or_else(|| invalid("site input disappeared"))?;
                if sha(&bytes) != f.sha256 {
                    return Err(invalid("site input changed while reading its envelope"));
                }
                if let Ok(v) = serde_json::from_str(&text(&bytes)) {
                    json.insert(name.clone(), v);
                }
            }
            files.push(name)
        }
        utf16_sort(&mut files);
        snapshot.verify()?;
        Ok(Self {
            snapshot,
            files,
            hashes,
            json,
        })
    }
}
fn observation(r: Response) -> Observed {
    let headers = algorithms::COMPARED
        .iter()
        .filter_map(|k| {
            r.headers
                .get(*k)
                .map(|v| ((*k).into(), algorithms::js_trim(v).into()))
        })
        .collect();
    Observed {
        status: r.status,
        sha: sha(&r.body),
        cf_cache: r.headers.get("cf-cache-status").cloned(),
        headers,
    }
}
fn allow(failures: &[String], patterns: &[String]) -> io::Result<Vec<bool>> {
    if patterns.is_empty() {
        return Ok(vec![false; failures.len()]);
    }
    if patterns.len() > 128 || patterns.iter().map(String::len).sum::<usize>() > 65536 {
        return Err(invalid("allow-pattern budget exceeded"));
    }
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().map_err(invalid)?)?;
    let stage = crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize()?)?;
    let mut page = driver(&browser, &stage.path)?;
    let script=format!("try{{const a={}.map(p=>new RegExp(p));const failures={};__homeSend({{ok:true,denied:[],accepted:failures.map(f=>a.some(r=>r.test(f)))}})}}catch(e){{__homeSend({{ok:false,denied:[],error:String(e.message??e)}})}}",json!(patterns),json!(failures));
    let result = crate::home_web_build::bounded_worker(&mut page, &script)?;
    if result["ok"] != true {
        return Err(invalid(format!(
            "invalid allow pattern: {}",
            result["error"]
        )));
    }
    let flags: Vec<bool> = serde_json::from_value(result["accepted"].clone()).map_err(invalid)?;
    if flags.len() != failures.len() {
        return Err(invalid("allow filter lost failure evidence"));
    }
    Ok(flags)
}
fn driver(browser: &crate::browser::Browser, path: &Path) -> io::Result<crate::browser::Page> {
    let file = path.join("driver.html");
    std::fs::write(
        &file,
        "<!doctype html><meta charset=utf-8><title>native site verification</title>",
    )?;
    let mut page = browser.page()?;
    for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
        page.command(method, json!({}))?;
    }
    page.command(
        "Fetch.enable",
        json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
    )?;
    let url = reqwest::Url::from_file_path(file)
        .map_err(|_| invalid("invalid site verification driver URL"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("document.readyState==='complete'")?;
    Ok(page)
}
pub fn verify_with(root: &Path, options: &Options, fetcher: &impl Fetcher) -> io::Result<Report> {
    verify_inner(root, options, fetcher, || Ok(()))
}
fn verify_inner(
    root: &Path,
    options: &Options,
    fetcher: &impl Fetcher,
    after_filter: impl FnOnce() -> io::Result<()>,
) -> io::Result<Report> {
    let authority_sha256 = check_authority(root)?;
    if options.concurrency == 0 || options.concurrency > 32 {
        return Err(invalid("site verification concurrency must be 1..32"));
    }
    let base = parse_base(&options.base)?;
    let candidate = options.candidate.as_deref().map(parse_base).transpose()?;
    let mut anchor_source = None;
    let jwk = if let Some(key) = &options.public_key {
        if key.get("d").is_some() {
            return Err(invalid(
                "verification requires a public key without private material",
            ));
        }
        key.clone()
    } else {
        let b = read_verified_file(&root.join("kernel/src/update.ts"), 4 * 1024 * 1024)?
            .ok_or_else(|| invalid("updater source missing"))?;
        anchor_source = Some(sha(&b));
        release_jwk(&text(&b))?
    };
    update::validate_key(&jwk)?;
    let tree = Tree::capture(&options.tree)?;
    let plan = url_plan(&tree.files);
    if plan.len() > 100000 {
        return Err(invalid("site verification exceeds URL plan budget"));
    }
    let hosts = if let Some(c) = &candidate {
        vec![base.clone(), c.clone()]
    } else {
        vec![base.clone()]
    };
    // Each index owns one result; collection order is the original plan order.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = Mutex::new(vec![None; plan.len()]);
    std::thread::scope(|scope| {
        for _ in 0..options.concurrency.min(plan.len()) {
            let next = &next;
            let results = &results;
            let plan = &plan;
            let hosts = &hosts;
            scope.spawn(move || loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= plan.len() {
                    break;
                }
                let mut row = BTreeMap::new();
                for h in hosts {
                    row.insert(
                        h.clone(),
                        fetcher
                            .get(&format!("{h}{}", plan[i].path))
                            .map(observation)
                            .map_err(|e| e.to_string()),
                    );
                }
                results.lock().unwrap()[i] = Some(row);
            });
        }
    });
    let rows = results
        .into_inner()
        .map_err(|_| invalid("site request result lock failed"))?;
    let mut failures = vec![];
    let mut expected = vec![];
    let mut notes = vec![];
    for (p, row) in plan.iter().zip(rows) {
        let row = row.ok_or_else(|| invalid("site request did not complete"))?;
        for h in &hosts {
            match &row[h] {
                Err(e) => failures.push(format!("{} [{h}]: request failed: {e}", p.path)),
                Ok(r) => {
                    if let Some(f) = &p.file {
                        if r.status == 200 && r.sha != tree.hashes[f] {
                            failures.push(format!(
                                "{} [{h}]: served sha256 {} ≠ tree {} ({f})",
                                p.path,
                                &r.sha[..12],
                                &tree.hashes[f][..12]
                            ));
                        }
                    }
                    if p.kind == "file" && r.status != 200 {
                        failures.push(format!(
                            "{} [{h}]: {} for a published file",
                            p.path, r.status
                        ));
                    }
                }
            }
        }
        if let Some(c) = &candidate {
            if let (Ok(a), Ok(b)) = (&row[&base], &row[c]) {
                let comp = compare_responses(a, b, &base, c, options.preview);
                failures.extend(comp.fails.into_iter().map(|s| format!("{}: {s}", p.path)));
                expected.extend(
                    comp.expected
                        .into_iter()
                        .map(|s| format!("{}: {s}", p.path)),
                );
            }
        }
    }
    for h in &hosts {
        let report = update::check(h, &tree.files, &tree.json, &jwk, fetcher)?;
        failures.extend(
            report
                .fails
                .into_iter()
                .map(|s| format!("update path [{h}]: {s}")),
        );
        notes.extend(report.notes.into_iter().map(|s| format!("[{h}] {s}")));
    }
    let recheck = || -> io::Result<()> {
        fetcher.finish()?;
        tree.snapshot.verify()?;
        if check_authority(root)? != authority_sha256 {
            return Err(invalid(
                "original site verifier bytes changed during verification",
            ));
        }
        if let Some(expected) = &anchor_source {
            let current = read_verified_file(&root.join("kernel/src/update.ts"), 4 * 1024 * 1024)?
                .ok_or_else(|| invalid("updater public anchor disappeared"))?;
            if sha(current) != *expected {
                return Err(invalid("updater public anchor changed during verification"));
            }
        }
        Ok(())
    };
    recheck()?;
    let accepted_flags = allow(&failures, &options.allow)?;
    after_filter()?;
    recheck()?;
    let mut accepted = vec![];
    let mut kept = vec![];
    for (f, yes) in failures.into_iter().zip(accepted_flags) {
        if yes {
            accepted.push(f)
        } else {
            kept.push(f)
        }
    }
    Ok(Report {
        read_only: true,
        release_eligible: false,
        authority: SOURCE,
        authority_sha256,
        tree: tree.snapshot.root,
        base,
        candidate,
        verification_key: if options.public_key.is_some() {
            "explicit-public-key"
        } else {
            "shipped-updater-public-key"
        },
        public_key_sha256: sha(crate::release_artifacts::payload_json(&jwk)?),
        files: tree.files.len(),
        checked: plan.len(),
        failures: kept,
        accepted,
        expected,
        notes,
    })
}
pub fn verify(root: &Path, options: &Options) -> io::Result<Report> {
    let fetcher = HttpFetcher::new()?;
    verify_with(root, options, &fetcher)
}
#[derive(Debug)]
pub struct CliError {
    pub exit_code: u8,
    pub message: String,
}
impl CliError {
    fn usage(e: impl std::fmt::Display) -> Self {
        Self {
            exit_code: 2,
            message: e.to_string(),
        }
    }
}
impl From<io::Error> for CliError {
    fn from(e: io::Error) -> Self {
        Self {
            exit_code: 1,
            message: e.to_string(),
        }
    }
}
pub fn handles(s: &str) -> bool {
    s == "site-verify"
}
pub fn run(args: &[String]) -> Result<(), CliError> {
    let mut root = crate::default_root()?;
    let mut values = BTreeMap::new();
    let mut patterns = vec![];
    let mut preview = false;
    let mut json_output = false;
    let mut i = 1;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--preview" {
            preview = true;
            i += 1;
            continue;
        }
        if flag == "--json" {
            json_output = true;
            i += 1;
            continue;
        }
        if !matches!(
            flag,
            "--tree"
                | "--base"
                | "--candidate"
                | "--root"
                | "--allow"
                | "--public-key"
                | "--concurrency"
        ) {
            return Err(CliError::usage(format!(
                "unknown site-verify option {flag}"
            )));
        }
        let value = args
            .get(i + 1)
            .filter(|v| !v.is_empty() && !v.starts_with("--"))
            .ok_or_else(|| CliError::usage(format!("{flag} requires a value")))?;
        if flag == "--allow" {
            patterns.push(value.clone())
        } else if values.insert(flag, value.clone()).is_some() {
            return Err(CliError::usage(format!("repeated {flag}")));
        }
        i += 2;
    }
    if let Some(r) = values.remove("--root") {
        root = PathBuf::from(r)
    }
    let root = crate::canonical_root(root)?;
    let tree = values
        .remove("--tree")
        .map(PathBuf::from)
        .ok_or_else(|| CliError::usage("site-verify requires an explicit --tree DIRECTORY"))?;
    let absolute = if tree.is_absolute() {
        tree
    } else {
        std::env::current_dir()?.join(tree)
    };
    if read_verified_file(&absolute.join("index.html"), MAX_FILE)?.is_none() {
        return Err(CliError::usage(
            "--tree is not a published site tree (no index.html)",
        ));
    }
    let public_key = if let Some(file) = values.remove("--public-key") {
        let p = PathBuf::from(file);
        let p = if p.is_absolute() {
            p
        } else {
            std::env::current_dir()?.join(p)
        };
        let b = read_verified_file(&p, 64 * 1024)?
            .ok_or_else(|| CliError::usage("explicit public key missing"))?;
        Some(serde_json::from_slice(&b).map_err(CliError::usage)?)
    } else {
        None
    };
    let options = Options {
        tree: absolute,
        base: values
            .remove("--base")
            .unwrap_or_else(|| "https://bento.page".into()),
        candidate: values.remove("--candidate"),
        preview,
        allow: patterns,
        concurrency: values
            .remove("--concurrency")
            .map_or(Ok(8), |s| s.parse::<usize>().map_err(CliError::usage))?,
        public_key,
    };
    let report = verify(&root, &options)?;
    let fail = report.failures.len();
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(CliError::usage)?
        )
    } else {
        println!("site-verify: {} file(s), {} URL(s), {} differences, {} accepted, {} preview differences",report.files,report.checked,fail,report.accepted.len(),report.expected.len());
        for f in &report.failures {
            println!("  FAIL {f}")
        }
        for n in &report.notes {
            println!("  {n}")
        }
    }
    if fail > 0 {
        return Err(CliError {
            exit_code: 1,
            message: format!("{fail} site verification differences"),
        });
    }
    Ok(())
}
