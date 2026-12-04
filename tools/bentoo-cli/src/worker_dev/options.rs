// SPDX-License-Identifier: MIT
use std::{
    collections::BTreeSet,
    io,
    net::{IpAddr, Ipv4Addr},
    path::{Path, PathBuf},
};
pub struct Options {
    pub root: PathBuf,
    pub service: String,
    pub state: PathBuf,
    pub host: IpAddr,
    pub port: u16,
    pub watch: bool,
    pub no_download: bool,
    pub prepare_only: bool,
    pub duration_ms: Option<u64>,
    pub vars: Option<PathBuf>,
    pub runtime_archive: Option<PathBuf>,
}
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
fn path(value: &str) -> io::Result<PathBuf> {
    let value = PathBuf::from(value);
    crate::native_file_ops::normalized_file_path(&if value.is_absolute() {
        value
    } else {
        std::env::current_dir()?.join(value)
    })
}
fn integer(value: &str) -> io::Result<u64> {
    if value.is_empty() || !value.bytes().all(|c| c.is_ascii_digit()) {
        return Err(invalid("worker-dev numeric option needs ASCII digits"));
    }
    value
        .parse()
        .map_err(|_| invalid("worker-dev numeric option exceeds its range"))
}
impl Options {
    pub fn parse(args: &[String], default_root: &Path) -> io::Result<Self> {
        if args.first().is_none_or(|s| s != "worker-dev") {
            return Err(invalid("expected worker-dev"));
        }
        let mut root = default_root.to_owned();
        let (mut service, mut state, mut vars) = (None, None, None);
        let mut runtime_archive = None;
        let mut host = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let mut port = 8787;
        let (mut watch, mut no_download, mut prepare_only) = (true, false, false);
        let mut duration_ms = None;
        let mut seen = BTreeSet::new();
        let mut at = 1;
        while at < args.len() {
            let flag = args[at].as_str();
            if !seen.insert(flag) {
                return Err(invalid("duplicate worker-dev option"));
            }
            match flag {
                "--no-watch" => {
                    watch = false;
                    at += 1;
                    continue;
                }
                "--no-download" => {
                    no_download = true;
                    at += 1;
                    continue;
                }
                "--prepare-only" => {
                    prepare_only = true;
                    at += 1;
                    continue;
                }
                _ => {}
            }
            if !matches!(
                flag,
                "--root"
                    | "--service"
                    | "--state"
                    | "--port"
                    | "--host"
                    | "--vars"
                    | "--duration-ms"
                    | "--runtime-archive"
            ) {
                return Err(invalid("unknown worker-dev option"));
            }
            let value = args
                .get(at + 1)
                .filter(|s| !s.is_empty() && !s.starts_with('-'))
                .ok_or_else(|| invalid("worker-dev option requires a value"))?;
            match flag {
                "--root" => root = path(value)?,
                "--state" => state = Some(path(value)?),
                "--vars" => vars = Some(path(value)?),
                "--runtime-archive" => runtime_archive = Some(path(value)?),
                "--service" => {
                    if !matches!(value.as_str(), "directory" | "sync" | "guestbook") {
                        return Err(invalid(
                            "worker-dev service must be directory, sync or guestbook",
                        ));
                    }
                    service = Some(value.clone())
                }
                "--port" => {
                    port = u16::try_from(integer(value)?)
                        .map_err(|_| invalid("worker-dev port must be 0..65535"))?
                }
                "--host" => {
                    let text = value
                        .strip_prefix('[')
                        .and_then(|s| s.strip_suffix(']'))
                        .unwrap_or(value);
                    host = text
                        .parse()
                        .map_err(|_| invalid("worker-dev host must be a literal loopback IP"))?;
                    if !host.is_loopback() {
                        return Err(invalid("worker-dev refuses non-loopback listeners"));
                    }
                }
                "--duration-ms" => {
                    let duration = integer(value)?;
                    if !(1..=86_400_000).contains(&duration) {
                        return Err(invalid(
                            "worker-dev duration must be 1..86400000 milliseconds",
                        ));
                    }
                    duration_ms = Some(duration)
                }
                _ => unreachable!(),
            }
            at += 2;
        }
        let root = crate::canonical_root(root)?;
        crate::deck_assets::direct(&root)?;
        Ok(Self {
            root,
            service: service.ok_or_else(|| invalid("--service is required"))?,
            state: state.ok_or_else(|| {
                invalid("--state is required; no production profile is discovered")
            })?,
            host,
            port,
            watch,
            no_download,
            prepare_only,
            duration_ms,
            vars,
            runtime_archive,
        })
    }
}
