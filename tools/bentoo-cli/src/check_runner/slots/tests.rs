// SPDX-License-Identifier: MIT
use super::*;
use std::process::{Child, Command, Stdio};
const TEST: &str = "check_runner::slots::tests::slot_child_probe";
struct Owned(Child);
impl Drop for Owned {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn child(mode: &str, context: Option<&Context>, root: &Path, tag: &str, kind: Kind) -> Owned {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", TEST, "--nocapture"])
        .env("BENTOO_SLOTS_PROBE", mode)
        .env("BENTOO_SLOTS_DIR", root)
        .env("BENTOO_SLOTS_TAG", tag)
        .env(
            "BENTOO_SLOTS_KIND",
            if kind == Kind::Shared {
                "shared"
            } else {
                "exclusive"
            },
        )
        // These historical variables must not influence a typed issued context.
        .env("BENTO_JOB_SLOTS", root.join("must-not-be-read"))
        .env("BENTO_JOB_SLOTS_N", "999999")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(context) = context {
        command.env(
            "BENTOO_SLOTS_CONTEXT",
            serde_json::to_string(context).unwrap(),
        );
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    Owned(command.spawn().unwrap())
}
fn wait(path: &Path) {
    let began = Instant::now();
    while !path.exists() {
        assert!(
            began.elapsed() < Duration::from_secs(8),
            "timed out waiting for {}",
            path.display()
        );
        thread::sleep(Duration::from_millis(10));
    }
}
fn release(root: &Path, tag: &str, child: &mut Owned) {
    fs::write(root.join(format!("{tag}.release")), b"release").unwrap();
    assert!(child.0.wait().unwrap().success());
}
fn lease(pool: &Pool, kind: Kind) -> Lease {
    match pool
        .acquire(
            kind,
            &AtomicBool::new(false),
            Some(Instant::now() + Duration::from_secs(3)),
        )
        .unwrap()
    {
        Acquire::Lease(value) => value,
        _ => panic!("expected a real slot lease"),
    }
}
#[test]
fn slot_child_probe() {
    let Ok(mode) = std::env::var("BENTOO_SLOTS_PROBE") else {
        return;
    };
    let root = PathBuf::from(std::env::var_os("BENTOO_SLOTS_DIR").unwrap());
    let tag = std::env::var("BENTOO_SLOTS_TAG").unwrap();
    if mode == "owner" {
        let pool = Pool::create_owned(&root, 1).unwrap();
        fs::write(
            root.join(format!("{tag}.ready")),
            serde_json::to_vec(&pool.context()).unwrap(),
        )
        .unwrap();
        let began = Instant::now();
        while !root.join(format!("{tag}.release")).exists() {
            assert!(began.elapsed() < Duration::from_secs(15));
            thread::sleep(Duration::from_millis(10));
        }
        return;
    }
    // Test bootstrap is explicit; production exposes no env import function.
    let context: Context =
        serde_json::from_str(&std::env::var("BENTOO_SLOTS_CONTEXT").unwrap()).unwrap();
    let pool = Pool::attach(&context).unwrap();
    let kind = if std::env::var("BENTOO_SLOTS_KIND").unwrap() == "shared" {
        Kind::Shared
    } else {
        Kind::Exclusive
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let watcher = if mode == "cancel" {
        let signal = cancel.clone();
        let stop = stop.clone();
        let path = root.join(format!("{tag}.cancel"));
        Some(thread::spawn(move || {
            while !stop.load(Ordering::Acquire) {
                if path.exists() {
                    signal.store(true, Ordering::Release);
                    break;
                }
                thread::sleep(Duration::from_millis(5));
            }
        }))
    } else {
        None
    };
    fs::write(root.join(format!("{tag}.waiting")), b"waiting").unwrap();
    let acquired = pool
        .acquire(
            kind,
            &cancel,
            Some(Instant::now() + Duration::from_secs(10)),
        )
        .unwrap();
    stop.store(true, Ordering::Release);
    if let Some(watcher) = watcher {
        watcher.join().unwrap();
    }
    if mode == "cancel" {
        assert!(matches!(acquired, Acquire::Cancelled));
        fs::write(root.join(format!("{tag}.ready")), b"cancelled").unwrap();
        return;
    }
    let Acquire::Lease(held) = acquired else {
        panic!("native slot child did not acquire a lease");
    };
    assert_eq!(held.kind(), kind);
    fs::write(root.join(format!("{tag}.ready")), held.index().to_string()).unwrap();
    let began = Instant::now();
    while !root.join(format!("{tag}.release")).exists() {
        assert!(began.elapsed() < Duration::from_secs(12));
        thread::sleep(Duration::from_millis(10));
    }
    drop(held);
}
#[test]
fn two_real_processes_share_capacity_release_cancel_and_recover_after_a_holder_crash() {
    let temp = evidence::Temp::new().unwrap();
    let pool = Pool::create_owned(&temp.path, 2).unwrap();
    let context = pool.context();
    let mut first = child("hold", Some(&context), &temp.path, "one", Kind::Shared);
    wait(&temp.path.join("one.ready"));
    let mut second = child("hold", Some(&context), &temp.path, "two", Kind::Shared);
    wait(&temp.path.join("two.ready"));
    assert_ne!(
        fs::read_to_string(temp.path.join("one.ready")).unwrap(),
        fs::read_to_string(temp.path.join("two.ready")).unwrap()
    );
    assert!(matches!(
        pool.acquire(
            Kind::Shared,
            &AtomicBool::new(false),
            Some(Instant::now() + Duration::from_millis(80))
        )
        .unwrap(),
        Acquire::Deadline
    ));
    let mut cancelled = child("cancel", Some(&context), &temp.path, "cancel", Kind::Shared);
    wait(&temp.path.join("cancel.waiting"));
    fs::write(temp.path.join("cancel.cancel"), b"cancel").unwrap();
    wait(&temp.path.join("cancel.ready"));
    assert!(cancelled.0.wait().unwrap().success());
    second.0.kill().unwrap();
    second.0.wait().unwrap();
    let recovered = lease(&pool, Kind::Shared);
    assert_eq!(recovered.kind(), Kind::Shared);
    drop(recovered);
    release(&temp.path, "one", &mut first);
    let a = lease(&pool, Kind::Shared);
    let b = lease(&pool, Kind::Shared);
    assert_ne!(a.index(), b.index());
    assert_eq!(
        pool.context(),
        context,
        "crash recovery must not unlink or replace lock identities"
    );
    assert!(!temp.path.join("must-not-be-read").exists());
}
#[test]
fn independent_runs_keep_their_original_jobs_capacity() {
    let temp = evidence::Temp::new().unwrap();
    let first = Pool::create_owned(&temp.path, 1).unwrap();
    let second = Pool::create_owned(&temp.path, 3).unwrap();
    let a = lease(&first, Kind::Shared);
    let b = lease(&second, Kind::Shared);
    let c = lease(&second, Kind::Shared);
    let d = lease(&second, Kind::Shared);
    assert_eq!(first.context().capacity(), 1);
    assert_eq!(second.context().capacity(), 3);
    assert_ne!(first.context().path(), second.context().path());
    assert!(matches!(
        first
            .acquire(
                Kind::Shared,
                &AtomicBool::new(false),
                Some(Instant::now() + Duration::from_millis(40))
            )
            .unwrap(),
        Acquire::Deadline
    ));
    drop((a, b, c, d));
}
#[test]
fn exclusive_waiter_blocks_new_shared_work_then_runs_alone_across_processes() {
    let temp = evidence::Temp::new().unwrap();
    let pool = Pool::create_owned(&temp.path, 2).unwrap();
    let ordinary = lease(&pool, Kind::Shared);
    let mut exclusive = child(
        "hold",
        Some(&pool.context()),
        &temp.path,
        "alone",
        Kind::Exclusive,
    );
    wait(&temp.path.join("alone.waiting"));
    let began = Instant::now();
    loop {
        let entry = pool.open("entry.lock").unwrap();
        if !try_lock(&entry, true).unwrap() {
            break;
        }
        assert!(began.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!temp.path.join("alone.ready").exists());
    assert!(matches!(
        pool.acquire(
            Kind::Shared,
            &AtomicBool::new(false),
            Some(Instant::now() + Duration::from_millis(80))
        )
        .unwrap(),
        Acquire::Deadline
    ));
    drop(ordinary);
    wait(&temp.path.join("alone.ready"));
    assert!(matches!(
        pool.acquire(
            Kind::Shared,
            &AtomicBool::new(false),
            Some(Instant::now() + Duration::from_millis(80))
        )
        .unwrap(),
        Acquire::Deadline
    ));
    release(&temp.path, "alone", &mut exclusive);
    drop(lease(&pool, Kind::Shared));
}
#[test]
fn owner_process_death_invalidates_its_context_and_wakes_attached_waiters() {
    let temp = evidence::Temp::new().unwrap();
    let mut owner = child("owner", None, &temp.path, "owner", Kind::Shared);
    let ready = temp.path.join("owner.ready");
    wait(&ready);
    let context: Context = serde_json::from_slice(&fs::read(ready).unwrap()).unwrap();
    let attached = Pool::attach(&context).unwrap();
    let held = lease(&attached, Kind::Shared);
    owner.0.kill().unwrap();
    owner.0.wait().unwrap();
    assert!(Pool::attach(&context).is_err());
    assert!(matches!(
        attached
            .acquire(
                Kind::Shared,
                &AtomicBool::new(false),
                Some(Instant::now() + Duration::from_secs(1))
            )
            .unwrap(),
        Acquire::OwnerGone
    ));
    drop(held);
}
#[test]
fn cancellation_deadline_invalid_context_and_replaced_lock_files_fail_closed() {
    let temp = evidence::Temp::new().unwrap();
    assert!(Pool::create_owned(&temp.path, 0).is_err());
    assert!(Pool::create_owned(&temp.path, 65).is_err());
    let pool = Pool::create_owned(&temp.path, 1).unwrap();
    assert!(matches!(
        pool.acquire(Kind::Shared, &AtomicBool::new(true), None)
            .unwrap(),
        Acquire::Cancelled
    ));
    assert!(matches!(
        pool.acquire(Kind::Shared, &AtomicBool::new(false), Some(Instant::now()))
            .unwrap(),
        Acquire::Deadline
    ));
    let context = pool.context();
    let mut forged = context.clone();
    forged.capacity = 2;
    assert!(Pool::attach(&forged).is_err());
    let mut forged = context.clone();
    forged.format = 99;
    assert!(Pool::attach(&forged).is_err());
    let mut forged = context.clone();
    forged.platform = "other-platform".into();
    assert!(Pool::attach(&forged).is_err());
    let mut forged = context.clone();
    forged.nonce = "a".repeat(64);
    assert!(Pool::attach(&forged).is_err());
    let mut forged = context.clone();
    forged.path = forged.path.join("..");
    assert!(Pool::attach(&forged).is_err());
    let target = context.path().join("slot-0.lock");
    fs::rename(&target, context.path().join("old-slot")).unwrap();
    fs::write(&target, b"").unwrap();
    assert!(Pool::attach(&context).is_err());
    assert!(pool
        .acquire(
            Kind::Shared,
            &AtomicBool::new(false),
            Some(Instant::now() + Duration::from_secs(1))
        )
        .is_err());
}
#[test]
fn leased_executor_waits_cancellably_and_holds_capacity_until_process_cleanup() {
    let temp = evidence::Temp::new().unwrap();
    let pool = Pool::create_owned(&temp.path, 1).unwrap();
    let held = lease(&pool, Kind::Shared);
    let args = vec![
        "--exact".into(),
        "check_runner::tests::native_child_probe".into(),
        "--nocapture".into(),
    ];
    let env = BTreeMap::from([("BENTOO_RUNNER_PROBE".into(), "sleep".into())]);
    let program = std::env::current_exe().unwrap();
    let cancelled = process::execute_leased(
        &program,
        &args,
        &temp.path,
        &env,
        &temp.path.join("cancel.log"),
        1000,
        &AtomicBool::new(true),
        &pool,
        Kind::Shared,
        None,
    )
    .unwrap();
    assert_eq!(cancelled.status, Status::Cancelled);
    assert_eq!(cancelled.code, None);
    assert_eq!(cancelled.memory, memory::Usage::default());
    let deferred = process::execute_leased(
        &program,
        &args,
        &temp.path,
        &env,
        &temp.path.join("defer.log"),
        1000,
        &AtomicBool::new(false),
        &pool,
        Kind::Shared,
        Some(Instant::now() + Duration::from_millis(60)),
    )
    .unwrap();
    assert_eq!(deferred.status, Status::Deferred);
    assert_eq!(deferred.code, None);
    assert_eq!(deferred.memory, memory::Usage::default());
    drop(held);
    thread::scope(|scope| {
        let worker = scope.spawn(|| {
            process::execute_leased(
                &program,
                &args,
                &temp.path,
                &env,
                &temp.path.join("actual.log"),
                750,
                &AtomicBool::new(false),
                &pool,
                Kind::Shared,
                None,
            )
            .unwrap()
        });
        let began = Instant::now();
        loop {
            let file = pool.open("slot-0.lock").unwrap();
            if !try_lock(&file, false).unwrap() {
                break;
            }
            assert!(began.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(
            pool.acquire(
                Kind::Shared,
                &AtomicBool::new(false),
                Some(Instant::now() + Duration::from_millis(50))
            )
            .unwrap(),
            Acquire::Deadline
        ));
        let outcome = worker.join().unwrap();
        assert_eq!(outcome.status, Status::TimedOut);
    });
    drop(lease(&pool, Kind::Shared));
}
