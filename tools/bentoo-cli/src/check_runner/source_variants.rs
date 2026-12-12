// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Three complete, reviewed CI statements. This never interprets shell assignments.
use super::{Invocation, Step};

pub(super) fn translate(step: &Step) -> Option<Invocation> {
    if step.wd != "." {
        return None;
    }
    let command = step.run.trim_matches([' ', '\t', '\n']);
    let (name, parameters): (&str, &[&str]) = match command {
        "SEEDS=300 node scripts/test-sync.ts" => ("sync", &["--seeds", "300"]),
        "SEEDS=250 STEPS=80 ACTORS=4 node scripts/test-sync-spaces.ts" => (
            "sync-spaces",
            &["--seeds", "250", "--steps", "80", "--actors", "4"],
        ),
        "SEEDS=250 STEPS=80 ACTORS=4 node scripts/test-sync-type.ts" => (
            "sync-type",
            &["--seeds", "250", "--steps", "80", "--actors", "4"],
        ),
        _ => return None,
    };
    let mut args = vec!["test-scripts".into(), "--test".into(), name.into()];
    args.extend(parameters.iter().map(|s| (*s).to_string()));
    Some(Invocation {
        args,
        kind: "original-source-rig".into(),
        proof: format!(
            "complete original {name} CI variant with authenticated seed/step/actor footprint; no shell execution or ambient override"
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::super::{tests::step, translate as guarded, Mode};
    use super::*;

    const COMMANDS: [&str; 3] = [
        "SEEDS=300 node scripts/test-sync.ts",
        "SEEDS=250 STEPS=80 ACTORS=4 node scripts/test-sync-spaces.ts",
        "SEEDS=250 STEPS=80 ACTORS=4 node scripts/test-sync-type.ts",
    ];

    #[test]
    fn all_three_real_ci_statements_keep_the_complete_reviewed_tuple() {
        let yaml: serde_json::Value = serde_yaml_ng::from_str(include_str!(
            "../../../../.github/actions/validate-kernel/action.yml"
        ))
        .unwrap();
        let mut found = vec![];
        for value in yaml["runs"]["steps"].as_array().unwrap() {
            let Some(run) = value["run"].as_str() else {
                continue;
            };
            let Some(invocation) = translate(&step(run)) else {
                continue;
            };
            assert!(crate::script_tests::native_invocation(
                &invocation
                    .args
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
            ));
            assert!(guarded(&step(run), Mode::Full).1.is_empty());
            found.push(run);
        }
        assert_eq!(found, COMMANDS);
        assert_eq!(
            translate(&step(COMMANDS[0])).unwrap().args,
            ["test-scripts", "--test", "sync", "--seeds", "300"]
        );
        for (command, name) in COMMANDS[1..].iter().zip(["sync-spaces", "sync-type"]) {
            assert_eq!(
                translate(&step(command)).unwrap().args,
                [
                    "test-scripts",
                    "--test",
                    name,
                    "--seeds",
                    "250",
                    "--steps",
                    "80",
                    "--actors",
                    "4"
                ]
            );
        }
    }

    #[test]
    fn altered_counts_strict_equivalence_and_shell_syntax_remain_blocked() {
        for command in COMMANDS {
            for invalid in [
                command.replace("300", "299").replace("250", "249"),
                format!("STRICT=1 {command}"),
                format!("REQUIRE_LIVE=1 {command}"),
                format!("{command} --strict"),
                format!("{command}; true"),
                format!("{command}\ntrue"),
                command.replace("node ", "node --eval "),
                command.replace(' ', "\u{a0}"),
                command.replace("SEEDS=", "SEEDS ="),
                command.replace("node ", "env node "),
                format!("{command}\r"),
            ] {
                assert!(translate(&step(&invalid)).is_none(), "{invalid}");
                assert!(
                    !guarded(&step(&invalid), Mode::Full).1.is_empty(),
                    "{invalid}"
                );
            }
        }
        for invalid in [
            "STEPS=80 SEEDS=250 ACTORS=4 node scripts/test-sync-spaces.ts",
            "SEEDS=300 STEPS=140 ACTORS=3 node scripts/test-sync.ts",
            "SEEDS=250 STEPS=80 ACTORS=4 node scripts/test-dash-sync.ts",
            "REQUIRE_LIVE=1 SEEDS=200 STEPS=60 ACTORS=4 node scripts/test-sync-equiv.ts",
        ] {
            assert!(translate(&step(invalid)).is_none());
            assert!(!guarded(&step(invalid), Mode::Full).1.is_empty());
        }
    }

    #[test]
    fn reviewed_inline_tuples_do_not_bypass_existing_step_guards() {
        for command in COMMANDS {
            let mut changed = step(command);
            changed.env.insert("SEEDS".into(), serde_json::json!("300"));
            assert!(!guarded(&changed, Mode::Full).1.is_empty());
            changed.env.clear();
            changed.condition = Some("success()".into());
            assert!(!guarded(&changed, Mode::Full).1.is_empty());
            changed.condition = None;
            changed.shell = Some("unreviewed-wrapper {0}".into());
            assert!(!guarded(&changed, Mode::Full).1.is_empty());
            changed.shell = None;
            changed.wd = "slides".into();
            assert!(translate(&changed).is_none());
            changed.wd = ".".into();
            changed.tier.sweep_env.insert("STRICT".into(), "1".into());
            assert!(!guarded(&changed, Mode::Full).1.is_empty());
        }
    }
}
