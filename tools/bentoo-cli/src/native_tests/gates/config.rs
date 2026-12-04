// SPDX-License-Identifier: MIT
//! Additional formatter/linter controls are explicit, not ambient overrides.
use super::*;
pub(super) struct Configuration {
    missing: Vec<PathBuf>,
    held: Vec<crate::native_file_ops::HeldDirectory>,
    clippy: bool,
    global: Option<Vec<PathBuf>>,
}
// rustfmt's dirs::home_dir/config_dir fallback is part of the actual command,
// including Windows known folders rather than the mutable APPDATA spelling.
#[cfg(windows)]
fn global_format_dirs() -> io::Result<Vec<PathBuf>> {
    use std::{
        ffi::{c_void, OsString},
        os::windows::ffi::OsStringExt,
    };
    #[repr(C)]
    struct Guid {
        a: u32,
        b: u16,
        c: u16,
        d: [u8; 8],
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetKnownFolderPath(
            id: *const Guid,
            flags: u32,
            token: *mut c_void,
            path: *mut *mut u16,
        ) -> i32;
    }
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoTaskMemFree(path: *mut c_void);
    }
    let mut paths = vec![];
    for (id, suffix) in [
        (
            Guid {
                a: 0x5e6c858f,
                b: 0x0e22,
                c: 0x4760,
                d: [0x9a, 0xfe, 0xea, 0x33, 0x17, 0xb6, 0x71, 0x73],
            },
            None,
        ),
        (
            Guid {
                a: 0x3eb685db,
                b: 0x65f9,
                c: 0x4cf6,
                d: [0xa0, 0x3a, 0xe3, 0xef, 0x65, 0x72, 0x9f, 0x3d],
            },
            Some("rustfmt"),
        ),
    ] {
        let mut pointer = std::ptr::null_mut();
        let status = unsafe { SHGetKnownFolderPath(&id, 0, std::ptr::null_mut(), &mut pointer) };
        if status != 0 || pointer.is_null() {
            unsafe { CoTaskMemFree(pointer.cast()) };
            return Err(invalid(
                "cannot bind rustfmt's actual Windows known folders",
            ));
        }
        let mut count = 0;
        while count < 32768 && unsafe { *pointer.add(count) } != 0 {
            count += 1;
        }
        if count == 32768 {
            unsafe { CoTaskMemFree(pointer.cast()) };
            return Err(invalid("oversized Windows known folder"));
        }
        let value = OsString::from_wide(unsafe { std::slice::from_raw_parts(pointer, count) });
        unsafe { CoTaskMemFree(pointer.cast()) };
        let mut path = PathBuf::from(value);
        if !path.is_absolute() {
            return Err(invalid("rustfmt known folder is not absolute"));
        }
        if let Some(suffix) = suffix {
            path.push(suffix);
        }
        paths.push(path);
    }
    Ok(paths)
}
#[cfg(not(windows))]
fn global_format_dirs() -> io::Result<Vec<PathBuf>> {
    // Refuse the unsupported passwd-database fallback rather than approximate
    // it. Normal Linux/macOS environments provide an absolute, nonempty HOME.
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| invalid("formatter gate requires an absolute HOME"))?;
    #[cfg(target_os = "macos")]
    let config = home.join("Library").join("Application Support");
    #[cfg(not(target_os = "macos"))]
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    Ok(vec![home, config.join("rustfmt")])
}
fn ambient(clippy: bool) -> io::Result<()> {
    if clippy {
        for (name, _) in std::env::vars_os() {
            let text = name.to_string_lossy();
            let key = if cfg!(windows) {
                text.to_ascii_uppercase()
            } else {
                text.into_owned()
            };
            if key.starts_with("CLIPPY_") {
                return Err(invalid(format!(
                    "unreviewed Clippy environment control {key}"
                )));
            }
        }
    }
    Ok(())
}
impl Configuration {
    pub(super) fn capture(root: &Path, fmt: bool, clippy: bool) -> io::Result<Self> {
        ambient(clippy)?;
        let root = host_path(root);
        let mut dirs = BTreeSet::new();
        for entry in [
            root.to_path_buf(),
            root.join("tools/bentoo-cli"),
            root.join("tools/bentoo-cli/src"),
            root.join("tools/bentoo-cli/tests"),
        ] {
            for ancestor in entry.ancestors() {
                dirs.insert(ancestor.to_path_buf());
            }
        }
        let global = fmt.then(global_format_dirs).transpose()?;
        if let Some(global) = &global {
            dirs.extend(global.iter().cloned());
        }
        let names = if fmt && clippy {
            vec![
                "rustfmt.toml",
                ".rustfmt.toml",
                "clippy.toml",
                ".clippy.toml",
            ]
        } else if fmt {
            vec!["rustfmt.toml", ".rustfmt.toml"]
        } else if clippy {
            vec!["clippy.toml", ".clippy.toml"]
        } else {
            vec![]
        };
        let mut missing = vec![];
        let mut held = vec![];
        let mut seen = BTreeSet::new();
        for dir in dirs {
            for name in &names {
                let path = dir.join(name);
                match fs::symlink_metadata(&path) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                    Ok(_) => {
                        return Err(invalid(format!(
                            "formatter/linter configuration needs an explicit native contract: {}",
                            path.display()
                        )))
                    }
                }
                missing.push(path);
            }
            let mut existing = dir.as_path();
            while !existing.exists() {
                existing = existing
                    .parent()
                    .ok_or_else(|| invalid("gate configuration path has no existing parent"))?;
            }
            let canonical = existing.canonicalize()?;
            if seen.insert(canonical.clone()) {
                held.push(crate::native_file_ops::hold_directory(&canonical)?);
            }
        }
        Ok(Self {
            missing,
            held,
            clippy,
            global,
        })
    }
    pub(super) fn verify(&self) -> io::Result<()> {
        ambient(self.clippy)?;
        if let Some(paths) = &self.global {
            if global_format_dirs()? != *paths {
                return Err(invalid("rustfmt global configuration directories changed"));
            }
        }
        for directory in &self.held {
            directory.check()?;
        }
        for path in &self.missing {
            match fs::symlink_metadata(path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
                Ok(_) => {
                    return Err(invalid(
                        "formatter/linter configuration changed during native gate",
                    ))
                }
            }
        }
        Ok(())
    }
    pub(super) fn proof(&self) -> Value {
        json!({"format":1,"missing_configuration_paths":self.missing,"clippy_environment":"no ambient CLIPPY_ controls admitted"})
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_formatter_overrides_and_late_configuration_do_not_bypass_a_gate() {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let root = stage.path.join("root");
        fs::create_dir_all(root.join("tools/bentoo-cli/src")).unwrap();
        let config = Configuration::capture(&root, true, true).unwrap();
        config.verify().unwrap();
        let path = root.join("tools/bentoo-cli/src/rustfmt.toml");
        fs::write(&path, "disable_all_formatting=true\n").unwrap();
        assert!(config.verify().is_err());
        assert!(Configuration::capture(&root, true, true).is_err());
    }
}
