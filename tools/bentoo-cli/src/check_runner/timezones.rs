// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! A deliberately finite translation of the original pure date-rig loops.
//! Recognizing these statements never evaluates shell text or substitutions.
use super::{Invocation, Step};
use std::collections::BTreeSet;

pub(super) fn translate(step: &Step) -> Option<Invocation> {
    if step.wd != "." {
        return None;
    }
    let normalized = step.run.replace("\r\n", "\n");
    if normalized.contains('\r') {
        return None;
    }
    let lines = normalized
        .lines()
        .map(|line| line.trim_matches([' ', '\t']))
        .collect::<Vec<_>>();
    let bundled_trail = lines.len() == 6
        && lines[0] == "slides/node_modules/.bin/esbuild scripts/test-spaces-trail.ts --bundle --platform=node --format=esm \\"
        && lines[1] == "--outfile=\"$RUNNER_TEMP/test-spaces-trail.mjs\"";
    let lines = if bundled_trail {
        &lines[2..]
    } else {
        &lines[..]
    };
    if lines.len() != 4 || lines[1] != "echo \"--- $tz\"" || lines[3] != "done" {
        return None;
    }
    let zones = lines[0].strip_prefix("for tz in ")?.strip_suffix("; do")?;
    let name = if bundled_trail {
        if lines[2] != "TZ=$tz node \"$RUNNER_TEMP/test-spaces-trail.mjs\"" {
            return None;
        }
        "spaces-trail"
    } else {
        lines[2]
            .strip_prefix("TZ=$tz node scripts/test-")?
            .strip_suffix(".ts")?
    };
    if !matches!(
        name,
        "spaces-journal" | "spaces-gantt" | "spaces-calc" | "spaces-trail"
    ) {
        return None;
    }
    let mut args = vec!["test-scripts".into(), "--test".into(), name.into()];
    let mut seen = BTreeSet::new();
    for zone in zones.split([' ', '\t']).filter(|s| !s.is_empty()) {
        if !crate::script_tests::supported_timezone(zone) || !seen.insert(zone) {
            return None;
        }
        args.extend(["--timezone".into(), zone.into()]);
    }
    if seen.is_empty() {
        return None;
    }
    Some(Invocation {
        args,
        kind: "original-source-rig".into(),
        proof: format!(
            "unchanged {name} assertions in every original sequential timezone; no shell execution"
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::super::{tests::step, translate as guarded, Mode};
    use super::*;
    #[test]
    fn actual_original_date_matrices_keep_every_zone_and_its_order() {
        let yaml: serde_json::Value = serde_yaml_ng::from_str(include_str!(
            "../../../../.github/actions/validate-spaces/action.yml"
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
            let original = run
                .lines()
                .map(str::trim)
                .find(|line| line.starts_with("for tz in "))
                .unwrap();
            let zones = original
                .strip_prefix("for tz in ")
                .unwrap()
                .strip_suffix("; do")
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>();
            let actual = invocation.args[3..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| pair[1].as_str())
                .collect::<Vec<_>>();
            assert_eq!(actual, zones);
            assert!(crate::script_tests::native_invocation(
                &invocation
                    .args
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
            ));
            assert!(guarded(&step(run), Mode::Full).1.is_empty());
            found.push(invocation.args[2].clone());
        }
        assert_eq!(
            found,
            [
                "spaces-journal",
                "spaces-gantt",
                "spaces-calc",
                "spaces-trail"
            ]
        );
    }
    #[test]
    fn changed_commands_injections_and_unimplemented_variants_remain_blocked() {
        let valid = "for tz in UTC Europe/Berlin; do\n  echo \"--- $tz\"\n  TZ=$tz node scripts/test-spaces-calc.ts\ndone";
        assert!(translate(&step(valid)).is_some());
        for invalid in [
            valid.replace("UTC Europe/Berlin", "UTC\u{a0}Europe/Berlin"),
            valid.replace("UTC Europe/Berlin", "UTC\u{b}Europe/Berlin"),
            valid.replace("UTC Europe/Berlin", "UTC\u{c}Europe/Berlin"),
            format!("\u{a0}{valid}"),
            format!("{valid}\r"),
            valid.replace("UTC Europe/Berlin", "UTC UTC"),
            valid.replace("UTC Europe/Berlin", "UTC Unknown/Place"),
            valid.replace("UTC Europe/Berlin", "$(node bad)"),
            valid.replace("$tz node", "$tz node --eval"),
            valid.replace("calc.ts", "calc.ts --mutants"),
            valid.replace("calc.ts", "calc.ts; true"),
            valid.replace("spaces-calc", "type-math"),
            format!("{valid}\ntrue"),
            valid.replace("echo \"--- $tz\"", "node bad.ts"),
        ] {
            assert!(translate(&step(&invalid)).is_none(), "{invalid}");
            assert!(
                !guarded(&step(&invalid), Mode::Full).1.is_empty(),
                "{invalid}"
            );
        }
        let mut conditional = step(valid);
        assert!(translate(&step(&valid.replace('\n', "\r\n"))).is_some());
        conditional.condition = Some("success()".into());
        assert!(!guarded(&conditional, Mode::Full).1.is_empty());
        let mut environment = step(valid);
        environment.env.insert("SEEDS".into(), serde_json::json!(2));
        assert!(!guarded(&environment, Mode::Full).1.is_empty());
    }
    #[test]
    fn changed_bundler_flags_or_output_paths_cannot_claim_the_trail_matrix() {
        let valid = "slides/node_modules/.bin/esbuild scripts/test-spaces-trail.ts --bundle --platform=node --format=esm \\\n  --outfile=\"$RUNNER_TEMP/test-spaces-trail.mjs\"\nfor tz in UTC Pacific/Niue; do\n  echo \"--- $tz\"\n  TZ=$tz node \"$RUNNER_TEMP/test-spaces-trail.mjs\"\ndone";
        assert!(translate(&step(valid)).is_some());
        for invalid in [
            valid.replace("--format=esm", "--format=cjs"),
            valid.replace("--platform=node", "--platform=node --define:bad=true"),
            valid.replace("--outfile=", "--outfile=../"),
            valid.replace("test-spaces-trail.mjs\"\ndone", "another.mjs\"\ndone"),
            valid.replace("--bundle", "--bundle && true"),
            valid.replace("test-spaces-trail.ts", "test-spaces-calc.ts"),
        ] {
            assert!(translate(&step(&invalid)).is_none(), "{invalid}");
            assert!(
                !guarded(&step(&invalid), Mode::Full).1.is_empty(),
                "{invalid}"
            );
        }
    }
}
