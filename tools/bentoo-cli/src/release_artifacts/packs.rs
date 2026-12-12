// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fs, path::PathBuf};
const PACK_APP: &str = "slides";
const INDEX_APP: &str = "bento-slides";
const PACKS_BYTES: usize = 64 * 1024 * 1024;
fn files(dir: &Path) -> io::Result<Vec<String>> {
    let mut files = vec![];
    for item in fs::read_dir(dir)? {
        let item = item?;
        let name = item
            .file_name()
            .into_string()
            .map_err(|_| invalid("pack filename is not UTF8"))?;
        if !name.ends_with(".pack.json") {
            continue;
        }
        if !item.file_type()?.is_file() || name.contains(['\\', '%', '?', '#', '\0']) {
            return Err(invalid("pack path is not a regular local filename"));
        }
        files.push(name);
        if files.len() > 10_000 {
            return Err(invalid("pack file-count budget exceeded"));
        }
    }
    files.sort();
    Ok(files)
}
fn lang(value: &Value) -> io::Result<&str> {
    let value = value
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("pack has no language string"))?;
    if value.len() > 128
        || value
            .split('-')
            .any(|s| s.is_empty() || s.len() > 8 || !s.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err(invalid("pack language is not an ASCII language tag"));
    }
    Ok(value)
}
/// Listings include `strings` for a dry-run summary; the signed index omits it.
pub fn list_packs(dir: &Path, url_base: &str) -> io::Result<Vec<Value>> {
    let mut result = vec![];
    let mut seen = BTreeSet::new();
    let mut folded = BTreeSet::new();
    let mut total = 0;
    for name in files(dir)? {
        let bytes = read(&dir.join(&name), JSON_LIMIT)?;
        total += bytes.len();
        if total > PACKS_BYTES {
            return Err(invalid("pack aggregate-byte budget exceeded"));
        }
        let pack = parse(&bytes)?;
        if truthy(&pack["app"]) && pack["app"] != PACK_APP {
            return Err(invalid("pack is for another app"));
        }
        let language = lang(&pack["lang"])?;
        if pack["label"].as_str().is_none_or(|s| s.is_empty()) {
            return Err(invalid("pack has no label string"));
        }
        let strings = pack["strings"]
            .as_object()
            .ok_or_else(|| invalid("pack has no strings object"))?;
        if !seen.insert(language.to_string()) || !folded.insert(language.to_ascii_lowercase()) {
            return Err(invalid("two packs claim the same language"));
        }
        let mut listing = json!({"lang":language,"label":pack["label"]});
        if let Some(version) = pack.get("version") {
            listing["version"] = version.clone();
        }
        listing["url"] = json!(format!(
            "{}/{}",
            url_base.strip_suffix('/').unwrap_or(url_base),
            name
        ));
        listing["sha256"] = json!(sha(&bytes));
        listing["bytes"] = json!(bytes.len());
        listing["strings"] = json!(strings.len());
        result.push(listing);
    }
    // Canonical ASCII language tags have the same ordering as the browser's
    // default locale collation; case aliases are refused instead of guessing.
    result.sort_by_key(|p| p["lang"].as_str().unwrap().to_ascii_lowercase());
    Ok(result)
}
pub struct SignPacksOptions<'a> {
    pub packs_dir: &'a Path,
    pub key: &'a Path,
    pub version: Option<&'a str>,
    pub url_base: &'a str,
    pub at: &'a str,
}
/// A missing/empty pack directory produces no index and never opens the key.
pub fn sign_packs(options: &SignPacksOptions<'_>) -> io::Result<Option<String>> {
    if !options.packs_dir.try_exists()? {
        return Ok(None);
    }
    let mut packs = list_packs(options.packs_dir, options.url_base)?;
    if packs.is_empty() {
        return Ok(None);
    }
    nonempty(options.at, "at")?;
    let version = options.version.map(|s| json!(s)).unwrap_or_else(|| {
        packs[0]
            .get("version")
            .cloned()
            .filter(|v| !v.is_null())
            .unwrap_or(json!("0.0.0"))
    });
    for p in &mut packs {
        p.as_object_mut().unwrap().shift_remove("strings");
    }
    let payload = json!({"app":INDEX_APP,"version":version,"packs":packs,"at":options.at});
    Ok(Some(sign_payload(&payload_json(&payload)?, options.key)?))
}
fn basename(url: &str) -> io::Result<&str> {
    let name = url
        .rsplit('/')
        .next()
        .filter(|s| {
            !s.is_empty() && !matches!(*s, "." | "..") && !s.contains(['\\', '%', '?', '#', '\0'])
        })
        .ok_or_else(|| invalid("pack listing has no local basename"))?;
    if !name.ends_with(".pack.json") {
        return Err(invalid("pack listing is not a pack filename"));
    }
    Ok(name)
}
pub fn gate_pack_index(index: &Path, dir: &Path, public_jwk: &Value) -> io::Result<Value> {
    let raw = read(index, JSON_LIMIT)?;
    let payload = verify_envelope(
        std::str::from_utf8(&raw).map_err(|_| invalid("pack index is not UTF8"))?,
        public_jwk,
    )?;
    if payload["app"] != INDEX_APP {
        return Err(invalid("pack index is for another app"));
    }
    let packs = payload["packs"]
        .as_array()
        .ok_or_else(|| invalid("pack index has no packs array"))?;
    if packs.len() > 10_000 {
        return Err(invalid("pack index file-count budget exceeded"));
    }
    let root = dir.canonicalize()?;
    let mut indexed = BTreeSet::new();
    let mut langs = BTreeSet::new();
    let mut total = 0;
    for listing in packs {
        let name = basename(
            listing["url"]
                .as_str()
                .ok_or_else(|| invalid("pack listing has no URL"))?,
        )?;
        if !indexed.insert(name.to_string()) || !langs.insert(lang(&listing["lang"])?) {
            return Err(invalid("pack index has duplicate listings"));
        }
        let path: PathBuf = root.join(name);
        if fs::symlink_metadata(&path)?.file_type().is_symlink()
            || !path.canonicalize()?.starts_with(&root)
        {
            return Err(invalid("indexed pack escapes its directory"));
        }
        let bytes = read(&path, JSON_LIMIT)?;
        total += bytes.len();
        if total > PACKS_BYTES {
            return Err(invalid("pack aggregate-byte budget exceeded"));
        }
        if listing["sha256"] != sha(&bytes) {
            return Err(invalid("published pack does not match its SIGNED hash"));
        }
    }
    for name in files(dir)? {
        if !indexed.contains(&name) {
            return Err(invalid(
                "pack file is published but NOT in the signed index",
            ));
        }
    }
    Ok(payload)
}
