// SPDX-License-Identifier: MIT
//! Finite Cargo command contracts and fail-closed stable-libtest evidence.
//!
//! This module does not grant credit to a shell block containing one of these
//! commands. Its caller must retain the complete CI/platform/env/provider guard,
//! freshly build and seal every selected artifact, and require successful exits.
//! The CLI package has no library/doctest target. Runtime workspace tests are
//! deliberately absent: replacing those with only executable tests loses rustdoc.

use std::{collections::BTreeSet, io};

const MANIFEST: &str = "tools/bentoo-cli/Cargo.toml";
const MAX_OUTPUT: usize = 16 * 1024 * 1024;
const MAX_TESTS: usize = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TargetScope {
    All,
    Bin,
    Integration(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum IgnoredMode {
    Default,
    Include,
    Only,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Contract {
    pub id: &'static str,
    pub scope: TargetScope,
    pub filter: Option<&'static str>,
    pub ignored: IgnoredMode,
    pub exact: bool,
    pub threads: Option<usize>,
    /// Cargo argv, without the program name; order and spelling are contractual.
    pub original_args: &'static [&'static str],
}

macro_rules! contract {
    ($id:literal, $scope:expr, $filter:expr, $ignored:ident, $exact:literal, $threads:expr; $($arg:literal),* $(,)?) => {
        Contract {
            id: $id,
            scope: $scope,
            filter: $filter,
            ignored: IgnoredMode::$ignored,
            exact: $exact,
            threads: $threads,
            original_args: &["test", "--locked", "--manifest-path", MANIFEST, $($arg),*],
        }
    };
}

// These are complete individual argv from the reviewed CI, not a Cargo parser.
// Inline env, Edge shell setup, rsync prerequisites, and fmt/clippy blocks must
// receive their own full-step contract rather than being partially extracted.
const CONTRACTS: &[Contract] = &[
    contract!("cli", TargetScope::All, None, Default, false, Some(2);
        "--", "--test-threads=2"),
    // Preserve the original plain Cargo invocation and its harness default as
    // a separate available contract; it does not inherit the bounded variant.
    contract!("cli-default", TargetScope::All, None, Default, false, None;),
    contract!("release-artifacts", TargetScope::All, Some("release_artifacts"), Include, false, None;
        "release_artifacts", "--", "--include-ignored"),
    contract!("source-files", TargetScope::Bin, Some("source_file_tests"), Include, false, None;
        "--bin", "bentoo", "source_file_tests", "--", "--include-ignored"),
    contract!("model-keys", TargetScope::Bin, Some("model_keys"), Include, false, Some(1);
        "--bin", "bentoo", "model_keys", "--", "--include-ignored", "--test-threads=1"),
    contract!("display-table", TargetScope::Bin, Some("display_table"), Include, false, Some(1);
        "--bin", "bentoo", "display_table", "--", "--include-ignored", "--test-threads=1"),
    contract!("home-release", TargetScope::Bin, Some("home_release"), Include, false, Some(1);
        "--bin", "bentoo", "home_release", "--", "--include-ignored", "--test-threads=1"),
    contract!("ci-tier-parity", TargetScope::All, Some("ci_tier_parity"), Include, false, None;
        "ci_tier_parity", "--", "--include-ignored"),
    contract!("script-tests", TargetScope::Bin, Some("script_tests"), Include, false, Some(1);
        "--bin", "bentoo", "script_tests", "--", "--include-ignored", "--test-threads=1"),
    contract!("codegen", TargetScope::All, Some("codegen"), Include, false, None;
        "codegen", "--", "--include-ignored"),
    contract!("site-host", TargetScope::Integration("native_site_host"), None, Include, false, None;
        "--test", "native_site_host", "--", "--include-ignored"),
    contract!("site-inventory", TargetScope::Integration("native_site_inventory"), None, Only, false, Some(1);
        "--test", "native_site_inventory", "--", "--ignored", "--test-threads=1"),
    contract!("site-prepare", TargetScope::Bin, Some("site_prepare::oracle"), Include, false, Some(1);
        "--bin", "bentoo", "site_prepare::oracle", "--", "--include-ignored", "--test-threads=1"),
    contract!("site-verify", TargetScope::Bin, Some("site_verify::oracle::"), Only, false, Some(1);
        "--bin", "bentoo", "site_verify::oracle::", "--", "--ignored", "--test-threads=1"),
    contract!("home-serve", TargetScope::Bin, Some("home_web_serve"), Only, false, Some(1);
        "--bin", "bentoo", "home_web_serve", "--", "--ignored", "--test-threads=1"),
    contract!("deck-check", TargetScope::Bin, Some("deck_check"), Only, false, Some(1);
        "--bin", "bentoo", "deck_check", "--", "--ignored", "--test-threads=1"),
    contract!("signin-serve", TargetScope::Bin, Some("signin_serve"), Only, false, Some(1);
        "--bin", "bentoo", "signin_serve", "--", "--ignored", "--test-threads=1"),
    contract!("home-hosting", TargetScope::Bin, Some("home_hosting"), Only, false, Some(1);
        "--bin", "bentoo", "home_hosting", "--", "--ignored", "--test-threads=1"),
    contract!("home-build", TargetScope::Bin, Some("home_web_build"), Only, false, Some(1);
        "--bin", "bentoo", "home_web_build", "--", "--ignored", "--test-threads=1"),
    contract!("home-signing", TargetScope::Bin, Some("home_signing::oracle::"), Only, false, Some(1);
        "--bin", "bentoo", "home_signing::oracle::", "--", "--ignored", "--test-threads=1"),
    contract!("home-signing-rows", TargetScope::Bin, Some("home_signing::row_oracle::"), Only, false, Some(1);
        "--bin", "bentoo", "home_signing::row_oracle::", "--", "--ignored", "--test-threads=1"),
    contract!("webext-pack", TargetScope::Bin,
        Some("webext_pack::tests::webext_full_original_program_oracle_and_browser_decode"), Only, true, Some(1);
        "--bin", "bentoo", "webext_pack::tests::webext_full_original_program_oracle_and_browser_decode",
        "--", "--ignored", "--exact", "--test-threads=1"),
    contract!("webext-id", TargetScope::Bin, Some("webext_id"), Only, false, Some(1);
        "--bin", "bentoo", "webext_id", "--", "--ignored", "--test-threads=1"),
    contract!("signin-signing", TargetScope::Bin, Some("signin_signing"), Only, false, Some(1);
        "--bin", "bentoo", "signin_signing", "--", "--ignored", "--test-threads=1"),
    contract!("history-backfill", TargetScope::Bin, Some("history_backfill"), Only, false, Some(1);
        "--bin", "bentoo", "history_backfill", "--", "--ignored", "--test-threads=1"),
    contract!("id-pages", TargetScope::All, Some("id_pages"), Include, false, None;
        "id_pages", "--", "--include-ignored"),
    contract!("qr-page", TargetScope::Integration("native_qr_page"), Some("qr_"), Include, false, None;
        "--test", "native_qr_page", "qr_", "--", "--include-ignored"),
    contract!("guestbook", TargetScope::Integration("native_guestbook"), Some("guestbook_"), Include, false, Some(1);
        "--test", "native_guestbook", "guestbook_", "--", "--include-ignored", "--test-threads=1"),
    contract!("deck-assets", TargetScope::Integration("native_deck_assets"), Some("decks_"), Include, false, Some(1);
        "--test", "native_deck_assets", "decks_", "--", "--include-ignored", "--test-threads=1"),
    contract!("legacy-shell-gate", TargetScope::Integration("native_legacy_shell_gate"), None, Include, false, None;
        "--test", "native_legacy_shell_gate", "--", "--include-ignored"),
    contract!("affected-plan", TargetScope::All, Some("affected_plan"), Include, false, None;
        "affected_plan", "--", "--include-ignored"),
    contract!("check-runner", TargetScope::All, Some("check_runner"), Default, false, None;
        "check_runner"),
    contract!("workflow-commands", TargetScope::All, Some("workflow_commands"), Default, false, None;
        "workflow_commands"),
    contract!("pins-browser-controls", TargetScope::All,
        Some("pins_browser_native_save_csp_controls_and_negative_cases"), Include, false, None;
        "pins_browser_native_save_csp_controls_and_negative_cases", "--", "--include-ignored"),
    contract!("dev-browser", TargetScope::Integration("native_dev"), None, Include, false, Some(1);
        "--test", "native_dev", "--", "--include-ignored", "--test-threads=1"),
    contract!("directory-devvars", TargetScope::Bin, Some("directory_devvars"), Include, false, Some(1);
        "--bin", "bentoo", "directory_devvars", "--", "--include-ignored", "--test-threads=1"),
    contract!("guestbook-archive", TargetScope::Bin, Some("guestbook_ops"), Include, false, Some(1);
        "--bin", "bentoo", "guestbook_ops", "--", "--include-ignored", "--test-threads=1"),
    contract!("directory-lever", TargetScope::Bin, Some("directory_lever"), Include, false, Some(1);
        "--bin", "bentoo", "directory_lever", "--", "--include-ignored", "--test-threads=1"),
    contract!("guestbook-reseed", TargetScope::Bin, Some("guestbook_reseed"), Include, false, Some(1);
        "--bin", "bentoo", "guestbook_reseed", "--", "--include-ignored", "--test-threads=1"),
    contract!("directory-logkeys", TargetScope::Bin, Some("directory_logkeys"), Include, false, Some(1);
        "--bin", "bentoo", "directory_logkeys", "--", "--include-ignored", "--test-threads=1"),
    contract!("worker-tools", TargetScope::Bin, Some("worker_tools"), Include, false, Some(1);
        "--bin", "bentoo", "worker_tools", "--", "--include-ignored", "--test-threads=1"),
    contract!("worker-dev", TargetScope::Bin, Some("worker_dev"), Include, false, Some(1);
        "--bin", "bentoo", "worker_dev", "--", "--include-ignored", "--test-threads=1"),
    contract!("i18n-packs", TargetScope::Bin, Some("i18n::tests::slides_packs"), Include, false, Some(1);
        "--bin", "bentoo", "i18n::tests::slides_packs", "--", "--include-ignored", "--test-threads=1"),
];

pub(super) fn contracts() -> &'static [Contract] {
    CONTRACTS
}

pub(super) fn by_id(id: &str) -> Option<&'static Contract> {
    CONTRACTS.iter().find(|contract| contract.id == id)
}

pub(super) fn from_cargo_args(args: &[&str]) -> Option<&'static Contract> {
    CONTRACTS
        .iter()
        .find(|contract| contract.original_args == args)
}

fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

fn bounded(text: &str) -> io::Result<()> {
    if text.len() > MAX_OUTPUT
        || text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\r')
        || text.replace("\r\n", "").contains('\r')
    {
        return Err(invalid("unsupported or oversized libtest transcript"));
    }
    Ok(())
}

fn number(text: &str) -> io::Result<usize> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid("invalid libtest count"));
    }
    let value = text.parse::<usize>().map_err(invalid)?;
    if value > MAX_TESTS || value.to_string() != text {
        return Err(invalid("noncanonical or oversized libtest count"));
    }
    Ok(value)
}

fn name_set(names: &[String]) -> io::Result<BTreeSet<&str>> {
    if names.len() > MAX_TESTS {
        return Err(invalid("libtest inventory exceeds test-count bound"));
    }
    let mut set = BTreeSet::new();
    for name in names {
        if name.is_empty()
            || name.chars().any(|c| c.is_control() || c.is_whitespace())
            || !set.insert(name.as_str())
        {
            return Err(invalid("invalid or duplicate libtest test name"));
        }
    }
    Ok(set)
}

/// Parses `--list --format=pretty --color=never` for one sealed test binary.
/// Call separately without ignored filtering and with `--ignored`; passing the
/// run filter to discovery would hide the other tests and lose filtered counts.
pub(super) fn parse_listing(text: &str) -> io::Result<Vec<String>> {
    bounded(text)?;
    let mut names = Vec::new();
    let mut summary = false;
    for line in text.lines().filter(|line| !line.is_empty()) {
        if summary {
            return Err(invalid("unexpected output after libtest listing summary"));
        }
        if let Some(name) = line.strip_suffix(": test") {
            names.push(name.to_owned());
            if names.len() > MAX_TESTS {
                return Err(invalid("libtest inventory exceeds test-count bound"));
            }
            continue;
        }
        let expected = format!(
            "{} {}, 0 benchmarks",
            names.len(),
            if names.len() == 1 { "test" } else { "tests" }
        );
        if line != expected {
            return Err(invalid("unknown libtest listing output or wrong count"));
        }
        summary = true;
    }
    if !summary {
        return Err(invalid("missing libtest listing summary"));
    }
    name_set(&names)?;
    Ok(names)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RunProof {
    pub passed: usize,
    pub failed: usize,
    pub ignored: usize,
    pub measured: usize,
    pub filtered_out: usize,
    /// Actual successful execution order, excluding known default-ignored tests.
    pub executed: Vec<String>,
}

fn summary(line: &str) -> io::Result<[usize; 5]> {
    let body = line
        .strip_prefix("test result: ok. ")
        .ok_or_else(|| invalid("libtest did not report success"))?;
    let (counts, time) = body
        .split_once("; finished in ")
        .ok_or_else(|| invalid("missing libtest completion time"))?;
    let time = time
        .strip_suffix('s')
        .ok_or_else(|| invalid("invalid libtest completion time"))?;
    let (whole, fraction) = time
        .split_once('.')
        .ok_or_else(|| invalid("invalid libtest completion time"))?;
    if whole.is_empty()
        || fraction.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(invalid("invalid libtest completion time"));
    }
    let parts: Vec<_> = counts.split("; ").collect();
    if parts.len() != 5 {
        return Err(invalid("invalid libtest result fields"));
    }
    let mut values = [0; 5];
    for (index, suffix) in [
        " passed",
        " failed",
        " ignored",
        " measured",
        " filtered out",
    ]
    .iter()
    .enumerate()
    {
        values[index] = number(
            parts[index]
                .strip_suffix(*suffix)
                .ok_or_else(|| invalid("invalid libtest result field"))?,
        )?;
    }
    Ok(values)
}

fn test_name(text: &str) -> &str {
    text.strip_suffix(" - should panic").unwrap_or(text)
}

fn warning<'a>(line: &'a str, selected: &BTreeSet<&str>) -> Option<&'a str> {
    let body = line.strip_prefix("test ")?;
    let name = body.strip_suffix(" has been running for over 60 seconds")?;
    selected.contains(name).then_some(name)
}

/// Verifies one successful, bounded, pretty/colorless libtest run against its
/// independently discovered complete and ignored inventories. Exit status and
/// source/artifact freshness are separate mandatory caller checks. A legitimate
/// zero-match artifact is allowed; the caller must reject aggregate zero runs.
pub(super) fn verify_run(
    contract: &Contract,
    all: &[String],
    ignored: &[String],
    transcript: &str,
) -> io::Result<RunProof> {
    bounded(transcript)?;
    let all = name_set(all)?;
    let ignored = name_set(ignored)?;
    if !ignored.is_subset(&all) {
        return Err(invalid(
            "ignored test inventory is not a subset of all tests",
        ));
    }
    let selected: BTreeSet<_> = all
        .iter()
        .copied()
        .filter(|name| {
            contract.filter.is_none_or(|filter| {
                if contract.exact {
                    *name == filter
                } else {
                    name.contains(filter)
                }
            }) && (contract.ignored != IgnoredMode::Only || ignored.contains(name))
        })
        .collect();
    let expected_ignored: BTreeSet<_> = if contract.ignored == IgnoredMode::Default {
        selected.intersection(&ignored).copied().collect()
    } else {
        BTreeSet::new()
    };
    let expected_passed = selected.len() - expected_ignored.len();
    let filtered_out = all.len() - selected.len();
    let mut started = false;
    let mut completed = false;
    let mut seen = BTreeSet::new();
    let mut warned = BTreeSet::new();
    let mut executed = Vec::new();
    let mut pending: Option<&str> = None;
    for line in transcript.lines().filter(|line| !line.is_empty()) {
        if completed {
            return Err(invalid("unexpected output after libtest result"));
        }
        if !started {
            let expected = format!(
                "running {} {}",
                selected.len(),
                if selected.len() == 1 { "test" } else { "tests" }
            );
            if line != expected {
                return Err(invalid("wrong or missing libtest run count"));
            }
            started = true;
            continue;
        }
        if line.starts_with("test result:") {
            if pending.is_some()
                || summary(line)? != [expected_passed, 0, expected_ignored.len(), 0, filtered_out]
                || seen != selected
            {
                return Err(invalid("libtest results differ from discovered inventory"));
            }
            completed = true;
            continue;
        }
        if let Some(name) = warning(line, &selected) {
            if expected_ignored.contains(name) || seen.contains(name) || !warned.insert(name) {
                return Err(invalid("unexpected or repeated libtest timeout warning"));
            }
            continue;
        }
        let (name, result) = if let Some(name) = pending.take() {
            (name, line)
        } else {
            let body = line
                .strip_prefix("test ")
                .ok_or_else(|| invalid("unknown libtest run output"))?;
            let (name, result) = body
                .split_once(" ... ")
                .ok_or_else(|| invalid("unknown libtest test result"))?;
            let name = test_name(name);
            if !selected.contains(name) || seen.contains(name) {
                return Err(invalid("unknown or repeated libtest test result"));
            }
            // Serial libtest prints a name without a newline before running it.
            // Its timeout notice therefore shares that first physical line.
            if result.is_empty() || warning(result, &selected) == Some(name) {
                if expected_ignored.contains(name)
                    || (result.is_empty() && contract.threads != Some(1))
                    || (!result.is_empty() && !warned.insert(name))
                {
                    return Err(invalid("unexpected libtest serial progress"));
                }
                pending = Some(name);
                continue;
            }
            (name, result)
        };
        if expected_ignored.contains(name) {
            if result != "ignored"
                && result
                    .strip_prefix("ignored, ")
                    .is_none_or(|reason| reason.is_empty())
            {
                return Err(invalid("known ignored libtest case was not ignored"));
            }
        } else if result == "ok" {
            executed.push(name.to_owned());
        } else {
            return Err(invalid("libtest case did not pass"));
        }
        if !seen.insert(name) {
            return Err(invalid("repeated libtest test result"));
        }
    }
    if !started || !completed {
        return Err(invalid("missing complete libtest run/result"));
    }
    Ok(RunProof {
        passed: expected_passed,
        failed: 0,
        ignored: expected_ignored.len(),
        measured: 0,
        filtered_out,
        executed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).into()).collect()
    }

    fn test_contract(filter: Option<&'static str>, ignored: IgnoredMode) -> Contract {
        Contract {
            filter,
            ignored,
            ..*by_id("cli").unwrap()
        }
    }

    #[test]
    fn finite_cargo_contracts_are_unique_and_exact() {
        assert_eq!(contracts().len(), 43);
        let mut ids = BTreeSet::new();
        let mut commands = BTreeSet::new();
        for contract in contracts() {
            assert!(ids.insert(contract.id));
            assert!(commands.insert(contract.original_args));
            assert_eq!(by_id(contract.id), Some(contract));
            assert_eq!(from_cargo_args(contract.original_args), Some(contract));
            assert_eq!(
                &contract.original_args[..4],
                ["test", "--locked", "--manifest-path", MANIFEST]
            );
            for index in 0..contract.original_args.len() {
                let mut changed = contract.original_args.to_vec();
                changed.remove(index);
                // Removing the filter from check-runner/workflow-commands is
                // exactly the separately approved default whole-CLI command.
                // It cannot retain the old contract's narrower identity.
                if let Some(other) = from_cargo_args(&changed) {
                    assert_ne!(other.id, contract.id);
                    assert_eq!(other.id, "cli-default");
                    assert_eq!(other.original_args, changed.as_slice());
                }
                let mut changed = contract.original_args.to_vec();
                changed[index] = "UNREVIEWED";
                assert!(from_cargo_args(&changed).is_none());
            }
            for extra in [
                "--skip",
                "--exact",
                "--nocapture",
                "--ignored",
                "--test-threads=2",
                "--workspace",
                "--release",
                "--config",
                "--offline",
            ] {
                let mut changed = contract.original_args.to_vec();
                changed.push(extra);
                assert!(from_cargo_args(&changed).is_none());
            }
        }
        assert!(by_id("runtime").is_none());
        assert!(from_cargo_args(&[
            "test",
            "--locked",
            "--manifest-path",
            "runtime/Cargo.toml",
            "--workspace"
        ])
        .is_none());
    }

    #[test]
    fn ordinary_bounded_threads_and_original_default_remain_distinct_contracts() {
        let bounded = by_id("cli").unwrap();
        let original = by_id("cli-default").unwrap();
        assert_eq!(bounded.scope, TargetScope::All);
        assert_eq!(bounded.ignored, IgnoredMode::Default);
        assert_eq!(bounded.threads, Some(2));
        assert_eq!(&bounded.original_args[4..], ["--", "--test-threads=2"]);
        assert_eq!(original.scope, TargetScope::All);
        assert_eq!(original.ignored, IgnoredMode::Default);
        assert_eq!(original.threads, None);
        assert_eq!(original.original_args.len(), 4);
        assert_eq!(from_cargo_args(original.original_args), Some(original));
        assert_eq!(from_cargo_args(bounded.original_args), Some(bounded));
    }

    #[test]
    fn operator_ci_contracts_keep_complete_ignored_suites_and_one_thread_only() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let workflow = std::fs::read_to_string(root.join(".github/workflows/ci.yml")).unwrap();
        for (id, filter) in [
            ("directory-lever", "directory_lever"),
            ("guestbook-reseed", "guestbook_reseed"),
        ] {
            let contract = by_id(id).unwrap();
            assert_eq!(contract.scope, TargetScope::Bin);
            assert_eq!(contract.filter, Some(filter));
            assert_eq!(contract.ignored, IgnoredMode::Include);
            assert!(!contract.exact);
            assert_eq!(contract.threads, Some(1));
            let expected = [
                "test",
                "--locked",
                "--manifest-path",
                MANIFEST,
                "--bin",
                "bentoo",
                filter,
                "--",
                "--include-ignored",
                "--test-threads=1",
            ];
            assert_eq!(contract.original_args, expected);
            let line = format!("run: cargo {}", expected.join(" "));
            assert_eq!(
                workflow
                    .lines()
                    .filter(|value| value.trim() == line)
                    .count(),
                1,
                "the actual CI must run the complete finite {id} contract"
            );
            for (old, replacement) in [
                ("--include-ignored", "--ignored"),
                ("--test-threads=1", "--test-threads=2"),
                ("--bin", "--test"),
                (filter, "UNREVIEWED_FILTER"),
            ] {
                let altered = expected.map(|arg| if arg == old { replacement } else { arg });
                assert!(
                    from_cargo_args(&altered).is_none(),
                    "unapproved {id} variant"
                );
            }
            let mut shell = expected.to_vec();
            shell.extend(["&&", "node", "UNREVIEWED"]);
            assert!(from_cargo_args(&shell).is_none());
        }
        assert_eq!(
            by_id("directory-devvars").unwrap().filter,
            Some("directory_devvars")
        );
        assert_eq!(
            by_id("guestbook-archive").unwrap().filter,
            Some("guestbook_ops")
        );
    }

    #[test]
    fn migration19_ci_appends_three_complete_suites_without_changing_previous_slots() {
        assert_eq!(
            contracts()
                .iter()
                .take(39)
                .map(|contract| contract.id)
                .collect::<Vec<_>>(),
            [
                "cli",
                "cli-default",
                "release-artifacts",
                "source-files",
                "model-keys",
                "display-table",
                "home-release",
                "ci-tier-parity",
                "script-tests",
                "codegen",
                "site-host",
                "site-inventory",
                "site-prepare",
                "site-verify",
                "home-serve",
                "deck-check",
                "signin-serve",
                "home-hosting",
                "home-build",
                "home-signing",
                "home-signing-rows",
                "webext-pack",
                "webext-id",
                "signin-signing",
                "history-backfill",
                "id-pages",
                "qr-page",
                "guestbook",
                "deck-assets",
                "legacy-shell-gate",
                "affected-plan",
                "check-runner",
                "workflow-commands",
                "pins-browser-controls",
                "dev-browser",
                "directory-devvars",
                "guestbook-archive",
                "directory-lever",
                "guestbook-reseed"
            ]
        );
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let workflow = std::fs::read_to_string(root.join(".github/workflows/ci.yml")).unwrap();
        for (at, id, filter) in [
            (39, "directory-logkeys", "directory_logkeys"),
            (40, "worker-tools", "worker_tools"),
            (41, "worker-dev", "worker_dev"),
            (42, "i18n-packs", "i18n::tests::slides_packs"),
        ] {
            let contract = by_id(id).unwrap();
            assert_eq!(contracts()[at], *contract);
            assert_eq!(contract.scope, TargetScope::Bin);
            assert_eq!(contract.filter, Some(filter));
            assert_eq!(contract.ignored, IgnoredMode::Include);
            assert!(!contract.exact);
            assert_eq!(contract.threads, Some(1));
            let expected = [
                "test",
                "--locked",
                "--manifest-path",
                MANIFEST,
                "--bin",
                "bentoo",
                filter,
                "--",
                "--include-ignored",
                "--test-threads=1",
            ];
            assert_eq!(contract.original_args, expected);
            let line = format!("run: cargo {}", expected.join(" "));
            assert_eq!(
                workflow
                    .lines()
                    .filter(|value| value.trim() == line)
                    .count(),
                1,
                "the actual CI must execute the complete {id} suite"
            );
            for index in [6, 8, 9] {
                let mut missing = expected.to_vec();
                missing.remove(index);
                assert!(
                    from_cargo_args(&missing).is_none(),
                    "partial {id} command received credit"
                );
            }
            let mut widened = expected.to_vec();
            widened.extend(["&&", "node", "UNREVIEWED"]);
            assert!(from_cargo_args(&widened).is_none());
        }
    }

    #[test]
    fn contract_fields_preserve_exact_cargo_scope_and_harness_semantics() {
        for contract in contracts() {
            let mut args = contract.original_args[4..].iter().copied();
            match contract.scope {
                TargetScope::All => {}
                TargetScope::Bin => {
                    assert_eq!(args.next(), Some("--bin"));
                    assert_eq!(args.next(), Some("bentoo"));
                }
                TargetScope::Integration(target) => {
                    assert_eq!(args.next(), Some("--test"));
                    assert_eq!(args.next(), Some(target));
                }
            }
            if let Some(filter) = contract.filter {
                assert_eq!(args.next(), Some(filter));
            }
            let harness: Vec<_> = args.collect();
            let mut expected = Vec::new();
            if contract.ignored != IgnoredMode::Default
                || contract.exact
                || contract.threads.is_some()
            {
                expected.push("--");
            }
            match contract.ignored {
                IgnoredMode::Default => {}
                IgnoredMode::Include => expected.push("--include-ignored"),
                IgnoredMode::Only => expected.push("--ignored"),
            }
            if contract.exact {
                expected.push("--exact");
            }
            if let Some(threads) = contract.threads {
                expected.push(match threads {
                    1 => "--test-threads=1",
                    2 => "--test-threads=2",
                    _ => panic!("unreviewed harness concurrency"),
                });
            }
            assert_eq!(harness, expected, "{}", contract.id);
        }
    }

    #[test]
    fn full_listing_requires_exact_count_unique_names_and_no_benchmarks() {
        assert_eq!(
            parse_listing("α::test: test\r\nother: test\r\n\r\n2 tests, 0 benchmarks\r\n").unwrap(),
            names(&["α::test", "other"])
        );
        assert_eq!(
            parse_listing("one: test\n\n1 test, 0 benchmarks\n").unwrap(),
            names(&["one"])
        );
        assert!(parse_listing("0 tests, 0 benchmarks\n").unwrap().is_empty());
        for text in [
            "",
            "a: test\n",
            "a: test\n0 tests, 0 benchmarks\n",
            "a: test\na: test\n2 tests, 0 benchmarks\n",
            "b: benchmark\n0 tests, 1 benchmark\n",
            "0 tests, 0 benchmarks\nforged: test\n",
            "0 tests, 0 benchmarks\n0 tests, 0 benchmarks\n",
            "one: test\n1 tests, 0 benchmarks\n",
            "\u{1b}[32m0 tests, 0 benchmarks\n",
            "name with space: test\n1 test, 0 benchmarks\n",
            "0 tests, 0 benchmarks\r",
        ] {
            assert!(parse_listing(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn default_include_and_only_preserve_real_ignored_semantics() {
        let all = names(&["mod::a", "mod::b", "other"]);
        let ignored = names(&["mod::b"]);
        let default = "\nrunning 2 tests\ntest mod::a ... ok\ntest mod::b ... ignored, browser required\n\ntest result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 1 filtered out; finished in 0.02s\n";
        let proof = verify_run(
            &test_contract(Some("mod::"), IgnoredMode::Default),
            &all,
            &ignored,
            default,
        )
        .unwrap();
        assert_eq!(proof.executed, names(&["mod::a"]));
        assert_eq!(proof.ignored, 1);
        let included = default.replace("ignored, browser required", "ok").replace(
            "1 passed; 0 failed; 1 ignored",
            "2 passed; 0 failed; 0 ignored",
        );
        assert_eq!(
            verify_run(
                &test_contract(Some("mod::"), IgnoredMode::Include),
                &all,
                &ignored,
                &included
            )
            .unwrap()
            .passed,
            2
        );
        assert!(verify_run(
            &test_contract(Some("mod::"), IgnoredMode::Include),
            &all,
            &ignored,
            default
        )
        .is_err());
        let only = "running 1 test\ntest mod::b ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.01s\n";
        assert_eq!(
            verify_run(
                &test_contract(Some("mod::"), IgnoredMode::Only),
                &all,
                &ignored,
                only
            )
            .unwrap()
            .executed,
            names(&["mod::b"])
        );
        assert!(verify_run(
            &test_contract(Some("mod::"), IgnoredMode::Default),
            &all,
            &ignored,
            only
        )
        .is_err());
        assert!(verify_run(
            &test_contract(None, IgnoredMode::Default),
            &all,
            &names(&["unknown"]),
            default
        )
        .is_err());
    }

    #[test]
    fn exact_filters_and_unmatched_artifact_zero_are_distinct_from_empty_credit() {
        let all = names(&["one", "one_more"]);
        let contract = Contract {
            exact: true,
            ..test_contract(Some("one"), IgnoredMode::Include)
        };
        let text = "running 1 test\ntest one ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.01s\n";
        assert_eq!(verify_run(&contract, &all, &[], text).unwrap().passed, 1);
        assert!(verify_run(
            &Contract {
                exact: false,
                ..contract
            },
            &all,
            &[],
            text
        )
        .is_err());
        let zero = "running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.00s\n";
        let zero_proof = verify_run(
            &test_contract(Some("unmatched"), IgnoredMode::Include),
            &all,
            &[],
            zero,
        )
        .unwrap();
        assert_eq!(zero_proof.passed, 0);
        assert!(zero_proof.executed.is_empty());
        assert!(verify_run(&test_contract(None, IgnoredMode::Include), &all, &[], zero).is_err());
    }

    #[test]
    fn pretty_results_require_every_discovered_case_exactly_once() {
        let all = names(&["a", "b"]);
        let contract = test_contract(None, IgnoredMode::Include);
        let text = "running 2 tests\ntest b - should panic ... ok\ntest a ... ok\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
        assert_eq!(
            verify_run(&contract, &all, &[], text).unwrap().executed,
            names(&["b", "a"])
        );
        for mutant in [text.replace("test a ... ok\n", ""), text.replace("test a ... ok", "test b ... ok"), text.replace("test a ... ok", "test unknown ... ok"), text.replace("test a ... ok", "test a ... FAILED"), text.replace("test a ... ok", "test a ... ignored"), text.replace("2 passed", "1 passed"), text.replace("0 failed", "1 failed"), text.replace("0 measured", "1 measured"), text.replace("0 filtered out", "1 filtered out"), text.replace("running 2 tests", "running 0 tests"), text.replace("test result: ok.", "test result: FAILED."), format!("{text}test a ... ok\n"), format!("{text}{text}"), text.replace("test a ... ok", "test a ... ok\nSKIP source suite"), text.replace("test a ... ok", "test a ... ok\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s")] {
            assert!(verify_run(&contract, &all, &[], &mutant).is_err(), "{mutant:?}");
        }
        for inventory in [names(&["a", "a"]), names(&["a\nforged", "b"])] {
            assert!(verify_run(&contract, &inventory, &[], text).is_err());
        }
    }

    #[test]
    fn known_long_test_warnings_preserve_serial_and_parallel_results() {
        let all = names(&["long"]);
        let contract = test_contract(None, IgnoredMode::Include);
        let text = "running 1 test\ntest long has been running for over 60 seconds\ntest long ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 61.03s\n";
        assert_eq!(verify_run(&contract, &all, &[], text).unwrap().passed, 1);
        let serial = text
            .replace("test long has been", "test long ... test long has been")
            .replace("test long ... ok", "ok");
        assert_eq!(
            verify_run(
                &Contract {
                    threads: Some(1),
                    ..contract
                },
                &all,
                &[],
                &serial
            )
            .unwrap()
            .passed,
            1
        );
        for mutant in [
            text.replace("long has been", "unknown has been"),
            text.replace("60 seconds", "20 seconds"),
            text.replace(
                "test long ... ok",
                "test long ... ok\ntest long has been running for over 60 seconds",
            ),
            text.replace(
                "test long ... ok",
                "test long has been running for over 60 seconds\ntest long ... ok",
            ),
        ] {
            assert!(verify_run(&contract, &all, &[], &mutant).is_err());
        }
    }

    #[test]
    fn truncated_ansi_terse_json_and_malformed_times_do_not_become_proofs() {
        let contract = test_contract(None, IgnoredMode::Include);
        let all = names(&["a"]);
        let text = "running 1 test\ntest a ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n";
        for mutant in [
            String::new(),
            "running 1 test\ntest a ... ok\n".into(),
            text.replace("test a ... ok", "."),
            text.replace("ok\n", "\u{1b}[32mok\n"),
            text.replace("0.01s", "NaNs"),
            text.replace("0.01s", "0.01s; forged"),
            text.replace("1 passed", "01 passed"),
            text.replace("1 passed", "100001 passed"),
            text.replace("test a ... ok", "{\"event\":\"ok\"}"),
        ] {
            assert!(
                verify_run(&contract, &all, &[], &mutant).is_err(),
                "{mutant:?}"
            );
        }
        assert!(parse_listing(&"x".repeat(MAX_OUTPUT + 1)).is_err());
    }
}
