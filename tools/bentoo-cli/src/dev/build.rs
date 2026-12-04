// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeMap, path::PathBuf, sync::atomic::Ordering};

pub(super) struct Builder {
    executable: PathBuf,
    executable_sha256: String,
    held: crate::native_file_ops::HeldFile,
}
impl Builder {
    pub fn new(root: &Path) -> io::Result<Self> {
        if crate::recipe_hash::fingerprint(&root.join("tools/bentoo-cli"))?
            != env!("BENTOO_COMPILED_RECIPE")
        {
            return Err(invalid(
                "native dev source differs from this executable; rebuild bentoo",
            ));
        }
        let executable = std::env::current_exe()?.canonicalize()?;
        let (held, _) = crate::native_file_ops::file_identity(&executable)?;
        let bytes = crate::home_web_serve::read_verified_file(&executable, 256 << 20)?
            .ok_or_else(|| invalid("native dev executable disappeared"))?;
        held.check()?;
        Ok(Self {
            executable,
            executable_sha256: hash(bytes),
            held,
        })
    }
    fn verify(&self) -> io::Result<()> {
        self.held.check()?;
        let bytes = crate::home_web_serve::read_verified_file(&self.executable, 256 << 20)?
            .ok_or_else(|| invalid("native dev executable disappeared"))?;
        if hash(bytes) != self.executable_sha256 {
            return Err(invalid("native dev executable bytes changed"));
        }
        self.held.check()
    }
    pub fn build(&self, options: &options::Options, cancel: &AtomicBool) -> io::Result<String> {
        self.verify()?;
        let output = output_preflight(&options.root, &options.app)?;
        let stage = crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize()?)?;
        let args = vec![
            "build".into(),
            "--app".into(),
            options.app.clone(),
            "--root".into(),
            options.root.display().to_string(),
        ];
        let outcome = crate::check_runner::test_child(
            &self.executable,
            &args,
            &options.root,
            &BTreeMap::new(),
            &stage.path.join("build.log"),
            45 * 60 * 1000,
            cancel,
        )?;
        self.verify()?;
        output.check()?;
        if cancel.load(Ordering::Acquire) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "native development build cancelled",
            ));
        }
        if outcome.status != crate::check_runner::Status::Passed || outcome.code != Some(0) {
            return Err(invalid(format!(
                "native {} build failed ({:?}, exit {:?})\n{}\n{}",
                options.app,
                outcome.status,
                outcome.code,
                tail(&outcome.stdout),
                tail(&outcome.stderr)
            )));
        }
        validate_output(&output, &options.app)?;
        let path = options.root.join(format!(
            "{}/dist-single/bentoo_{}.bento.html",
            options.app, options.app
        ));
        let bytes = crate::home_web_serve::read_verified_file(&path, 64 << 20)?
            .ok_or_else(|| invalid("successful native build produced no application HTML"))?;
        let html = String::from_utf8(bytes).map_err(invalid)?;
        let js = crate::pack::runtime_javascript(&html).map_err(invalid)?;
        let css = crate::pack::runtime_stylesheet(&html).map_err(invalid)?;
        crate::pack::gate_html(&html).map_err(invalid)?;
        crate::build_receipt::verify(&options.root, &options.app, &html, &js, &css)?;
        // Runtime Rust inputs are outside the frontend receipt's source tree.
        crate::runtime::check(&options.root, Some(&options.app))?;
        self.verify()?;
        output.check()?;
        Ok(html)
    }
}

/// Existing native builds write three fixed leaves through PID-temporary
/// files plus rename. Hold the output directory and reject static redirections
/// and pre-existing temporary names before that writer runs. This is not an
/// adversarial final-leaf race guarantee for the existing builder.
pub(super) fn output_preflight(
    root: &Path,
    app: &str,
) -> io::Result<crate::native_file_ops::HeldDirectory> {
    if !crate::runtime::APPS.contains(&app) {
        return Err(invalid("unknown native development output app"));
    }
    let directory = crate::artifact_output::ensure_directory(&root.join(app).join("dist-single"))?;
    validate_output(&directory, app)?;
    Ok(directory)
}
fn validate_output(directory: &crate::native_file_ops::HeldDirectory, app: &str) -> io::Result<()> {
    directory.check()?;
    for entry in std::fs::read_dir(directory.path())? {
        let name = entry?
            .file_name()
            .into_string()
            .map_err(|_| invalid("non-UTF8 native development output name"))?;
        let folded = name.to_ascii_lowercase();
        if folded.contains(".native-") && folded.ends_with(".tmp") {
            return Err(invalid("native development output has a pre-existing builder temporary file; retained without cleanup"));
        }
    }
    for name in [
        format!("Bento_{}.bento.html", app[..1].to_uppercase() + &app[1..]),
        format!("bentoo_{app}.bento.html"),
        "native-build.json".into(),
    ] {
        let path = directory.path().join(name);
        match std::fs::symlink_metadata(&path) {
            Ok(metadata) => {
                #[cfg(windows)]
                let reparse = {
                    use std::os::windows::fs::MetadataExt;
                    metadata.file_attributes() & 0x400 != 0
                };
                #[cfg(not(windows))]
                let reparse = false;
                if metadata.file_type().is_symlink() || reparse || !metadata.is_file() {
                    return Err(invalid(
                        "native development output leaf is a link/reparse point or nonregular file",
                    ));
                }
                if crate::native_file_ops::file_link_count(&path)? != 1 {
                    return Err(invalid(
                        "native development output leaf has a hard-link alias",
                    ));
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    directory.check()
}
fn tail(bytes: &[u8]) -> String {
    String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(8 * 1024)..]).into_owned()
}
