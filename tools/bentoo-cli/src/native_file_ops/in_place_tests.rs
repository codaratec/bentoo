// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::tests::{contents, link_file, Fixture};
use super::*;
use std::os::windows::fs::OpenOptionsExt;

#[test]
fn native_in_place_normal_growth_shrink_empty_and_source_retained() {
    for (old, new) in [
        (b"long original document".to_vec(), b"short".to_vec()),
        (vec![], vec![42; 96 * 1024]),
        (b"old".to_vec(), vec![]),
    ] {
        let f = Fixture::new();
        let [source, target, backup] = f.ready();
        fs::write(&target, &old).unwrap();
        fs::write(&source, &new).unwrap();
        let old_id = file_identity(&target).unwrap().1;
        let source_id = file_identity(&source).unwrap().1;
        let r = pinned_in_place(&source, &target, &backup, &sha256(&old), &sha256(&new)).unwrap();
        assert_eq!(r.target_identity, old_id);
        assert_eq!(r.source_identity, source_id);
        assert_ne!(r.backup_identity, old_id);
        assert_eq!(file_identity(&backup).unwrap().1, r.backup_identity);
        assert_eq!(contents(&target), new);
        assert_eq!(contents(&source), new);
        assert_eq!(contents(&backup), old);
    }
}

#[test]
fn native_in_place_unaliased_refuses_existing_alias_but_default_keeps_old_behavior() {
    let f = Fixture::new();
    let [source, target, backup] = f.ready();
    let alias = f.path.join("other-name");
    fs::hard_link(&target, &alias).unwrap();
    let error = pinned_in_place_unaliased(
        &source,
        &target,
        &backup,
        &sha256(b"expected original"),
        &sha256(b"new candidate"),
    )
    .unwrap_err();
    assert_eq!(error.phase, InPlacePhase::Preflight);
    assert!(!error.writes_started);
    assert!(!backup.exists());
    assert_eq!(contents(&target), b"expected original");
    assert_eq!(contents(&alias), b"expected original");
    assert_eq!(contents(&source), b"new candidate");
    pinned_in_place(
        &source,
        &target,
        &backup,
        &sha256(b"expected original"),
        &sha256(b"new candidate"),
    )
    .unwrap();
    assert_eq!(contents(&target), b"new candidate");
    assert_eq!(contents(&alias), b"new candidate");
    assert_eq!(contents(&backup), b"expected original");
}

#[test]
fn native_in_place_unaliased_regular_target_succeeds_with_source_retained() {
    let f = Fixture::new();
    let [source, target, backup] = f.ready();
    let id = file_identity(&target).unwrap().1;
    let report = pinned_in_place_unaliased(
        &source,
        &target,
        &backup,
        &sha256(b"expected original"),
        &sha256(b"new candidate"),
    )
    .unwrap();
    assert_eq!(report.target_identity, id);
    assert_eq!(contents(&target), b"new candidate");
    assert_eq!(contents(&source), b"new candidate");
    assert_eq!(contents(&backup), b"expected original");
    for path in [&source, &target, &backup] {
        assert_eq!(file_link_count(path).unwrap(), 1);
    }
}

#[test]
fn native_in_place_unaliased_checks_actual_locked_target_before_backup_and_write() {
    for checkpoint in ["verified", "backed-up"] {
        let f = Fixture::new();
        let [source, target, backup] = f.ready();
        let alias = f.path.join("late-name");
        let mut attempted = false;
        let mut linked = false;
        let result = in_place_inner_mode(
            &source,
            &target,
            &backup,
            &sha256(b"expected original"),
            &sha256(b"new candidate"),
            true,
            &mut |at| {
                if at == checkpoint {
                    attempted = true;
                    linked = fs::hard_link(&target, &alias).is_ok();
                }
                Ok(())
            },
        );
        assert!(attempted);
        if linked {
            let error = result.unwrap_err();
            assert!(!error.writes_started);
            assert_eq!(
                error.phase,
                if checkpoint == "verified" {
                    InPlacePhase::Preflight
                } else {
                    InPlacePhase::Backup
                }
            );
            assert_eq!(contents(&target), b"expected original");
            assert_eq!(contents(&alias), b"expected original");
            if checkpoint == "backed-up" {
                assert_eq!(contents(&backup), b"expected original");
            } else {
                assert!(!backup.exists());
            }
        } else {
            // The held Windows share mode itself may refuse the new link.
            // That is an observed protection, never an ignored failure.
            result.unwrap();
            assert!(!alias.exists());
            assert_eq!(contents(&target), b"new candidate");
            assert_eq!(file_link_count(&target).unwrap(), 1);
        }
        assert_eq!(contents(&source), b"new candidate");
    }
}

#[test]
fn native_in_place_preopen_reparse_source_and_target_refused_without_external_io() {
    for which in [0, 1] {
        let f = Fixture::new();
        let paths = f.ready();
        let sentinel = f.path.join("external-sentinel");
        let saved = f.path.join("saved-original");
        fs::write(&sentinel, b"external sentinel remains").unwrap();
        let id = file_identity(&sentinel).unwrap().1;
        fs::rename(&paths[which], &saved).unwrap();
        link_file(&sentinel, &paths[which]);
        let err = pinned_in_place(
            &paths[0],
            &paths[1],
            &paths[2],
            &sha256(b"expected original"),
            &sha256(b"new candidate"),
        )
        .unwrap_err();
        assert_eq!(err.phase, InPlacePhase::Preflight);
        assert!(!err.writes_started);
        assert_eq!(contents(&sentinel), b"external sentinel remains");
        assert_eq!(file_identity(&sentinel).unwrap().1, id);
        assert!(!paths[2].exists());
        assert!(fs::symlink_metadata(&paths[which])
            .unwrap()
            .file_type()
            .is_symlink());
    }
}

#[test]
fn native_in_place_after_last_hash_os_blocks_source_target_write_and_rename() {
    let f = Fixture::new();
    let [source, target, backup] = f.ready();
    let mut observed = false;
    in_place_inner(
        &source,
        &target,
        &backup,
        &sha256(b"expected original"),
        &sha256(b"new candidate"),
        &mut |at| {
            if at == "verified" {
                for path in [&source, &target] {
                    assert!(fs::write(path, b"concurrent write").is_err());
                    assert!(fs::rename(path, f.path.join("raced-entry")).is_err());
                }
                assert!(fs::rename(f.path.join("served"), f.path.join("served-moved")).is_err());
                assert!(
                    fs::rename(f.path.join("candidates"), f.path.join("candidates-moved")).is_err()
                );
                observed = true;
            }
            Ok(())
        },
    )
    .unwrap();
    assert!(observed);
    assert_eq!(contents(&source), b"new candidate");
    assert_eq!(contents(&target), b"new candidate");
    assert_eq!(contents(&backup), b"expected original");
}

#[test]
fn native_in_place_late_backup_create_new_collision_preserves_target() {
    let f = Fixture::new();
    let [source, target, backup] = f.ready();
    let error = in_place_inner(
        &source,
        &target,
        &backup,
        &sha256(b"expected original"),
        &sha256(b"new candidate"),
        &mut |at| {
            if at == "verified" {
                fs::write(&backup, b"late unrelated backup")?;
            }
            Ok(())
        },
    )
    .unwrap_err();
    assert_eq!(error.phase, InPlacePhase::Backup);
    assert!(!error.writes_started);
    assert_eq!(
        error.preserved_paths,
        [source.clone(), target.clone(), backup.clone()]
    );
    assert_eq!(contents(&backup), b"late unrelated backup");
    assert_eq!(contents(&target), b"expected original");
    assert_eq!(contents(&source), b"new candidate");
}

#[test]
fn native_in_place_existing_writer_handle_refused_before_backup() {
    for which in [0, 1] {
        let f = Fixture::new();
        let paths = f.ready();
        let _writer = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(1 | 2 | 4)
            .open(&paths[which])
            .unwrap();
        let error = pinned_in_place(
            &paths[0],
            &paths[1],
            &paths[2],
            &sha256(b"expected original"),
            &sha256(b"new candidate"),
        )
        .unwrap_err();
        assert_eq!(error.phase, InPlacePhase::Preflight);
        assert!(!error.writes_started);
        assert!(!paths[2].exists());
        assert_eq!(contents(&paths[0]), b"new candidate");
        assert_eq!(contents(&paths[1]), b"expected original");
    }
}

#[test]
fn native_in_place_partial_write_error_retains_all_three_objects() {
    let f = Fixture::new();
    let [source, target, backup] = f.ready();
    fs::write(&source, b"NEW").unwrap();
    let error = in_place_inner(
        &source,
        &target,
        &backup,
        &sha256(b"expected original"),
        &sha256(b"NEW"),
        &mut |at| {
            if at == "after-prefix" {
                Err(io::Error::other(
                    "injected interruption after actual target write",
                ))
            } else {
                Ok(())
            }
        },
    )
    .unwrap_err();
    assert_eq!(error.phase, InPlacePhase::Write);
    assert!(error.writes_started);
    assert_eq!(
        error.preserved_paths,
        [source.clone(), target.clone(), backup.clone()]
    );
    assert_eq!(contents(&source), b"NEW");
    assert_eq!(contents(&backup), b"expected original");
    assert_eq!(contents(&target), b"NEWected original");
    assert_ne!(sha256(&contents(&target)), sha256(b"NEW"));
    assert_ne!(sha256(&contents(&target)), sha256(b"expected original"));
}

#[test]
fn native_in_place_bad_expected_hash_or_bound_refused_before_backup() {
    for (old, new) in [
        ("invalid".to_string(), sha256(b"new candidate")),
        (sha256(b"other original"), sha256(b"new candidate")),
        (sha256(b"expected original"), sha256(b"other candidate")),
    ] {
        let f = Fixture::new();
        let [source, target, backup] = f.ready();
        let error = pinned_in_place(&source, &target, &backup, &old, &new).unwrap_err();
        assert_eq!(error.phase, InPlacePhase::Preflight);
        assert!(!error.writes_started);
        assert!(!backup.exists());
        assert_eq!(contents(&target), b"expected original");
        assert_eq!(contents(&source), b"new candidate");
    }
    let f = Fixture::new();
    let [source, target, backup] = f.ready();
    OpenOptions::new()
        .write(true)
        .open(&source)
        .unwrap()
        .set_len(MAX_FILE + 1)
        .unwrap();
    let error = pinned_in_place(
        &source,
        &target,
        &backup,
        &sha256(b"expected original"),
        &sha256(b"new candidate"),
    )
    .unwrap_err();
    assert_eq!(error.phase, InPlacePhase::Preflight);
    assert!(!error.writes_started);
    assert!(!backup.exists());
    assert_eq!(contents(&target), b"expected original");
}
