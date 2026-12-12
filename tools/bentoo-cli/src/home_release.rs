// SPDX-License-Identifier: MIT
//! Complete home/web release-helper decisions, exposed as a READ-ONLY plan.
//! No default private-key discovery, signing, deletion, build or publication.
mod commands;
#[cfg(test)]
mod oracle;
mod paths;
#[cfg(test)]
mod tests;
use crate::home_signing::InputSnapshot;
pub use commands::{plan, run, Plan};
pub use paths::{holds_earlier_build, prepare_home_web_out, within, Preparation};
use serde::{Deserialize, Serialize};
#[cfg(test)]
use serde_json::json;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
};
pub const LIBRARY_ORIGIN: &str = "https://home.bento.page";
const SOURCE_PIN: &str = "a85f7afec9973b11f775992759d1008f9e210414a4780e44c7e5e632cec9db22";
fn invalid(s: impl std::fmt::Display) -> io::Error {
    io::Error::other(s.to_string())
}
fn hash(b: impl AsRef<[u8]>) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(b.as_ref()))
}
pub fn handles(command: &str) -> bool {
    command == "home-web-release-plan"
}
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(v) => *v,
        Value::Number(v) => v.as_f64().is_some_and(|n| n != 0.0),
        Value::String(v) => !v.is_empty(),
        _ => true,
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub frame_origin: String,
    pub library_origin: Option<String>,
    pub out: PathBuf,
    pub dev: bool,
    pub first: bool,
    pub identity: bool,
    pub dev_key: Option<Value>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct App {
    pub key: String,
    #[serde(rename = "appId")]
    pub app_id: String,
    pub dir: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct History {
    #[serde(rename = "appId")]
    pub app_id: String,
    pub file: PathBuf,
}
pub fn registered_apps() -> Vec<App> {
    ["slides", "spaces", "dash"]
        .into_iter()
        .map(|s| App {
            key: s.into(),
            app_id: format!("bento-{s}"),
            dir: s.into(),
        })
        .collect()
}
fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|s| s == &format!("--{name}"))
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}
pub fn home_web_options(args: &[String], site: &Path) -> io::Result<Option<Options>> {
    let asked = args.iter().any(|s| s == "--home-web");
    let frame = option(args, "frame-origin");
    let out = option(args, "home-web-out");
    let flag = |name: &str| args.iter().any(|s| s == name);
    let (dev, first, identity) = (
        flag("--home-web-dev"),
        flag("--home-web-first"),
        flag("--home-web-identity"),
    );
    if !asked {
        if frame.is_some_and(|s| !s.is_empty())
            || out.is_some_and(|s| !s.is_empty())
            || dev
            || first
            || identity
        {
            return Err(invalid("--frame-origin, --home-web-dev, --home-web-out, --home-web-first and --home-web-identity only mean something with --home-web"));
        }
        return Ok(None);
    }
    let frame=frame.filter(|s|!s.is_empty()&&!s.starts_with("--")).ok_or_else(||invalid("--home-web needs --frame-origin <url>: the frame site is a separate domain, and it is the maintainer's to choose (there is no default)"))?;
    if out.is_some_and(|s| s.starts_with("--")) {
        return Err(invalid("--home-web-out needs a folder"));
    }
    Ok(Some(Options {
        frame_origin: frame.into(),
        library_origin: Some(LIBRARY_ORIGIN.into()),
        out: paths::absolute(
            out.map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(format!("{}.home-web", site.display())))
                .as_path(),
        )?,
        dev,
        first,
        identity,
        dev_key: None,
    }))
}
pub fn home_web_key(
    key: Option<&Value>,
    release_key: &Value,
    dev: bool,
) -> io::Result<Option<Value>> {
    let Some(key) = key else { return Ok(None) };
    let public = &key["public"];
    let same = public.is_object()
        && ["kty", "crv", "x", "y"]
            .iter()
            .all(|k| public.get(k) == release_key.get(k));
    if !same && !dev {
        return Err(invalid("--key is not the release key, so the histories it signs would not verify in a production home/web build. A rehearsal passes --home-web-dev"));
    }
    if same {
        return Ok(None);
    }
    let public = public
        .as_object()
        .ok_or_else(|| invalid("explicit release key has no public object"))?;
    Ok(Some(Value::Object(
        ["kty", "crv", "x", "y"]
            .iter()
            .filter_map(|k| public.get(*k).map(|v| ((*k).into(), v.clone())))
            .collect(),
    )))
}
pub fn home_web_build_args(
    root: &Path,
    opts: &Options,
    histories: &[History],
    dev_key_file: Option<&Path>,
    check: bool,
) -> Vec<String> {
    let mut a = vec![
        root.join("home/web/build.mjs")
            .to_string_lossy()
            .into_owned(),
        "--out".into(),
        opts.out.to_string_lossy().into_owned(),
        "--frame-origin".into(),
        opts.frame_origin.clone(),
    ];
    if let Some(origin) = opts.library_origin.as_ref().filter(|s| !s.is_empty()) {
        a.extend(["--library-origin".into(), origin.clone()]);
    }
    if check {
        a.push("--check".into())
    }
    for h in histories {
        a.extend(["--history".into(), h.file.to_string_lossy().into_owned()]);
    }
    if opts.dev {
        a.push("--dev".into())
    }
    if let Some(p) = dev_key_file {
        a.extend(["--key".into(), p.to_string_lossy().into_owned()]);
    }
    if opts.identity {
        a.push("--identity".into())
    }
    a
}
pub fn served_list_path(site: &Path) -> PathBuf {
    site.join("releases/home-web/served.json")
}
pub fn served_list_args(
    root: &Path,
    site: &Path,
    opts: &Options,
    key: Option<&Path>,
) -> Vec<String> {
    let output = served_list_path(site);
    let mut a = vec![
        root.join("scripts/sign-home-web-served.mjs")
            .to_string_lossy()
            .into_owned(),
        "--build".into(),
        opts.out.to_string_lossy().into_owned(),
        "--out".into(),
        output.to_string_lossy().into_owned(),
    ];
    if opts.first {
        a.push("--first".into())
    } else {
        a.extend(["--held".into(), output.to_string_lossy().into_owned()]);
    }
    if let Some(k) = key {
        a.extend(["--key".into(), k.to_string_lossy().into_owned()]);
    }
    if opts.dev {
        a.push("--dev".into())
    }
    a
}
pub fn served_list_check(
    held: Option<&str>,
    opts: &Options,
    release_key: &Value,
) -> io::Result<Option<Value>> {
    if held.is_none() && !opts.first {
        return Err(invalid("no bento/home release list is published (releases/home-web/served.json): every extension would refuse a new one as a rollback. The very first passes --home-web-first"));
    }
    if held.is_some() && opts.first {
        return Err(invalid("a bento/home release list is already published: --home-web-first would start it over, and every extension would refuse it as a rollback"));
    }
    if opts.dev && opts.dev_key.as_ref().is_none_or(|v| !truthy(v)) {
        return Err(invalid("--home-web-dev signs the bento/home release list with a throwaway key only: pass --key <throwaway key>"));
    }
    if !opts.dev && opts.library_origin.as_deref() != Some(LIBRARY_ORIGIN) {
        return Err(invalid(format!(
            "a release lists only {LIBRARY_ORIGIN} as the library origin, not {}",
            opts.library_origin.as_deref().unwrap_or("undefined")
        )));
    }
    let Some(raw) = held else { return Ok(None) };
    let list=crate::release_artifacts::verify_envelope(raw,opts.dev_key.as_ref().filter(|v|!v.is_null()).unwrap_or(release_key)).map_err(|e|invalid(format!("the published bento/home release list (releases/home-web/served.json) does not verify against the key this release signs with ({e}): find out why before releasing; starting it over would be a rollback for every extension")))?;
    let serial = list["serial"]
        .as_f64()
        .is_some_and(|v| v.is_finite() && v.fract() == 0.0 && v.abs() <= 9_007_199_254_740_991.0);
    if list["type"] != "bento/home-web/served"
        || list["v"].as_f64() != Some(1.0)
        || !serial
        || !list["releases"].is_array()
    {
        return Err(invalid("the published bento/home release list (releases/home-web/served.json) is signed but is not a v1 bento/home list"));
    }
    Ok(Some(list))
}
pub fn directory_keys_shape(keys: &Value) -> bool {
    keys.as_object().is_some_and(|map| {
        !map.is_empty()
            && map.iter().all(|(k, v)| {
                !k.is_empty()
                    && k.len() <= 63
                    && k.bytes()
                        .next()
                        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                    && k.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                    && v.as_str().is_some_and(|s| {
                        s.len() == 87
                            && s.bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                    })
            })
    })
}
pub fn identity_data_check(
    opts: Option<&Options>,
    keys: Option<&Value>,
    present: bool,
) -> io::Result<Option<Vec<String>>> {
    if opts.is_none_or(|o| !o.identity) {
        return Ok(None);
    }
    let none = if !present {
        Some("kernel/src/directory-keys.ts does not exist yet")
    } else if keys.is_none_or(Value::is_null) {
        Some("kernel/src/directory-keys.ts exports no DIRECTORY_KEYS")
    } else if keys.is_some_and(|v| v.as_object().is_some_and(|o| o.is_empty())) {
        Some("kernel/src/directory-keys.ts pins no key")
    } else {
        None
    };
    if let Some(reason) = none {
        return Err(invalid(format!("--home-web-identity: no pinned directory keys ({reason}): bento/home cannot carry bento/id until the kernel pins the directory's keys")));
    }
    let keys = keys.unwrap();
    if !directory_keys_shape(keys) {
        return Err(invalid("kernel/src/directory-keys.ts: DIRECTORY_KEYS is not {\"<kid>\": \"<raw P-256 point, base64url>\"}"));
    }
    Ok(Some(keys.as_object().unwrap().keys().cloned().collect()))
}
pub fn identity_check(root: &Path, opts: Option<&Options>) -> io::Result<Option<Vec<String>>> {
    if opts.is_none_or(|o| !o.identity) {
        return Ok(None);
    }
    let (value, receipts) = crate::home_web_build::pinned_directory_data(root)?;
    identity_data_check(
        opts,
        value.as_ref(),
        receipts
            .iter()
            .any(|r| r.path == "kernel/src/directory-keys.ts"),
    )
}
pub fn published_histories(
    root: &Path,
    site: &Path,
    apps: &[App],
    pending: Option<&str>,
) -> io::Result<Vec<History>> {
    let mut ctx = Context::new(root)?;
    let result = ctx.published_histories(site, apps, pending)?;
    ctx.verify()?;
    Ok(result)
}

pub struct Context {
    snapshot: InputSnapshot,
    missing: BTreeSet<PathBuf>,
    directories: BTreeSet<PathBuf>,
    paths: paths::IdentitySnapshot,
}
impl Context {
    pub fn new(root: &Path) -> io::Result<Self> {
        let mut s = Self {
            snapshot: InputSnapshot::new(),
            missing: BTreeSet::new(),
            directories: BTreeSet::new(),
            paths: paths::IdentitySnapshot::default(),
        };
        for (name, pin) in [
            ("scripts/home-web-release.mjs", SOURCE_PIN),
            (
                "scripts/apps.mjs",
                "9b9463db5460482f2a8b3458b4694d3d1ab0c1d36846f037b6587e7d551bce52",
            ),
            (
                "scripts/lib/directory-keys-pin.mjs",
                "8645e113dbe8f6ebec85e46207e471880ac5b0861ab9bf88a21c94344603071e",
            ),
            (
                "scripts/sign-payload.mjs",
                "6f2c66d694ed87cd5a4864a5acbb0746db31803bc46784b21976d63d01166104",
            ),
        ] {
            let b = s.snapshot.read(&root.join(name), 1024 * 1024)?;
            let text = String::from_utf8(b).map_err(invalid)?;
            if hash(text.replace("\r\n", "\n")) != pin {
                return Err(invalid(format!(
                    "complete release helper authority changed: {name}"
                )));
            }
        }
        Ok(s)
    }
    fn exists(&mut self, path: &Path) -> io::Result<bool> {
        let p = paths::absolute(path)?;
        match std::fs::symlink_metadata(&p) {
            Ok(_) => {
                crate::deck_assets::direct(&p)?;
                if let Some(parent) = p.parent() {
                    self.directory(parent)?;
                }
                Ok(true)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.missing.insert(p.clone());
                let mut parent = p.parent();
                while let Some(p) = parent {
                    match std::fs::symlink_metadata(p) {
                        Ok(_) => {
                            self.directory(p)?;
                            break;
                        }
                        Err(e) if e.kind() == io::ErrorKind::NotFound => parent = p.parent(),
                        Err(e) => return Err(e),
                    }
                }
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }
    fn directory(&mut self, path: &Path) -> io::Result<Vec<(String, bool)>> {
        if self.directories.insert(path.into()) {
            self.snapshot.directory(path)
        } else {
            let mut temp = InputSnapshot::new();
            temp.directory(path)
        }
    }
    pub fn verify(&self) -> io::Result<()> {
        self.snapshot.verify()?;
        self.paths.verify()?;
        for p in &self.missing {
            match std::fs::symlink_metadata(p) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
                Ok(_) => return Err(invalid("missing release planning input appeared")),
            }
        }
        Ok(())
    }
    pub fn receipts(&self) -> Vec<crate::home_signing::InputReceipt> {
        self.snapshot.receipts()
    }
    pub fn published_histories(
        &mut self,
        site: &Path,
        apps: &[App],
        pending: Option<&str>,
    ) -> io::Result<Vec<History>> {
        let mut out = vec![];
        for app in apps {
            if app.dir.contains(['/', '\\', ':', '\0'])
                || matches!(app.dir.as_str(), "" | "." | "..")
            {
                return Err(invalid("unsafe release app directory"));
            }
            let dir = site.join("releases").join(&app.dir);
            if !self.exists(&dir.join("manifest.json"))? {
                continue;
            }
            let history = dir.join("history.json");
            if !self.exists(&history)? {
                if pending == Some(app.key.as_str()) {
                    continue;
                }
                return Err(invalid(format!("{} is published (releases/{}/manifest.json) but has no releases/{}/history.json",app.app_id,app.dir,app.dir)));
            }
            out.push(History {
                app_id: app.app_id.clone(),
                file: history,
            });
        }
        if out.is_empty() && pending.is_none() {
            return Err(invalid(
                "the site publishes no app, so there is no history to build home/web with",
            ));
        }
        Ok(out)
    }
}
