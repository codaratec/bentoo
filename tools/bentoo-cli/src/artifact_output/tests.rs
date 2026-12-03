#[cfg(any(windows, target_os = "linux"))]
mod artifact_output_tests {
    use crate::artifact_output::*;
    use crate::deck_assets::sha256;
    use std::{
        collections::BTreeMap,
        fs, io,
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(1);
    struct Fixture {
        path: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let parent = std::env::temp_dir().canonicalize().unwrap();
            let path = parent.join(format!(
                "bentoo-artifact-output-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self { path }
        }
        fn archives(&self) -> Vec<PathBuf> {
            let parent = self
                .path
                .join("tools")
                .join("bentoo-cli")
                .join(".cache")
                .join("artifact-output");
            fs::read_dir(parent)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.is_dir())
                .collect()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let parent = std::env::temp_dir().canonicalize().unwrap();
            if self.path.parent() == Some(parent.as_path())
                && self
                    .path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("bentoo-artifact-output-")
            {
                let _ = fs::remove_dir_all(&self.path);
            }
        }
    }
    fn write(f: &Fixture, target: &Path, new: &[u8], old: Option<&[u8]>) -> io::Result<Report> {
        write_artifact(&f.path, target, new, old, &[], None, &mut || Ok(()))
    }
    #[test]
    fn artifact_output_new_retains_intent_and_references_before_callback() {
        let f = Fixture::new();
        let target = f.path.join("public").join("new").join("envelope.json");
        let mut calls = 0;
        let report = write_artifact(
            &f.path,
            &target,
            b"fake public envelope",
            None,
            &[],
            None,
            &mut || {
                calls += 1;
                assert!(!target.exists());
                let archives = f.archives();
                assert_eq!(archives.len(), 1);
                assert_eq!(
                    fs::read(archives[0].join("candidate"))?,
                    b"fake public envelope"
                );
                assert_eq!(
                    fs::read(archives[0].join("new-reference"))?,
                    b"fake public envelope"
                );
                let intent: serde_json::Value =
                    serde_json::from_slice(&fs::read(archives[0].join("intent.json"))?)?;
                assert_eq!(intent["mode"], "new-no-replace");
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(report.mode, Mode::NewNoReplace);
        assert_eq!(report.before_sha256, None);
        assert_eq!(report.after_sha256, sha256(b"fake public envelope"));
        assert_eq!(fs::read(target).unwrap(), b"fake public envelope");
        assert!(!report.atomic);
        assert!(!report.automatic_recovery);
    }
    #[test]
    fn artifact_output_same_file_update_retains_raw_old_and_new() {
        let f = Fixture::new();
        let target = f.path.join("envelope.json");
        fs::write(&target, b"old fake public envelope\r\n").unwrap();
        let old_id = crate::native_file_ops::file_identity(&target).unwrap().1;
        let report = write(
            &f,
            &target,
            b"new public envelope",
            Some(b"old fake public envelope\r\n"),
        )
        .unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new public envelope");
        assert_eq!(
            fs::read(report.archive.join("old-reference")).unwrap(),
            b"old fake public envelope\r\n"
        );
        assert_eq!(
            fs::read(report.archive.join("displaced")).unwrap(),
            b"old fake public envelope\r\n"
        );
        assert_eq!(
            report.before_sha256,
            Some(sha256(b"old fake public envelope\r\n"))
        );
        #[cfg(windows)]
        {
            assert_eq!(report.mode, Mode::WindowsPinnedInPlace);
            assert!(!report.atomic);
            assert_eq!(
                crate::native_file_ops::file_identity(&target).unwrap().1,
                old_id
            );
            assert!(report.archive.join("candidate").is_file());
        }
        #[cfg(target_os = "linux")]
        {
            assert_eq!(report.mode, Mode::LinuxRetainingExchange);
            assert!(report.atomic);
            assert_eq!(
                crate::native_file_ops::file_identity(&report.archive.join("displaced"))
                    .unwrap()
                    .1,
                old_id
            );
            assert!(!report.archive.join("candidate").exists());
        }
    }
    #[test]
    fn artifact_output_prior_is_exact_and_existing_needs_authorization() {
        let f = Fixture::new();
        let target = f.path.join("envelope.json");
        fs::write(&target, b"old\r\n").unwrap();
        assert!(write(&f, &target, b"new", None).is_err());
        assert!(write(&f, &target, b"new", Some(b"old\n")).is_err());
        assert_eq!(fs::read(target).unwrap(), b"old\r\n");
        assert!(write(&f, &f.path.join("missing.json"), b"new", Some(b"old")).is_err());
    }
    #[test]
    fn artifact_output_callback_failure_keeps_all_evidence_without_write() {
        let f = Fixture::new();
        let target = f.path.join("envelope.json");
        fs::write(&target, b"old").unwrap();
        let error = write_artifact(
            &f.path,
            &target,
            b"new",
            Some(b"old"),
            &[],
            None,
            &mut || Err(io::Error::other("input changed")),
        )
        .unwrap_err();
        assert!(error.to_string().contains("evidence retained"));
        assert!(error.to_string().contains("no automatic rollback"));
        assert_eq!(fs::read(target).unwrap(), b"old");
        let archive = &f.archives()[0];
        for name in ["candidate", "old-reference", "new-reference", "intent.json"] {
            assert!(archive.join(name).is_file());
        }
    }
    #[test]
    fn artifact_output_late_writer_is_preserved_and_not_overwritten() {
        let f = Fixture::new();
        let target = f.path.join("envelope.json");
        fs::write(&target, b"old").unwrap();
        assert!(write_artifact(
            &f.path,
            &target,
            b"new",
            Some(b"old"),
            &[],
            None,
            &mut || fs::write(&target, b"third party")
        )
        .is_err());
        assert_eq!(fs::read(&target).unwrap(), b"third party");
        assert_eq!(
            fs::read(f.archives()[0].join("old-reference")).unwrap(),
            b"old"
        );
        let fresh = f.path.join("fresh.json");
        assert!(
            write_artifact(&f.path, &fresh, b"new", None, &[], None, &mut || fs::write(
                &fresh,
                b"late create"
            ))
            .is_err()
        );
        assert_eq!(fs::read(fresh).unwrap(), b"late create");
    }
    #[test]
    fn artifact_output_protected_path_and_hardlink_never_change() {
        let f = Fixture::new();
        let protected = f.path.join("fake-input.txt");
        fs::write(&protected, b"fake public input").unwrap();
        let protected_paths = vec![protected.clone()];
        assert!(write_artifact(
            &f.path,
            &protected,
            b"new",
            Some(b"fake public input"),
            &protected_paths,
            None,
            &mut || panic!("must reject first")
        )
        .is_err());
        let alias = f.path.join("alias.json");
        fs::hard_link(&protected, &alias).unwrap();
        assert!(write_artifact(
            &f.path,
            &alias,
            b"new",
            Some(b"fake public input"),
            &protected_paths,
            None,
            &mut || panic!("must reject first")
        )
        .is_err());
        assert_eq!(fs::read(&protected).unwrap(), b"fake public input");
        assert_eq!(fs::read(alias).unwrap(), b"fake public input");
    }
    #[test]
    fn artifact_output_archive_tamper_is_refused_and_retained() {
        let f = Fixture::new();
        let target = f.path.join("envelope.json");
        fs::write(&target, b"old").unwrap();
        assert!(write_artifact(
            &f.path,
            &target,
            b"new",
            Some(b"old"),
            &[],
            None,
            &mut || fs::write(f.archives()[0].join("candidate"), b"tampered")
        )
        .is_err());
        assert_eq!(fs::read(target).unwrap(), b"old");
        assert_eq!(
            fs::read(f.archives()[0].join("candidate")).unwrap(),
            b"tampered"
        );
    }
    #[test]
    fn artifact_output_unknown_archive_and_replaced_lock_fail_closed() {
        let f = Fixture::new();
        let target = f.path.join("envelope.json");
        write(&f, &target, b"first", None).unwrap();
        let history = f
            .path
            .join("tools")
            .join("bentoo-cli")
            .join(".cache")
            .join("artifact-output");
        let unknown = history.join("unrelated.txt");
        fs::write(&unknown, b"keep").unwrap();
        assert!(write(&f, &target, b"second", Some(b"first")).is_err());
        assert_eq!(fs::read(&unknown).unwrap(), b"keep");
        fs::remove_file(unknown).unwrap();
        fs::rename(
            history.join(".artifact-output.lock"),
            history.join("old-lock"),
        )
        .unwrap();
        fs::write(history.join(".artifact-output.lock"), b"").unwrap();
        let error = write(&f, &target, b"second", Some(b"first")).unwrap_err();
        assert!(error.to_string().contains("persisted owner identity"));
        assert_eq!(fs::read(target).unwrap(), b"first");
    }
    #[test]
    fn artifact_output_content_addressed_create_identical_and_conflict() {
        let f = Fixture::new();
        let dir = f.path.join("public").join("scripts");
        let script = "console.log('public fake');\r\n";
        let sha = sha256(script);
        let scripts = BTreeMap::from([(sha.clone(), script.to_owned())]);
        let first = write_content_addressed(&dir, &scripts).unwrap();
        assert_eq!(first.created, vec![dir.join(format!("{sha}.js"))]);
        assert!(first.retained_identical.is_empty());
        let second = write_content_addressed(&dir, &scripts).unwrap();
        assert!(second.created.is_empty());
        assert_eq!(second.retained_identical, first.created);
        fs::write(&first.created[0], b"other bytes").unwrap();
        assert!(write_content_addressed(&dir, &scripts).is_err());
        assert_eq!(fs::read(&first.created[0]).unwrap(), b"other bytes");
        assert!(
            write_content_addressed(&dir, &BTreeMap::from([("../bad".into(), script.into())]))
                .is_err()
        );
        assert!(
            write_content_addressed(&dir, &BTreeMap::from([("0".repeat(64), script.into())]))
                .is_err()
        );
    }
    #[test]
    fn artifact_output_empty_shrink_and_budget() {
        let f = Fixture::new();
        let target = f.path.join("envelope.json");
        fs::write(&target, b"long old envelope").unwrap();
        write(&f, &target, b"", Some(b"long old envelope")).unwrap();
        assert!(fs::read(&target).unwrap().is_empty());
        let oversized = vec![b'x'; 16 * 1024 * 1024 + 1];
        assert!(write(&f, &target, &oversized, Some(b"")).is_err());
        assert_eq!(f.archives().len(), 1);
    }
    #[test]
    fn artifact_output_archive_tree_is_not_an_output() {
        let f = Fixture::new();
        let target = f.path.join("envelope.json");
        write(&f, &target, b"first", None).unwrap();
        let bad = f.archives()[0].join("bad.json");
        assert!(write(&f, &bad, b"bad", None).is_err());
        assert!(!bad.exists());
    }
    #[test]
    fn artifact_output_unaliased_refuses_initial_link_before_read_or_callback() {
        let f = Fixture::new();
        let target = f.path.join("public.json");
        let alias = f.path.join("other-name");
        fs::write(&target, b"old public bytes").unwrap();
        fs::hard_link(&target, &alias).unwrap();
        let mut called = false;
        let error = write_artifact_unaliased(
            &f.path,
            &target,
            b"new public bytes",
            Some(b"old public bytes"),
            &[],
            None,
            &mut || {
                called = true;
                Ok(())
            },
        )
        .unwrap_err();
        assert!(error.to_string().contains("exactly one hard link"));
        assert!(!called);
        assert_eq!(fs::read(&target).unwrap(), b"old public bytes");
        assert_eq!(fs::read(alias).unwrap(), b"old public bytes");
        assert!(
            !f.path.join("tools").exists(),
            "initial alias refusal must not create archive state"
        );
    }
    #[test]
    fn artifact_output_unaliased_refuses_callback_late_link_and_retains_evidence() {
        let f = Fixture::new();
        let target = f.path.join("public.json");
        let alias = f.path.join("late-name");
        fs::write(&target, b"old public bytes").unwrap();
        let mut calls = 0;
        let error = write_artifact_unaliased(
            &f.path,
            &target,
            b"new public bytes",
            Some(b"old public bytes"),
            &[],
            None,
            &mut || {
                calls += 1;
                fs::hard_link(&target, &alias)
            },
        )
        .unwrap_err();
        assert_eq!(calls, 1);
        assert!(error.to_string().contains("evidence retained"));
        assert!(error.to_string().contains("exactly one hard link"));
        assert_eq!(fs::read(&target).unwrap(), b"old public bytes");
        assert_eq!(fs::read(alias).unwrap(), b"old public bytes");
        let archives = f.archives();
        assert_eq!(archives.len(), 1);
        assert_eq!(
            fs::read(archives[0].join("old-reference")).unwrap(),
            b"old public bytes"
        );
        assert_eq!(
            fs::read(archives[0].join("new-reference")).unwrap(),
            b"new public bytes"
        );
        assert!(!archives[0].join("displaced").exists());
    }
    #[test]
    fn artifact_output_unaliased_fresh_and_repeat_preserve_normal_operation() {
        let f = Fixture::new();
        let target = f.path.join("public.json");
        let first = write_artifact_unaliased(
            &f.path,
            &target,
            b"old public bytes",
            None,
            &[],
            None,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(first.mode, Mode::NewNoReplace);
        assert_eq!(crate::native_file_ops::file_link_count(&target).unwrap(), 1);
        let report = write_artifact_unaliased(
            &f.path,
            &target,
            b"new public bytes",
            Some(b"old public bytes"),
            &[],
            None,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new public bytes");
        assert_eq!(
            fs::read(report.archive.join("displaced")).unwrap(),
            b"old public bytes"
        );
        let intent: serde_json::Value =
            serde_json::from_slice(&fs::read(report.archive.join("intent.json")).unwrap()).unwrap();
        assert_eq!(intent["targetLinkPolicy"], "single-link");
    }
    #[test]
    fn artifact_output_default_hardlink_behavior_is_not_changed_by_strict_api() {
        let f = Fixture::new();
        let target = f.path.join("public.json");
        let alias = f.path.join("other-name");
        fs::write(&target, b"old public bytes").unwrap();
        fs::hard_link(&target, &alias).unwrap();
        let report = write(&f, &target, b"new public bytes", Some(b"old public bytes")).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new public bytes");
        assert_eq!(
            fs::read(report.archive.join("displaced")).unwrap(),
            b"old public bytes"
        );
        #[cfg(windows)]
        assert_eq!(fs::read(alias).unwrap(), b"new public bytes");
        #[cfg(target_os = "linux")]
        assert_eq!(fs::read(alias).unwrap(), b"old public bytes");
        let intent: serde_json::Value =
            serde_json::from_slice(&fs::read(report.archive.join("intent.json")).unwrap()).unwrap();
        assert!(intent.get("targetLinkPolicy").is_none());
    }
    #[test]
    fn artifact_output_real_reparse_and_late_protected_alias_refused() {
        let f = Fixture::new();
        let sentinel = f.path.join("external-public-sentinel");
        fs::write(&sentinel, b"keep external").unwrap();
        let target = f.path.join("envelope.json");
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(&sentinel, &target).unwrap();
        #[cfg(target_os = "linux")]
        std::os::unix::fs::symlink(&sentinel, &target).unwrap();
        assert!(write(&f, &target, b"bad", Some(b"keep external")).is_err());
        assert_eq!(fs::read(&sentinel).unwrap(), b"keep external");
        fs::remove_file(&target).unwrap();
        fs::write(&target, b"old").unwrap();
        let protected = vec![sentinel.clone()];
        assert!(write_artifact(
            &f.path,
            &target,
            b"bad",
            Some(b"old"),
            &protected,
            None,
            &mut || {
                fs::remove_file(&target)?;
                fs::hard_link(&sentinel, &target)
            }
        )
        .is_err());
        assert_eq!(fs::read(&sentinel).unwrap(), b"keep external");
        assert_eq!(fs::read(&target).unwrap(), b"keep external");
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn artifact_output_linux_symlinks_refused_and_public_modes_preserved() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let f = Fixture::new();
        let target = f.path.join("envelope.json");
        write(&f, &target, b"first", None).unwrap();
        assert_ne!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o044,
            0
        );
        let report = write(&f, &target, b"second", Some(b"first")).unwrap();
        assert_eq!(
            fs::metadata(&report.archive).unwrap().permissions().mode() & 0o077,
            0
        );
        assert_ne!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o044,
            0
        );
        let alias = f.path.join("alias.json");
        symlink(&target, &alias).unwrap();
        assert!(write(&f, &alias, b"bad", Some(b"second")).is_err());
        assert_eq!(fs::read(target).unwrap(), b"second");
        let dir = f.path.join("alias-dir");
        symlink(f.path.join("public"), &dir).unwrap();
        assert!(write(&f, &dir.join("out.json"), b"bad", None).is_err());
    }
}
