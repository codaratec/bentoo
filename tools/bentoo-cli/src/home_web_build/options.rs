// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::inputs::{direct, invalid};
use std::{
    io,
    path::{Path, PathBuf},
};
#[derive(Clone, Default)]
pub struct Options {
    pub workspace: Option<String>,
    pub out: Option<PathBuf>,
    pub library_origin: Option<String>,
    pub frame_origin: Option<String>,
    pub release_base: Option<String>,
    pub histories: Vec<PathBuf>,
    pub dev: bool,
    pub key: Option<PathBuf>,
    pub save_cap: Option<String>,
    pub identity: bool,
    pub directory_keys: Option<PathBuf>,
    pub live: bool,
    pub sync_origin: Option<String>,
    pub check: bool,
}
impl Options {
    pub fn parse(args: &[String], default_root: &Path) -> io::Result<(PathBuf, Self)> {
        if args.first().is_none_or(|s| s != "home-web-build") {
            return Err(invalid("expected home-web-build command"));
        }
        let mut root = default_root.to_path_buf();
        let mut options = Self::default();
        let mut i = 1;
        while i < args.len() {
            let flag = args[i].as_str();
            match flag {
                "--dev" => options.dev = true,
                "--check" => options.check = true,
                "--identity" => options.identity = true,
                "--live" => options.live = true,
                "--workspace" | "--out" | "--root" | "--library-origin" | "--frame-origin"
                | "--release-base" | "--history" | "--key" | "--save-cap" | "--directory-keys"
                | "--sync-origin" => {
                    i += 1;
                    let v = args
                        .get(i)
                        .filter(|s| !s.is_empty() && !s.starts_with("--"))
                        .ok_or_else(|| invalid(format!("{flag} needs a value")))?;
                    match flag {
                        "--workspace" => options.workspace = Some(v.clone()),
                        "--out" => options.out = Some(v.into()),
                        "--root" => root = v.into(),
                        "--library-origin" => options.library_origin = Some(v.clone()),
                        "--frame-origin" => options.frame_origin = Some(v.clone()),
                        "--release-base" => options.release_base = Some(v.clone()),
                        "--history" => options.histories.push(v.into()),
                        "--key" => options.key = Some(v.into()),
                        "--save-cap" => options.save_cap = Some(v.clone()),
                        "--directory-keys" => options.directory_keys = Some(v.into()),
                        "--sync-origin" => options.sync_origin = Some(v.clone()),
                        _ => unreachable!(),
                    }
                }
                "--json" => {}
                _ => return Err(invalid(format!("unknown home-web-build argument: {flag}"))),
            }
            i += 1;
        }
        if options.workspace.is_some() && options.out.is_some() {
            return Err(invalid(
                "--workspace and --out select the same owned destination; use one",
            ));
        }
        let root = if root.is_absolute() {
            root
        } else {
            std::env::current_dir()?.join(root)
        };
        direct(&root)?;
        let root = root.canonicalize()?;
        Ok((root, options))
    }
    /// Keep original raw URL/Number strings: the source policy evaluates them
    /// with WHATWG URL and ECMAScript Number, including their boundary quirks.
    pub fn policy_args(
        &self,
        history_names: &[String],
        key_name: Option<&str>,
        directory_name: Option<&str>,
    ) -> Vec<String> {
        let mut args = vec![];
        for (flag, value) in [
            ("--library-origin", self.library_origin.as_deref()),
            ("--frame-origin", self.frame_origin.as_deref()),
            ("--release-base", self.release_base.as_deref()),
            ("--save-cap", self.save_cap.as_deref()),
            ("--sync-origin", self.sync_origin.as_deref()),
        ] {
            if let Some(v) = value {
                args.extend([flag.into(), v.into()]);
            }
        }
        for flag in [
            self.dev.then_some("--dev"),
            self.identity.then_some("--identity"),
            self.live.then_some("--live"),
            self.check.then_some("--check"),
        ]
        .into_iter()
        .flatten()
        {
            args.push(flag.into());
        }
        for name in history_names {
            args.extend(["--history".into(), name.clone()]);
        }
        if let Some(name) = key_name {
            args.extend(["--key".into(), name.into()]);
        }
        if let Some(name) = directory_name {
            args.extend(["--directory-keys".into(), name.into()]);
        }
        args
    }
}
pub fn reject_environment() -> io::Result<()> {
    for name in ["ESBUILD", "BENTO_HOME_WEB_MUTANT"] {
        if std::env::var_os(name).is_some() {
            return Err(invalid(format!("home-web-build refuses ambient {name}; compiler selection is locked and source mutants are not supported by this native command")));
        }
    }
    Ok(())
}
