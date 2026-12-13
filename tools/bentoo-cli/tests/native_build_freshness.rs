// SPDX-License-Identifier: MIT
//! Explicit serialized integration check over an owned, already built checkout.
//! No Node runner. All temporary source edits are checked before restoration.
//! The probed app is built first, with the executable under test: every receipt
//! covers the whole native tool cache, and a later job step can add to it.
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};
struct Edit {
    path: PathBuf,
    before: Vec<u8>,
    after: Vec<u8>,
    restored: bool,
}
impl Edit {
    fn new(path: PathBuf) -> io::Result<Self> {
        let before = fs::read(&path)?;
        let mut after = before.clone();
        after.extend_from_slice(b"\n// bentoo native freshness negative control\n");
        fs::write(&path, &after)?;
        Ok(Self {
            path,
            before,
            after,
            restored: false,
        })
    }
    fn restore(&mut self) -> io::Result<()> {
        if fs::read(&self.path)? != self.after {
            return Err(io::Error::other(
                "source changed externally; refusing to overwrite",
            ));
        }
        fs::write(&self.path, &self.before)?;
        self.restored = true;
        Ok(())
    }
}
impl Drop for Edit {
    fn drop(&mut self) {
        if !self.restored {
            let _ = self.restore();
        }
    }
}
fn check(bin: &Path, root: &Path) -> std::process::Output {
    Command::new(bin)
        .args(["check", "--app", "spaces", "--root"])
        .arg(root)
        .output()
        .expect("execute native check")
}
#[test]
#[ignore = "requires BENTOO_BUILT_ROOT and BENTOO_CHECK_BIN after native build; mutates only owned source briefly, run serially"]
fn stale_frontend_and_stale_builder_never_pass_current_checks() {
    let root = PathBuf::from(
        std::env::var_os("BENTOO_BUILT_ROOT").expect("owned built checkout required"),
    );
    let bin = PathBuf::from(
        std::env::var_os("BENTOO_CHECK_BIN")
            .expect("exact executable that built the receipt required"),
    );
    // The job builds every app once. A step after that can install a locked
    // package on its first use (the QR page's), and that package is a build
    // input of every app, so the earlier receipts report them stale. The
    // control starts from an artifact that is fresh at this point of the job.
    let built = Command::new(&bin)
        .args(["build", "--app", "spaces", "--root"])
        .arg(&root)
        .output()
        .expect("execute native build");
    assert!(
        built.status.success(),
        "spaces must build before the freshness control: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    assert!(
        check(&bin, &root).status.success(),
        "fresh native artifact must pass before the negative control"
    );
    for (relative, reason) in [
        ("spaces/src/calc.ts", "stale native build"),
        (
            "tools/bentoo-cli/src/node_audit.rs",
            "native CLI source differs",
        ),
    ] {
        let mut edit = Edit::new(root.join(relative)).unwrap();
        let result = check(&bin, &root);
        edit.restore().unwrap();
        assert!(
            !result.status.success(),
            "modified {relative} must not pass"
        );
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(reason),
            "expected {reason}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(
            check(&bin, &root).status.success(),
            "original bytes must pass on the same executable after restoration"
        );
    }
}
