// SPDX-License-Identifier: MIT
//! Real CLI regression: inherited variants must fail before any tool/browser work.
use std::process::Command;
fn command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bentoo"));
    for key in [
        "SEEDS",
        "SEED_ONLY",
        "DBG_EL",
        "STEPS",
        "ACTORS",
        "DIFF_WIDTH",
        "DBG_NODE",
        "TRACE_SHAPE",
        "TRACE_ORDER",
        "STRICT",
        "PAGES",
        "SEED",
    ] {
        command.env_remove(key);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}
#[test]
fn direct_cli_refuses_overrides_instead_of_passing_the_default_variant() {
    for (name, key) in [
        ("sync-spaces", "STRICT"),
        ("sync-type", "ACTORS"),
        ("sync", "SEED_ONLY"),
        ("dash-sync", "TRACE_ORDER"),
        ("dash-canvassync", "DIFF_WIDTH"),
        ("draw-svg", "PAGES"),
    ] {
        for value in ["", "DO_NOT_LOG_THIS_VARIANT_VALUE"] {
            let out = command()
                .args([
                    "test-scripts",
                    "--test",
                    name,
                    "--root",
                    "missing-source-root",
                ])
                .env(key, value)
                .output()
                .unwrap();
            assert!(!out.status.success(), "{name}/{key} unexpectedly passed");
            let text = String::from_utf8_lossy(&out.stderr);
            assert!(
                text.contains("unsupported ambient source-test variant") && text.contains(key),
                "{text}"
            );
            assert!(!text.contains("DO_NOT_LOG_THIS_VARIANT_VALUE"));
            assert!(
                out.stdout.is_empty(),
                "variant must fail before dependency/bootstrap output"
            );
        }
    }
}
#[test]
fn listing_and_unknown_selection_do_not_misreport_test_execution() {
    let listed = command()
        .args(["test-scripts", "--list"])
        .env("STRICT", "1")
        .output()
        .unwrap();
    assert!(listed.status.success());
    assert!(!String::from_utf8_lossy(&listed.stdout).contains("passed"));
    let unknown = command()
        .args(["test-scripts", "--test", "unregistered-rig"])
        .env("STRICT", "1")
        .output()
        .unwrap();
    assert!(!unknown.status.success());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("unsupported source rig"));
}
