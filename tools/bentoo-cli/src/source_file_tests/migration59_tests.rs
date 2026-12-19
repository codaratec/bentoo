// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The one source-file rig admitted in migration 59, with the count of its own
/// run under the native driver (three runs, the same count each time).
const ADMITTED: [(&str, usize); 1] = [("slides-starterdeck", 941)];
/// The size of the rig's import closure: every module it reaches is staged
/// and pinned, and nothing else is.
const GRAPH: [usize; 1] = [40];

#[test]
fn previous_two_hundred_fifty_three_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(253).collect::<Vec<_>>();
    assert_eq!(old.len(), 253);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 35109);
    let mut tuples = String::new();
    for rig in &old {
        writeln!(
            tuples,
            "{}\n{}\n{}\n{}\n{}",
            rig.name, rig.extension, rig.pin, rig.terminal, rig.minimum
        )
        .unwrap();
        for path in rig.reads {
            writeln!(tuples, "read:{path}").unwrap();
        }
        for (path, pin) in rig.modules {
            writeln!(tuples, "module:{path}:{pin}").unwrap();
        }
        writeln!(tuples, "--").unwrap();
    }
    // The eight that follow the 245 tuples migration 58's own test pins are its
    // own admissions, named here so the hashed order is checked as well.
    let names = old.iter().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(
        &names[245..],
        [
            "type-rust-pagination",
            "type-share",
            "dash-surfaces",
            "dash-session-replace",
            "dash-xlsx-package",
            "spaces-copytiers",
            "spaces-invite",
            "directory"
        ]
    );
    assert_eq!(
        super::super::hash(tuples),
        "a2ad26a85b0a812b70647e95e366dc796c6778cba81df2ed279dff8de41b913e"
    );
}

#[test]
fn the_starter_deck_rig_keeps_its_graph_and_rides_the_const_arrow_observer() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 254);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration59::MIGRATION59
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (at, rig) in migration59::MIGRATION59.iter().enumerate() {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        assert_eq!(rig.modules.len(), GRAPH[at], "{}", rig.name);
        let paths = rig
            .modules
            .iter()
            .map(|(path, _)| *path)
            .collect::<BTreeSet<_>>();
        assert_eq!(paths.len(), GRAPH[at]);
        assert!(paths
            .iter()
            .all(|path| path.ends_with(".ts") || path.ends_with(".css")));
        assert_eq!(rig.reads, [] as [&str; 0]);
        assert!(binary_reads(rig).is_empty());
        assert!(!binary_fs(rig));
        // Not terminal: its one exit call is failure-only, on the line before
        // the summary log, and a passing run never reaches it.
        assert!(!rig.terminal);
        assert_eq!(source.matches("process.exit(").count(), 1);
        assert!(source.contains(
            "if (failures) { console.error(`${failures} failure(s)`); process.exit(1) }"
        ));
        assert!(source
            .trim_end()
            .lines()
            .last()
            .is_some_and(|last| last.starts_with("console.log(")));
        assert_eq!(
            rig.minimum,
            ADMITTED
                .iter()
                .find(|(name, _)| *name == rig.name)
                .unwrap()
                .1
        );
        // The rig keeps a `failures` counter and no `checks` binding: its
        // checks are the calls of its own const-arrow `ok`, which the reviewed
        // observer wraps and counts. It is the first such rig that also
        // registers the TypeScript resolve hook.
        assert!(!source.contains("checks"));
        assert!(source.contains("let failures = 0"));
        assert!(source.contains("const ok = (c: unknown, msg: string) => {"));
        assert!(observed_profile(rig));
        assert!(observed_helper(rig).is_none());
        assert!(ts_hooks(rig));
        assert!(!css_hooks(rig));
        assert_eq!(counter_contract(rig), "observed ok/failures");
        assert_eq!(counter_names(rig), None);
        assert!(named_counter_profile(rig).is_none());
        assert_eq!(ambient_keys(rig), [] as [&str; 0]);
        assert_eq!(event_loop(rig), None);
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        assert!(directory_rules(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        assert!(!assert_module(rig));
        assert!(!checks_only(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!byte_object(rig));
        assert!(!utf8_buffer(rig));
        assert!(!jsdom_refusal(rig));
        assert!(reviewed_skip_note(rig).is_none());
        assert!(!strict_assertions(rig));
        assert!(!byte_buffer(rig));
        assert!(!byte_compare(rig));
        assert!(!exit_code_write(rig));
        assert!(!relative_alias(rig));
    }
    // Exactly the observer's own rigs ride it, this one last.
    let observed = all()
        .filter(|rig| observed_profile(rig))
        .map(|rig| rig.name)
        .collect::<Vec<_>>();
    let expected: BTreeSet<&str> = [
        "anim-elements",
        "anim-inline",
        "codediff",
        "doc-layout",
        "locale-resolve",
        "slides-starterdeck",
        "tokenize",
    ]
    .into_iter()
    .collect();
    assert_eq!(observed.iter().copied().collect::<BTreeSet<_>>(), expected);
    assert_eq!(observed.last(), Some(&"slides-starterdeck"));
    // No earlier rig combines the observer with the TypeScript resolve hook.
    for rig in all().take(253) {
        assert!(!(observed_profile(rig) && ts_hooks(rig)), "{}", rig.name);
    }
}

#[test]
fn migration59_minimum_is_the_count_of_the_native_run() {
    assert_eq!(
        migration59::MIGRATION59
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        941
    );
}
