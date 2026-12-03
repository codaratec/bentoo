// SPDX-License-Identifier: MIT
use super::*;
use std::collections::BTreeSet;
pub struct Description {
    pub release: Value,
    pub inputs: Vec<shared::InputReceipt>,
}
pub fn describe_signin(root: &Path, dir: &Path, origin: &str, at: &str) -> io::Result<Description> {
    let mut snapshot = authorities(root)?;
    let mut description = capture(root, dir, origin, at, &mut snapshot)?;
    snapshot.verify()?;
    description.inputs = snapshot.receipts();
    Ok(description)
}
fn asset_path(
    dir: &Path,
    asset: &str,
    snapshot: &mut InputSnapshot,
    seen: &mut BTreeSet<PathBuf>,
) -> io::Result<PathBuf> {
    let relative = asset.trim_start_matches('/');
    if relative.is_empty()
        || relative.contains(['\\', ':', '\0'])
        || relative
            .split('/')
            .any(|p| p.is_empty() || matches!(p, "." | ".."))
    {
        return Err(invalid("sign-in FILES asset is not a bounded public path"));
    }
    let public = dir.join("public");
    let path = public.join(relative);
    let mut parent = path.parent();
    while let Some(p) = parent {
        if !p.starts_with(&public) {
            break;
        }
        if seen.insert(p.into()) {
            snapshot.directory(p)?;
        }
        if p == public {
            break;
        }
        parent = p.parent();
    }
    Ok(path)
}
pub(super) fn capture(
    root: &Path,
    dir: &Path,
    origin: &str,
    at: &str,
    snapshot: &mut InputSnapshot,
) -> io::Result<Description> {
    let base = reqwest::Url::parse(origin).map_err(invalid)?;
    if base.origin().ascii_serialization() != origin {
        return Err(invalid("sign-in origin must be a canonical URL origin"));
    }
    let dir = crate::native_file_ops::normalized_file_path(dir)?;
    snapshot.directory(&dir)?;
    let model = super::module_data::read(root, &dir, snapshot)?;
    let mut files = serde_json::Map::new();
    let mut seen = BTreeSet::new();
    let entries = model["files"]
        .as_object()
        .ok_or_else(|| invalid("sign-in worker FILES is not string data"))?;
    if entries.is_empty() || entries.len() > 512 {
        return Err(invalid("sign-in FILES path count exceeds 1..512"));
    }
    for (p, value) in entries {
        if !p.starts_with('/') || p.starts_with("//") || p.contains(['\\', '\0']) {
            return Err(invalid(
                "sign-in worker route is not an absolute served path",
            ));
        }
        let pair = value
            .as_array()
            .filter(|v| v.len() == 2)
            .ok_or_else(|| invalid("sign-in FILES tuple must carry asset and type"))?;
        let asset = pair[0]
            .as_str()
            .ok_or_else(|| invalid("sign-in asset is not a string"))?;
        let content_type = pair[1]
            .as_str()
            .ok_or_else(|| invalid("sign-in asset type is not a string"))?;
        let path = asset_path(&dir, asset, snapshot, &mut seen)?;
        let bytes = snapshot.read(&path, 64 * 1024 * 1024)?;
        let doc = content_type.strip_prefix("text/html").is_some_and(|rest| {
            rest.chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
        });
        let mut entry = json!({"sha256":hash(&bytes),"bytes":bytes.len(),"kind":if doc{"document"}else{"asset"}});
        if doc {
            let html = String::from_utf8_lossy(&bytes);
            let scripts = shared::document_scripts(&html, &format!("{origin}{p}"))?;
            if scripts.iter().any(|s| s.get("sha256").is_some()) {
                return Err(invalid(format!("{asset} has an inline script: the sign-in host's CSP would refuse it, and a list never names one")));
            }
            entry["scripts"] = json!(scripts);
            entry["elements"] = json!(shared::document_elements(&html)?);
            entry["csp"] = model["headers"]["content-security-policy"].clone();
            entry["cacheControl"] = model["headers"]["cache-control"].clone();
        }
        files.insert(p.clone(), entry);
    }
    let origins = BTreeMap::from([(origin, json!({"role":"signin","files":files}))]);
    Ok(Description {
        release: json!({"at":at,"workers":[],"origins":origins}),
        inputs: vec![],
    })
}
