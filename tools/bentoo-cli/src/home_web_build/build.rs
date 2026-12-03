// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::{
    compiler::Compiler,
    inputs::{self, invalid, read, Snapshot, DIRECTORY_MODULE},
    options,
    policy::{self, Data, Phase},
    render, Options,
};
use crate::{
    browser::{Browser, Page},
    deck_assets::{owned_stage, Stage},
    deps,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};
#[derive(Clone, Serialize)]
pub struct ExternalInput {
    pub path: String,
    pub bytes: usize,
    pub sha256: String,
}
pub struct Prepared {
    pub snapshot: Snapshot,
    pub compiler: Compiler,
    pub model: Value,
    pub history_paths: Vec<String>,
    pub verifier: String,
    pub page: Page,
    _browser: Browser,
    _stage: Stage,
    external: Vec<(PathBuf, Vec<u8>)>,
}
fn absolute(path: &Path) -> io::Result<PathBuf> {
    let p = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    inputs::direct(
        p.parent()
            .ok_or_else(|| invalid("home input has no parent"))?,
    )?;
    Ok(p)
}
fn relative(root: &Path, path: &Path) -> String {
    let a = root
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    let b = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    let same = |a: &str, b: &str| {
        if cfg!(windows) {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    let common = a.iter().zip(&b).take_while(|(a, b)| same(a, b)).count();
    if common == 0 {
        return path.to_string_lossy().into_owned();
    }
    let mut parts = vec!["..".to_string(); a.len() - common];
    parts.extend_from_slice(&b[common..]);
    parts.join(if cfg!(windows) { "\\" } else { "/" })
}
pub fn driver(browser: &Browser, path: &Path) -> io::Result<Page> {
    let file = path.join("driver.html");
    fs::write(
        &file,
        "<!doctype html><meta charset=utf-8><title>owned native home builder</title>",
    )?;
    let mut page = browser.page()?;
    for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
        page.command(method, json!({}))?;
    }
    page.command(
        "Fetch.enable",
        json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
    )?;
    page.command("Page.navigate",json!({"url":reqwest::Url::from_file_path(&file).map_err(|_|invalid("home build driver URL"))?.as_str()}))?;
    page.wait("document.readyState==='complete'")?;
    Ok(page)
}
fn public_jwk(value: &Value) -> io::Result<()> {
    let o = value
        .as_object()
        .ok_or_else(|| invalid("home verification key must be a public P-256 JWK"))?;
    if o.contains_key("d") || value["kty"] != "EC" || value["crv"] != "P-256" {
        return Err(invalid(
            "home verification key must contain public P-256 material only",
        ));
    }
    let mut point = vec![4];
    for name in ["x", "y"] {
        let s = value[name]
            .as_str()
            .ok_or_else(|| invalid("public JWK missing coordinate"))?;
        let bytes = URL_SAFE_NO_PAD.decode(s).map_err(invalid)?;
        if bytes.len() != 32 || URL_SAFE_NO_PAD.encode(&bytes) != s {
            return Err(invalid(
                "public JWK coordinate is not canonical P-256 base64url",
            ));
        }
        point.extend(bytes);
    }
    p256::PublicKey::from_sec1_bytes(&point)
        .map_err(|_| invalid("public JWK is not a P-256 point"))?;
    Ok(())
}
pub fn directory_points(value: &Value) -> io::Result<BTreeMap<String, Vec<u8>>> {
    let map = value
        .as_object()
        .filter(|m| !m.is_empty())
        .ok_or_else(|| invalid("directory pins must be a nonempty own public-string map"))?;
    let mut out = BTreeMap::new();
    for (k, v) in map {
        if k.is_empty()
            || k.len() > 63
            || !k.as_bytes()[0].is_ascii_lowercase() && !k.as_bytes()[0].is_ascii_digit()
            || !k
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(invalid("invalid directory pin kid"));
        }
        let text = v
            .as_str()
            .filter(|s| s.len() == 87)
            .ok_or_else(|| invalid("directory pin is not an encoded P-256 point"))?;
        let point = URL_SAFE_NO_PAD.decode(text).map_err(invalid)?;
        if point.len() != 65
            || point[0] != 4
            || URL_SAFE_NO_PAD.encode(&point) != text
            || p256::PublicKey::from_sec1_bytes(&point).is_err()
        {
            return Err(invalid(
                "directory pin must be a canonical uncompressed P-256 point",
            ));
        }
        out.insert(k.clone(), point);
    }
    Ok(out)
}
fn module_value(module: Option<&str>) -> io::Result<Option<Value>> {
    match module {
        None | Some("export {};") => Ok(None),
        Some(s) => {
            let text = s
                .strip_prefix("export const DIRECTORY_KEYS=")
                .and_then(|s| s.strip_suffix(';'))
                .ok_or_else(|| invalid("untyped directory module result"))?;
            let value: Value = serde_json::from_str(text).map_err(invalid)?;
            if value.is_object() {
                Ok(Some(value))
            } else {
                Ok(None)
            }
        }
    }
}
impl Prepared {
    pub fn new(root: &Path, options: &Options, brand: bool) -> io::Result<Self> {
        options::reject_environment()?;
        if options.histories.len() > 4 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "home recognizes four apps and admits at most four distinct signed histories",
            ));
        }
        let mut snapshot = Snapshot::capture(root)?;
        let stage = owned_stage(&std::env::temp_dir().canonicalize()?)?;
        let browser = Browser::launch_with_proxy(&"127.0.0.1:9".parse().map_err(invalid)?)?;
        let mut page = driver(&browser, &stage.path)?;
        let history_names = (0..options.histories.len())
            .map(|i| format!("/inputs/history-{i}"))
            .collect::<Vec<_>>();
        let mut data = Data {
            args: options.policy_args(
                &history_names,
                options.key.as_ref().map(|_| "/inputs/key"),
                options.directory_keys.as_ref().map(|_| "/inputs/directory"),
            ),
            files: BTreeMap::new(),
            directory_present: snapshot.files.contains_key(DIRECTORY_MODULE),
        };
        // Run source URL/Number/dev guards before opening explicit data files.
        let basic = policy::evaluate(&mut page, &snapshot, &data, None, None, Phase::Arguments)?;
        let mut external = Vec::new();
        let mut history_paths = Vec::new();
        if options.histories.is_empty() {
            let path = "home/fixtures/gate1/real/slides-1.2.10/history.json";
            let bytes = snapshot.take(path, 16 * 1024 * 1024)?;
            data.files
                .insert(format!("/repo/{path}"), inputs::text(&bytes)?);
            history_paths.push(path.replace('/', if cfg!(windows) { "\\" } else { "/" }));
        } else {
            for (i, path) in options.histories.iter().enumerate() {
                let path = absolute(path)?;
                let bytes = read(&path, 16 * 1024 * 1024)?;
                data.files
                    .insert(history_names[i].clone(), inputs::text(&bytes)?);
                history_paths.push(relative(root, &path.canonicalize()?));
                external.push((path, bytes));
            }
        }
        if let Some(path) = &options.key {
            let path = absolute(path)?;
            let bytes = read(&path, 64 * 1024)?;
            let value: Value = serde_json::from_slice(&bytes).map_err(invalid)?;
            public_jwk(&value)?;
            data.files
                .insert("/inputs/key".into(), inputs::text(&bytes)?);
            external.push((path, bytes));
        }
        data.files.insert(
            "/repo/home/webext/src/release.js".into(),
            snapshot.source("home/webext/src/release.js")?,
        );
        let native = if options.check {
            deps::verify_installed(root)?
        } else {
            deps::prepare(root)?
        };
        let mut compiler = Compiler::new(&snapshot, &native, &stage.path, brand)?;
        let wrapper=compiler.generated("native-policy.ts","export {Histories} from './home/web/src/verify.ts';export {scanBlocks,markupProblems,startTags} from './kernel/src/gate1.ts';")?;
        let verifier = compiler.bundle(&wrapper, &json!({}), true)?;
        policy::evaluate(
            &mut page,
            &snapshot,
            &data,
            Some(&verifier.javascript),
            None,
            Phase::Histories,
        )?;
        policy::evaluate(
            &mut page,
            &snapshot,
            &data,
            Some(&verifier.javascript),
            None,
            Phase::IdentityOptions,
        )?;
        if options.directory_keys.is_some() && !options.identity {
            // This original branch refuses without opening its unused file.
            policy::evaluate(
                &mut page,
                &snapshot,
                &data,
                Some(&verifier.javascript),
                None,
                Phase::Complete,
            )?;
            return Err(invalid("directory-key option requires identity"));
        }
        // Only the identity branch evaluates the mutable public key module.
        // It is isolated from the source-pinned history/gate verifier realm.
        let module = if options.identity && data.directory_present {
            let bundle = compiler.bundle(DIRECTORY_MODULE, &json!({}), true)?;
            Some(policy::directory_data_module(
                &mut page,
                &bundle.javascript,
            )?)
        } else {
            None
        };
        let pinned = module_value(module.as_deref())?;
        if let Some(value) = &pinned {
            directory_points(value)?;
        }
        if let Some(path) = &options.directory_keys {
            let path = absolute(path)?;
            let bytes = read(&path, 64 * 1024)?;
            let value: Value = serde_json::from_slice(&bytes).map_err(invalid)?;
            directory_points(&value)?;
            data.files
                .insert("/inputs/directory".into(), inputs::text(&bytes)?);
            external.push((path, bytes));
        }
        let complete = policy::evaluate(
            &mut page,
            &snapshot,
            &data,
            Some(&verifier.javascript),
            module.as_deref(),
            Phase::Complete,
        )?;
        let model = complete["model"].clone();
        public_jwk(&model["key"])?;
        if model["identity"] == true {
            let actual = directory_points(&model["directoryKeys"])?;
            if model["identityPort"] == true {
                if let Some(prod) = &pinned {
                    let prod = directory_points(prod)?;
                    for (k, p) in actual {
                        if prod.contains_key(&k) || prod.values().any(|v| v == &p) {
                            return Err(invalid(
                                "identity port must not pin a production directory key",
                            ));
                        }
                    }
                }
            }
        }
        if basic["model"]["saveCap"] != model["saveCap"] {
            return Err(invalid("home policy evidence changed between phases"));
        }
        snapshot.recheck()?;
        Ok(Self {
            snapshot,
            compiler,
            model,
            history_paths,
            verifier: verifier.javascript,
            page,
            _browser: browser,
            _stage: stage,
            external,
        })
    }
    pub fn recheck(&self) -> io::Result<()> {
        self.snapshot.recheck()?;
        for (path, bytes) in &self.external {
            if read(path, 16 * 1024 * 1024)? != *bytes {
                return Err(invalid(
                    "explicit public home build input changed while building",
                ));
            }
        }
        if inputs::hash(read(&self.compiler.executable, 64 * 1024 * 1024)?)
            != self.compiler.executable_sha256
        {
            return Err(invalid("private native home compiler changed"));
        }
        Ok(())
    }
    pub fn external_receipts(&self) -> Vec<ExternalInput> {
        self.external
            .iter()
            .map(|(p, b)| ExternalInput {
                path: p.to_string_lossy().into_owned(),
                bytes: b.len(),
                sha256: inputs::hash(b),
            })
            .collect()
    }
    pub fn render(&mut self, brand: bool) -> io::Result<render::Rendered> {
        render::render(
            &self.snapshot,
            &self.model,
            &self.history_paths,
            &mut self.compiler,
            &mut self.page,
            &self.verifier,
            brand,
        )
    }
}
