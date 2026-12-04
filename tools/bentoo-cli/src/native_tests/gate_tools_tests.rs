// SPDX-License-Identifier: MIT
use super::*;
fn fixture_version() -> String {
    format!("rustc 1.95.0 (59807616e 2026-04-14)\ncommit-hash: {:0<40}\ncommit-date: 2026-04-14\nhost: fixture\nrelease: 1.95.0","59807616e1")
}
fn compiler(root: &Path) -> Compiler {
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    let cargo = bin.join(if cfg!(windows) { "cargo.exe" } else { "cargo" });
    let rustc = bin.join(if cfg!(windows) { "rustc.exe" } else { "rustc" });
    fs::write(&cargo, b"MZfixture-cargo").unwrap();
    fs::write(&rustc, b"MZfixture-rustc").unwrap();
    Compiler {
        cargo_sha256: hash(b"MZfixture-cargo"),
        rustc_sha256: hash(b"MZfixture-rustc"),
        cargo,
        rustc,
        sysroot: root.to_path_buf(),
        host: "fixture".into(),
        version: fixture_version(),
        cargo_home: root.to_path_buf(),
    }
}
fn filename(tool: Tool) -> String {
    format!("{}{}", tool.name(), if cfg!(windows) { ".exe" } else { "" })
}
#[test]
fn rust_gate_tools_requests_are_finite_and_preserve_plugin_protocol() {
    assert!(requested(&[]).is_err());
    assert_eq!(
        requested(&[Tool::CargoFmt, Tool::CargoFmt]).unwrap(),
        BTreeSet::from([Tool::CargoFmt, Tool::Rustfmt])
    );
    assert_eq!(
        requested(&[Tool::CargoClippy]).unwrap(),
        BTreeSet::from([Tool::CargoClippy, Tool::ClippyDriver])
    );
    assert_eq!(
        requested(&[Tool::Rustdoc]).unwrap(),
        BTreeSet::from([Tool::Rustdoc])
    );
    assert_eq!(Tool::CargoFmt.version_args(), vec!["fmt", "--version"]);
    assert_eq!(
        Tool::CargoClippy.version_args(),
        vec!["clippy", "--version"]
    );
    assert_eq!(Tool::Rustdoc.version_args(), vec!["--version"]);
}
#[test]
fn rust_gate_tools_response_and_compiler_binding_refuse_forged_versions() {
    let owned =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let compiler = compiler(&owned.path);
    for (tool, line) in [
        (
            Tool::Rustfmt,
            "rustfmt 1.9.0-stable (59807616e1 2026-04-14)",
        ),
        (
            Tool::CargoFmt,
            "rustfmt 1.9.0-stable (59807616e1 2026-04-14)",
        ),
        (Tool::CargoClippy, "clippy 0.1.95 (59807616e1 2026-04-14)"),
        (Tool::ClippyDriver, "clippy 0.1.95 (59807616e1 2026-04-14)"),
        (Tool::Rustdoc, "rustdoc 1.95.0 (59807616e 2026-04-14)"),
    ] {
        version(tool, line, &compiler).unwrap();
    }
    for line in [
        "rustdoc 1.94.0 (59807616e 2026-04-14)",
        "rustdoc 1.95.0 (deadbeef0 2026-04-14)",
        "rustdoc 1.95.0 (59807616e 2026-04-13)",
        "clippy 0.1.95 (59807616e1 2026-04-14)",
        "rustdoc fake",
        "rustdoc 1.95.0 (59807616e 2026-04-14)\nextra",
    ] {
        assert!(version(Tool::Rustdoc, line, &compiler).is_err(), "{line}");
    }
    for bytes in [
        b"".as_slice(),
        b"a\nb\n",
        b"\nversion\n",
        b"version \n",
        b"version\r",
        b"\xff",
    ] {
        assert!(response(bytes).is_err());
    }
    assert_eq!(response(b"version\r\n").unwrap(), "version");
    assert_eq!(response(b"version\n").unwrap(), "version");
    assert_eq!(response(b"version").unwrap(), "version");
}
#[test]
fn rust_gate_tools_physical_directory_and_requested_file_are_enforced() {
    let owned =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let _compiler = compiler(&owned.path);
    let bin = owned.path.join("bin").canonicalize().unwrap();
    let tool = bin.join(filename(Tool::Rustfmt));
    fs::write(&tool, b"MZrustfmt fixture").unwrap();
    assert_eq!(
        physical(&bin, &tool, Tool::Rustfmt).unwrap(),
        tool.canonicalize().unwrap()
    );
    let elsewhere = owned.path.join("unselected");
    fs::create_dir(&elsewhere).unwrap();
    let outside = elsewhere.join(filename(Tool::Rustfmt));
    fs::write(&outside, b"MZrustfmt fixture").unwrap();
    assert!(physical(&bin, &outside, Tool::Rustfmt).is_err());
    assert!(physical(&bin, &tool, Tool::Rustdoc).is_err());
    assert!(physical(&bin, &bin.join("missing"), Tool::Rustfmt).is_err());
    #[cfg(windows)]
    {
        let alias = PathBuf::from(host_path(&tool).to_string_lossy().to_ascii_uppercase());
        assert_eq!(
            physical(&bin, &alias, Tool::Rustfmt).unwrap(),
            tool.canonicalize().unwrap()
        );
    }
}
#[test]
fn rust_gate_tools_native_image_seal_detects_changed_bytes_and_identity() {
    let owned =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let file = owned.path.join("native-image.exe");
    fs::write(&file, b"MZfixture native image").unwrap();
    let (image, pin) = Image::capture(&file).unwrap();
    image.verify().unwrap();
    pin.check().unwrap();
    let mut wrong = image.clone();
    wrong.sha256 = hash(b"other");
    assert!(wrong.verify().is_err());
    #[cfg(windows)]
    assert!(fs::write(&file, b"MZmust not replace pinned image").is_err());
    drop(pin);
    fs::write(&file, b"MZchanged native image").unwrap();
    assert!(image.verify().is_err());
    fs::write(&file, b"#!/bin/sh\necho not native").unwrap();
    assert!(Image::capture(&file).is_err());
}
#[test]
#[ignore = "requires installed physical rustup toolchain components; only which/version probes, no Cargo build"]
fn rust_gate_tools_actual_physical_toolchain_discovery_and_plugin_versions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let cancel = AtomicBool::new(false);
    let compiler = Compiler::capture(&root, &stage.path, &cancel).unwrap();
    let tools = GateTools::capture(
        &root,
        &compiler,
        &stage.path,
        &[Tool::CargoFmt, Tool::CargoClippy, Tool::Rustdoc],
        &cancel,
    )
    .unwrap();
    assert_eq!(tools.proof.tools.len(), 5);
    assert_eq!(
        tools.receipt(Tool::CargoFmt).unwrap().version,
        tools.receipt(Tool::Rustfmt).unwrap().version
    );
    assert_eq!(
        tools.receipt(Tool::CargoClippy).unwrap().version,
        tools.receipt(Tool::ClippyDriver).unwrap().version
    );
    for tool in [
        Tool::CargoFmt,
        Tool::Rustfmt,
        Tool::CargoClippy,
        Tool::ClippyDriver,
        Tool::Rustdoc,
    ] {
        let receipt = tools.receipt(tool).unwrap();
        assert_eq!(tools.path(tool).unwrap(), receipt.path);
        assert_eq!(receipt.sha256.len(), 64);
        assert!(receipt.bytes > 0);
    }
    assert_eq!(tools.proof()["tools"].as_object().unwrap().len(), 5);
    tools.verify().unwrap();
}
