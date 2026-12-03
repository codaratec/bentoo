// SPDX-License-Identifier: MIT
//! Exercise the actual CLI refusal before source, tool, cache or browser setup.
use std::{path::PathBuf, process::Command};

#[test]
fn selected_source_fixture_override_is_refused_before_native_setup_without_disclosing_value() {
    let impossible = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(".cache")
        .join(format!("ambient-must-not-create-{}", std::process::id()));
    assert!(!impossible.exists());
    for choice in [vec!["--test", "webauthn"], vec!["--all"]] {
        for value in ["", "DO_NOT_DISCLOSE_FIXTURE_VALUE"] {
            let output = Command::new(env!("CARGO_BIN_EXE_bentoo"))
                .arg("test-source-files")
                .args(&choice)
                .arg("--root")
                .arg(&impossible)
                .env("WEBAUTHN_FIXTURE", value)
                .output()
                .unwrap();
            let stderr = String::from_utf8(output.stderr).unwrap();
            assert!(!output.status.success());
            assert!(stderr.contains("WEBAUTHN_FIXTURE"), "{stderr}");
            assert!(!stderr.contains("DO_NOT_DISCLOSE_FIXTURE_VALUE"));
            assert!(output.stdout.is_empty());
            assert!(!impossible.exists());
        }
    }
}

#[test]
fn unrelated_source_selection_does_not_inherit_fixture_override_or_refuse_it_globally() {
    let impossible = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(".cache")
        .join(format!(
            "unrelated-ambient-missing-root-{}",
            std::process::id()
        ));
    assert!(!impossible.exists());
    let output = Command::new(env!("CARGO_BIN_EXE_bentoo"))
        .args(["test-source-files", "--test", "webext-route", "--root"])
        .arg(&impossible)
        .env("WEBAUTHN_FIXTURE", "DO_NOT_DISCLOSE_FIXTURE_VALUE")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!stderr.contains("WEBAUTHN_FIXTURE"), "{stderr}");
    assert!(!stderr.contains("DO_NOT_DISCLOSE_FIXTURE_VALUE"));
    assert!(!impossible.exists());
}
