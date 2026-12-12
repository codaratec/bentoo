// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, net::IpAddr, path::PathBuf};

#[derive(Clone)]
pub(super) struct Options {
    pub root: PathBuf,
    pub app: String,
    pub host: IpAddr,
    pub port: u16,
}
impl Options {
    pub fn parse(args: &[String], default_root: &Path) -> io::Result<Self> {
        if args.first().is_none_or(|value| value != "dev") {
            return Err(invalid("expected dev command"));
        }
        let mut root = default_root.to_owned();
        let mut app = None;
        let mut host = "127.0.0.1".parse::<IpAddr>().map_err(invalid)?;
        let mut port = 5173;
        let mut seen = BTreeSet::new();
        let mut at = 1;
        while at < args.len() {
            let flag = args[at].as_str();
            if !matches!(flag, "--root" | "--app" | "--host" | "--port") || !seen.insert(flag) {
                return Err(invalid(format!("unknown or duplicate dev option: {flag}")));
            }
            let value = args
                .get(at + 1)
                .filter(|value| !value.is_empty() && !value.starts_with('-'))
                .ok_or_else(|| invalid(format!("{flag} requires a value")))?;
            match flag {
                "--root" => root = value.into(),
                "--app" => app = Some(value.clone()),
                "--host" => {
                    host = value
                        .parse()
                        .map_err(|_| invalid("dev host must be a loopback IP address"))?
                }
                "--port" => {
                    port = value
                        .parse()
                        .map_err(|_| invalid("dev port must be 0 or 1024 through 65535"))?
                }
                _ => unreachable!(),
            }
            at += 2;
        }
        let app = app
            .filter(|app| crate::runtime::APPS.contains(&app.as_str()))
            .ok_or_else(|| {
                invalid("dev requires --app and exactly one of the eight application names")
            })?;
        if !host.is_loopback() || (port != 0 && port < 1024) {
            return Err(invalid(
                "dev requires a loopback IP address and port 0 or 1024 through 65535",
            ));
        }
        for name in [
            "BENTO_TEST_SEAL",
            "ESBUILD_BINARY_PATH",
            "NODE_OPTIONS",
            "NODE_PATH",
        ] {
            if std::env::var_os(name).is_some() {
                return Err(invalid(format!("native dev refuses ambient {name}; it uses the fixed unsealed native build and lock-pinned compiler")));
            }
        }
        let root = if root.is_absolute() {
            root
        } else {
            std::env::current_dir()?.join(root)
        };
        crate::deck_assets::direct(&root)?;
        let root = crate::canonical_root(root)?;
        if crate::home_web_serve::read_verified_file(
            &root.join("home/local-preview/index.html"),
            4 << 20,
        )?
        .is_none()
        {
            return Err(invalid(
                "dev root must contain home/local-preview/index.html",
            ));
        }
        Ok(Self {
            root,
            app,
            host,
            port,
        })
    }
}
