// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, path::PathBuf};

pub(super) struct Options {
    pub root: PathBuf,
    pub base: reqwest::Url,
    pub key: PathBuf,
    pub out: PathBuf,
    pub backup: Option<PathBuf>,
    pub json: bool,
}
fn absolute(value: &str) -> io::Result<PathBuf> {
    let path = PathBuf::from(value);
    let path = if path.is_absolute() {
        path
    } else {
        std::env::current_dir()?.join(path)
    };
    crate::native_file_ops::normalized_file_path(&path)
}
impl Options {
    pub fn parse(args: &[String], default_root: &Path) -> io::Result<Self> {
        if args.first().is_none_or(|s| s != "guestbook-archive-pull") {
            return Err(invalid("expected guestbook-archive-pull"));
        }
        let mut root = default_root.to_owned();
        let mut base = None;
        let mut key = None;
        let mut out = None;
        let mut backup = None;
        let mut machine = false;
        let mut seen = BTreeSet::new();
        let mut at = 1;
        while at < args.len() {
            let flag = args[at].as_str();
            if !seen.insert(flag) {
                return Err(invalid("duplicate guestbook archive option"));
            }
            if flag == "--json" {
                machine = true;
                at += 1;
                continue;
            }
            if !matches!(
                flag,
                "--base" | "--admin-key" | "--out" | "--backup-dir" | "--root"
            ) {
                return Err(invalid("unknown guestbook archive option"));
            }
            let value = args
                .get(at + 1)
                .filter(|s| !s.is_empty() && !s.starts_with('-'))
                .ok_or_else(|| invalid("guestbook archive option requires a value"))?;
            match flag {
                "--root" => root = absolute(value)?,
                "--admin-key" => key = Some(absolute(value)?),
                "--out" => out = Some(absolute(value)?),
                "--backup-dir" => backup = Some(absolute(value)?),
                "--base" => {
                    let url = reqwest::Url::parse(value)
                        .map_err(|_| invalid("base must be an explicit HTTP(S) origin"))?;
                    let loopback = url
                        .host_str()
                        .and_then(|host| {
                            host.trim_matches(['[', ']'])
                                .parse::<std::net::IpAddr>()
                                .ok()
                        })
                        .is_some_and(|ip| ip.is_loopback());
                    if !url.username().is_empty()
                        || url.password().is_some()
                        || url.query().is_some()
                        || url.fragment().is_some()
                        || url.path() != "/"
                        || !(url.scheme() == "https" || url.scheme() == "http" && loopback)
                    {
                        return Err(invalid("base must be an explicit HTTPS origin or literal loopback HTTP origin, with no credentials/path/query/fragment"));
                    }
                    base = Some(url);
                }
                _ => unreachable!(),
            }
            at += 2;
        }
        let root = crate::canonical_root(root)?;
        crate::deck_assets::direct(&root)?;
        Ok(Self {
            root,
            base: base
                .ok_or_else(|| invalid("--base is required; no production default is used"))?,
            key: key
                .ok_or_else(|| invalid("--admin-key is required; no working key is discovered"))?,
            out: out.ok_or_else(|| invalid("--out is required"))?,
            backup,
            json: machine,
        })
    }
}
