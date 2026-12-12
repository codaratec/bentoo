// SPDX-License-Identifier: MIT
//! Separate, fixed workerd profile: three regular USTAR files, never npm hooks.
//! This does not change deps.rs's browser-source 96 MiB member limit.
use super::*;
#[cfg(unix)]
use std::fs;
use std::{
    collections::BTreeSet,
    fs::OpenOptions,
    io::{Cursor, Write},
};

pub(super) fn inspect(
    bytes: &[u8],
    profile: &Profile,
    destination: Option<&Path>,
) -> io::Result<BTreeMap<String, Member>> {
    sri(bytes, profile)?;
    if profile.unpacked_size > TOTAL_LIMIT {
        return Err(invalid(
            "workerd expanded package exceeds its independent profile",
        ));
    }
    let expanded_limit = profile
        .unpacked_size
        .checked_add(64 * 1024)
        .ok_or_else(|| invalid("workerd expanded byte overflow"))?;
    // Finish decompression to authenticate CRC and reject a second gzip member
    // or a compressed tail. Tar metadata/padding itself is bounded as well.
    let mut decoder = flate2::bufread::GzDecoder::new(bytes);
    let mut expanded = vec![];
    decoder
        .by_ref()
        .take(expanded_limit + 1)
        .read_to_end(&mut expanded)?;
    if expanded.len() as u64 > expanded_limit || !decoder.into_inner().is_empty() {
        return Err(invalid(
            "workerd gzip member/tail or expanded metadata exceeds its profile",
        ));
    }
    let expected = BTreeSet::from([
        "package.json".to_string(),
        "README.md".to_string(),
        profile.executable.clone(),
    ]);
    let mut archive = tar::Archive::new(Cursor::new(expanded.as_slice()));
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    for entry in archive.entries()?.raw(true) {
        let entry = entry?;
        if files.len() >= 3 || !matches!(entry.header().entry_type().as_byte(), 0 | b'0') {
            return Err(invalid("workerd archive admits exactly three regular files; no links/directories/PAX/GNU metadata"));
        }
        let name = std::str::from_utf8(&entry.path_bytes())
            .map_err(|_| invalid("workerd archive member path is not UTF8"))?
            .strip_prefix("package/")
            .ok_or_else(|| invalid("workerd archive lacks its exact package/ root"))?
            .to_string();
        if !expected.contains(&name) || files.contains_key(&name) {
            return Err(invalid(
                "workerd archive contains an unknown/duplicate/aliased member path",
            ));
        }
        let length = entry.size();
        total = total
            .checked_add(length)
            .ok_or_else(|| invalid("workerd archive byte overflow"))?;
        if length > FILE_LIMIT
            || total > profile.unpacked_size
            || (name != profile.executable && length > 64 * 1024)
        {
            return Err(invalid(
                "workerd archive member exceeds the fixed native/metadata profile",
            ));
        }
        let start = usize::try_from(entry.raw_file_position()).map_err(invalid)?;
        let end = start
            .checked_add(usize::try_from(length).map_err(invalid)?)
            .ok_or_else(|| invalid("workerd archive offset overflow"))?;
        let content = expanded
            .get(start..end)
            .ok_or_else(|| invalid("workerd archive member is truncated"))?;
        let mode = entry.header().mode()?;
        if mode & 0o7000 != 0 {
            return Err(invalid(
                "workerd archive special permission bits are not admitted",
            ));
        }
        if name == profile.executable {
            native_image(content, profile)?
        }
        if name == "package.json" {
            package(content, profile)?
        }
        let installed_mode = if cfg!(unix) {
            Some(if name == profile.executable {
                0o755
            } else {
                0o644
            })
        } else {
            None
        };
        if let Some(destination) = destination {
            let path = destination.join(&name);
            let parent = crate::artifact_output::ensure_directory(path.parent().unwrap())?;
            parent.check()?;
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(installed_mode.unwrap());
            }
            let mut file = options.open(&path)?;
            file.write_all(content)?;
            file.sync_all()?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(fs::Permissions::from_mode(installed_mode.unwrap()))?;
            }
            parent.check()?;
        }
        files.insert(
            name,
            Member {
                bytes: length,
                sha256: hash(content),
                archive_mode: mode,
                installed_mode,
            },
        );
    }
    let position = archive.into_inner().position() as usize;
    if files.keys().cloned().collect::<BTreeSet<_>>() != expected
        || total != profile.unpacked_size
        || expanded
            .get(position..)
            .is_none_or(|tail| tail.iter().any(|b| *b != 0))
    {
        return Err(invalid("workerd archive member set/expanded size/trailing tar bytes differ from its fixed profile"));
    }
    Ok(files)
}
fn package(bytes: &[u8], profile: &Profile) -> io::Result<()> {
    let package: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|_| invalid("workerd package metadata is not JSON"))?;
    if package["name"] != profile.name
        || package["version"] != VERSION
        || package["os"] != serde_json::json!([profile.os])
        || package["cpu"] != serde_json::json!([profile.cpu])
        || package["license"] != "Apache-2.0"
    {
        return Err(invalid(
            "workerd package identity/platform/license differs from its profile",
        ));
    }
    for field in ["scripts", "dependencies", "optionalDependencies"] {
        if package
            .get(field)
            .is_some_and(|v| !v.as_object().is_some_and(|m| m.is_empty()))
        {
            return Err(invalid(
                "native workerd platform package cannot require scripts or dependency resolution",
            ));
        }
    }
    if package.get("bin").is_some() || package["hasInstallScript"] == true {
        return Err(invalid(
            "native workerd platform package cannot install a wrapper or hook",
        ));
    }
    Ok(())
}
pub(super) fn native_image(bytes: &[u8], profile: &Profile) -> io::Result<()> {
    let word = |at: usize| {
        bytes
            .get(at..at + 2)
            .map(|v| u16::from_le_bytes(v.try_into().unwrap()))
    };
    let okay = match profile.platform.as_str() {
        "windows-x86_64" => {
            if bytes.len() < 64 || !bytes.starts_with(b"MZ") {
                false
            } else {
                let at = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
                bytes.get(at..at + 4) == Some(b"PE\0\0")
                    && word(at + 4) == Some(0x8664)
                    && word(at + 24) == Some(0x20b)
            }
        }
        "linux-x86_64" | "linux-aarch64" => {
            bytes.len() >= 64
                && bytes.starts_with(b"\x7fELF\x02\x01")
                && word(18)
                    == Some(if profile.platform == "linux-x86_64" {
                        62
                    } else {
                        183
                    })
        }
        _ => false,
    };
    if !okay {
        return Err(invalid("workerd platform package is not its declared native PE/ELF image; no script wrapper is admitted"));
    }
    Ok(())
}
