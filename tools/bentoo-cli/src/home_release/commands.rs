// SPDX-License-Identifier: MIT
use super::*;
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub command: &'static str,
    pub asked: bool,
    pub options: Option<Options>,
    pub preparation: Option<Preparation>,
    pub histories: Vec<History>,
    pub directory_kids: Option<Vec<String>>,
    pub identity_inputs: Vec<crate::home_web_build::DirectoryInputReceipt>,
    pub held_served: Option<Value>,
    pub build_args: Vec<String>,
    pub served_args: Vec<String>,
    /// Legacy argv above is retained only for the original helper contract.
    /// These are bentoo subcommands, including the captured repository root.
    pub native_build_args: Vec<String>,
    pub native_served_args: Vec<String>,
    pub execution_requirements: Vec<&'static str>,
    pub key_explicit: bool,
    pub inputs: Vec<crate::home_signing::InputReceipt>,
    pub read_only: bool,
    pub build_performed: bool,
    pub signed: bool,
    pub published: bool,
    pub release_eligible: bool,
    #[serde(skip_serializing)]
    context: Context,
}
impl Plan {
    pub fn verify_inputs(&self) -> io::Result<()> {
        self.context.verify()
    }
}
pub fn plan(args: &[String], default_root: &Path) -> io::Result<Plan> {
    if args.first().is_none_or(|s| !handles(s)) {
        return Err(invalid("expected home-web-release-plan"));
    }
    let mut values = BTreeMap::new();
    let mut original = vec![];
    let mut at = 1;
    while at < args.len() {
        let flag = args[at].as_str();
        match flag {
            "--home-web" | "--home-web-dev" | "--home-web-first" | "--home-web-identity" => {
                original.push(flag.to_string())
            }
            "--json" => {}
            "--site" | "--published" | "--root" | "--key" | "--pending" | "--frame-origin"
            | "--home-web-out" => {
                at += 1;
                let value = args
                    .get(at)
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or_else(|| invalid(format!("{flag} needs a value")))?;
                values.entry(flag).or_insert(value.as_str());
                if matches!(flag, "--frame-origin" | "--home-web-out") {
                    original.extend([flag.into(), value.clone()]);
                }
            }
            _ => {
                return Err(invalid(format!(
                    "unknown home-web-release-plan argument: {flag}"
                )))
            }
        }
        at += 1;
    }
    let root = values
        .get("--root")
        .map(|s| paths::absolute(Path::new(s)))
        .transpose()?
        .unwrap_or_else(|| default_root.into());
    let site = paths::absolute(Path::new(
        values
            .get("--site")
            .ok_or_else(|| invalid("home-web-release-plan requires --site DIR"))?,
    ))?;
    let mut context = Context::new(&root)?;
    let mut opts = home_web_options(&original, &site)?;
    let mut result = Plan {
        command: "home-web-release-plan",
        asked: opts.is_some(),
        options: None,
        preparation: None,
        histories: vec![],
        directory_kids: None,
        identity_inputs: vec![],
        held_served: None,
        build_args: vec![],
        served_args: vec![],
        native_build_args: vec![],
        native_served_args: vec![],
        execution_requirements: vec![],
        key_explicit: values.contains_key("--key"),
        inputs: vec![],
        read_only: true,
        build_performed: false,
        signed: false,
        published: false,
        release_eligible: false,
        context: Context {
            snapshot: InputSnapshot::new(),
            missing: BTreeSet::new(),
            directories: BTreeSet::new(),
            paths: paths::IdentitySnapshot::default(),
        },
    };
    if let Some(ref mut opts) = opts {
        result.preparation = Some(paths::prepare(
            &mut context,
            &site,
            &opts.out,
            values.get("--published").map(Path::new),
        )?);
        let anchor = context.snapshot.public_anchor(&root)?;
        let key_path = values
            .get("--key")
            .map(|s| paths::absolute(Path::new(s)))
            .transpose()?;
        let key = key_path
            .as_ref()
            .map(|p| context.snapshot.json(p, 64 * 1024))
            .transpose()?;
        opts.dev_key = home_web_key(key.as_ref(), &anchor, opts.dev)?;
        if opts.identity {
            let present_before = context.exists(&root.join("kernel/src/directory-keys.ts"))?;
            let (keys, receipts) = crate::home_web_build::pinned_directory_data(&root)?;
            let present = receipts
                .iter()
                .any(|r| r.path == "kernel/src/directory-keys.ts");
            if present_before != present {
                return Err(invalid(
                    "directory module presence changed during release planning",
                ));
            }
            for receipt in &receipts {
                if !receipt.path.starts_with('@') {
                    let bytes = context
                        .snapshot
                        .read(&root.join(&receipt.path), 64 * 1024 * 1024)?;
                    if hash(bytes) != receipt.sha256 {
                        return Err(invalid(
                            "directory module source changed after identity evaluation",
                        ));
                    }
                }
            }
            result.directory_kids = identity_data_check(Some(opts), keys.as_ref(), present)?;
            result.identity_inputs = receipts;
        }
        let pending = values.get("--pending").copied();
        let apps = registered_apps();
        if pending.is_some_and(|p| !apps.iter().any(|a| a.key == p)) {
            return Err(invalid("--pending is not a registered release app"));
        }
        result.histories = context.published_histories(&site, &apps, pending)?;
        let list = served_list_path(&site);
        let held = if context.exists(&list)? {
            Some(context.snapshot.text(&list, 16 * 1024 * 1024)?)
        } else {
            None
        };
        result.held_served = served_list_check(held.as_deref(), opts, &anchor)?;
        // A dev public-key temporary file is an eventual retained preparation,
        // not the private key input. No such file is created by this command.
        let public_file = opts
            .dev_key
            .as_ref()
            .map(|_| Path::new("<owned-public-key-file-required>"));
        result.build_args = home_web_build_args(&root, opts, &result.histories, public_file, true);
        result.served_args = served_list_args(&root, &site, opts, key_path.as_deref());
        result.native_build_args = vec![
            "home-web-build".into(),
            "--root".into(),
            root.to_string_lossy().into_owned(),
        ];
        result
            .native_build_args
            .extend(result.build_args.iter().skip(1).cloned());
        result.native_served_args = vec![
            "sign-home-web-served".into(),
            "--root".into(),
            root.to_string_lossy().into_owned(),
        ];
        result
            .native_served_args
            .extend(result.served_args.iter().skip(1).cloned());
        if key_path.is_none() {
            result.native_served_args.extend([
                "--key".into(),
                "<explicit-private-key-file-required>".into(),
            ]);
            result.execution_requirements.push("signing requires an explicit private key file; the planner never discovers a default key");
        }
        if public_file.is_some() {
            result.execution_requirements.push("export the explicit development key's public JWK to an owned file before the native checked build");
        }
        result.execution_requirements.push("native output ownership, retained journal and full build/signature gates still apply; this read-only plan does not authorize or execute them");
    }
    context.verify()?;
    result.inputs = context.receipts();
    result.options = opts;
    result.context = context;
    Ok(result)
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    let report = plan(args, default_root)?;
    report.verify_inputs()?;
    println!(
        "{}",
        serde_json::to_string_pretty(&report).map_err(invalid)?
    );
    Ok(())
}
