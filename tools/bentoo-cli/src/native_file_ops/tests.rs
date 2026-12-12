// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::*;
#[cfg(target_os = "linux")]
use sha2::{Digest, Sha256};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) struct Fixture {
    pub(super) path: PathBuf,
    parent: PathBuf,
}
impl Fixture {
    pub(super) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let path = parent.join(format!(
            "bentoo-native-file-ops-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        crate::guestbook::private_dir(&path).unwrap();
        for name in ["candidates", "served", "archive"] {
            crate::guestbook::private_dir(&path.join(name)).unwrap();
        }
        Self { path, parent }
    }
    fn paths(&self) -> [PathBuf; 3] {
        [
            self.path.join("candidates/source"),
            self.path.join("served/target"),
            self.path.join("archive/displaced"),
        ]
    }
    pub(super) fn ready(&self) -> [PathBuf; 3] {
        let paths = self.paths();
        fs::write(&paths[0], b"new candidate").unwrap();
        fs::write(&paths[1], b"expected original").unwrap();
        paths
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.path.parent() == Some(self.parent.as_path())
            && self
                .path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("bentoo-native-file-ops-")
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
pub(super) fn contents(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap()
}

#[test]
fn native_link_count_queries_the_same_regular_object_without_reading_its_bytes() {
    let f = Fixture::new();
    let [source, target, _] = f.ready();
    assert_eq!(file_link_count(&source).unwrap(), 1);
    assert_eq!(file_link_count(&target).unwrap(), 1);
    let alias = f.path.join("public-alias");
    fs::hard_link(&target, &alias).unwrap();
    assert_eq!(file_link_count(&target).unwrap(), 2);
    assert_eq!(file_link_count(&alias).unwrap(), 2);
    fs::remove_file(&alias).unwrap();
    assert_eq!(file_link_count(&target).unwrap(), 1);
    assert!(file_link_count(&f.path).is_err());
    assert!(file_link_count(&f.path.join("absent")).is_err());
    let reparse = f.path.join("reparse-alias");
    link_file(&target, &reparse);
    assert!(file_link_count(&reparse).is_err());
    assert_eq!(contents(&target), b"expected original");
}

#[test]
fn native_file_identity_is_pinned_and_serde_is_strict() {
    let f = Fixture::new();
    let [source, _, _] = f.ready();
    let (held, id) = file_identity(&source).unwrap();
    let encoded = serde_json::to_value(&id).unwrap();
    assert_eq!(
        serde_json::from_value::<FileIdentity>(encoded.clone()).unwrap(),
        id
    );
    let mut unknown = encoded;
    unknown
        .as_object_mut()
        .unwrap()
        .insert("invented".into(), true.into());
    assert!(serde_json::from_value::<FileIdentity>(unknown).is_err());
    let saved = f.path.join("candidates/original");
    fs::rename(&source, &saved).unwrap();
    fs::write(&source, b"replacement object").unwrap();
    assert!(held.check().is_err());
    assert_ne!(file_identity(&source).unwrap().1, id);
    assert_eq!(file_identity(&saved).unwrap().1, id);
}

#[test]
fn native_pinned_lock_refuses_new_inode_and_repeated_live_lock() {
    let f = Fixture::new();
    let path = f.path.join("lock");
    fs::write(&path, []).unwrap();
    let id = file_identity(&path).unwrap().1;
    let lock = open_pinned_lock(&path, &id).unwrap();
    lock.check().unwrap();
    assert!(open_pinned_lock(&path, &id).is_err());
    let saved = f.path.join("old-lock");
    #[cfg(windows)]
    {
        // The OS, not a later metadata check, must block lock-file rename.
        assert!(fs::rename(&path, &saved).is_err());
        lock.check().unwrap();
        drop(lock);
        fs::rename(&path, &saved).unwrap();
    }
    #[cfg(target_os = "linux")]
    {
        fs::rename(&path, &saved).unwrap();
        assert!(lock.check().is_err());
    }
    fs::write(&path, []).unwrap();
    assert!(open_pinned_lock(&path, &id).is_err());
    assert_ne!(file_identity(&path).unwrap().1, id);
    assert_eq!(contents(&saved), b"");
}

#[cfg(target_os = "linux")]
#[test]
fn native_replacement_keeps_exact_prior_object() {
    let f = Fixture::new();
    let [source, target, displaced] = f.ready();
    // Metadata-only identity handles may coexist with the replacement.
    let (_source_probe, new_id) = file_identity(&source).unwrap();
    let (_target_probe, old_id) = file_identity(&target).unwrap();
    let outcome = atomic_replace_retaining(&source, &target, &displaced).unwrap();
    assert_eq!(outcome.previous_identity, old_id);
    assert_eq!(file_identity(&displaced).unwrap().1, old_id);
    assert_eq!(file_identity(&target).unwrap().1, new_id);
    assert_eq!(contents(&target), b"new candidate");
    assert_eq!(contents(&displaced), b"expected original");
    assert!(!source.exists());
}

#[cfg(target_os = "linux")]
#[test]
fn native_replacement_after_last_digest_retains_actual_third_party_object() {
    let f = Fixture::new();
    let [source, target, displaced] = f.ready();
    let old_id = file_identity(&target).unwrap().1;
    let observed_digest = Sha256::digest(contents(&target));
    let saved = f.path.join("served/pre-race-original");
    let mut raced_id = None;
    let result = replace_inner(
        &source,
        &target,
        &displaced,
        &mut || {
            // A concrete path replacement after ALL primitive preflight probes,
            // corresponding to a caller's final old-hash check racing a writer.
            assert_eq!(Sha256::digest(contents(&target)), observed_digest);
            fs::rename(&target, &saved)?;
            fs::write(&target, b"actual concurrent third-party data")?;
            raced_id = Some(file_identity(&target)?.1);
            Ok(())
        },
        &mut || Ok(()),
    )
    .unwrap();
    assert_ne!(result.previous_identity, old_id);
    assert_eq!(Some(result.previous_identity), raced_id);
    assert_eq!(contents(&displaced), b"actual concurrent third-party data");
    assert_eq!(contents(&saved), b"expected original");
    assert_eq!(contents(&target), b"new candidate");
}

#[test]
fn native_replacement_refuses_existing_backup_and_missing_target_without_deleting() {
    let f = Fixture::new();
    let [source, target, displaced] = f.ready();
    fs::write(&displaced, b"never overwrite backup").unwrap();
    let error = atomic_replace_retaining(&source, &target, &displaced).unwrap_err();
    assert_eq!(error.phase, ReplacePhase::Preflight);
    assert_eq!(
        error.preserved_paths,
        [source.clone(), target.clone(), displaced.clone()]
    );
    assert_eq!(contents(&source), b"new candidate");
    assert_eq!(contents(&target), b"expected original");
    assert_eq!(contents(&displaced), b"never overwrite backup");
    fs::remove_file(&displaced).unwrap();
    let old = f.path.join("served/retained-original");
    fs::rename(&target, &old).unwrap();
    assert!(atomic_replace_retaining(&source, &target, &displaced).is_err());
    assert_eq!(contents(&source), b"new candidate");
    assert_eq!(contents(&old), b"expected original");
    assert!(!displaced.exists());
}

#[cfg(target_os = "linux")]
#[test]
fn native_replacement_late_backup_collision_never_overwrites_the_backup() {
    let f = Fixture::new();
    let [source, target, displaced] = f.ready();
    let result = replace_inner(
        &source,
        &target,
        &displaced,
        &mut || {
            fs::write(&displaced, b"late unrelated backup")?;
            Ok(())
        },
        &mut || Ok(()),
    );
    assert!(
        result.is_err(),
        "the atomic primitive must not overwrite an existing backup"
    );
    assert_eq!(contents(&displaced), b"late unrelated backup");
    let old = b"expected original";
    assert!(fs::read(&source).is_ok_and(|b| b == old) || fs::read(&target).is_ok_and(|b| b == old));
}

#[cfg(target_os = "linux")]
#[test]
fn native_replacement_phase_two_failure_explicitly_keeps_previous_at_source() {
    let f = Fixture::new();
    let [source, target, displaced] = f.ready();
    let error = replace_inner(&source, &target, &displaced, &mut || Ok(()), &mut || {
        fs::write(&displaced, b"concurrent backup entry")?;
        Ok(())
    })
    .unwrap_err();
    assert_eq!(error.phase, ReplacePhase::Preserve);
    assert_eq!(error.previous_location, PreviousLocation::Source);
    assert_eq!(contents(&source), b"expected original");
    assert_eq!(contents(&target), b"new candidate");
    assert_eq!(contents(&displaced), b"concurrent backup entry");
}

pub(super) fn link_file(target: &Path, link: &Path) {
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(target, link)
        .expect("Windows symlink control requires actual local symlink capability");
    #[cfg(target_os = "linux")]
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn native_replacement_after_last_check_target_reparse_never_touches_external_sentinel() {
    let f = Fixture::new();
    let [source, target, displaced] = f.ready();
    let sentinel = f.path.join("external-sentinel");
    let saved = f.path.join("served/original-before-link");
    fs::write(&sentinel, b"external sentinel must remain").unwrap();
    let external_id = file_identity(&sentinel).unwrap().1;
    let result = replace_inner(
        &source,
        &target,
        &displaced,
        &mut || {
            fs::rename(&target, &saved)?;
            link_file(&sentinel, &target);
            Ok(())
        },
        &mut || Ok(()),
    );
    assert_eq!(contents(&sentinel), b"external sentinel must remain");
    assert_eq!(file_identity(&sentinel).unwrap().1, external_id);
    assert!(
        result.is_err(),
        "a displaced reparse object cannot be reported as a regular-file success"
    );
    assert_eq!(contents(&saved), b"expected original");
}

#[cfg(target_os = "linux")]
#[test]
fn native_replacement_after_last_check_source_reparse_never_touches_external_sentinel() {
    let f = Fixture::new();
    let [source, target, displaced] = f.ready();
    let sentinel = f.path.join("external-sentinel");
    let saved = f.path.join("candidates/original-before-link");
    fs::write(&sentinel, b"external candidate sentinel must remain").unwrap();
    let external_id = file_identity(&sentinel).unwrap().1;
    let result = replace_inner(
        &source,
        &target,
        &displaced,
        &mut || {
            fs::rename(&source, &saved)?;
            link_file(&sentinel, &source);
            Ok(())
        },
        &mut || Ok(()),
    );
    assert_eq!(
        contents(&sentinel),
        b"external candidate sentinel must remain"
    );
    assert_eq!(file_identity(&sentinel).unwrap().1, external_id);
    assert!(result.is_err());
    assert_eq!(contents(&saved), b"new candidate");
}

#[test]
fn native_file_operations_refuse_links_and_relative_or_hidden_components() {
    let f = Fixture::new();
    let [source, target, displaced] = f.ready();
    let link = f.path.join("link");
    link_file(&source, &link);
    assert!(file_identity(&link).is_err());
    assert!(atomic_replace_retaining(&link, &target, &displaced).is_err());
    assert!(file_identity(Path::new("relative")).is_err());
    let raw_parent = PathBuf::from(format!("{}/../native-file-ops-escape", f.path.display()));
    assert!(file_identity(&raw_parent).is_err());
    let raw_dot = PathBuf::from(format!("{}/./candidates/source", f.path.display()));
    assert!(file_identity(&raw_dot).is_err());
    assert_eq!(contents(&source), b"new candidate");
    assert_eq!(contents(&target), b"expected original");
}

#[cfg(windows)]
#[test]
fn native_windows_retaining_replacement_is_unsupported_before_io() {
    let f = Fixture::new();
    let [source, target, displaced] = f.ready();
    assert_eq!(
        check_retaining_replace_supported().unwrap_err().kind(),
        io::ErrorKind::Unsupported
    );
    let error = atomic_replace_retaining(&source, &target, &displaced).unwrap_err();
    assert_eq!(error.error.kind(), io::ErrorKind::Unsupported);
    assert_eq!(error.phase, ReplacePhase::Preflight);
    assert_eq!(
        error.preserved_paths,
        [source.clone(), target.clone(), displaced.clone()]
    );
    assert_eq!(contents(&source), b"new candidate");
    assert_eq!(contents(&target), b"expected original");
    assert!(!displaced.exists());
    // No stat/create attempt should occur, even for completely absent paths.
    let absent = f.path.join("not-created");
    assert_eq!(
        atomic_replace_retaining(
            &absent.join("source"),
            &absent.join("target"),
            &absent.join("displaced")
        )
        .unwrap_err()
        .error
        .kind(),
        io::ErrorKind::Unsupported
    );
    assert!(!absent.exists());
}

#[cfg(windows)]
#[test]
fn native_windows_unsupported_replacement_preserves_link_sentinel_and_existing_backup() {
    let f = Fixture::new();
    let [source, target, displaced] = f.ready();
    let sentinel = f.path.join("external-source-sentinel");
    fs::write(&sentinel, b"external sentinel remains untouched").unwrap();
    fs::remove_file(&source).unwrap();
    link_file(&sentinel, &source);
    fs::write(&displaced, b"unrelated backup remains untouched").unwrap();
    let identity = file_identity(&sentinel).unwrap().1;
    let error = atomic_replace_retaining(&source, &target, &displaced).unwrap_err();
    assert_eq!(error.error.kind(), io::ErrorKind::Unsupported);
    assert_eq!(contents(&sentinel), b"external sentinel remains untouched");
    assert_eq!(file_identity(&sentinel).unwrap().1, identity);
    assert!(fs::symlink_metadata(&source)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(contents(&displaced), b"unrelated backup remains untouched");
    assert_eq!(contents(&target), b"expected original");
}
