// SPDX-License-Identifier: AGPL-3.0-only
// Port of server/directory/logkeys.mjs; see server/directory/LICENSE.
//! Explicit offline log/VRF key generation. No existing key discovery or network.
mod keys;
mod sources;
#[cfg(test)]
mod tests;

use std::{
    io,
    path::{Path, PathBuf},
};

const DEFAULT_NAME: &str = "id.bento.page/roster-log/v1";
const USAGE: &str = "usage: directory-logkeys keygen --out <path> [--name <log origin>]";
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
pub fn handles(command: &str) -> bool {
    command == "directory-logkeys"
}

pub struct Options {
    pub out: PathBuf,
    pub name: String,
}
pub struct Outcome {
    pub code: u8,
    pub message: String,
}
fn usage() -> Outcome {
    Outcome {
        code: 2,
        message: USAGE.into(),
    }
}
fn options(argv: &[String]) -> std::result::Result<Options, Outcome> {
    let out_at = argv.iter().position(|s| s == "--out");
    let out = out_at
        .and_then(|n| argv.get(n + 1))
        .filter(|s| !s.is_empty() && !s.starts_with("--"));
    if argv.first().is_none_or(|s| s != "keygen") {
        return Err(usage());
    }
    let out = out.ok_or_else(usage)?;
    // The original looks up the first occurrence, including overlapping option
    // values and a final --name selecting its default. Preserve those warts.
    let mut covered = vec![false; argv.len()];
    covered[0] = true;
    for (at, arg) in argv.iter().enumerate().skip(1) {
        if matches!(arg.as_str(), "--out" | "--name") {
            covered[at] = true;
            if at + 1 < argv.len() {
                covered[at + 1] = true;
            }
        }
    }
    if covered.iter().any(|v| !*v) {
        return Err(usage());
    }
    let name = argv
        .iter()
        .position(|s| s == "--name")
        .filter(|n| *n > 0)
        .and_then(|n| argv.get(n + 1))
        .map_or(DEFAULT_NAME, |s| s.as_str())
        .to_owned();
    // vkeyOf itself does not validate parseVkey's ASCII-name grammar. Unicode,
    // spaces, plus signs and the empty name therefore remain original values.
    if name.len() > 1024 || name.chars().any(char::is_control) {
        return Err(Outcome {
            code: 2,
            message:
                "directory-logkeys refuses control characters or public names above 1024 UTF8 bytes"
                    .into(),
        });
    }
    Ok(Options {
        out: PathBuf::from(out),
        name,
    })
}
fn rollback(file: crate::private_file::NewPrivateFile, path: &Path, error: io::Error) -> io::Error {
    match file.rollback(){Ok(())=>error,Err(cleanup)=>invalid(format!("logkeys write failed ({error}); exact owned secret cleanup also failed at {} ({cleanup}); inspect this retained file",path.display()))}
}
fn generate_with(
    root: &Path,
    options: &Options,
    mut before_finish: impl FnMut() -> io::Result<()>,
) -> io::Result<Outcome> {
    let snapshot = sources::capture(root)?;
    let material = keys::Material::fresh()?;
    let generated = material.output(&options.name)?;
    snapshot.verify()?;
    // Mint before checking existence, exactly as the original main does.
    // CREATE_NEW never reads, adopts, follows or overwrites an existing object.
    let mut file = match crate::private_file::NewPrivateFile::create(&options.out) {
        Ok(file) => file,
        Err(_) => {
            return Ok(Outcome {
                code: 1,
                message: format!(
                    "refused: {} exists or cannot be created",
                    options.out.display()
                ),
            })
        }
    };
    if let Err(error) = file
        .write_all(&generated.secrets)
        .and_then(|_| before_finish())
        .and_then(|_| snapshot.verify())
        .and_then(|_| file.finish())
        .and_then(|_| snapshot.verify())
    {
        return Err(rollback(file, &options.out, error));
    }
    drop(file);
    Ok(Outcome {
        code: 0,
        message: format!(
            "wrote the two private keys to {} (keep it offline)\nlog vkey: {}\nVRF public key: {}",
            options.out.display(),
            generated.vkey,
            generated.vrf_public
        ),
    })
}
pub fn generate(root: &Path, options: &Options) -> io::Result<Outcome> {
    if options.name.len() > 1024 || options.name.chars().any(char::is_control) {
        return Err(invalid(
            "log public name outside the reviewed bounded/control-free admission",
        ));
    }
    generate_with(root, options, || Ok(()))
}
/// Arguments follow directory-logkeys. Preserve original 0/1/2 process results.
pub fn run(args: &[String], root: &Path) -> io::Result<u8> {
    let mut selected = root.to_owned();
    let mut rest = Vec::new();
    let mut at = 0;
    let mut root_seen = false;
    while at < args.len() {
        if args[at] == "--root" {
            if root_seen {
                println!("{USAGE}");
                return Ok(2);
            }
            root_seen = true;
            at += 1;
            let Some(value) = args
                .get(at)
                .filter(|v| !v.is_empty() && !v.starts_with("--"))
            else {
                println!("{USAGE}");
                return Ok(2);
            };
            selected = PathBuf::from(value);
        } else {
            rest.push(args[at].clone())
        }
        at += 1;
    }
    let result = match options(&rest) {
        Ok(options) => {
            let selected = crate::canonical_root(selected)?;
            crate::guestbook::check_recipe(&selected)?;
            generate(&selected, &options)?
        }
        Err(outcome) => outcome,
    };
    println!("{}", result.message);
    Ok(result.code)
}
