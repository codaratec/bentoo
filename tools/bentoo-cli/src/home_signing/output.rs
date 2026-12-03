// SPDX-License-Identifier: MIT
//! Local output only: explicit keys are handled by the original signing plan.
//! This module neither discovers keys nor publishes, deploys or rolls back.
use super::*;
use crate::{artifact_output, native_file_ops};
use std::collections::BTreeSet;

struct Options {
    original: Vec<String>,
    backup_dir: Option<PathBuf>,
    json: bool,
    root: PathBuf,
}
fn absolute(value: &str) -> io::Result<PathBuf> {
    let path = PathBuf::from(value);
    Ok(if path.is_absolute() {
        path
    } else {
        std::env::current_dir()?.join(path)
    })
}
fn options(args: &[String], default_root: &Path) -> Result<Options, ToolError> {
    let mut original = Vec::with_capacity(args.len());
    let mut backup_dir = None;
    let mut json = false;
    let mut root = default_root.to_path_buf();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => {
                if json {
                    return Err(refused("duplicate --json"));
                }
                json = true;
            }
            "--backup-dir" => {
                if backup_dir.is_some() {
                    return Err(refused("duplicate --backup-dir"));
                }
                let value = args
                    .get(i + 1)
                    .filter(|v| !v.is_empty() && !v.starts_with('-'))
                    .ok_or_else(|| refused("--backup-dir is missing its value"))?;
                backup_dir = Some(absolute(value)?);
                i += 1;
            }
            "--root" => {
                // The core parser remains authoritative for all original
                // options (including its last-occurrence semantics).
                if let Some(value) = args
                    .get(i + 1)
                    .filter(|v| !v.is_empty() && !v.starts_with("--"))
                {
                    root = absolute(value)?;
                }
                original.push(args[i].clone());
            }
            _ => original.push(args[i].clone()),
        }
        i += 1;
    }
    if backup_dir.is_some() && !original.iter().any(|v| v == "--out") {
        return Err(refused("--backup-dir requires --out"));
    }
    Ok(Options {
        original,
        backup_dir,
        json,
        root,
    })
}

#[derive(Debug, Serialize)]
pub struct OutputReport {
    pub command: &'static str,
    pub artifact: artifact_output::Report,
    pub scripts: artifact_output::ContentAddressedReport,
    pub warnings: Vec<String>,
    pub published: bool,
}
pub enum Emission {
    PublicEnvelope(String),
    Written(Box<OutputReport>),
}
fn probe(
    path: &Path,
) -> io::Result<Option<(native_file_ops::HeldFile, native_file_ops::FileIdentity)>> {
    match native_file_ops::file_identity(path) {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn normalized(path: &Path) -> io::Result<PathBuf> {
    native_file_ops::normalized_file_path(path)
}
fn guard_destinations(
    artifacts: &Artifacts,
    output: &Path,
    scripts: Option<&Path>,
    backup: Option<&Path>,
) -> io::Result<()> {
    super::check_output_destination(artifacts, output)?;
    if let Some(directory) = scripts {
        // Even an empty script set must not create a directory in a described site.
        super::check_output_destination(
            artifacts,
            &directory.join(".bentoo-sidecar-output-probe"),
        )?;
    }
    if let Some(directory) = backup {
        super::check_output_destination(
            artifacts,
            &directory.join(".bentoo-archive-output-probe"),
        )?;
    }
    Ok(())
}

/// Metadata guards precede the first output-byte read. Only the exact verified
/// prior envelope input may be exempted for an explicitly requested same-file
/// update. A key, another input, or any alias of either remains protected.
pub fn write_plan(
    root: &Path,
    plan: &CommandPlan,
    backup_dir: Option<&Path>,
) -> Result<Emission, ToolError> {
    let artifacts = &plan.artifacts;
    let Some(output) = &plan.output else {
        if backup_dir.is_some() || !artifacts.scripts.is_empty() || plan.kind == Kind::Served {
            return Err(refused("local served/script/backup output requires --out"));
        }
        verify_inputs(artifacts)?;
        return Ok(Emission::PublicEnvelope(artifacts.envelope.clone()));
    };
    let output = normalized(output)?;
    guard_destinations(artifacts, &output, plan.scripts_dir.as_deref(), backup_dir)?;
    let key_path = normalized(&plan.key_path)?;
    let (key_held, key_id) = native_file_ops::file_identity(&key_path)?;
    let current = probe(&output)?;
    let target_id = current.as_ref().map(|(_, id)| id);
    if output == key_path || target_id.is_some_and(|id| id == &key_id) {
        return Err(refused(
            "--out is the explicit key path or the same file object; no output bytes were read",
        ));
    }
    let prior_path = artifacts
        .prior_envelope
        .as_ref()
        .map(|p| normalized(&p.path))
        .transpose()?;
    let prior_identity = prior_path.as_deref().map(probe).transpose()?.flatten();
    let same_prior = target_id
        .zip(prior_identity.as_ref().map(|(_, id)| id))
        .is_some_and(|(a, b)| a == b);
    if let Some(prior) = &artifacts.prior_envelope {
        if hash(&prior.bytes) != prior.sha256 {
            return Err(refused("prior envelope snapshot SHA-256 is inconsistent"));
        }
    }
    let mut protected = BTreeSet::from([key_path]);
    let mut all_input_ids = vec![key_id.clone()];
    let mut guards = vec![];
    for input in &artifacts.inputs {
        let path = normalized(&input.path)?;
        let (held, id) = native_file_ops::file_identity(&path)?;
        let authorized_prior = same_prior
            && prior_path.as_ref() == Some(&path)
            && target_id == Some(&id)
            && id != key_id
            && artifacts.prior_envelope.as_ref().is_some_and(|prior| {
                prior.sha256 == input.sha256 && prior.bytes.len() == input.bytes
            });
        if target_id.is_some_and(|target| target == &id) && !authorized_prior {
            return Err(refused(
                "--out is a protected signing input path or file object; no output bytes were read",
            ));
        }
        if !authorized_prior {
            protected.insert(path);
        }
        all_input_ids.push(id);
        guards.push(held);
    }
    key_held.check()?;
    // Sidecar collision reads also must never read a key or another input.
    // Probe every leaf before creating ANY sidecar, directory or archive.
    if let Some(directory) = &plan.scripts_dir {
        for sha in artifacts.scripts.keys() {
            let path = normalized(&directory.join(format!("{sha}.js")))?;
            let current = probe(&path)?;
            if current
                .as_ref()
                .is_some_and(|(_, id)| all_input_ids.contains(id))
            {
                return Err(refused("script output is a protected signing input file object; no collision bytes were read"));
            }
            super::check_output_destination(artifacts, &path)?;
        }
    }
    // All protected path/fileID comparisons above finish before this read.
    let expected_prior = if let Some((held, _)) = &current {
        let bytes = crate::home_web_serve::read_verified_file(&output, JSON_LIMIT)?
            .ok_or_else(|| invalid("explicit output disappeared while snapshotting"))?;
        held.check()?;
        if same_prior
            && artifacts
                .prior_envelope
                .as_ref()
                .is_some_and(|prior| prior.bytes != bytes)
        {
            return Err(refused(
                "same-file output no longer matches the verified prior envelope",
            ));
        }
        Some(bytes)
    } else {
        None
    };
    verify_inputs(artifacts)?;
    let scripts = match (&plan.scripts_dir, artifacts.scripts.is_empty()) {
        (Some(dir), _) => artifact_output::write_content_addressed(dir, &artifacts.scripts)?,
        (None, true) => artifact_output::ContentAddressedReport::default(),
        (None, false) => return Err(refused("script artifacts have no output directory")),
    };
    // Sidecars can affect a scanned input directory; do not mutate the envelope
    // if any input snapshot no longer matches. Retained sidecars are harmless
    // local evidence, never an implicit publication.
    verify_inputs(artifacts)?;
    let protected: Vec<_> = protected.into_iter().collect();
    let artifact = artifact_output::write_artifact(
        root,
        &output,
        artifacts.envelope.as_bytes(),
        expected_prior.as_deref(),
        &protected,
        backup_dir,
        &mut || {
            guard_destinations(artifacts, &output, plan.scripts_dir.as_deref(), backup_dir)?;
            key_held.check()?;
            for held in &guards {
                held.check()?;
            }
            if let Some((held, _)) = &prior_identity {
                held.check()?;
            }
            verify_inputs(artifacts)
        },
    )?;
    Ok(Emission::Written(Box::new(OutputReport {
        command: if plan.kind == Kind::Status {
            "sign-home-status"
        } else {
            "sign-home-web-served"
        },
        artifact,
        scripts,
        warnings: artifacts.warnings.clone(),
        published: false,
    })))
}

pub fn run(args: &[String], default_root: &Path) -> Result<(), ToolError> {
    let options = options(args, default_root)?;
    let plan = super::plan(&options.original, default_root)?;
    match write_plan(&options.root, &plan, options.backup_dir.as_deref())? {
        Emission::PublicEnvelope(envelope) => {
            for warning in &plan.artifacts.warnings {
                eprintln!("warning: {warning}");
            }
            print!("{envelope}");
        }
        Emission::Written(report) => {
            if options.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(io::Error::from)?
                );
            } else {
                for warning in &report.warnings {
                    eprintln!("warning: {warning}");
                }
                println!("{}: wrote {} (sha256 {}; {:?}); scripts {} created, {} retained identical; evidence {}",report.command,report.artifact.target.display(),report.artifact.after_sha256,report.artifact.mode,report.scripts.created.len(),report.scripts.retained_identical.len(),report.artifact.archive.display());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn status_plan(
        f: &super::super::tests::Fixture,
        output: Option<PathBuf>,
        from: Option<&Path>,
    ) -> CommandPlan {
        let artifacts = sign_status(
            &super::super::tests::root(),
            &StatusOptions {
                key: &f.key,
                from,
                served: None,
                first: false,
                seq: None,
                withdraw: &[],
                at: super::super::tests::T,
            },
        )
        .unwrap();
        CommandPlan {
            kind: Kind::Status,
            artifacts,
            output,
            key_path: f.key.clone(),
            scripts_dir: None,
        }
    }
    fn served_plan(f: &super::super::tests::Fixture, out: PathBuf) -> CommandPlan {
        let artifacts = sign_served(&super::super::tests::root(), &f.served()).unwrap();
        CommandPlan {
            kind: Kind::Served,
            artifacts,
            scripts_dir: Some(out.parent().unwrap().join("scripts")),
            output: Some(out),
            key_path: f.key.clone(),
        }
    }
    #[test]
    fn signing_output_options_preserve_original_values_and_refuse_bad_extensions() {
        let root = Path::new("unused");
        let args = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let o = options(
            &args(&[
                "sign-home-status",
                "--key",
                "fake.json",
                "--out",
                "out.json",
                "--json",
                "--backup-dir",
                "archive",
            ]),
            root,
        )
        .unwrap();
        assert!(o.json);
        assert!(o.backup_dir.unwrap().is_absolute());
        assert_eq!(
            o.original,
            args(&[
                "sign-home-status",
                "--key",
                "fake.json",
                "--out",
                "out.json"
            ])
        );
        for bad in [
            &["sign-home-status", "--json", "--json"][..],
            &["sign-home-status", "--backup-dir"][..],
            &["sign-home-status", "--backup-dir", "archive"][..],
            &[
                "sign-home-status",
                "--out",
                "out",
                "--backup-dir",
                "a",
                "--backup-dir",
                "b",
            ][..],
        ] {
            assert_eq!(options(&args(bad), root).err().unwrap().exit_code, 2);
        }
    }
    #[test]
    fn signing_output_stdout_is_public_envelope_without_any_file_writes() {
        let f = super::super::tests::Fixture::new();
        let plan = status_plan(&f, None, None);
        let envelope = plan.artifacts.envelope.clone();
        match write_plan(&super::super::tests::root(), &plan, None).unwrap() {
            Emission::PublicEnvelope(actual) => assert_eq!(actual, envelope),
            _ => panic!("unexpected file output"),
        }
        assert!(!f.stage.path.join("archive").exists());
        assert!(!envelope.contains("private"));
    }
    #[test]
    fn signing_output_same_verified_prior_can_be_explicit_destination() {
        let f = super::super::tests::Fixture::new();
        let out = f.stage.path.join("public-status.json");
        let backup = f.stage.path.join("archive");
        let first = status_plan(&f, Some(out.clone()), None);
        write_plan(&super::super::tests::root(), &first, Some(&backup)).unwrap();
        let old = fs::read(&out).unwrap();
        let next = status_plan(&f, Some(out.clone()), Some(&out));
        let written = write_plan(&super::super::tests::root(), &next, Some(&backup)).unwrap();
        let Emission::Written(report) = written else {
            panic!("missing report")
        };
        assert_eq!(report.artifact.before_sha256, Some(hash(&old)));
        assert_eq!(
            fs::read(report.artifact.archive.join("old-reference")).unwrap(),
            old
        );
        assert_ne!(fs::read(&out).unwrap(), old);
        assert!(!report.published);
    }
    #[test]
    fn signing_output_key_and_other_input_aliases_refused_before_archive() {
        let f = super::super::tests::Fixture::new();
        let backup = f.stage.path.join("archive");
        let key_before = fs::read(&f.key).unwrap();
        let plan = status_plan(&f, Some(f.key.clone()), None);
        assert_eq!(
            write_plan(&super::super::tests::root(), &plan, Some(&backup))
                .err()
                .unwrap()
                .exit_code,
            2
        );
        let alias = f.stage.path.join("alias.json");
        fs::hard_link(&f.key, &alias).unwrap();
        let plan = status_plan(&f, Some(alias), None);
        assert_eq!(
            write_plan(&super::super::tests::root(), &plan, Some(&backup))
                .err()
                .unwrap()
                .exit_code,
            2
        );
        assert_eq!(fs::read(&f.key).unwrap(), key_before);
        assert!(!backup.exists());
    }
    #[test]
    fn signing_output_changed_input_blocks_even_explicit_existing_output() {
        let f = super::super::tests::Fixture::new();
        let out = f.stage.path.join("public.json");
        fs::write(&out, b"old public bytes").unwrap();
        let backup = f.stage.path.join("archive");
        let plan = status_plan(&f, Some(out.clone()), None);
        fs::write(&f.key, b"changed throwaway fixture").unwrap();
        assert!(write_plan(&super::super::tests::root(), &plan, Some(&backup)).is_err());
        assert_eq!(fs::read(out).unwrap(), b"old public bytes");
        assert!(!backup.exists());
    }
    #[test]
    fn signing_output_actual_served_scripts_are_created_then_retained_identical() {
        let f = super::super::tests::Fixture::new();
        let out = f.stage.path.join("public").join("served.json");
        let backup = f.stage.path.join("archive");
        let plan = served_plan(&f, out.clone());
        let Emission::Written(first) =
            write_plan(&super::super::tests::root(), &plan, Some(&backup)).unwrap()
        else {
            panic!("missing report")
        };
        assert_eq!(first.scripts.created.len(), plan.artifacts.scripts.len());
        assert!(first.scripts.retained_identical.is_empty());
        for (sha, text) in &plan.artifacts.scripts {
            assert_eq!(
                fs::read(
                    out.parent()
                        .unwrap()
                        .join("scripts")
                        .join(format!("{sha}.js"))
                )
                .unwrap(),
                text.as_bytes()
            );
        }
        let Emission::Written(second) =
            write_plan(&super::super::tests::root(), &plan, Some(&backup)).unwrap()
        else {
            panic!("missing report")
        };
        assert!(second.scripts.created.is_empty());
        assert_eq!(second.scripts.retained_identical, first.scripts.created);
        assert_eq!(
            second.artifact.before_sha256,
            Some(hash(plan.artifacts.envelope.as_bytes()))
        );
    }
    #[test]
    fn signing_output_sidecars_cannot_silently_change_scanned_inputs() {
        let f = super::super::tests::Fixture::new();
        let out = f.stage.path.join("served.json");
        let backup = f.stage.path.join("archive");
        let mut plan = served_plan(&f, out.clone());
        let input_directory = f.build.join("library");
        plan.scripts_dir = Some(input_directory.clone());
        assert!(write_plan(&super::super::tests::root(), &plan, Some(&backup)).is_err());
        assert!(!out.exists());
        assert!(!backup.exists());
        for sha in plan.artifacts.scripts.keys() {
            assert!(!input_directory.join(format!("{sha}.js")).exists());
        }
        let protected_out = f.build.join("frame").join("frame.html");
        let before = fs::read(&protected_out).unwrap();
        // This plan's already-captured receipts still name the actual source
        // document. The metadata guard precedes any output snapshot/read.
        plan.output = Some(protected_out.clone());
        assert!(write_plan(&super::super::tests::root(), &plan, Some(&backup)).is_err());
        assert_eq!(fs::read(protected_out).unwrap(), before);
    }
    #[test]
    fn signing_output_fresh_and_prior_envelopes_inside_described_site_refused() {
        let f = super::super::tests::Fixture::new();
        let backup = f.stage.path.join("archive");
        let fresh = f.build.join("library").join("new-served.json");
        let plan = served_plan(&f, fresh.clone());
        assert!(write_plan(&super::super::tests::root(), &plan, Some(&backup)).is_err());
        assert!(!fresh.exists());
        assert!(!backup.exists());
        // A held envelope can itself be a described build asset. Its input
        // role must stay protected even when it is also the verified prior.
        let prior = f.build.join("library").join("served.json");
        fs::write(&prior, plan.artifacts.envelope.as_bytes()).unwrap();
        let mut options = f.served();
        options.held = Some(&prior);
        options.first = false;
        let artifacts = sign_served(&super::super::tests::root(), &options).unwrap();
        let before = fs::read(&prior).unwrap();
        let plan = CommandPlan {
            kind: Kind::Served,
            artifacts,
            output: Some(prior.clone()),
            key_path: f.key.clone(),
            scripts_dir: Some(f.stage.path.join("scripts")),
        };
        assert!(write_plan(&super::super::tests::root(), &plan, Some(&backup)).is_err());
        assert_eq!(fs::read(prior).unwrap(), before);
        assert!(!backup.exists());
    }
    #[test]
    fn signing_output_sidecar_key_path_and_input_hardlinks_refused_without_reads() {
        let f = super::super::tests::Fixture::new();
        let out = f.stage.path.join("public").join("served.json");
        let backup = f.stage.path.join("archive");
        let plan = served_plan(&f, out.clone());
        let scripts = out.parent().unwrap().join("scripts");
        fs::create_dir_all(&scripts).unwrap();
        let sha = plan.artifacts.scripts.keys().next().unwrap();
        let collision = scripts.join(format!("{sha}.js"));
        fs::hard_link(&f.key, &collision).unwrap();
        assert_eq!(
            write_plan(&super::super::tests::root(), &plan, Some(&backup))
                .err()
                .unwrap()
                .exit_code,
            2
        );
        assert!(!out.exists());
        assert!(!backup.exists());
        fs::remove_file(&collision).unwrap();
        let source = f.build.join("frame").join("frame.html");
        let before = fs::read(&source).unwrap();
        fs::hard_link(&source, &collision).unwrap();
        assert_eq!(
            write_plan(&super::super::tests::root(), &plan, Some(&backup))
                .err()
                .unwrap()
                .exit_code,
            2
        );
        assert_eq!(fs::read(source).unwrap(), before);
        assert!(!out.exists());
    }
    #[test]
    fn signing_output_exact_sidecar_key_name_is_protected() {
        let mut f = super::super::tests::Fixture::new();
        let out = f.stage.path.join("public").join("served.json");
        let backup = f.stage.path.join("archive");
        let first = served_plan(&f, out.clone());
        let sha = first.artifacts.scripts.keys().next().unwrap();
        let scripts = out.parent().unwrap().join("scripts");
        fs::create_dir_all(&scripts).unwrap();
        let key = scripts.join(format!("{sha}.js"));
        fs::rename(&f.key, &key).unwrap();
        f.key = key.clone();
        let before = fs::read(&key).unwrap();
        let plan = served_plan(&f, out.clone());
        assert_eq!(
            write_plan(&super::super::tests::root(), &plan, Some(&backup))
                .err()
                .unwrap()
                .exit_code,
            2
        );
        assert_eq!(fs::read(key).unwrap(), before);
        assert!(!out.exists());
        assert!(!backup.exists());
    }
}
