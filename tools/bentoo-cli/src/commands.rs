// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use crate::{browser, deps, frontend, i18n, pack, runtime};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub fn handles(command: &str) -> bool {
    matches!(
        command,
        "build"
            | "runtime"
            | "i18n"
            | "typecheck"
            | "tools"
            | "check"
            | "browser-check"
            | "convert"
            | "release-history"
            | "online-check"
            | "export"
    )
}
struct Options {
    root: PathBuf,
    app: Option<String>,
    check: bool,
    browser: bool,
    output: Option<PathBuf>,
    warn: bool,
    base: Option<String>,
}
fn parse(args: &[String]) -> io::Result<Options> {
    let mut root = crate::default_root()?;
    let mut app = None;
    let mut all = false;
    let mut check = false;
    let mut browser = false;
    let mut output = None;
    let mut warn = false;
    let mut base = None;
    let mut at = 1;
    while at < args.len() {
        match args[at].as_str() {
            "--base-url" if args[0] == "online-check" => {
                base = Some(
                    args.get(at + 1)
                        .filter(|s| !s.starts_with("--"))
                        .ok_or_else(|| {
                            io::Error::new(io::ErrorKind::InvalidInput, "--base-url needs a URL")
                        })?
                        .clone(),
                );
                at += 2;
            }
            "--out" if matches!(args[0].as_str(), "convert" | "export") => {
                output = Some(PathBuf::from(
                    args.get(at + 1)
                        .filter(|s| !s.starts_with("--"))
                        .ok_or_else(|| {
                            io::Error::new(io::ErrorKind::InvalidInput, "--out needs a path")
                        })?,
                ));
                at += 2;
            }
            "--warn" if args[0] == "release-history" => {
                warn = true;
                at += 1;
            }
            "--root" | "--app" => {
                let value = args
                    .get(at + 1)
                    .filter(|s| !s.starts_with("--"))
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "option needs a value")
                    })?;
                if args[at] == "--root" {
                    root = PathBuf::from(value);
                } else {
                    if app.is_some() || !runtime::APPS.contains(&value.as_str()) {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "--app must name exactly one of the eight applications",
                        ));
                    }
                    app = Some(value.clone());
                }
                at += 2;
            }
            "--all" => {
                all = true;
                at += 1;
            }
            "--single" if args[0] == "build" => {
                at += 1;
            }
            "--check" if matches!(args[0].as_str(), "runtime" | "i18n") => {
                check = true;
                at += 1;
            }
            "--browser" if args[0] == "check" => {
                browser = true;
                at += 1;
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("unknown {} option {}", args[0], args[at]),
                ))
            }
        }
    }
    if all && app.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "choose --all or --app",
        ));
    }
    Ok(Options {
        root: crate::canonical_root(root)?,
        app,
        check,
        browser,
        output,
        warn,
        base,
    })
}
pub fn run(args: Vec<String>) -> io::Result<()> {
    let options = parse(&args)?;
    let root = &options.root;
    let app = options.app.as_deref();
    let apps: Vec<String> = app.map_or_else(
        || runtime::APPS.iter().map(|s| s.to_string()).collect(),
        |s| vec![s.into()],
    );
    match args[0].as_str() {
        "export" => crate::deploy::export(
            root,
            &options
                .output
                .map(|p| root.join(p))
                .unwrap_or_else(|| root.join("deploy/static/public")),
        )?,
        "online-check" => browser::check_online(
            root,
            &apps,
            options.base.as_deref().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "online-check needs --base-url")
            })?,
        )?,
        "release-history" => crate::history::check(root, options.warn)?,
        "convert" => {
            let tools = deps::prepare(root)?;
            crate::convert::build(
                root,
                &tools.esbuild,
                &options
                    .output
                    .map(|p| root.join(p))
                    .unwrap_or_else(|| root.join("tools/bentoo-cli/.cache/convert")),
            )?;
        }
        "runtime" => {
            print_runtimes(if options.check {
                runtime::check(root, app)?
            } else {
                runtime::build(root, app)?
            });
        }
        "i18n" => {
            print_locales(i18n::generate(root, app, options.check)?);
        }
        "browser-check" => browser::check(root, &apps)?,
        "tools" => {
            let _ = deps::prepare(root)?;
        }
        "typecheck" => {
            let tools = deps::prepare(root)?;
            for app in apps {
                crate::typecheck(root, &app, &tools)?;
            }
        }
        "build" => {
            let tools = deps::prepare(root)?;
            print_runtimes(runtime::build(root, app)?);
            print_locales(i18n::generate(root, app, false)?);
            for app in apps {
                crate::typecheck(root, &app, &tools)?;
                let built = frontend::build_frontend(
                    root,
                    &app,
                    &tools.esbuild,
                    Some(&tools.modules),
                    false,
                )?;
                isolation(root, &app, &built.javascript)?;
                let html = pack::pack_html(root, &app, &built.html).map_err(io::Error::other)?;
                let output = root.join(&app).join("dist-single");
                fs::create_dir_all(&output)?;
                let legacy = format!("Bento_{}.bento.html", app[..1].to_uppercase() + &app[1..]);
                atomic_write(&output.join(&legacy), html.as_bytes())?;
                let branded = output.join(format!("bentoo_{app}.bento.html"));
                atomic_write(&branded, html.as_bytes())?;
                let hashes = json!({"format":1,"builder":"bentoo native Rust CLI","app":app,"html_sha256":hash(html.as_bytes()),"javascript_sha256":hash(built.javascript.as_bytes()),"css_sha256":hash(built.css.as_bytes()),"source_inputs":built.inputs.iter().map(|p|p.to_string_lossy().replace('\\',"/")).collect::<Vec<_>>()});
                atomic_write(
                    &output.join("native-build.json"),
                    &serde_json::to_vec_pretty(&hashes)?,
                )?;
                println!(
                    "bentoo/{app}: fresh native single-file build {} ({} bytes)",
                    branded.display(),
                    html.len()
                );
            }
            if app.is_none() {
                crate::convert::build(
                    root,
                    &tools.esbuild,
                    &root.join("tools/bentoo-cli/.cache/convert"),
                )?;
            }
        }
        "check" => {
            print_runtimes(runtime::check(root, app)?);
            print_locales(i18n::generate(root, app, true)?);
            let tools = deps::prepare(root)?;
            for app in &apps {
                crate::typecheck(root, app, &tools)?;
                let html = fs::read_to_string(
                    root.join(format!("{app}/dist-single/bentoo_{app}.bento.html")),
                )?;
                let js = pack::runtime_javascript(&html).map_err(io::Error::other)?;
                isolation(root, app, &js)?;
                println!("bentoo/{app}: native shell/splice and packaged module isolation passed");
            }
            if options.browser {
                browser::check(root, &apps)?;
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let staged = path.with_extension(format!("native-{}.tmp", std::process::id()));
    fs::write(&staged, bytes)?;
    fs::rename(staged, path)
}
fn print_runtimes(reports: Vec<runtime::RuntimeReport>) {
    for r in reports {
        println!(
            "bentoo/{}/runtime: {} independent WASM bytes, binary {}, sources {}",
            r.app, r.bytes, r.wasm_sha256, r.source_sha256
        );
    }
}
fn print_locales(reports: Vec<i18n::I18nReport>) {
    for r in reports {
        println!(
            "bentoo/{}/i18n: {} keys, {} locales, {}",
            r.app,
            r.keys,
            r.locales,
            if r.changed { "generated" } else { "current" }
        );
    }
}
fn isolation(root: &Path, app: &str, javascript: &str) -> io::Result<()> {
    for candidate in runtime::APPS {
        let source =
            fs::read_to_string(root.join(candidate).join("src/runtime-bytes.generated.ts"))?;
        let payload = source
            .split_once("export const WASM_BASE64 = '")
            .and_then(|(_, s)| s.split_once('\''))
            .map(|(s, _)| s)
            .ok_or_else(|| io::Error::other("missing app WASM payload"))?;
        let count = javascript.matches(payload).count();
        let expected = usize::from(candidate == app);
        if count != expected {
            return Err(io::Error::other(format!(
                "bentoo/{app} contains {count} {candidate} payloads; expected {expected}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arguments_never_silently_skip_invalid_or_conflicting_options() {
        for args in [
            vec!["build", "--app", "unknown"],
            vec!["build", "--all", "--app", "type"],
            vec!["build", "--root"],
            vec!["build", "--node"],
            vec!["tools", "--browser"],
            vec!["check", "--check"],
            vec!["runtime", "--app", "dash", "--app", "mail"],
        ] {
            assert!(parse(&args.into_iter().map(str::to_string).collect::<Vec<_>>()).is_err());
        }
        let valid = parse(&[
            "build".into(),
            "--app".into(),
            "type".into(),
            "--single".into(),
        ])
        .unwrap();
        assert_eq!(valid.app.as_deref(), Some("type"));
    }
}
