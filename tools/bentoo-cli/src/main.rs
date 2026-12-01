// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
mod browser;
mod commands;
mod convert;
mod deps;
mod frontend;
mod history;
mod i18n;
mod pack;
mod runtime;
mod serve;

use std::{env, io, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    match run(env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("bentoo: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> io::Result<()> {
    if args.is_empty() || matches!(args[0].as_str(), "help" | "--help" | "-h") {
        println!("bentoo build [--all | --app NAME] [--single]\nbentoo runtime [--all | --app NAME] [--check]\nbentoo i18n [--all | --app NAME] [--check]\nbentoo typecheck [--all | --app NAME]\nbentoo check [--all | --app NAME] [--browser]\nbentoo browser-check [--all | --app NAME]\nbentoo convert [--out DIRECTORY]\nbentoo release-history [--warn]\nbentoo tools\nbentoo serve [--host IP] [--port PORT]\n\nAll commands accept --root PATH. Builds and checks use native executables.\nServe defaults to loopback 127.0.0.1:4174; port 0 chooses an available port.\nNo Node.js/npm/Python environment is needed for these commands.");
        return Ok(());
    }
    if matches!(args[0].as_str(), "--version" | "-V") {
        println!("bentoo {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if commands::handles(&args[0]) {
        return commands::run(args);
    }
    if args[0] != "serve" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unknown command; use bentoo --help",
        ));
    }
    let mut root = default_root()?;
    let mut bind = "127.0.0.1".to_string();
    let mut port = 4174;
    let mut at = 1;
    while at < args.len() {
        if matches!(args[at].as_str(), "--help" | "-h") {
            return run(vec!["--help".into()]);
        }
        let value = args
            .get(at + 1)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "option needs a value"))?;
        match args[at].as_str() {
            "--root" => root = PathBuf::from(value),
            "--host" => bind.clone_from(value),
            "--port" => {
                port = value.parse().map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "port must be 0 or 1024 through 65535",
                    )
                })?
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "unknown serve option",
                ))
            }
        }
        at += 2;
    }
    serve::serve(&root, &bind, port)
}

fn typecheck(root: &std::path::Path, app: &str, native: &deps::NativeDeps) -> io::Result<()> {
    let config = root.join(format!("tools/bentoo-cli/.cache/{app}.tsconfig.json"));
    let settings = serde_json::json!({
        "extends": root.join(app).join("tsconfig.json"),
        "files": [root.join("tools/bentoo-cli/browser-assets.d.ts")],
        "compilerOptions": {
            "paths": {
                "reveal.js": [native.modules.join("@types/reveal.js/index.d.ts")],
                "*": [format!("{}/*", native.modules.display()).replace('\\', "/")]
            },
            "typeRoots": [native.modules.join("@types")],
            "types": []
        }
    });
    std::fs::write(&config, serde_json::to_vec_pretty(&settings)?)?;
    let status = std::process::Command::new(&native.typescript)
        .arg("--project")
        .arg(config)
        .arg("--noEmit")
        .current_dir(root)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "bentoo/{app} native semantic typecheck failed"
        )));
    }
    println!("bentoo/{app}: native semantic typecheck passed");
    Ok(())
}

fn default_root() -> io::Result<PathBuf> {
    let cwd = env::current_dir()?;
    if cwd.join("home/local-preview/index.html").is_file() {
        return Ok(cwd);
    }
    Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn canonical_root(path: PathBuf) -> io::Result<PathBuf> {
    let path = path.canonicalize()?;
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
            return Ok(PathBuf::from(format!(r"\\{unc}")));
        }
        if let Some(disk) = text.strip_prefix(r"\\?\") {
            return Ok(PathBuf::from(disk));
        }
    }
    Ok(path)
}
