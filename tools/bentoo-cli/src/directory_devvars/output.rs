// SPDX-License-Identifier: AGPL-3.0-only
// Original devvars write/refusal contract: server/directory/lever.mjs.
// See server/directory/LICENSE.
use super::*;
use crate::private_file::NewPrivateFile;
use std::fs;

fn exists(path: &Path) -> io::Result<bool> {
    // Never open/read an existing key; dangling links also count as taken.
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
fn appeared(path: &Path) -> Outcome {
    refusal(format!(
        "devvars refuses to write over {}: it appeared while devvars ran",
        path.display()
    ))
}
fn rollback(file: NewPrivateFile, path: &Path, original: io::Error) -> io::Error {
    match file.rollback() {
        Ok(()) => original,
        Err(cleanup) => invalid(format!(
            "directory devvars failed ({original}); owned secret rollback also failed for {} ({cleanup}); inspect this retained path",
            path.display()
        )),
    }
}

pub(super) fn write_pair(
    options: &Options,
    files: &keys::Files,
    verify: impl Fn() -> io::Result<()>,
    before_create: impl FnMut(&Path) -> io::Result<()>,
) -> io::Result<Outcome> {
    write_pair_with_finish(options, files, verify, before_create, |_, file| {
        file.finish()
    })
}

fn write_pair_with_finish(
    options: &Options,
    files: &keys::Files,
    verify: impl Fn() -> io::Result<()>,
    mut before_create: impl FnMut(&Path) -> io::Result<()>,
    mut finish: impl FnMut(&Path, &NewPrivateFile) -> io::Result<()>,
) -> io::Result<Outcome> {
    let mut taken = vec![];
    for path in [&options.key, &options.out] {
        if exists(path)? {
            taken.push(path.display().to_string());
        }
    }
    if !taken.is_empty() {
        return Ok(refusal(format!(
            "devvars refuses to write over {}: remove it, or choose another path",
            taken.join(" and ")
        )));
    }
    verify()?;
    before_create(&options.key)?;
    let mut key = match NewPrivateFile::create(&options.key) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            return Ok(appeared(&options.key))
        }
        Err(error) => return Err(error),
    };
    if let Err(error) = key.write_all(&files.key) {
        return Err(rollback(key, &options.key, error));
    }
    if let Err(error) = before_create(&options.out).and_then(|_| verify()) {
        return Err(rollback(key, &options.key, error));
    }
    let mut out = match NewPrivateFile::create(&options.out) {
        Ok(file) => file,
        Err(error) => {
            let collision = error.kind() == io::ErrorKind::AlreadyExists;
            let error = rollback(key, &options.key, error);
            if collision && error.kind() == io::ErrorKind::AlreadyExists {
                return Ok(appeared(&options.out));
            }
            return Err(error);
        }
    };
    if let Err(error) = out.write_all(&files.vars).and_then(|_| verify()) {
        let error = rollback(out, &options.out, error);
        return Err(rollback(key, &options.key, error));
    }
    // Keep BOTH exact-object rollback owners until both flushes/checks succeed.
    // Each file is individually synced. This is not a two-file transaction.
    if let Err(error) = finish(&options.out, &out)
        .and_then(|_| finish(&options.key, &key))
        .and_then(|_| verify())
    {
        let error = rollback(out, &options.out, error);
        return Err(rollback(key, &options.key, error));
    }
    drop(out);
    drop(key);
    Ok(Outcome {
        code: 0,
        message: format!(
            "wrote {} (test keys, local only) and the drill key {}",
            options.out.display(),
            options.key.display()
        ),
    })
}

#[cfg(test)]
pub(super) fn write_pair_finish_fault(
    options: &Options,
    files: &keys::Files,
    failed_path: &Path,
) -> io::Result<Outcome> {
    write_pair_with_finish(
        options,
        files,
        || Ok(()),
        |_| Ok(()),
        |path, file| {
            if path == failed_path {
                Err(invalid("injected devvars finish failure"))
            } else {
                file.finish()
            }
        },
    )
}
