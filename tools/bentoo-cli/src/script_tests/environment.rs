// SPDX-License-Identifier: MIT
//! Default-only source variants must never silently ignore caller overrides.
use super::*;
use std::collections::BTreeSet;

pub(super) fn keys(name: &str) -> &'static [&'static str] {
    match name {
        "sync" => &["SEEDS", "SEED_ONLY", "DBG_EL", "STEPS", "ACTORS"],
        "dash-canvassync" => &["SEEDS", "SEED_ONLY", "STEPS", "DIFF_WIDTH", "ACTORS"],
        "dash-sync" => &[
            "SEEDS",
            "SEED_ONLY",
            "STEPS",
            "DIFF_WIDTH",
            "ACTORS",
            "DBG_NODE",
            "TRACE_SHAPE",
            "TRACE_ORDER",
        ],
        "sync-spaces" | "sync-type" => &["SEEDS", "STEPS", "ACTORS", "STRICT"],
        "draw-svg" => &["PAGES", "SEED"],
        _ => &[],
    }
}
fn supplied<'a>(
    names: impl Iterator<Item = &'a str>,
    present: impl Fn(&str) -> bool,
) -> BTreeSet<&'static str> {
    names
        .flat_map(keys)
        .copied()
        .filter(|key| present(key))
        .collect()
}
pub(super) fn check<'a>(names: impl Iterator<Item = &'a str>) -> io::Result<()> {
    let supplied = supplied(names, |key| std::env::var_os(key).is_some());
    if !supplied.is_empty() {
        return Err(invalid(format!("unsupported ambient source-test variant: {}; only the reviewed default variant is admitted; remove these overrides rather than treating a default result as strict/custom evidence",supplied.into_iter().collect::<Vec<_>>().join(", "))));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_original_environment_read_has_an_independent_default_variant_contract() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let pattern =
            regex::Regex::new(r"\bprocess\s*\.\s*env\s*\.\s*([A-Za-z_$][A-Za-z0-9_$]*)").unwrap();
        for rig in TESTS {
            let source =
                fs::read_to_string(root.join(format!("scripts/test-{}.ts", rig.name))).unwrap();
            let actual = pattern
                .captures_iter(&source)
                .map(|m| m[1].to_string())
                .filter(|key| key != "TZ")
                .collect::<BTreeSet<_>>();
            let expected = keys(rig.name)
                .iter()
                .map(|key| key.to_string())
                .collect::<BTreeSet<_>>();
            assert_eq!(
                actual, expected,
                "new environment reads require a reviewed variant contract: {}",
                rig.name
            );
        }
        for name in [
            "sync-fixtures.ts",
            "sync-fixtures-spaces.ts",
            "sync-fixtures-type.ts",
        ] {
            let source = fs::read_to_string(root.join("scripts/lib").join(name)).unwrap();
            assert!(
                !pattern.is_match(&source),
                "{name} added an unreviewed inherited variant"
            );
        }
    }
    #[test]
    fn variant_presence_is_selected_scoped_and_values_are_never_logged() {
        let selected = ["sync-spaces"].into_iter();
        assert_eq!(
            supplied(selected, |key| key == "STRICT"),
            BTreeSet::from(["STRICT"])
        );
        assert!(supplied(["draw-svg"].into_iter(), |key| key == "STRICT").is_empty());
        assert!(supplied(["sync-spaces"].into_iter(), |key| key == "TZ").is_empty());
        assert!(supplied(["form-seal"].into_iter(), |_| true).is_empty());
        let all = supplied(TESTS.iter().map(|rig| rig.name), |_| true);
        assert_eq!(all.len(), 12);
        assert!(
            all.contains("TRACE_ORDER") && all.contains("TRACE_SHAPE") && all.contains("DBG_NODE")
        );
    }
}
