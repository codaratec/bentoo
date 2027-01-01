// SPDX-License-Identifier: MIT
//! Source-pinned counter names, over the existing completion protocol.
use super::*;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NamedSourceCounters {
    TypeChrome,
    TypeLive,
    DashXlsxIndependent,
    FormRustRuntime,
    DashSessionReplace,
    DashXlsxPackage,
    DashXlsxMetadata,
    TypeRustMath,
    TypeRustPagination,
    SpacesSaveRevisions,
    SpacesMentions,
    StarterDeck,
    DashRustPivot,
    RustApps,
    DocIndex,
    I18nCoverage,
    PeopleTiers,
    DiskChange,
    SpacesRustRuntime,
    TalkRustText,
    DrawRustRouting,
    SpacesRustCalc,
    MailRustSearch,
}
/// The completion protocol over a reviewed rig's own counter names. The entry
/// itself is already authenticated by the registry pin; the names must be plain
/// identifiers, so they can only read the rig's lexical counters.
pub(crate) fn source_entry_with_counter_names(
    source: &str,
    checks: &str,
    failures: &str,
    terminal_token: Option<&str>,
) -> io::Result<String> {
    let plain = |name: &str| {
        !name.is_empty()
            && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    if !plain(checks) || !plain(failures) || checks == failures {
        return Err(invalid(
            "reviewed counter names must be distinct plain identifiers",
        ));
    }
    if terminal_token.is_some_and(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Err(invalid(
            "named counter profile has the wrong terminal registration",
        ));
    }
    let body = source
        .strip_prefix("#!")
        .and_then(|_| source.split_once('\n').map(|(_, rest)| rest))
        .unwrap_or(source);
    if let Some(token) = terminal_token {
        let token = serde_json::to_string(token).map_err(invalid)?;
        Ok(format!("__bentooSetTerminalCapture({token}, () => ({{checks:{checks}, failures:{failures}}}));\n{body}\n;__bentooTerminalFallthrough();\n"))
    } else {
        Ok(format!(
            "{body}\n;__bentooDone({{checks:{checks}, failures:{failures}}});\n"
        ))
    }
}
pub(crate) fn source_entry_with_named_counters(
    source: &str,
    profile: NamedSourceCounters,
    terminal_token: Option<&str>,
) -> io::Result<String> {
    if profile == NamedSourceCounters::StarterDeck {
        // The original has only a `failures` counter; its 18 `ok()` call sites
        // are a fixed, pinned property of this complete reviewed body.
        if format!(
            "{:x}",
            Sha256::digest(source.replace("\r\n", "\n").as_bytes())
        ) != "e587836db2f12bdc167b7b9ba4c9c76f20cbbbf91475b86dee97b200b37d67a2"
            || terminal_token.is_some()
        {
            return Err(invalid(
                "starter deck named counters require the complete reviewed original body",
            ));
        }
        let body = source
            .strip_prefix("#!")
            .and_then(|_| source.split_once('\n').map(|(_, rest)| rest))
            .unwrap_or(source);
        return Ok(format!(
            "{body}\n;__bentooDone({{checks:18, failures:failures}});\n"
        ));
    }
    if profile == NamedSourceCounters::DocIndex {
        // The original rig only counts `failed`; 89 checks are the pinned
        // contract of its 3 constant checks, 2 corpus checks, and 7 checks per
        // fixture case plus 7 verbatim-text checks over the authenticated
        // `home/fixtures/expected.json` corpus.
        if format!(
            "{:x}",
            Sha256::digest(source.replace("\r\n", "\n").as_bytes())
        ) != "1726369b4e4aea6093bd2a4226d6762fc5cd6a7826d495b2712ba0c666e0b56c"
            || terminal_token.is_some()
        {
            return Err(invalid(
                "doc-index named counters require the complete reviewed adapted exit body",
            ));
        }
        let body = source
            .strip_prefix("#!")
            .and_then(|_| source.split_once('\n').map(|(_, rest)| rest))
            .unwrap_or(source);
        return Ok(format!(
            "{body}\n;__bentooDone({{checks:89, failures:failed}});\n"
        ));
    }
    if profile == NamedSourceCounters::PeopleTiers {
        // The original rig counts only its module-level `failures`; its checks
        // are the pinned row count plus one exercise per reviewed mutant, and
        // the reviewed exit is the doc-index-style conditional failure exit.
        if format!(
            "{:x}",
            Sha256::digest(source.replace("\r\n", "\n").as_bytes())
        ) != "0db9a449be25e345007a5c8bd695c1d45a45dcda06ecc4b353c2c1e54f1c7753"
            || terminal_token.is_some()
        {
            return Err(invalid(
                "people-tiers named counters require the complete reviewed adapted body",
            ));
        }
        let body = source
            .strip_prefix("#!")
            .and_then(|_| source.split_once('\n').map(|(_, rest)| rest))
            .unwrap_or(source);
        return Ok(format!(
            "{body}\n;__bentooDone({{checks:ROWS.length + MUTANTS.length, failures:failures}});\n"
        ));
    }
    if profile == NamedSourceCounters::DiskChange {
        // The reviewed rig counts its assertions inside suite(); the module
        // scope holds `real` (the unmutated run's tallies) and `failed` (the
        // total across the control, the pin check and the mutants). The
        // terminal getter observes them at the reviewed exit.
        if format!(
            "{:x}",
            Sha256::digest(source.replace("\r\n", "\n").as_bytes())
        ) != "1710df9fee11558abd9d1551a24c67b7065964517672767f50ec3f23a2b90303"
            || terminal_token.is_none()
        {
            return Err(invalid(
                "disk-change named counters require the complete reviewed adapted body",
            ));
        }
        let body = source
            .strip_prefix("#!")
            .and_then(|_| source.split_once('\n').map(|(_, rest)| rest))
            .unwrap_or(source);
        let token = serde_json::to_string(terminal_token.unwrap()).map_err(invalid)?;
        return Ok(format!(
            "__bentooSetTerminalCapture({token}, () => ({{checks:real.checks + 1, failures:failed}}));\n{body}\n;__bentooTerminalFallthrough();\n"
        ));
    }
    let (pin, checks, failures, terminal) = match profile {
        NamedSourceCounters::DocIndex => unreachable!("doc-index handled above"),
        NamedSourceCounters::PeopleTiers => unreachable!("people-tiers handled above"),
        NamedSourceCounters::DiskChange => unreachable!("disk-change handled above"),
        NamedSourceCounters::TypeChrome => (
            "3cfaf3dd2fd3b49f5dbc589c536f16c6ad518508c82ee434341f980f1c991930",
            "checks",
            "bad",
            false,
        ),
        // esbuild warns on the original `=== null ?? true` at the final check:
        // the boolean comparison can never be nullish, so the operator is a
        // no-op and the warning cannot change the assertion result.
        NamedSourceCounters::TypeLive => (
            "45a93de38c47ac70901bfddd260e8de54add2413430f58d6aea9f34ba1bb7209",
            "checks",
            "bad",
            false,
        ),
        // These three complete assert-only rigs count their own assertions in
        // the reviewed assertion shim; the node assertion count is part of the
        // worker's own completion protocol, never a replacement for the rig.
        NamedSourceCounters::DashXlsxIndependent => (
            "1ee03992dbe8722e59574781f5460f1205d7d8709bf5cd56d3859db9ab931ce9",
            "globalThis.__bentooNodeAssertions",
            "0",
            false,
        ),
        NamedSourceCounters::FormRustRuntime => (
            "e3b5b04af8fd04861e3a4a721e58b3f7198fcbfa3cab330288e72811f889177e",
            "checks + globalThis.__bentooNodeAssertions",
            "0",
            false,
        ),
        NamedSourceCounters::DashSessionReplace => (
            "43d7fc5dc535253a1ae701616f8622e51477c1836944c2fa5d44eb461adb2596",
            "checks + globalThis.__bentooNodeAssertions",
            "0",
            false,
        ),
        // These four complete assert-importing rigs increment their own `checks`
        // counter once per assertion; the assertion shim also counts each
        // `node:assert` call, so the rig's own counter is the exact tally.
        NamedSourceCounters::DashXlsxPackage => (
            "95fff81daffebaf3ce929ddee5a8c74865af372ec30a791fd3910ce099702060",
            "checks",
            "0",
            false,
        ),
        NamedSourceCounters::DashXlsxMetadata => (
            "d9555ee05eb92bdff738d8d428fb05e2498f01381ba41a26c529b0563596f73d",
            "checks",
            "0",
            false,
        ),
        NamedSourceCounters::TypeRustMath => (
            "cad922852d0a08caf6797aff74b1841ef69cc97fcf2ffa9c5493e8a3f825a66f",
            "checks",
            "0",
            false,
        ),
        NamedSourceCounters::TypeRustPagination => (
            "b3cc6e48738e75ceb62503ce2356ab7fde411bf514ff01e5ce6fa79cb31a9c07",
            "checks",
            "0",
            false,
        ),
        NamedSourceCounters::SpacesSaveRevisions => (
            "93bded50737f8f16ecaf2214369671d48569a02be5f6ce96ffcd1fa20d12c195",
            "globalThis.__bentooNodeAssertions",
            "0",
            false,
        ),
        NamedSourceCounters::SpacesMentions => (
            "1488cd30dcfb9eca8e9e76ae30b173efe098feae97fabe6eda06b7e1320841f9",
            "ran",
            "failed",
            true,
        ),
        NamedSourceCounters::DashRustPivot => (
            "f86e1d0a9e863ab552d95646735940e13f5c1c66797572c71b5bceb476d3eb4e",
            "globalThis.__bentooNodeAssertions",
            "0",
            false,
        ),
        NamedSourceCounters::RustApps => (
            "a52cc9286ee5d87436c7a871e29e91af0b7613f50a2d161016c9e9db7d25de89",
            "globalThis.__bentooNodeAssertions",
            "0",
            false,
        ),
        // These two differential rust-runtime rigs increment their own `checks`
        // counter once per reviewed comparison; the assertion shim also counts
        // each `node:assert` call, so the rig's own counter is the exact tally.
        NamedSourceCounters::SpacesRustRuntime => (
            "61baa04a705033d6d1592b122a4f23b91b7b45e0d7dee735cf960905dccd4590",
            "checks",
            "0",
            false,
        ),
        NamedSourceCounters::TalkRustText => (
            "9d449104c3ba1aefa997c9257edf619b3172421bbf2fea935e3f648f29c360da",
            "checks",
            "0",
            false,
        ),
        // This differential rust rig increments its own `checks` counter once
        // per reviewed comparison; the assertion shim also counts each
        // `node:assert` call, so the rig's own counter is the exact tally.
        NamedSourceCounters::DrawRustRouting => (
            "8043436ba38bd0bb40121ad3dc81689b2fd7bc728175a329a6b55d64f4d6f66e",
            "checks",
            "0",
            false,
        ),
        // This differential rust rig increments its own `checks` counter once
        // per reviewed comparison; the assertion shim also counts each
        // `node:assert` call, so the rig's own counter is the exact tally.
        NamedSourceCounters::SpacesRustCalc => (
            "e480c36efb0e481f2dcd5d6cf26f2113e761661a7c3c754f4a85312247c1fc52",
            "checks",
            "0",
            false,
        ),
        // This differential rust rig increments its own `checks` counter once
        // per reviewed comparison; the assertion shim also counts each
        // `node:assert` call, so the rig's own counter is the exact tally.
        NamedSourceCounters::MailRustSearch => (
            "e858850cf2391afa43799e09101c89e9354dc3f4ed01cb20ba5b328326daab31",
            "checks",
            "0",
            false,
        ),
        // The coverage gate counts its own locale/pack gates once each; the
        // boolean `failed` reports every below-coverage locale or pack.
        NamedSourceCounters::I18nCoverage => (
            "19950eaa3bde05d9f4404aabf2cc795f9034be149f72db8835fbbc8e9382af7f",
            "LOCALES.length + packs.length",
            "failed ? LOCALES.length + packs.length : 0",
            false,
        ),
        NamedSourceCounters::StarterDeck => unreachable!("handled above"),
    };
    if format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    ) != pin
    {
        return Err(invalid(
            "named source counters require the complete reviewed original body",
        ));
    }
    if terminal != terminal_token.is_some()
        || terminal_token
            .is_some_and(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(invalid(
            "named counter profile has the wrong terminal registration",
        ));
    }
    let body = source
        .strip_prefix("#!")
        .and_then(|_| source.split_once('\n').map(|(_, rest)| rest))
        .unwrap_or(source);
    if let Some(token) = terminal_token {
        let token = serde_json::to_string(token).map_err(invalid)?;
        Ok(format!("__bentooSetTerminalCapture({token}, () => ({{checks:{checks}, failures:{failures}}}));\n{body}\n;__bentooTerminalFallthrough();\n"))
    } else {
        Ok(format!(
            "{body}\n;__bentooDone({{checks:{checks}, failures:{failures}}});\n"
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_counter_profiles_keep_original_bodies_and_do_not_accept_changed_or_crossed_sources() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let token = "a".repeat(64);
        for (file, profile, terminal) in [
            (
                "scripts/test-type-chrome.ts",
                NamedSourceCounters::TypeChrome,
                None,
            ),
            (
                "scripts/test-type-live.ts",
                NamedSourceCounters::TypeLive,
                None,
            ),
            (
                "scripts/test-dash-xlsx-independent.ts",
                NamedSourceCounters::DashXlsxIndependent,
                None,
            ),
            (
                "scripts/test-form-rust-runtime.ts",
                NamedSourceCounters::FormRustRuntime,
                None,
            ),
            (
                "scripts/test-dash-session-replace.ts",
                NamedSourceCounters::DashSessionReplace,
                None,
            ),
            (
                "scripts/test-dash-xlsx-package.ts",
                NamedSourceCounters::DashXlsxPackage,
                None,
            ),
            (
                "scripts/test-dash-xlsx-metadata.ts",
                NamedSourceCounters::DashXlsxMetadata,
                None,
            ),
            (
                "scripts/test-type-rust-math.ts",
                NamedSourceCounters::TypeRustMath,
                None,
            ),
            (
                "scripts/test-type-rust-pagination.ts",
                NamedSourceCounters::TypeRustPagination,
                None,
            ),
            (
                "scripts/test-spaces-save-revisions.ts",
                NamedSourceCounters::SpacesSaveRevisions,
                None,
            ),
            (
                "scripts/test-spaces-mentions.ts",
                NamedSourceCounters::SpacesMentions,
                Some(token.as_str()),
            ),
            (
                "scripts/test-slides-starterdeck.ts",
                NamedSourceCounters::StarterDeck,
                None,
            ),
            (
                "scripts/test-doc-index.mjs",
                NamedSourceCounters::DocIndex,
                None,
            ),
        ] {
            let original = fs::read_to_string(root.join(file)).unwrap();
            let source = if profile == NamedSourceCounters::DocIndex {
                original.replace(
                    "process.exit(failed ? 1 : 0)",
                    "if (failed) process.exit(1)",
                )
            } else {
                original
            };
            let wrapped = source_entry_with_named_counters(&source, profile, terminal).unwrap();
            let body = source
                .strip_prefix("#!")
                .and_then(|_| source.split_once('\n').map(|(_, r)| r))
                .unwrap_or(&source);
            assert!(wrapped.contains(body));
            assert_eq!(wrapped.matches(body).count(), 1);
            assert!(source_entry_with_named_counters(
                &(source.clone() + "\n// changed"),
                profile,
                terminal
            )
            .is_err());
            assert!(source_entry_with_named_counters(
                &source,
                profile,
                if terminal.is_some() {
                    None
                } else {
                    Some(token.as_str())
                }
            )
            .is_err());
        }
    }

    #[test]
    fn i18n_coverage_profile_pins_the_reviewed_adapted_body() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let token = "a".repeat(64);
        let original = fs::read_to_string(root.join("scripts/test-i18n-coverage.mjs")).unwrap();
        // The profile pins the reviewed adapted body; the original and any
        // other drift must be refused.
        assert!(source_entry_with_named_counters(
            &original,
            NamedSourceCounters::I18nCoverage,
            None
        )
        .is_err());
        assert!(source_entry_with_named_counters(
            &original,
            NamedSourceCounters::I18nCoverage,
            Some(token.as_str())
        )
        .is_err());
        let mut packs = fs::read_dir(root.join("slides/src/i18n/packs"))
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".ts"))
            .collect::<Vec<_>>();
        packs.sort();
        assert_eq!(packs.len(), 22);
        let mut imports = vec![
            "import { PACKED, PACKED_LOCALES } from '../slides/src/i18n/packed.ts'".to_string(),
        ];
        for pack in &packs {
            imports.push(format!(
                "import * as pack_{} from '../slides/src/i18n/packs/{pack}'",
                pack.trim_end_matches(".ts")
            ));
        }
        imports.push(format!(
            "const packModules = {{{}}}",
            packs
                .iter()
                .map(|pack| format!("'{}':pack_{}", pack, pack.trim_end_matches(".ts")))
                .collect::<Vec<_>>()
                .join(",")
        ));
        let adapted = original
            .replace("\r\n", "\n")
            .replace("import { pathToFileURL } from 'node:url'\n", "")
            .replace(
                "const { PACKED, PACKED_LOCALES } = await import(pathToFileURL(join(coreDir, 'packed.ts')).href)\n",
                &format!("{}\n", imports.join("\n")),
            )
            .replace(
                "  const mod = await import(pathToFileURL(join(packDir, f)).href)\n",
                "  const mod = packModules[f]\n",
            );
        let wrapped =
            source_entry_with_named_counters(&adapted, NamedSourceCounters::I18nCoverage, None)
                .unwrap();
        assert_eq!(wrapped.matches(&adapted).count(), 1);
        assert!(wrapped.contains(
            ";__bentooDone({checks:LOCALES.length + packs.length, failures:failed ? LOCALES.length + packs.length : 0});"
        ));
        assert!(source_entry_with_named_counters(
            &(adapted + "\n// changed"),
            NamedSourceCounters::I18nCoverage,
            None
        )
        .is_err());
    }
}
