// SPDX-License-Identifier: MIT
//! Independent real rsync on fresh owned fixtures only. No production code
//! invokes this executable; the accepted profile is bytes, membership and
//! integer-second mtimes, with platform metadata limits stated explicitly.
use super::*;
use std::{
    process::Command,
    time::{Duration, Instant},
};
fn executable() -> PathBuf {
    std::env::var_os("BENTOO_RSYNC")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if cfg!(windows) {
                PathBuf::from("C:/softwares/cygwin64/bin/rsync.exe")
            } else {
                PathBuf::from("rsync")
            }
        })
}
fn run(stage: &crate::deck_assets::Stage, dry: bool) -> Vec<u8> {
    stage.owned().unwrap();
    let source = crate::native_file_ops::hold_directory(&stage.path.join("source")).unwrap();
    let receiver = crate::native_file_ops::hold_directory(&stage.path.join("receiver")).unwrap();
    source.check().unwrap();
    receiver.check().unwrap();
    let mut command = Command::new(executable());
    command.current_dir(&stage.path).args([
        "-a",
        "--delete",
        "--exclude",
        ".git",
        "--exclude",
        gates::MARKER,
        "--exclude",
        "guestbook.bento.html",
    ]);
    if dry {
        command.args(["-n", "-v", "--itemize-changes"]);
    }
    // Relative operands cannot accidentally become rsync's HOST:path remote
    // syntax on Windows. Both are direct descendants of this nonce-owned stage.
    command.args(["source/", "receiver/"]);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = command
        .spawn()
        .expect("real rsync is required for this ignored oracle; no skip/pretend success");
    let started = Instant::now();
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if started.elapsed() > Duration::from_secs(30) {
            child.kill().unwrap();
            let _ = child.wait();
            panic!("local rsync fixture timed out");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        result.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    stage.owned().unwrap();
    source.check().unwrap();
    receiver.check().unwrap();
    result.stdout
}
#[test]
#[ignore = "requires real native rsync; executes original dry flags then local-only archive mirror in a nonce-owned fixture"]
fn site_prepare_real_rsync_archive_quickcheck_exclusions_and_deletions() {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    for name in ["source", "receiver"] {
        fs::create_dir(stage.path.join(name)).unwrap();
    }
    let source_path = stage.path.join("source");
    let receiver_path = stage.path.join("receiver");
    for (path, key, value) in [
        (&source_path, "same-second.bin", b"aaaa".as_slice()),
        (&receiver_path, "same-second.bin", b"bbbb".as_slice()),
        (&source_path, "changed-time.bin", b"1111".as_slice()),
        (&receiver_path, "changed-time.bin", b"2222".as_slice()),
        (&source_path, "new/index.html", b"new".as_slice()),
        (&receiver_path, "remove.html", b"gone".as_slice()),
        (
            &receiver_path,
            "guestbook.bento.html",
            b"old room must remain".as_slice(),
        ),
        (&source_path, gates::MARKER, b"new local marker".as_slice()),
        (
            &receiver_path,
            gates::MARKER,
            b"old excluded marker".as_slice(),
        ),
        (
            &source_path,
            "nested/.bento-release.json",
            b"new nested marker".as_slice(),
        ),
        (
            &receiver_path,
            "nested/.bento-release.json",
            b"old nested marker".as_slice(),
        ),
        (
            &receiver_path,
            "nested/guestbook.bento.html",
            b"nested guestbook excluded".as_slice(),
        ),
        (
            &source_path,
            "nested/.git/file",
            b"excluded new git data".as_slice(),
        ),
        (
            &receiver_path,
            "nested/.git/file",
            b"preserved git data".as_slice(),
        ),
    ] {
        tests::write(path, key, value);
    }
    tests::stamp(&source_path.join("same-second.bin"), 1000, 100_000_000);
    tests::stamp(&receiver_path.join("same-second.bin"), 1000, 900_000_000);
    tests::stamp(&source_path.join("changed-time.bin"), 2000, 0);
    tests::stamp(&receiver_path.join("changed-time.bin"), 1000, 0);
    let source = tree::Tree::capture(&source_path).unwrap();
    let receiver = tree::Tree::capture(&receiver_path).unwrap();
    // inventory intentionally skips .git at every depth. Original rsync also
    // excludes it, so record the test-only sentinel independently.
    let git_sentinel = fs::read(tree::path(&receiver_path, "nested/.git/file").unwrap()).unwrap();
    let patterns = vec![
        ".git".into(),
        gates::MARKER.into(),
        "guestbook.bento.html".into(),
    ];
    let replay = mirror::plan(&source, &receiver, &patterns).unwrap();
    assert_eq!(replay.hidden_differences, vec!["same-second.bin"]);
    let predicted_path = stage.path.join("predicted");
    replay
        .materialize(&source, &receiver, &predicted_path)
        .unwrap();
    let predicted = tree::Tree::capture(&predicted_path).unwrap();
    let dry = run(&stage, true);
    assert!(!dry.is_empty());
    source.verify().unwrap();
    receiver.verify().unwrap();
    run(&stage, false);
    source.verify().unwrap();
    let actual = tree::Tree::capture(&receiver_path).unwrap();
    assert_eq!(
        actual.files.keys().collect::<Vec<_>>(),
        predicted.files.keys().collect::<Vec<_>>()
    );
    for (name, (entry, meta)) in &actual.files {
        let (want, expected_meta) = &predicted.files[name];
        assert_eq!(entry.sha256, want.sha256, "real rsync file {name}");
        assert_eq!(
            meta.modified_seconds, expected_meta.modified_seconds,
            "real rsync integer-second mtime {name}"
        );
    }
    assert_eq!(actual.read("same-second.bin").unwrap(), b"bbbb");
    assert_eq!(actual.read("changed-time.bin").unwrap(), b"1111");
    assert_eq!(
        fs::read(tree::path(&receiver_path, "nested/.git/file").unwrap()).unwrap(),
        git_sentinel
    );
    assert!(!receiver_path.join("remove.html").exists());
    println!("SITE_PREPARE_RSYNC real native -a dry and local mirror: {} files, size+mtime-second quickcheck, nested component exclusions, deletion and protected .git sentinel; no ACL/ownership/xattr or compression claims",actual.files.len());
}
