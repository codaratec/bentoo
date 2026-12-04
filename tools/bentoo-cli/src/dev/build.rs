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
        Ok(html)
    }
}
fn tail(bytes: &[u8]) -> String {
    String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(8 * 1024)..]).into_owned()
}
