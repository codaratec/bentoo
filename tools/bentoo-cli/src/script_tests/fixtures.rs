// SPDX-License-Identifier: MIT
//! Exact original mutation generators and two reviewed import-only entry facades.
use super::*;
use std::io::Read;

const MAX_FIXTURE: u64 = 512 * 1024;
struct Fixture {
    rig: &'static str,
    path: &'static str,
    normalized_sha256: &'static str,
}
// Full original bodies reviewed at 1b9803f8. Updating a pin requires reviewing
// its complete source, rather than regenerating pins from a changed checkout.
const FIXTURES: &[Fixture] = &[
    Fixture {
        rig: "sync",
        path: "scripts/lib/sync-fixtures.ts",
        normalized_sha256: "1f6274a5e2080930c4d2467a65c219d27a550ca27b1c009f4f7bac60bb7d2912",
    },
    Fixture {
        rig: "sync-spaces",
        path: "scripts/lib/sync-fixtures-spaces.ts",
        normalized_sha256: "e883d24d9c5bcdf372a3340987e7616d6fa07aa7c9b0bdb4307e1e47038abc63",
    },
    Fixture {
        rig: "sync-type",
        path: "scripts/lib/sync-fixtures-type.ts",
        normalized_sha256: "a7e52c254a543ba4f230f8cd3ca85f52fbfe5b346b7e3580f3f719813daa5e85",
    },
];
// These original entry modules re-export their app's frozen shape binding.
// Preserve those exports and all original statements: an import-only facade
// merely supplies the no-exports bundle boundary required by the worker.
const ENTRY_FACADES: &[(Fixture, &str)] = &[
    (
        Fixture {
            rig: "sync-spaces",
            path: "scripts/test-sync-spaces.ts",
            normalized_sha256: "9b48be0eda83fa416ed8b7913703ae7458ac0d669c1dc71305af876d5b414651",
        },
        "import './test-sync-spaces.ts';\n",
    ),
    (
        Fixture {
            rig: "sync-type",
            path: "scripts/test-sync-type.ts",
            normalized_sha256: "3236948d95dc9d6c6205926ece3e43840eeb02d17f10b04a2c4ae624731cb880",
        },
        "import './test-sync-type.ts';\n",
    ),
];
pub(super) fn evidence(rig: &str) -> Vec<Value> {
    FIXTURES
        .iter()
        .filter(|fixture| fixture.rig == rig)
        .map(|fixture| json!({"source":fixture.path,"normalized_sha256":fixture.normalized_sha256}))
        .collect()
}
pub(super) fn facade_evidence(rig: &str) -> Option<Value> {
    ENTRY_FACADES
        .iter()
        .find(|(entry, _)| entry.rig == rig)
        .map(|(entry, body)| {
            json!({"source":entry.path,"normalized_sha256":entry.normalized_sha256,"facade_sha256":format!("{:x}",Sha256::digest(body.as_bytes()))})
        })
}
pub(super) fn entry_facade(
    rig: &str,
    source: &str,
    stage: &Path,
    allowed: &mut BTreeMap<std::path::PathBuf, String>,
) -> io::Result<Option<std::path::PathBuf>> {
    let Some((entry, body)) = ENTRY_FACADES.iter().find(|(entry, _)| entry.rig == rig) else {
        return Ok(None);
    };
    validate(entry, source.as_bytes())?;
    let path = stage.join(format!("scripts/native-facade-{rig}.ts"));
    fs::write(&path, body)?;
    allowed.insert(
        path.canonicalize()?,
        format!("{:x}", Sha256::digest(body.as_bytes())),
    );
    Ok(Some(path))
}
fn validate(fixture: &Fixture, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() as u64 > MAX_FIXTURE {
        return Err(invalid("original source fixture exceeds its byte budget"));
    }
    let source = std::str::from_utf8(bytes).map_err(invalid)?;
    let normalized = source.replace("\r\n", "\n");
    if format!("{:x}", Sha256::digest(normalized.as_bytes())) != fixture.normalized_sha256 {
        return Err(invalid(format!(
            "original source fixture changed; review before updating its fixed pin: {}",
            fixture.path
        )));
    }
    Ok(())
}
pub(super) fn stage(
    root: &Path,
    stage: &Path,
    selected: &[SourceRig],
    copied: &mut BTreeMap<std::path::PathBuf, String>,
) -> io::Result<()> {
    for fixture in FIXTURES
        .iter()
        .filter(|fixture| selected.iter().any(|rig| rig.name == fixture.rig))
    {
        let source = root.join(fixture.path);
        let metadata = fs::symlink_metadata(&source)?;
        if metadata.file_type().is_symlink()
            || !metadata.is_file()
            || metadata.len() > MAX_FIXTURE
            || !source.canonicalize()?.starts_with(root.canonicalize()?)
        {
            return Err(invalid(format!(
                "source fixture is not a bounded owned regular file: {}",
                fixture.path
            )));
        }
        let mut bytes = Vec::new();
        fs::File::open(&source)?
            .take(MAX_FIXTURE + 1)
            .read_to_end(&mut bytes)?;
        validate(fixture, &bytes)?;
        let target = stage.join(fixture.path);
        fs::create_dir_all(
            target
                .parent()
                .ok_or_else(|| invalid("source fixture parent"))?,
        )?;
        fs::write(&target, &bytes)?;
        // The ordinary source input allowlist and final root-byte recheck also
        // cover this exact copied helper; the JavaScript worker gains no I/O.
        copied.insert(source, format!("{:x}", Sha256::digest(&bytes)));
    }
    Ok(())
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod tests;
