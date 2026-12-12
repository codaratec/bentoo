// SPDX-License-Identifier: AGPL-3.0-only
// Original CLI: server/directory/lever.mjs; see server/directory/LICENSE.
use super::*;
use std::collections::BTreeMap;
pub(super) const USAGE:&str="usage: --directory <url> --key <jwk> --id <id> open|run|close --t0 <time> [--t1 <time>] [--apply]";
pub(super) struct Options {
    pub directory: String,
    pub key: PathBuf,
    pub op: String,
    pub id: String,
    pub t0: f64,
    pub t1: Option<f64>,
    pub page: f64,
    pub cursor: String,
    pub apply: bool,
}
pub(super) enum Parsed {
    Keygen(PathBuf),
    Operate(Options),
}
pub(super) fn root(args: &[String], default: &Path) -> io::Result<(PathBuf, Vec<String>)> {
    let mut root = default.to_path_buf();
    let mut rest = vec![];
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--root" {
            i += 1;
            root = PathBuf::from(
                args.get(i)
                    .ok_or_else(|| invalid("--root needs a source directory"))?,
            )
        } else {
            rest.push(args[i].clone())
        }
        i += 1
    }
    Ok((crate::canonical_root(root)?, rest))
}
fn usage(message: impl Into<String>) -> Box<Outcome> {
    Box::new(Outcome::usage(message))
}
pub(super) fn parse(args: &[String]) -> Result<Parsed, Box<Outcome>> {
    let mut values = BTreeMap::new();
    let mut positions = vec![];
    let mut apply = false;
    let mut i = 0;
    while i < args.len() {
        let flag = &args[i];
        if flag == "--apply" {
            apply = true
        } else if flag.starts_with("--") {
            if !matches!(
                flag.as_str(),
                "--directory"
                    | "--key"
                    | "--id"
                    | "--t0"
                    | "--t1"
                    | "--page"
                    | "--cursor"
                    | "--out"
            ) {
                return Err(usage("unsupported directory-lever option (drill/devvars are separate, unadmitted commands)"));
            }
            i += 1;
            values.insert(flag.as_str(), args.get(i).map(String::as_str));
        } else {
            positions.push(flag.as_str())
        }
        i += 1
    }
    let get = |s| values.get(s).copied().flatten();
    if positions.first() == Some(&"keygen") {
        return get("--out")
            .filter(|v| !v.is_empty())
            .map(|v| Parsed::Keygen(v.into()))
            .ok_or_else(|| usage("keygen needs --out <path>"));
    }
    let directory = get("--directory").ok_or_else(|| usage("needs --directory <url>"))?;
    let key = get("--key").ok_or_else(|| usage("needs --key <path to the lever key (JWK)>"))?;
    let op = positions.first().copied().unwrap_or("");
    let id = get("--id");
    let t0 = values::time(get("--t0")).map_err(usage)?;
    let t1 = values::time(get("--t1")).map_err(usage)?;
    if !matches!(op, "open" | "run" | "close")
        || id.is_none()
        || !t0.is_some_and(values::safe)
        || (op != "open" && !t1.is_some_and(values::safe))
    {
        return Err(usage(USAGE));
    }
    let number = values::number(get("--page").unwrap_or("25"));
    let page = if number == 0.0 || number.is_nan() {
        25.0
    } else {
        number
    }
    .min(50.0);
    Ok(Parsed::Operate(Options {
        directory: directory.into(),
        key: key.into(),
        op: op.into(),
        id: id.unwrap().into(),
        t0: t0.unwrap(),
        t1,
        page,
        cursor: get("--cursor").unwrap_or("").into(),
        apply,
    }))
}
