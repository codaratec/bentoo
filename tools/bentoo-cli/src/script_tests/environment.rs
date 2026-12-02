// SPDX-License-Identifier: MIT
//! Explicit reviewed source variants; ambient overrides are never inherited.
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
        return Err(invalid(format!("unsupported ambient source-test variant: {}; remove these overrides and use an explicitly reviewed CLI variant rather than treating a default result as strict/custom evidence",supplied.into_iter().collect::<Vec<_>>().join(", "))));
    }
    Ok(())
}

#[derive(Default, Debug)]
struct Requested {
    seeds: Option<usize>,
    steps: Option<usize>,
    actors: Option<usize>,
}
impl Requested {
    fn any(&self) -> bool {
        self.seeds.is_some() || self.steps.is_some() || self.actors.is_some()
    }
    fn set(&mut self, flag: &str, value: &str) -> io::Result<()> {
        if value.is_empty()
            || !value.bytes().all(|byte| byte.is_ascii_digit())
            || value.starts_with('0')
        {
            return Err(invalid(
                "source variant values must be canonical positive decimal integers",
            ));
        }
        let value = value.parse::<usize>().map_err(invalid)?;
        let slot = match flag {
            "--seeds" => &mut self.seeds,
            "--steps" => &mut self.steps,
            "--actors" => &mut self.actors,
            _ => return Err(invalid("unknown source variant flag")),
        };
        if slot.replace(value).is_some() {
            return Err(invalid(format!("repeated source variant option {flag}")));
        }
        Ok(())
    }
    fn resolve(&self, name: Option<&str>) -> io::Result<Option<&'static Variant>> {
        if !self.any() {
            return Ok(None);
        }
        let name = name.ok_or_else(|| invalid("source variant options require one --test NAME"))?;
        let defaults = match name {
            "sync" => (40, 140, 3),
            "sync-spaces" | "sync-type" => (120, 60, 3),
            _ => return Err(invalid("this source rig has no reviewed explicit variant")),
        };
        let effective = (
            self.seeds.unwrap_or(defaults.0),
            self.steps.unwrap_or(defaults.1),
            self.actors.unwrap_or(defaults.2),
        );
        VARIANTS
            .iter()
            .find(|variant| variant.name == name && effective == (variant.seeds, variant.steps, variant.actors))
            .map(Some)
            .ok_or_else(|| invalid("unreviewed source variant; admitted: sync --seeds 300; sync-spaces/type --seeds 250 --steps 80 --actors 4; STRICT and custom/debug variants remain blocked"))
    }
}

#[derive(Default, Debug)]
pub(super) struct Arguments {
    pub root: Option<std::path::PathBuf>,
    pub selected: Option<String>,
    pub all: bool,
    pub list: bool,
    pub timezones: Vec<String>,
    pub variant: Option<&'static Variant>,
}
impl Arguments {
    pub fn parse(args: &[String]) -> io::Result<Self> {
        if args.first().map(String::as_str) != Some("test-scripts") {
            return Err(invalid("expected test-scripts command"));
        }
        let mut parsed = Self::default();
        let mut requested = Requested::default();
        let mut at = 1;
        while at < args.len() {
            match args[at].as_str() {
                "--all" => {
                    if parsed.all {
                        return Err(invalid("repeated --all"));
                    }
                    parsed.all = true;
                    at += 1;
                }
                "--list" => {
                    if parsed.list {
                        return Err(invalid("repeated --list"));
                    }
                    parsed.list = true;
                    at += 1;
                }
                flag
                @ ("--root" | "--test" | "--timezone" | "--seeds" | "--steps" | "--actors") => {
                    let value = args
                        .get(at + 1)
                        .filter(|value| !value.starts_with('-'))
                        .ok_or_else(|| invalid(format!("{flag} requires a value")))?;
                    match flag {
                        "--root" => {
                            if parsed.root.replace(value.into()).is_some() {
                                return Err(invalid("repeated --root"));
                            }
                        }
                        "--test" => {
                            if parsed.selected.replace(value.clone()).is_some() {
                                return Err(invalid("choose one --test"));
                            }
                            if !TESTS.iter().any(|rig| rig.name == value) {
                                return Err(invalid("unsupported source rig; use --list (unported rigs are never skipped or marked passed)"));
                            }
                        }
                        "--timezone" => {
                            if !supported_timezone(value) || parsed.timezones.contains(value) {
                                return Err(invalid(
                                    "unsupported or repeated source-test timezone",
                                ));
                            }
                            parsed.timezones.push(value.clone());
                        }
                        _ => requested.set(flag, value)?,
                    }
                    at += 2;
                }
                flag => return Err(invalid(format!("unknown test-scripts option {flag}"))),
            }
        }
        if parsed.all && parsed.selected.is_some() {
            return Err(invalid("choose --test or --all"));
        }
        if parsed.list
            && (parsed.all
                || parsed.selected.is_some()
                || !parsed.timezones.is_empty()
                || requested.any())
        {
            return Err(invalid("--list cannot execute tests"));
        }
        parsed.variant = requested.resolve(parsed.selected.as_deref())?;
        if parsed.variant.is_some() && parsed.timezones.iter().any(|zone| zone != "UTC") {
            return Err(invalid("reviewed CI source variants currently require UTC"));
        }
        if parsed.timezones.is_empty() {
            parsed.timezones.push("UTC".into());
        }
        Ok(parsed)
    }
}

#[derive(Debug)]
pub(super) struct Variant {
    pub name: &'static str,
    pub seeds: usize,
    pub steps: usize,
    pub actors: usize,
    pub minimum: usize,
    pub pin: &'static str,
    marker: &'static str,
}
// Complete original entries reviewed at 0f814365. The helpers remain sealed by
// fixtures::stage and its independently fixed full-source pins.
const VARIANTS: &[Variant] = &[
    Variant {
        name: "sync",
        seeds: 300,
        steps: 140,
        actors: 3,
        minimum: 46_410,
        pin: "78372a377fcb7747a567a1732733763aebca44ddd5d8d61d0ec46696ea32b7c2",
        marker: "  for (let seed = SEED_ONLY || 1; seed <= (SEED_ONLY || SEEDS); seed++) {",
    },
    Variant {
        name: "sync-spaces",
        seeds: 250,
        steps: 80,
        actors: 4,
        minimum: 16,
        pin: "9b48be0eda83fa416ed8b7913703ae7458ac0d669c1dc71305af876d5b414651",
        marker: "for (let seed = 1; seed <= SEEDS; seed++) {",
    },
    Variant {
        name: "sync-type",
        seeds: 250,
        steps: 80,
        actors: 4,
        minimum: 26,
        pin: "3236948d95dc9d6c6205926ece3e43840eeb02d17f10b04a2c4ae624731cb880",
        marker: "for (let seed = 1; seed <= SEEDS; seed++) {",
    },
];
impl Variant {
    fn validate_source(&self, source: &str) -> io::Result<String> {
        let normalized = source.replace("\r\n", "\n");
        if format!("{:x}", Sha256::digest(normalized.as_bytes())) != self.pin
            || normalized.matches(self.marker).count() != 1
        {
            return Err(invalid("complete approved variant entry changed; review before updating its fixed pin and seed-loop observation"));
        }
        Ok(normalized)
    }
    pub fn runtime(&'static self) -> io::Result<Runtime> {
        Ok(Runtime {
            variant: self,
            key: terminal_registration_token()?,
        })
    }
}
pub(super) struct Runtime {
    pub variant: &'static Variant,
    key: String,
}
impl Runtime {
    pub fn source(&self, source: &str) -> io::Result<String> {
        let original = self.variant.validate_source(source)?;
        let token = serde_json::to_string(&self.key).map_err(invalid)?;
        Ok(original.replacen(
            self.variant.marker,
            &format!(
                "{}\n__bentooSourceSeed({token}, seed, STEPS, ACTORS);",
                self.variant.marker
            ),
            1,
        ))
    }
    pub fn values(&self) -> Value {
        json!({"SEEDS":self.variant.seeds.to_string(),"STEPS":self.variant.steps.to_string(),"ACTORS":self.variant.actors.to_string()})
    }
    pub fn evidence(&self) -> Value {
        json!({"seeds":self.variant.seeds,"steps":self.variant.steps,"actors":self.variant.actors,"strict":false,"minimum":self.variant.minimum,"entry_normalized_sha256":self.variant.pin,"environment":self.values(),"seed_observation":"authenticated actual pinned loop entry","worker_timeout_seconds":120})
    }
    pub fn registration(&self) -> io::Result<String> {
        serde_json::to_string(&self.key).map_err(invalid)
    }
    pub fn bootstrap(&self) -> io::Result<String> {
        let key = self.registration()?;
        let Variant {
            seeds,
            steps,
            actors,
            ..
        } = self.variant;
        Ok(format!(
            r#"(() => {{
const expected={key},emit=__bentooEmit;let next=1,failed=false;
const refuse=()=>{{if(!failed)emit({{kind:'failure',error:'source seed observation authentication or sequence failed'}});failed=true;throw Error('source seed observation refused')}};
const observe=(key,seed,steps,actors)=>{{if(typeof key!=='string'||key!==expected||seed!==next||seed>{seeds}||steps!=={steps}||actors!=={actors})return refuse();emit({{kind:'source-seed-audit',capability:expected,seq:next++,seed,steps,actors}})}};
Object.defineProperty(globalThis,'__bentooSourceSeed',{{value:observe,writable:false,configurable:false}});
}})();"#
        ))
    }
    pub fn validate(&self, result: &Value) -> io::Result<()> {
        let observations = result["seedAudits"]
            .as_array()
            .filter(|events| events.len() == self.variant.seeds)
            .ok_or_else(|| invalid("source variant did not execute every reviewed seed"))?;
        for (at, event) in observations.iter().enumerate() {
            if *event
                != json!({"kind":"source-seed-audit","seq":at+1,"seed":at+1,"steps":self.variant.steps,"actors":self.variant.actors})
            {
                return Err(invalid(
                    "source variant seed order or actual dimensions differ from the reviewed run",
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "variant_tests.rs"]
mod variant_tests;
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
