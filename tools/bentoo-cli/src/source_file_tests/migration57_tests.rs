// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The four source-file rigs admitted in migration 57, with the count of each
/// one's own run under the native driver (three runs, the same count each time).
const ADMITTED: [(&str, usize); 4] = [
    ("dash-xlsx-style-overlay", 49),
    ("dash-xlsx-roundtrip", 33),
    ("dash-xlsx-edits", 317),
    ("dash-xlsx-drawings", 17),
];
/// The size of each rig's import closure: every module the rig reaches is
/// staged and pinned, and nothing else is.
const GRAPH: [usize; 4] = [3, 42, 52, 40];
const CSS: [usize; 4] = [0, 0, 3, 0];
/// Three rigs read one independent openpyxl workbook as bytes; the fourth
/// reads nothing.
const WORKBOOK: &str = "scripts/fixtures/dash-excel-independent.xlsx";
const READS: [&[&str]; 4] = [&[WORKBOOK], &[WORKBOOK], &[WORKBOOK], &[]];
/// Only the style overlay needs no timer: the other three ride the reviewed
/// Node event-loop profile.
const EVENT_LOOP: [Option<u64>; 4] = [None, Some(15_000), Some(15_000), Some(15_000)];

#[test]
fn previous_two_hundred_forty_one_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(241).collect::<Vec<_>>();
    assert_eq!(old.len(), 241);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 29137);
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
    // The one that follows the 240 tuples migration 56's own test pins is its
    // own admission, named here so the hashed order is checked as well.
    let names = old.iter().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(&names[240..], ["dash-save-revisions"]);
    assert_eq!(
        super::super::hash(tuples),
        "dfcb7802e9468378f900d26c23bc1592e56529ba1d45fe27742da25968cdcb81"
    );
}

#[test]
fn four_xlsx_rigs_keep_their_complete_graphs_reads_and_reviewed_profiles() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 254);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration57::MIGRATION57
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (at, rig) in migration57::MIGRATION57.iter().enumerate() {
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
        assert!(paths.iter().all(|path| {
            path.ends_with(".ts") || path.ends_with(".css") || path.ends_with(".mjs")
        }));
        assert_eq!(
            paths.iter().filter(|path| path.ends_with(".css")).count(),
            CSS[at]
        );
        // Each read is a separate declared input, outside the closure, and is
        // also the one path its no-encoding readFileSync admits.
        assert_eq!(rig.reads, READS[at]);
        for read in rig.reads {
            assert!(!paths.contains(read), "{read}");
        }
        assert_eq!(binary_reads(rig), READS[at]);
        assert_eq!(binary_fs(rig), !rig.reads.is_empty());
        // Not terminal: `process.exitCode` is only assigned when its own
        // `failures` counter is non-zero, so the driver's manual completion
        // publishes the counters.
        assert!(!rig.terminal);
        assert_eq!(source.matches("process.exit(").count(), 0);
        assert!(source
            .trim_end()
            .ends_with("if (failures) process.exitCode = 1"));
        assert_eq!(final_exit_suffix(rig), "if (failures) process.exitCode = 1");
        assert_eq!(
            rig.minimum,
            ADMITTED
                .iter()
                .find(|(name, _)| *name == rig.name)
                .unwrap()
                .1
        );
        assert_eq!(ambient_keys(rig), [] as [&str; 0]);
        assert_eq!(counter_names(rig), None);
        assert_eq!(counter_contract(rig), "checks/failures");
        assert_eq!(css_hooks(rig), rig.name == "dash-xlsx-edits");
        assert!(!ts_hooks(rig));
        assert_eq!(event_loop(rig), EVENT_LOOP[at]);
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        assert!(directory_rules(rig).is_empty());
        assert!(!assert_module(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        assert!(!byte_object(rig));
        assert!(!utf8_buffer(rig));
        assert!(!jsdom_refusal(rig));
        assert!(reviewed_skip_note(rig).is_none());
        assert!(!observed_profile(rig));
        assert!(!strict_assertions(rig));
        assert!(named_counter_profile(rig).is_none());
        assert!(!checks_only(rig));
        // The one byte capability each rig rides.
        assert!(!byte_buffer(rig));
        assert!(byte_compare(rig));
        assert!(!relative_alias(rig));
        // The one reviewed exit-code write.
        assert!(exit_code_write(rig));
    }
    // No earlier rig rides the byte-compare bridge, reads the workbook or
    // writes the exit code.
    for rig in all().take(241) {
        assert!(!byte_compare(rig), "{}", rig.name);
        assert!(!exit_code_write(rig), "{}", rig.name);
        assert!(binary_reads(rig).is_empty() || !binary_reads(rig).contains(&WORKBOOK));
    }
}

#[test]
fn only_the_four_xlsx_rigs_write_the_exit_code() {
    assert_eq!(
        all()
            .filter(|rig| exit_code_write(rig))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
}

#[test]
fn migration57_minimum_is_the_count_of_the_native_run() {
    // dash-xlsx-style-overlay 49, dash-xlsx-roundtrip 33, dash-xlsx-edits 317,
    // dash-xlsx-drawings 17.
    assert_eq!(
        migration57::MIGRATION57
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        416
    );
}
