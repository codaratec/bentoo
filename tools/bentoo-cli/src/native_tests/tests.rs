// SPDX-License-Identifier: MIT
use super::*;
#[test]
fn exact_native_contracts_never_admit_unknown_shell_or_test_variants() {
    assert!(native_args(&["rust-tests", "--suite", "model-keys"]));
    for args in [
        vec!["rust-tests", "--suite", "unknown"],
        vec!["rust-tests", "--suite", "model-keys", "--fresh"],
        vec!["rust-tests", "--prepare"],
    ] {
        assert!(!native_args(&args));
    }
    assert!(cargo_contract(&[
        "test",
        "--locked",
        "--manifest-path",
        "tools/bentoo-cli/Cargo.toml",
        "--bin",
        "bentoo",
        "model_keys",
        "--",
        "--include-ignored",
        "--test-threads=1"
    ])
    .is_some());
    assert!(cargo_contract(&[
        "test",
        "--locked",
        "--manifest-path",
        "runtime/Cargo.toml",
        "--workspace"
    ])
    .is_none());
}
#[test]
fn harness_arguments_preserve_ignored_exact_filter_and_parallelism() {
    let c = policy::by_id("model-keys").unwrap();
    assert_eq!(
        harness_args(c),
        [
            "model_keys",
            "--include-ignored",
            "--test-threads=1",
            "--format=pretty",
            "--color=never"
        ]
    );
    let ordinary = policy::by_id("cli").unwrap();
    assert_eq!(
        harness_args(ordinary),
        ["--test-threads=2", "--format=pretty", "--color=never"]
    );
    assert_eq!(
        harness_args(policy::by_id("cli-default").unwrap()),
        ["--format=pretty", "--color=never"]
    );
}
#[test]
fn sealed_executable_replacement_alias_and_non_native_data_refuse() {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let path = stage.path.join("test.exe");
    fs::write(&path, b"MZnative fixture bytes").unwrap();
    let binary = Binary {
        path: path.clone(),
        sha256: hash(b"MZnative fixture bytes"),
        bytes: 22,
        name: "fixture".into(),
        kind: "test".into(),
        source: stage.path.join("input.rs"),
        test: true,
        links: 1,
    };
    let mut binary = binary;
    binary.bytes = fs::metadata(&path).unwrap().len();
    verify_binary(&binary).unwrap();
    fs::write(&path, b"MZchanged fixture bytes").unwrap();
    assert!(verify_binary(&binary).is_err());
    fs::write(&path, b"MZnative fixture bytes").unwrap();
    let alias = stage.path.join("alias.exe");
    fs::hard_link(&path, &alias).unwrap();
    assert!(verify_binary(&binary).is_err());
    fs::remove_file(alias).unwrap();
    fs::write(&path, b"#!/bin/sh\nexit 0").unwrap();
    binary.sha256 = hash(read(&path, 1024).unwrap());
    binary.bytes = fs::metadata(&path).unwrap().len();
    assert!(verify_binary(&binary).is_err());
}
#[test]
fn package_environment_carries_original_cargo_package_and_target_roots() {
    let root = std::env::temp_dir().canonicalize().unwrap();
    let receipt = Receipt {
        format: 1,
        root: root.clone(),
        source_sha256: String::new(),
        recipe: String::new(),
        compiler: Compiler {
            cargo: root.join("cargo"),
            cargo_sha256: String::new(),
            rustc: root.join("rustc"),
            rustc_sha256: String::new(),
            sysroot: root.join("sysroot"),
            host: "host".into(),
            version: String::new(),
            cargo_home: root.join("cargo-home"),
        },
        environment: json!({}),
        package: json!({"name":"bentoo-cli","version":"0.1.0","authors":[]}),
        workspace: root.join("workspace"),
        binaries: vec![],
    };
    let env = package_env(&receipt).unwrap();
    assert_eq!(env["CARGO_PKG_NAME"], "bentoo-cli");
    assert_eq!(env["CARGO_PKG_VERSION_MINOR"], "1");
    assert_eq!(
        env["CARGO_TARGET_TMPDIR"],
        host_path(&receipt.workspace.join("target/tmp"))
            .display()
            .to_string()
    );
}
#[test]
fn compiler_spelling_keeps_native_objects_and_only_removes_windows_transport_prefixes() {
    let executable = std::env::current_exe().unwrap().canonicalize().unwrap();
    assert_eq!(host_path(&executable).canonicalize().unwrap(), executable);
    #[cfg(windows)]
    {
        assert_eq!(
            host_path(Path::new(r"\\?\D:\a\test.exe")),
            PathBuf::from(r"D:\a\test.exe")
        );
        assert_eq!(
            host_path(Path::new(r"\\?\UNC\server\share\test.exe")),
            PathBuf::from(r"\\server\share\test.exe")
        );
    }
    #[cfg(not(windows))]
    assert_eq!(
        host_path(Path::new("/tmp/test")),
        PathBuf::from("/tmp/test")
    );
}
