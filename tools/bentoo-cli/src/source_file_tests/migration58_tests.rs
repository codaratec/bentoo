// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The eight source-file rigs admitted in migration 58, with the count of
/// each one's own run under the native driver (three runs, the same count).
const ADMITTED: [(&str, usize); 8] = [
    ("type-rust-pagination", 4854),
    ("type-share", 120),
    ("dash-surfaces", 39),
    ("dash-session-replace", 59),
    ("dash-xlsx-package", 53),
    ("spaces-copytiers", 249),
    ("spaces-invite", 68),
    ("directory", 114),
];
/// The size of each rig's import closure: every module the rig reaches is
/// staged and pinned, and nothing else is.
const GRAPH: [usize; 8] = [39, 50, 27, 46, 3, 41, 27, 29];
const CSS: [usize; 8] = [0, 0, 2, 0, 0, 0, 0, 0];
const WORKBOOK: &str = "scripts/fixtures/dash-excel-independent.xlsx";
/// Each rig's declared text or byte reads. `dash-surfaces` reads four dash
/// sources as text, two of which are modules of its own graph as well.
const READS: [&[&str]; 8] = [
    &[],
    &["type/src/autosave.ts", "type/src/collab.ts"],
    &[
        "dash/src/about.ts",
        "dash/src/main.ts",
        "dash/src/saveui.ts",
        "dash/src/settings.ts",
    ],
    &[WORKBOOK],
    &[WORKBOOK],
    &["spaces/src/editor.ts"],
    &["kernel/src/sync/crdt.ts"],
    &[
        "kernel/fixtures/identity-v1.json",
        "server/directory/wrangler.toml",
    ],
];
/// Only the two rigs that await a real timer ride the Node event-loop profile.
const EVENT_LOOP: [Option<u64>; 8] = [
    None,
    None,
    Some(15_000),
    Some(15_000),
    None,
    None,
    None,
    None,
];
/// How each rig's own source ends: its failure count as a terminal exit code,
/// the failure-only exit a passing run never reaches, or no exit call at all.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ending {
    Terminal,
    FailureOnly,
    NoExit,
}
const ENDING: [Ending; 8] = [
    Ending::NoExit,
    Ending::FailureOnly,
    Ending::FailureOnly,
    Ending::NoExit,
    Ending::NoExit,
    Ending::FailureOnly,
    Ending::FailureOnly,
    Ending::Terminal,
];

#[test]
fn previous_two_hundred_forty_five_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(245).collect::<Vec<_>>();
    assert_eq!(old.len(), 245);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 29553);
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
    // The four that follow the 241 tuples migration 57's own test pins are its
    // own admissions, named here so the hashed order is checked as well.
    let names = old.iter().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(
        &names[241..],
        [
            "dash-xlsx-style-overlay",
            "dash-xlsx-roundtrip",
            "dash-xlsx-edits",
            "dash-xlsx-drawings"
        ]
    );
    assert_eq!(
        super::super::hash(tuples),
        "649f59a5d82e67323f5bc103db0c28907ad7c225e304639f2dc5b98c800eb4c8"
    );
}

#[test]
fn eight_rigs_keep_their_complete_graphs_reads_and_reviewed_profiles() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 253);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration58::MIGRATION58
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (at, rig) in migration58::MIGRATION58.iter().enumerate() {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        // The staged graph is the whole closure, each module once, in order.
        assert_eq!(rig.modules.len(), GRAPH[at], "{}", rig.name);
        let paths = rig
            .modules
            .iter()
            .map(|(path, _)| *path)
            .collect::<BTreeSet<_>>();
        assert_eq!(paths.len(), GRAPH[at]);
        if rig.name == "directory" {
            // The worker's own JavaScript sources and the kernel modules they
            // import; nothing else.
            let worker = paths
                .iter()
                .filter(|path| path.starts_with("server/directory/src/") && path.ends_with(".js"))
                .count();
            let kernel = paths
                .iter()
                .filter(|path| path.starts_with("kernel/src/") && path.ends_with(".ts"))
                .count();
            assert_eq!((worker, kernel, worker + kernel), (23, 6, GRAPH[at]));
        } else {
            assert!(paths.iter().all(|path| {
                path.ends_with(".ts") || path.ends_with(".css") || path.ends_with(".mjs")
            }));
        }
        assert_eq!(
            paths.iter().filter(|path| path.ends_with(".css")).count(),
            CSS[at]
        );
        // Each read is a separate declared input. Only `dash-surfaces` reads
        // two of its own modules again as text.
        assert_eq!(rig.reads, READS[at]);
        let again = rig
            .reads
            .iter()
            .filter(|read| paths.contains(**read))
            .copied()
            .collect::<Vec<_>>();
        if rig.name == "dash-surfaces" {
            assert_eq!(again, ["dash/src/about.ts", "dash/src/settings.ts"]);
        } else {
            assert!(again.is_empty(), "{}: {again:?}", rig.name);
        }
        // The workbook is the one path a no-encoding readFileSync admits.
        let binary: Vec<&str> = rig
            .reads
            .iter()
            .copied()
            .filter(|read| *read == WORKBOOK)
            .collect();
        assert_eq!(binary_reads(rig), binary.as_slice());
        assert_eq!(binary_fs(rig), !binary.is_empty());
        // How the unchanged source ends, and what that means for the driver.
        assert_eq!(rig.terminal, ENDING[at] == Ending::Terminal);
        match ENDING[at] {
            Ending::NoExit => {
                assert_eq!(source.matches("process.exit(").count(), 0);
                // It ends on its own summary log, with no exit to approve.
                assert!(source
                    .trim_end()
                    .lines()
                    .last()
                    .is_some_and(|last| last.starts_with("console.log(")));
            }
            Ending::FailureOnly => {
                assert_eq!(source.matches("process.exit(").count(), 1);
                assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            Ending::Terminal => {
                assert_eq!(source.matches("process.exit(").count(), 1);
                assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
                assert_eq!(final_exit_suffix(rig), "process.exit(fails)");
            }
        }
        assert_eq!(
            rig.minimum,
            ADMITTED
                .iter()
                .find(|(name, _)| *name == rig.name)
                .unwrap()
                .1
        );
        assert_eq!(ambient_keys(rig), [] as [&str; 0]);
        assert_eq!(
            counter_names(rig),
            (rig.name == "directory").then_some(("passes", "fails"))
        );
        assert_eq!(
            counter_contract(rig),
            if rig.name == "directory" {
                "passes/fails"
            } else {
                "checks/failures"
            }
        );
        assert_eq!(
            ts_hooks(rig),
            matches!(rig.name, "type-rust-pagination" | "type-share")
        );
        assert_eq!(css_hooks(rig), rig.name == "dash-surfaces");
        assert_eq!(event_loop(rig), EVENT_LOOP[at]);
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        let rules = directory_rules(rig);
        match rig.name {
            "type-share" => {
                assert_eq!(rules.len(), 1);
                assert_eq!(rules[0].path, "type/src");
                assert!(!rules[0].recursive);
                assert_eq!(rules[0].extensions, &["ts"]);
            }
            "spaces-copytiers" => {
                assert_eq!(rules.len(), 1);
                assert_eq!(rules[0].path, "spaces/src");
                assert!(!rules[0].recursive);
                assert_eq!(rules[0].extensions, &["ts"]);
            }
            // The worker's source directory, every file in it.
            "directory" => {
                assert_eq!(rules.len(), 1);
                assert_eq!(rules[0].path, "server/directory/src");
                assert!(!rules[0].recursive);
                assert_eq!(rules[0].extensions, &["*"]);
            }
            _ => assert!(rules.is_empty()),
        }
        assert_eq!(
            cwd_context(rig),
            matches!(rig.name, "spaces-copytiers" | "spaces-invite")
        );
        assert_eq!(cwd_required(rig), cwd_context(rig));
        assert_eq!(
            assert_module(rig),
            matches!(
                rig.name,
                "type-rust-pagination" | "dash-session-replace" | "dash-xlsx-package"
            )
        );
        // A thrown original assertion is the failure, so no `failures` counter.
        assert_eq!(checks_only(rig), assert_module(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!byte_object(rig));
        assert!(!utf8_buffer(rig));
        assert!(!jsdom_refusal(rig));
        assert!(reviewed_skip_note(rig).is_none());
        assert!(!observed_profile(rig));
        assert!(!strict_assertions(rig));
        assert!(named_counter_profile(rig).is_none());
        assert!(!byte_buffer(rig));
        assert_eq!(byte_compare(rig), rig.name == "dash-xlsx-package");
        assert!(!relative_alias(rig));
        assert!(!exit_code_write(rig));
    }
    // `dash-xlsx-package` is the one rig that combines the byte-compare bridge
    // with the assertion bridge; no rig admitted before rides both.
    let combined = all()
        .filter(|rig| byte_compare(rig) && assert_module(rig))
        .map(|rig| rig.name)
        .collect::<Vec<_>>();
    assert_eq!(combined, ["dash-xlsx-package"]);
    for rig in all().take(245) {
        assert!(!(byte_compare(rig) && assert_module(rig)), "{}", rig.name);
    }
}

#[test]
fn migration58_minimum_is_the_count_of_the_native_run() {
    // type-rust-pagination 4854, type-share 120, dash-surfaces 39,
    // dash-session-replace 59, dash-xlsx-package 53, spaces-copytiers 249,
    // spaces-invite 68, directory 114.
    assert_eq!(
        migration58::MIGRATION58
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        5556
    );
}
