// SPDX-License-Identifier: MIT
use super::*;
#[test]
fn only_whole_reviewed_cargo_gates_are_admitted() {
    let core = CORE_LINES.join("\n");
    assert_eq!(recipe(&core), Some("ci-core"));
    assert_eq!(
        recipe(&(core.replace('\n', "\r\n") + "\r\n")),
        Some("ci-core")
    );
    for index in 0..CORE_LINES.len() {
        let mut changed = CORE_LINES.to_vec();
        changed.remove(index);
        assert!(recipe(&changed.join("\n")).is_none());
    }
    let mut reversed = CORE_LINES.to_vec();
    reversed.reverse();
    assert!(recipe(&reversed.join("\n")).is_none());
    for changed in [
        format!("{core}\necho passed"),
        format!("TZ=UTC {core}"),
        core.replace("--all-targets", "--bin bentoo"),
        core.replace("-Dwarnings", "-Awarnings"),
        core.replace("--workspace", "--lib"),
        core.replace("--test-threads=2", "--test-threads=1"),
        format!("if node --version; then exit 1; fi\n{core}"),
    ] {
        assert!(recipe(&changed).is_none(), "{changed}");
    }
    for id in ["cli-fmt", "cli-clippy", "runtime", "ci-core"] {
        assert!(native_args(&["rust-gates", "--suite", id, "--json"]));
    }
    assert!(!native_args(&["rust-gates", "--suite", "unknown"]));
}
