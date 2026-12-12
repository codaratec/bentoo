// SPDX-License-Identifier: MIT
//! Audited lifecycle replacements. Matching argv alone never authorizes a
//! different package script, tsconfig, or generator algorithm. These proofs
//! describe native replacements, not legacy compiler/bundle byte identity.
use super::*;
use std::io::Read;
const APPS: [&str; 8] = crate::runtime::APPS;
const MAX_FILE: u64 = 2 * 1024 * 1024;
const MAX_TOTAL: u64 = 16 * 1024 * 1024;
// Manually reviewed at 08e21494. Never regenerate these from build.rs or an
// include_str! of the current source: doing so would auto-approve new behavior.
// Only CRLF -> LF is normalized; executable text otherwise remains exact.
const PINS: &[(&str, &str)] = &[
    (
        "scripts/build-i18n.mjs",
        "28e0cb5ec2b07071d5583532af2c915d18d94cb767c386dde6f8c9a4bfcabb96",
    ),
    (
        "scripts/build-spaces-i18n.mjs",
        "df985f809a90b87c64d4f8a74eeb3f4617da7cc651e29a90c6bf4f5fac92054a",
    ),
    (
        "scripts/build-talk-i18n.mjs",
        "b74bff67af7e3102f2ed278c913f5f3fa83d52c3f723264718a8cebffe7f1107",
    ),
    (
        "scripts/build-mail-i18n.mjs",
        "ac507a626ad43855a3cd817f2454897c30d9ce5fdcc6148b1709c44f0ebed0f7",
    ),
    (
        "scripts/build-type-i18n.mjs",
        "ba7b46eadbc626ee6dbdcf8ab1b07be16e2ddb0e595fd8623c283f7e239339ee",
    ),
    (
        "scripts/build-draw-i18n.mjs",
        "d1fbe5fe98177cdc3dd2e88feb5e8cc056118509a8c2268772ec45f511cfd7bc",
    ),
    (
        "scripts/build-form-i18n.mjs",
        "17f5a1818a44ef979e6ca679bb807393466fda7a11ad512a394bacb02426ffd6",
    ),
    (
        "scripts/test-dash-i18n.ts",
        "1ccb6c87c210b270dcb299b4174d86283c89e79e4ca4b6ea00c86ab40cfd1149",
    ),
    (
        "scripts/build-app.mjs",
        "33ea74155300167cc961fc1927f9cc1629c369bbe8c362e9c7479687a2de1751",
    ),
    (
        "scripts/build-runtime.mjs",
        "9829678fb20aab91d29777983e9763441ea8b475dd251b8d3ceaa98a6e0343b6",
    ),
    (
        "scripts/lib/app-artifacts.mjs",
        "6fcd0c9eb53fff562317ade7bc070b3c299b8b95c7f98bcec2bd871ea136e578",
    ),
    (
        "scripts/lib/runtime-artifacts.mjs",
        "5d7108ae9413843d08635eb503d097b9cd1aae56fa8932ba962416c1341206e3",
    ),
    (
        "scripts/postbuild-compress.mjs",
        "f3815234aab76c1a26270d18693c60f2119379ca1d5492a21b258e2e463718f2",
    ),
    (
        "scripts/lib/b86.mjs",
        "f5500c544df9b89fe1e571e1fa02daaeed642cc117ed8bba5b31f281d1425be6",
    ),
    (
        "scripts/lib/b91.mjs",
        "a33008c31c2088228fe58c8352370dc9f152da55ac7740acbeb3cf15a750411f",
    ),
    (
        "scripts/lib/unlzma.js",
        "3320575e80ca1ddab29903437ff4e501e00ac73fe980f37c415ca360eddc9565",
    ),
    (
        "slides/reveal-lite.ts",
        "9268b85c26c00a06950f18403a87893f3b6d5be86c00cf3e24514a72f8ee1238",
    ),
    (
        "tools/bentoo-cli/native-tools.lock.json",
        "80c483e3931c36dc22f1e6d5426e5e6409da39ceb6e78a6f6fbef68813008d7a",
    ),
    (
        "slides/vite.config.ts",
        "da5fc5bb5da0557d81ec25c37b9265e6aace86086fcff828aabbae0409084d0b",
    ),
    (
        "spaces/vite.config.ts",
        "3a3256a4900fe6e74dc12dfc7424db1621814cd0a3dd21ceba56d9a6b8aa2bef",
    ),
    (
        "dash/vite.config.ts",
        "3a3256a4900fe6e74dc12dfc7424db1621814cd0a3dd21ceba56d9a6b8aa2bef",
    ),
    (
        "type/vite.config.ts",
        "3a3256a4900fe6e74dc12dfc7424db1621814cd0a3dd21ceba56d9a6b8aa2bef",
    ),
    (
        "draw/vite.config.ts",
        "08289c017c9e465cdd78233a054f94a734e66bb645c434d0de32c0710d77c644",
    ),
    (
        "form/vite.config.ts",
        "3a3256a4900fe6e74dc12dfc7424db1621814cd0a3dd21ceba56d9a6b8aa2bef",
    ),
    (
        "talk/vite.config.ts",
        "3a3256a4900fe6e74dc12dfc7424db1621814cd0a3dd21ceba56d9a6b8aa2bef",
    ),
    (
        "mail/vite.config.ts",
        "3a3256a4900fe6e74dc12dfc7424db1621814cd0a3dd21ceba56d9a6b8aa2bef",
    ),
    (
        "slides/package-lock.json",
        "26233d076348fee7823a8411828bc73cf56e47ecde6540d64b52335279356bc7",
    ),
    (
        "spaces/package-lock.json",
        "730f9e006ce8c444e0e374ff02accb8e5e0cedd96e5275c62df93ef39499ce61",
    ),
    (
        "dash/package-lock.json",
        "9e7abd1c12a2596d44ae95d3afebed02ccf670a7417d1b5599fce851c4023916",
    ),
    (
        "type/package-lock.json",
        "273187400264afad4b64096ae31817e1c350f4055ea2757cd3316a790e4e9a3f",
    ),
    (
        "draw/package-lock.json",
        "a3c3eb392002f3f77a04c70a6b3f89aec7a026df9fe6e946f28f837383b49ae8",
    ),
    (
        "form/package-lock.json",
        "8b642b6f7de384053de20c427d92d0b0157eb783e8e9c1f33c3ba47bc0aa938d",
    ),
    (
        "talk/package-lock.json",
        "3c33786bb4e1b8caaa8c7c3c8c262c2e6e6f2bb3122d07879b2c01f1f89c5fe6",
    ),
    (
        "mail/package-lock.json",
        "e74adb4b73ce329b6101c60782131a8cc0674181337349415c3fe108f4c19ccc",
    ),
];
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Operation {
    Install(String),
    Typecheck(String),
    I18nCheck(String),
    BuildChecked(String),
}
#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub invocation: Invocation,
    pub operation: Operation,
}
#[derive(Debug, Clone, Serialize)]
pub struct Proof {
    pub operation: String,
    pub inputs: BTreeMap<String, String>,
    pub source_sha256: Option<String>,
    pub semantics: String,
}
pub fn native_operations(args: &[String]) -> Option<Vec<Operation>> {
    let words = args.iter().map(String::as_str).collect::<Vec<_>>();
    let (kind, projects): (&str, Vec<&str>) = match words.as_slice() {
        ["typecheck", "--all"] => ("typecheck", APPS.to_vec()),
        ["typecheck", "--app", app] if APPS.contains(app) => ("typecheck", vec![*app]),
        ["typecheck", "--project", project] if matches!(*project, "kernel" | "convert") => {
            ("typecheck", vec![*project])
        }
        ["i18n", "--all", "--check"] => ("i18n", APPS.to_vec()),
        ["i18n", "--app", app, "--check"] if APPS.contains(app) => ("i18n", vec![*app]),
        ["build-checked", "--all"] => ("build", APPS.to_vec()),
        ["build-checked", "--app", app] if APPS.contains(app) => ("build", vec![*app]),
        _ => return None,
    };
    Some(
        projects
            .into_iter()
            .map(|project| match kind {
                "typecheck" => Operation::Typecheck(project.into()),
                "i18n" => Operation::I18nCheck(project.into()),
                _ => Operation::BuildChecked(project.into()),
            })
            .collect(),
    )
}
pub fn candidate(step: &Step, tokens: &[String]) -> Option<Candidate> {
    let words = tokens.iter().map(String::as_str).collect::<Vec<_>>();
    let (operation, args) = match words.as_slice() {
        ["node_modules/.bin/tsc", "-b"] if APPS.contains(&step.wd.as_str()) => (
            Operation::Typecheck(step.wd.clone()),
            vec!["typecheck".into(), "--app".into(), step.wd.clone()],
        ),
        ["node_modules/.bin/tsc", "-p", project]
            if step.wd == "slides" && matches!(*project, "../kernel" | "../convert") =>
        {
            let project = project.strip_prefix("../")?.to_string();
            (
                Operation::Typecheck(project.clone()),
                vec!["typecheck".into(), "--project".into(), project],
            )
        }
        ["node", script, "--check"] if step.wd == "." => {
            let app = match *script {
                "scripts/build-i18n.mjs" => "slides",
                "scripts/build-spaces-i18n.mjs" => "spaces",
                "scripts/build-talk-i18n.mjs" => "talk",
                "scripts/build-mail-i18n.mjs" => "mail",
                _ => return None,
            };
            (
                Operation::I18nCheck(app.into()),
                vec!["i18n".into(), "--app".into(), app.into(), "--check".into()],
            )
        }
        _ => return None,
    };
    Some(Candidate { operation, invocation:Invocation {args,kind:"native-lifecycle-replacement".into(),proof:"audited source lifecycle contract; native TypeScript7/packing replacement, not old byte identity".into()} })
}
struct Input {
    text: String,
    sha256: String,
}
pub struct Contracts {
    inputs: BTreeMap<String, Input>,
    source_sha256: Option<String>,
}
impl Contracts {
    pub fn load(root: &Path, planned: &evidence::Snapshot) -> io::Result<Self> {
        Self::read(root, Some(planned))
    }
    pub fn standalone(root: &Path) -> io::Result<Self> {
        Self::read(root, None)
    }
    fn read(root: &Path, planned: Option<&evidence::Snapshot>) -> io::Result<Self> {
        let mut names = PINS
            .iter()
            .map(|(p, _)| p.to_string())
            .collect::<BTreeSet<_>>();
        for app in APPS {
            for name in ["package.json", "tsconfig.json", ".npmrc", "binding.gyp"] {
                names.insert(format!("{app}/{name}"));
            }
        }
        names.extend(
            [
                "kernel/tsconfig.json",
                "convert/tsconfig.json",
                "tools/bentoo-cli/browser-assets.d.ts",
                ".npmrc",
            ]
            .map(str::to_string),
        );
        let mut inputs = BTreeMap::new();
        let mut total = 0u64;
        for name in names {
            let path = root.join(&name);
            let metadata = match fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    if planned.is_some_and(|s| s.files.contains_key(&name)) {
                        return Err(invalid(format!(
                            "lifecycle input disappeared after planning: {name}"
                        )));
                    }
                    continue;
                }
                Err(e) => return Err(e),
            };
            let path = evidence::safe_file(root, &name)?;
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                let mut at = root.to_path_buf();
                for component in Path::new(&name).components() {
                    at.push(component);
                    if fs::symlink_metadata(&at)?.file_attributes() & 0x400 != 0 {
                        return Err(invalid(format!(
                            "lifecycle input contains a junction/reparse link: {name}"
                        )));
                    }
                }
            }
            if !metadata.is_file() || metadata.len() > MAX_FILE {
                return Err(invalid(format!("unbounded lifecycle input: {name}")));
            }
            let mut bytes = vec![];
            fs::File::open(path)?
                .take(MAX_FILE + 1)
                .read_to_end(&mut bytes)?;
            total = total.saturating_add(bytes.len() as u64);
            if bytes.len() as u64 > MAX_FILE || total > MAX_TOTAL {
                return Err(invalid("lifecycle source byte budget exceeded"));
            }
            let sha256 = format!("{:x}", Sha256::digest(&bytes));
            if planned.is_some_and(|s| s.files.get(&name) != Some(&sha256)) {
                return Err(invalid(format!(
                    "lifecycle read differs from the planned source bytes: {name}"
                )));
            }
            let text = String::from_utf8(bytes).map_err(invalid)?;
            inputs.insert(name, Input { text, sha256 });
        }
        Ok(Self {
            inputs,
            source_sha256: planned.map(|p| p.sha256.clone()),
        })
    }
    pub fn admit(&self, candidate: &Candidate) -> Result<Proof, Vec<String>> {
        let expected = match &candidate.operation {
            Operation::Typecheck(project) if APPS.contains(&project.as_str()) => {
                vec!["typecheck".into(), "--app".into(), project.clone()]
            }
            Operation::Typecheck(project) if matches!(project.as_str(), "kernel" | "convert") => {
                vec!["typecheck".into(), "--project".into(), project.clone()]
            }
            Operation::I18nCheck(app) => {
                vec!["i18n".into(), "--app".into(), app.clone(), "--check".into()]
            }
            _ => return Err(vec!["unsupported lifecycle command candidate".into()]),
        };
        if candidate.invocation.args != expected
            || candidate.invocation.kind != "native-lifecycle-replacement"
        {
            return Err(vec![
                "lifecycle candidate arguments changed after recognition".into(),
            ]);
        }
        self.operation(&candidate.operation)
    }
    /// None means this module has no contract for that provider; the caller's
    /// ordinary provider allowlist must still reject unsupported names.
    pub fn provider(&self, name: &str) -> Result<Option<Proof>, Vec<String>> {
        if let Some(app) = name.strip_prefix("install:") {
            return self.operation(&Operation::Install(app.into())).map(Some);
        }
        let Some(app) = name.strip_prefix("build:") else {
            return Ok(None);
        };
        self.operation(&Operation::BuildChecked(app.into()))
            .map(Some)
    }
    pub fn operation(&self, operation: &Operation) -> Result<Proof, Vec<String>> {
        let mut check = Check {
            contracts: self,
            inputs: BTreeMap::new(),
            failures: vec![],
        };
        let (label, semantics) = match operation {
            Operation::Install(app) if APPS.contains(&app.as_str()) => {
                check.install(app);
                (format!("install:{app}"), "locked native source/tool dependency preparation; unsupported npm install lifecycles and dependency drift are refused without executing scripts")
            }
            Operation::Typecheck(project)
                if APPS.contains(&project.as_str())
                    || matches!(project.as_str(), "kernel" | "convert") =>
            {
                check.typecheck(project);
                (format!("typecheck:{project}"),"locked native TypeScript7 semantic check with audited strict project and declaration overlay; no legacy compiler byte/diagnostic identity")
            }
            Operation::I18nCheck(app) if APPS.contains(&app.as_str()) => {
                check.package(app, false);
                check.pin(generator(app));
                (format!("i18n-check:{app}"),"audited static generator replacement; catalogs and packed output are checked against actual source; no arbitrary Node evaluation")
            }
            Operation::BuildChecked(app) if APPS.contains(&app.as_str()) => {
                check.install(app);
                check.typecheck(app);
                check.package(app, true);
                check.pin(generator(app));
                for name in [
                    "scripts/build-app.mjs",
                    "scripts/build-runtime.mjs",
                    "scripts/lib/app-artifacts.mjs",
                    "scripts/lib/runtime-artifacts.mjs",
                    "scripts/postbuild-compress.mjs",
                    "scripts/lib/b86.mjs",
                    "scripts/lib/b91.mjs",
                    "scripts/lib/unlzma.js",
                ] {
                    check.pin(name);
                }
                check.pin(&format!("{app}/vite.config.ts"));
                if app == "slides" {
                    check.pin("slides/reveal-lite.ts");
                }
                for name in [".npmrc".to_string(), format!("{app}/.npmrc")] {
                    if self.inputs.contains_key(&name) {
                        check.failures.push(format!("unsupported npm configuration would alter the historical lifecycle contract: {name}"));
                    }
                }
                (format!("build-checked:{app}"),"native frontend/deflate-b86 packing replacement; caller MUST validate existing runtime and i18n before any output and MUST NOT regenerate them; not legacy Vite/terser/LZMA byte identity")
            }
            _ => return Err(vec!["unsupported lifecycle application/project".into()]),
        };
        if check.failures.is_empty() {
            Ok(Proof {
                operation: label,
                inputs: check.inputs,
                source_sha256: self.source_sha256.clone(),
                semantics: semantics.into(),
            })
        } else {
            Err(check.failures)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }
    fn step(wd: &str) -> Step {
        Step {
            id: "fixture#1".into(),
            legacy_id: "fixture#1".into(),
            file: ".github/checks/fixture.yml".into(),
            job_key: "fixture".into(),
            job: "fixture".into(),
            name: "lifecycle".into(),
            run: String::new(),
            env: serde_json::Map::new(),
            wd: wd.into(),
            shell: Some("bash".into()),
            uses: None,
            with: Value::Null,
            condition: None,
            origin: vec![],
            raw: Value::Null,
            platform: here().into(),
            legacy_catalog: true,
            setup: None,
            scripts: vec![],
            references: vec![],
            needs: vec![],
            job_providers: vec![],
            signature: "a".repeat(20),
            tier: crate::ci_catalog::tier::TierDecision::default(),
            execution: crate::ci_catalog::BlockedExecution {
                state: "blocked-not-run",
                reasons: vec![],
            },
        }
    }
    fn parse(wd: &str, source: &str) -> Option<Candidate> {
        candidate(&step(wd), &words(source).ok()?)
    }
    fn snapshot(contracts: &Contracts) -> evidence::Snapshot {
        evidence::Snapshot {
            commit: "a".repeat(40),
            sha256: "b".repeat(64),
            files: contracts
                .inputs
                .iter()
                .map(|(name, input)| (name.clone(), input.sha256.clone()))
                .collect(),
        }
    }
    fn change(c: &mut Contracts, name: &str, f: impl FnOnce(String) -> String) {
        let input = c.inputs.get_mut(name).unwrap();
        input.text = f(input.text.clone());
        input.sha256 = format!("{:x}", Sha256::digest(input.text.as_bytes()));
    }
    #[test]
    fn all_fourteen_current_exact_commands_and_eight_strict_builds_are_supported() {
        let c = Contracts::standalone(&root()).unwrap();
        for app in APPS {
            assert!(c.provider(&format!("install:{app}")).unwrap().is_some());
            let recognized = parse(app, "node_modules/.bin/tsc -b").unwrap();
            let proof = c.admit(&recognized).unwrap();
            assert!(proof.semantics.contains("TypeScript7"));
            let proof = c.provider(&format!("build:{app}")).unwrap().unwrap();
            assert!(proof.semantics.contains("MUST NOT regenerate"));
            assert!(proof.semantics.contains("deflate-b86"));
        }
        for project in ["kernel", "convert"] {
            assert!(c
                .admit(&parse("slides", &format!("node_modules/.bin/tsc -p ../{project}")).unwrap())
                .is_ok());
        }
        for app in ["slides", "spaces", "talk", "mail"] {
            assert!(c
                .admit(&parse(".", &format!("node {} --check", generator(app))).unwrap())
                .is_ok());
        }
        assert!(c.provider("jsdom").unwrap().is_none());
        assert!(c.provider("build:unknown").is_err());
    }
    #[test]
    fn native_routes_and_install_lifecycles_cannot_bypass_source_contracts() {
        let args = ["typecheck", "--all"].map(String::from);
        assert_eq!(native_operations(&args).unwrap().len(), 8);
        let mut config = Contracts::standalone(&root()).unwrap();
        change(&mut config, "form/tsconfig.json", |s| {
            s.replace("\"strict\": true", "\"strict\": false")
        });
        assert!(native_operations(&args)
            .unwrap()
            .iter()
            .any(|op| config.operation(op).is_err()));
        let mut generator = Contracts::standalone(&root()).unwrap();
        change(&mut generator, "scripts/build-mail-i18n.mjs", |s| {
            s + "\nthrow Error('unported');\n"
        });
        let args = ["i18n", "--app", "mail", "--check"].map(String::from);
        assert!(native_operations(&args)
            .unwrap()
            .iter()
            .all(|op| generator.operation(op).is_err()));
        for hook in [
            "preinstall",
            "install",
            "postinstall",
            "prepublish",
            "preprepare",
            "prepare",
            "postprepare",
            "dependencies",
        ] {
            let mut c = Contracts::standalone(&root()).unwrap();
            change(&mut c, "slides/package.json", |s| {
                let mut p: Value = serde_json::from_str(&s).unwrap();
                p["scripts"][hook] = json!("unported hook");
                p.to_string()
            });
            assert!(c.provider("install:slides").is_err(), "{hook}");
            assert!(c.provider("build:slides").is_err(), "{hook}");
        }
        let mut c = Contracts::standalone(&root()).unwrap();
        change(&mut c, "slides/package.json", |s| {
            let mut p: Value = serde_json::from_str(&s).unwrap();
            p["dependencies"]["unlocked"] = json!("1.0.0");
            p.to_string()
        });
        assert!(c.provider("install:slides").is_err());
        for name in ["slides/binding.gyp", "slides/.npmrc"] {
            let mut c = Contracts::standalone(&root()).unwrap();
            c.inputs.insert(
                name.into(),
                Input {
                    text: "unported input".into(),
                    sha256: "a".repeat(64),
                },
            );
            assert!(c.provider("install:slides").is_err());
        }
    }
    #[test]
    fn variants_additional_arguments_dynamic_shell_and_wrong_cwd_are_not_candidates() {
        for (wd, source) in [
            (".", "node_modules/.bin/tsc -b"),
            ("slides", "node_modules/.bin/tsc -b --pretty"),
            ("slides", "node_modules/.bin/tsc -p ../type"),
            ("type", "node_modules/.bin/tsc -p ../kernel"),
            (".", "node scripts/build-i18n.mjs --check --packs x"),
            ("slides", "node ../scripts/build-i18n.mjs --check"),
            (".", "node scripts/build-form-i18n.mjs --check"),
            ("slides", "npm run build:single"),
            ("slides", "node_modules/.bin/tsc -b && true"),
            ("slides", "node_modules/.bin/tsc\u{c}-b"),
        ] {
            assert!(parse(wd, source).is_none(), "{wd}: {source}");
        }
        let c = Contracts::standalone(&root()).unwrap();
        let mut p = parse("slides", "node_modules/.bin/tsc -b").unwrap();
        p.invocation.args.push("--all".into());
        assert!(c.admit(&p).is_err());
    }
    #[test]
    fn generator_algorithm_or_build_recipe_drift_requires_manual_review() {
        for app in ["slides", "spaces", "talk", "mail"] {
            let mut c = Contracts::standalone(&root()).unwrap();
            change(&mut c, generator(app), |s| {
                s + "\nthrow new Error('new unported assertion')\n"
            });
            assert!(c
                .admit(&parse(".", &format!("node {} --check", generator(app))).unwrap())
                .is_err());
        }
        for name in [
            "scripts/build-app.mjs",
            "scripts/build-runtime.mjs",
            "scripts/postbuild-compress.mjs",
            "scripts/lib/app-artifacts.mjs",
            "scripts/lib/runtime-artifacts.mjs",
            "scripts/lib/b91.mjs",
            "slides/reveal-lite.ts",
            "slides/vite.config.ts",
        ] {
            let mut c = Contracts::standalone(&root()).unwrap();
            change(&mut c, name, |s| s + "\n// changed recipe\n");
            assert!(c.provider("build:slides").is_err(), "{name}");
        }
        let mut c = Contracts::standalone(&root()).unwrap();
        change(&mut c, "scripts/build-i18n.mjs", |s| {
            s.replace("\r\n", "\n").replace('\n', "\r\n")
        });
        assert!(c
            .admit(&parse(".", "node scripts/build-i18n.mjs --check").unwrap())
            .is_ok());
    }
    #[test]
    fn hooks_script_body_and_typescript_or_lock_drift_are_not_ignored() {
        for (key, value) in [
            ("prebuild:single", json!("node extra.mjs")),
            ("postbuild:single", json!("echo done")),
            ("prebuild:single", json!("")),
            (
                "build:single",
                json!("node ../scripts/build-app.mjs --single && echo unchecked"),
            ),
        ] {
            let mut c = Contracts::standalone(&root()).unwrap();
            change(&mut c, "slides/package.json", |s| {
                let mut v: Value = serde_json::from_str(&s).unwrap();
                v["scripts"][key] = value;
                v.to_string()
            });
            assert!(c.provider("build:slides").is_err(), "{key}");
        }
        let mut c = Contracts::standalone(&root()).unwrap();
        change(&mut c, "slides/package.json", |s| {
            s.replace("~5.8.3", "~5.9.0")
        });
        assert!(c
            .admit(&parse("slides", "node_modules/.bin/tsc -b").unwrap())
            .is_err());
        let mut c = Contracts::standalone(&root()).unwrap();
        change(&mut c, "slides/package-lock.json", |s| s + " ");
        assert!(c.provider("build:slides").is_err());
        let mut c = Contracts::standalone(&root()).unwrap();
        c.inputs.insert(
            ".npmrc".into(),
            Input {
                text: "ignore-scripts=true".into(),
                sha256: "a".repeat(64),
            },
        );
        assert!(c.provider("build:slides").is_err());
    }
    #[test]
    fn project_shape_rejects_references_extends_plugins_emit_and_unknown_flags() {
        let mut duplicated = Contracts::standalone(&root()).unwrap();
        change(&mut duplicated, "slides/tsconfig.json", |s| {
            s.replace("\"strict\": true", "\"strict\": true, \"strict\": true")
        });
        assert!(duplicated
            .admit(&parse("slides", "node_modules/.bin/tsc -b").unwrap())
            .is_err());
        for (key, value) in [
            ("references", json!([{"path":"../other"}])),
            ("extends", json!("../other.json")),
            ("extra", json!(true)),
        ] {
            let mut c = Contracts::standalone(&root()).unwrap();
            change(&mut c, "slides/tsconfig.json", |s| {
                let mut v: Value = serde_json::from_str(&s).unwrap();
                v[key] = value;
                v.to_string()
            });
            assert!(c
                .admit(&parse("slides", "node_modules/.bin/tsc -b").unwrap())
                .is_err());
        }
        for (key, value) in [
            ("plugins", json!([{"name":"custom"}])),
            ("noEmit", json!(false)),
            ("strict", json!(false)),
        ] {
            let mut c = Contracts::standalone(&root()).unwrap();
            change(&mut c, "slides/tsconfig.json", |s| {
                let mut v: Value = serde_json::from_str(&s).unwrap();
                v["compilerOptions"][key] = value;
                v.to_string()
            });
            assert!(c.provider("build:slides").is_err());
        }
    }
    #[test]
    fn actual_reads_must_match_snapshot_and_standalone_never_clones_the_source_tree() {
        let c = Contracts::standalone(&root()).unwrap();
        assert!(c.inputs.len() < 80);
        let mut planned = snapshot(&c);
        let sealed = Contracts::load(&root(), &planned).unwrap();
        assert_eq!(
            sealed
                .admit(&parse("slides", "node_modules/.bin/tsc -b").unwrap())
                .unwrap()
                .source_sha256,
            Some(planned.sha256.clone())
        );
        planned
            .files
            .insert("slides/package.json".into(), "0".repeat(64));
        assert!(Contracts::load(&root(), &planned).is_err());
        let mut planned = snapshot(&c);
        planned.files.remove("scripts/build-i18n.mjs");
        assert!(Contracts::load(&root(), &planned).is_err());
        assert!(check_typecheck(&root(), "kernel").is_ok());
        assert!(check_build(&root(), "slides").is_ok());
        assert!(check_typecheck(&root(), "../slides").is_err());
    }
}
pub fn check_build(root: &Path, app: &str) -> Result<Proof, Vec<String>> {
    Contracts::standalone(root)
        .map_err(|e| vec![e.to_string()])?
        .operation(&Operation::BuildChecked(app.into()))
}
pub fn check_typecheck(root: &Path, project: &str) -> Result<Proof, Vec<String>> {
    Contracts::standalone(root)
        .map_err(|e| vec![e.to_string()])?
        .operation(&Operation::Typecheck(project.into()))
}
fn generator(app: &str) -> &str {
    match app {
        "slides" => "scripts/build-i18n.mjs",
        "spaces" => "scripts/build-spaces-i18n.mjs",
        "dash" => "scripts/test-dash-i18n.ts",
        "type" => "scripts/build-type-i18n.mjs",
        "draw" => "scripts/build-draw-i18n.mjs",
        "form" => "scripts/build-form-i18n.mjs",
        "talk" => "scripts/build-talk-i18n.mjs",
        "mail" => "scripts/build-mail-i18n.mjs",
        _ => "unsupported",
    }
}
struct Check<'a> {
    contracts: &'a Contracts,
    inputs: BTreeMap<String, String>,
    failures: Vec<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Project {
    compiler_options: CompilerOptions,
    include: Vec<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct CompilerOptions {
    target: String,
    use_define_for_class_fields: bool,
    module: String,
    lib: Vec<String>,
    skip_lib_check: bool,
    module_resolution: String,
    allow_importing_ts_extensions: bool,
    isolated_modules: bool,
    module_detection: String,
    no_emit: bool,
    strict: bool,
    no_unused_locals: bool,
    no_unused_parameters: bool,
    no_fallthrough_cases_in_switch: bool,
}
impl Check<'_> {
    fn install(&mut self, app: &str) {
        self.package(app, false);
        self.pin("tools/bentoo-cli/native-tools.lock.json");
        if let Some(package) = self.json(&format!("{app}/package.json")) {
            // npm ci lifecycle order plus the dependencies hook. Never silently
            // drop work that an original installation would execute.
            for hook in [
                "preinstall",
                "install",
                "postinstall",
                "prepublish",
                "preprepare",
                "prepare",
                "postprepare",
                "dependencies",
            ] {
                if package["scripts"].get(hook).is_some() {
                    self.failures.push(format!(
                        "unsupported npm installation lifecycle hook: {app} {hook}"
                    ));
                }
            }
            for key in ["workspaces", "overrides", "devEngines"] {
                if package.get(key).is_some() {
                    self.failures.push(format!(
                        "unsupported npm installation metadata: {app} {key}"
                    ));
                }
            }
            if let Some(lock) = self.json(&format!("{app}/package-lock.json")) {
                for key in [
                    "dependencies",
                    "devDependencies",
                    "optionalDependencies",
                    "peerDependencies",
                ] {
                    let empty = json!({});
                    let declared = package.get(key).unwrap_or(&empty);
                    let locked = lock["packages"][""].get(key).unwrap_or(&empty);
                    if !declared.is_object() || declared != locked {
                        self.failures.push(format!(
                            "package and locked root dependency declarations differ: {app} {key}"
                        ));
                    }
                }
            }
        }
        for name in [
            ".npmrc".to_string(),
            format!("{app}/.npmrc"),
            format!("{app}/binding.gyp"),
        ] {
            if self.contracts.inputs.contains_key(&name) {
                self.failures
                    .push(format!("unsupported npm installation input: {name}"));
            }
        }
    }
    fn input(&mut self, name: &str) -> Option<String> {
        match self.contracts.inputs.get(name) {
            Some(input) => {
                self.inputs.insert(name.into(), input.sha256.clone());
                Some(input.text.clone())
            }
            None => {
                self.failures
                    .push(format!("required lifecycle source is absent: {name}"));
                None
            }
        }
    }
    fn pin(&mut self, name: &str) {
        let Some(text) = self.input(name) else {
            return;
        };
        let expected = PINS.iter().find(|(p, _)| *p == name).map(|(_, sha)| *sha);
        let actual = format!(
            "{:x}",
            Sha256::digest(text.replace("\r\n", "\n").as_bytes())
        );
        if expected != Some(actual.as_str()) {
            self.failures.push(format!(
                "lifecycle recipe changed and requires an audited native mapping: {name}"
            ));
        }
    }
    fn json(&mut self, name: &str) -> Option<Value> {
        let text = self.input(name)?;
        match serde_json::from_str(&text) {
            Ok(value) => Some(value),
            Err(e) => {
                self.failures
                    .push(format!("invalid lifecycle JSON {name}: {e}"));
                None
            }
        }
    }
    fn package(&mut self, app: &str, build: bool) {
        let name = format!("{app}/package.json");
        let Some(package) = self.json(&name) else {
            return;
        };
        if package["devDependencies"]["typescript"] != "~5.8.3" {
            self.failures.push(format!(
                "legacy TypeScript package contract changed: {name}"
            ));
        }
        if build {
            if package["scripts"]["build:single"] != "node ../scripts/build-app.mjs --single" {
                self.failures.push(format!(
                    "complete build:single package script has no audited replacement: {name}"
                ));
            }
            for hook in ["prebuild:single", "postbuild:single"] {
                if package["scripts"].get(hook).is_some() {
                    self.failures.push(format!(
                        "npm lifecycle hook is unsupported and cannot be ignored: {app} {hook}"
                    ));
                }
            }
        }
        self.pin(&format!("{app}/package-lock.json"));
    }
    fn typecheck(&mut self, project: &str) {
        let app = if APPS.contains(&project) {
            project
        } else {
            "slides"
        };
        self.package(app, false);
        self.pin("tools/bentoo-cli/native-tools.lock.json");
        let name = format!("{project}/tsconfig.json");
        let Some(text) = self.input(&name) else {
            return;
        };
        // Typed deserialization also rejects duplicate compiler flags; a plain
        // JSON Value would silently retain the final occurrence.
        let actual = match serde_json::from_str::<Project>(&text).and_then(serde_json::to_value) {
            Ok(value) => value,
            Err(e) => {
                self.failures
                    .push(format!("unsupported or ambiguous tsconfig {name}: {e}"));
                return;
            }
        };
        let expected = json!({"compilerOptions":{"target":"ES2022","useDefineForClassFields":true,"module":"ESNext","lib":["ES2022","DOM","DOM.Iterable"],"skipLibCheck":true,"moduleResolution":"bundler","allowImportingTsExtensions":true,"isolatedModules":true,"moduleDetection":"force","noEmit":true,"strict":true,"noUnusedLocals":true,"noUnusedParameters":true,"noFallthroughCasesInSwitch":true},"include":if project=="convert" {vec!["src","page"]}else{vec!["src"]}});
        if actual != expected {
            self.failures.push(format!(
                "tsconfig changed outside the audited native project contract: {name}"
            ));
        }
        // These are declaration/recipe inputs to the native overlay, rather
        // than legacy flags. Their changing bytes remain bound in each proof.
        // They need not be frozen: the runner separately seals its full recipe.
        self.input("tools/bentoo-cli/browser-assets.d.ts");
    }
}
