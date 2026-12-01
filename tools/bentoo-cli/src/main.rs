// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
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
        println!("bentoo serve [--root PATH] [--host IP] [--port PORT]\n\nServe the eight local application builds. Defaults: loopback 127.0.0.1:4174.\nUse port 0 to choose an available port. No Node.js environment is needed.");
        return Ok(());
    }
    if matches!(args[0].as_str(), "--version" | "-V") {
        println!("bentoo {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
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

fn default_root() -> io::Result<PathBuf> {
    let cwd = env::current_dir()?;
    if cwd.join("home/local-preview/index.html").is_file() {
        return Ok(cwd);
    }
    Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}
