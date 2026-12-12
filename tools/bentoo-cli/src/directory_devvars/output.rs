// SPDX-License-Identifier: MIT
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
fn rollback(file: NewPrivateFile, original: io::Error) -> io::Error {
    match file.rollback() {
        Ok(()) => original,
        Err(cleanup) => invalid(format!(
            "directory devvars failed ({original}); owned secret rollback also failed ({cleanup})"
        )),
    }
}

pub(super) fn write_pair(
    options: &Options,
    files: &keys::Files,
    verify: impl Fn() -> io::Result<()>,
    mut before_create: impl FnMut(&Path) -> io::Result<()>,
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
        return Err(rollback(key, error));
    }
    if let Err(error) = before_create(&options.out).and_then(|_| verify()) {
        return Err(rollback(key, error));
    }
    let mut out = match NewPrivateFile::create(&options.out) {
        Ok(file) => file,
        Err(error) => {
            let collision = error.kind() == io::ErrorKind::AlreadyExists;
            let error = rollback(key, error);
            if collision && error.kind() == io::ErrorKind::AlreadyExists {
                return Ok(appeared(&options.out));
            }
            return Err(error);
        }
    };
    if let Err(error) = out.write_all(&files.vars).and_then(|_| verify()) {
        let error = rollback(out, error);
        return Err(rollback(key, error));
    }
    // Each file is individually synced. This is not a two-file transaction.
    if let Err(error) = out.commit() {
        return Err(rollback(key, error));
    }
    key.commit()?;
    Ok(Outcome {
        code: 0,
        message: format!(
            "wrote {} (test keys, local only) and the drill key {}",
            options.out.display(),
            options.key.display()
        ),
    })
}
