// SPDX-License-Identifier: MIT
use super::*;
use crate::ci_catalog::{self, tier::TierDecision};
use std::process::{Child, Command};
fn identity() -> Identity {
    Identity {
        platform: platform(),
        recipe_sha256: "a".repeat(64),
        executable_sha256: "b".repeat(64),
        environment_sha256: "c".repeat(64),
    }
}
fn item(signature_length: usize) -> Item {
    Item {
        step: Step {
            id: "memory#1".into(),
            legacy_id: "memory#1".into(),
            file: ".github/checks/memory.yml".into(),
            job_key: "memory".into(),
            job: "memory".into(),
            name: "memory".into(),
            run: "native fixture".into(),
            env: serde_json::Map::new(),
            wd: ".".into(),
            shell: None,
            uses: None,
            with: Value::Null,
            condition: None,
            origin: vec![],
            raw: json!({"run":"native fixture"}),
            platform: here().into(),
            legacy_catalog: false,
            setup: None,
            scripts: vec![],
            references: vec![],
            needs: vec![],
            job_providers: vec![],
            signature: "d".repeat(signature_length),
            tier: TierDecision::default(),
            execution: ci_catalog::BlockedExecution {
                state: "blocked-not-run",
                reasons: vec![],
            },
        },
        invocation: Some(Invocation {
            args: vec!["test-fixture".into()],
            kind: "native".into(),
            proof: "test".into(),
        }),
        needs: vec![],
        blocked: vec![],
        why: "memory test".into(),
        always: false,
        sequential: false,
        estimate_ms: 2000,
        memory_mb: 512,
    }
}
fn result(item: &Item, peak: u64) -> ResultEntry {
    let mut value = entry(item, Status::Passed, String::new());
    value.exit_code = Some(0);
    value.log = Some("memory.log".into());
    value.log_sha256 = Some("e".repeat(64));
    value.key = "f".repeat(64);
    value.memory = Usage {
        metric: METRIC.into(),
        peak_rss_bytes: Some(peak),
        samples: 3,
        complete: true,
        notes: vec![],
    };
    value
}
fn plan(items: Vec<Item>, mode: Mode) -> ExecutionPlan {
    ExecutionPlan {
        format: 1,
        mode,
        scope: "all".into(),
        base: None,
        items,
        omitted: vec![],
        diagnostics: vec![],
        contract_proofs: BTreeMap::new(),
        planned_source: evidence::Snapshot {
            commit: "a".repeat(40),
            sha256: "b".repeat(64),
            files: BTreeMap::new(),
        },
        definition_sha256: "c".repeat(64),
        execution_status: "not-run-plan-only",
        cache_policy: "no-pass-reuse",
    }
}
#[test]
fn last_two_max_is_rounded_up_and_only_successful_executed_runs_learn() {
    for length in [20, 64] {
        let temp = evidence::Temp::new().unwrap();
        let path = temp.path.join("memory.json");
        let i = item(length);
        let mut weights = Weights::load(&path, &identity()).unwrap();
        assert!(weights.notes[0].contains("absent"));
        for peak in [100 * MIB, 90 * MIB, 80 * MIB + 1, 70 * MIB, 60 * MIB] {
            assert!(weights.learn(&i, &result(&i, peak), Mode::Full).unwrap());
        }
        assert_eq!(
            weights
                .reservations(&plan(vec![i.clone()], Mode::Full))
                .unwrap()[&i.step.signature],
            70
        );
        let key = job_key(&i, Mode::Full).unwrap();
        assert_eq!(weights.records[&key].peaks_rss_bytes.len(), 4);
        let record = Record {
            signature: i.step.signature.clone(),
            peaks_rss_bytes: vec![80 * MIB + 1],
        };
        assert_eq!(record.weight().unwrap(), 81);
        for status in [
            Status::Failed,
            Status::TimedOut,
            Status::Cancelled,
            Status::Deferred,
            Status::Skipped,
            Status::Blocked,
            Status::NotHere,
            Status::Planned,
        ] {
            let mut r = result(&i, MIB);
            r.status = status;
            assert!(!weights.learn(&i, &r, Mode::Full).unwrap());
        }
        let mut r = result(&i, MIB);
        r.exit_code = Some(64);
        assert!(!weights.learn(&i, &r, Mode::Full).unwrap());
        r = result(&i, MIB);
        r.flaky = true;
        assert!(!weights.learn(&i, &r, Mode::Full).unwrap());
        r = result(&i, MIB);
        r.rerun = Some(Box::new(result(&i, MIB)));
        assert!(!weights.learn(&i, &r, Mode::Full).unwrap());
        for usage in [
            Usage::default(),
            Usage {
                complete: false,
                ..result(&i, MIB).memory
            },
            Usage {
                samples: 0,
                ..result(&i, MIB).memory
            },
            Usage {
                peak_rss_bytes: Some(0),
                ..result(&i, MIB).memory
            },
            Usage {
                peak_rss_bytes: Some(MAX_RSS + 1),
                ..result(&i, MIB).memory
            },
        ] {
            r = result(&i, MIB);
            r.memory = usage;
            assert!(!weights.learn(&i, &r, Mode::Full).unwrap());
        }
        assert_eq!(
            weights
                .reservations(&plan(vec![i.clone()], Mode::Full))
                .unwrap()[&i.step.signature],
            70
        );
        weights.save_atomic(&path).unwrap();
        let loaded = Weights::load(&path, &identity()).unwrap();
        assert!(loaded.notes.is_empty());
        assert_eq!(
            loaded
                .reservations(&plan(vec![i.clone()], Mode::Full))
                .unwrap()[&i.step.signature],
            70
        );
    }
}
#[test]
fn identity_and_actual_invocation_environment_cwd_mode_are_bound() {
    let temp = evidence::Temp::new().unwrap();
    let path = temp.path.join("memory.json");
    let i = item(20);
    let mut weights = Weights::load(&path, &identity()).unwrap();
    weights
        .learn(&i, &result(&i, 42 * MIB), Mode::Full)
        .unwrap();
    weights.save_atomic(&path).unwrap();
    for changed in [
        Identity {
            platform: "different-platform".into(),
            ..identity()
        },
        Identity {
            recipe_sha256: "1".repeat(64),
            ..identity()
        },
        Identity {
            executable_sha256: "2".repeat(64),
            ..identity()
        },
        Identity {
            environment_sha256: "3".repeat(64),
            ..identity()
        },
    ] {
        let stale = Weights::load(&path, &changed).unwrap();
        assert!(stale.records.is_empty());
        assert!(stale.notes[0].contains("stale"));
    }
    let mut altered = i.clone();
    altered
        .invocation
        .as_mut()
        .unwrap()
        .args
        .push("--changed".into());
    assert!(weights
        .reservations(&plan(vec![altered], Mode::Full))
        .unwrap()
        .is_empty());
    let mut altered = i.clone();
    altered.step.env.insert("SEEDS".into(), json!(9));
    assert!(weights
        .reservations(&plan(vec![altered], Mode::Full))
        .unwrap()
        .is_empty());
    let mut altered = i.clone();
    altered.step.wd = "slides".into();
    assert!(weights
        .reservations(&plan(vec![altered], Mode::Full))
        .unwrap()
        .is_empty());
    assert!(weights
        .reservations(&plan(vec![i.clone()], Mode::Affected))
        .unwrap()
        .is_empty());
    let mut bad = result(&i, 99 * MIB);
    bad.native.as_mut().unwrap().args.push("changed".into());
    assert!(weights.learn(&i, &bad, Mode::Full).is_err());
    let mut bad = result(&i, 99 * MIB);
    bad.key.clear();
    assert!(weights.learn(&i, &bad, Mode::Full).is_err());
}
fn serialized_cache() -> Value {
    let i = item(20);
    json!({"format":1,"metric":METRIC,"identity":identity(),"records":{job_key(&i,Mode::Full).unwrap():{"signature":i.step.signature,"peaks_rss_bytes":[MIB]}}})
}
#[test]
fn malformed_negative_unbounded_or_unknown_cache_values_are_rejected() {
    let temp = evidence::Temp::new().unwrap();
    let path = temp.path.join("memory.json");
    let valid = serialized_cache();
    let key = job_key(&item(20), Mode::Full).unwrap();
    let mut cases = vec![json!({}), json!([])];
    let mut c = valid.clone();
    c["format"] = json!(2);
    cases.push(c);
    let mut c = valid.clone();
    c["identity"]["recipe_sha256"] = json!("A".repeat(64));
    cases.push(c);
    let mut c = valid.clone();
    c["metric"] = json!("committed-memory");
    cases.push(c);
    let mut c = valid.clone();
    c["records"][&key]["signature"] = json!("x".repeat(20));
    cases.push(c);
    for peaks in [
        json!([]),
        json!([-1]),
        json!([0]),
        json!([1.5]),
        json!([MAX_RSS + 1]),
        json!([1, 2, 3, 4, 5]),
    ] {
        let mut c = valid.clone();
        c["records"][&key]["peaks_rss_bytes"] = peaks;
        cases.push(c);
    }
    let mut c = valid.clone();
    c["extra"] = json!(true);
    cases.push(c);
    for c in cases {
        fs::write(&path, serde_json::to_vec(&c).unwrap()).unwrap();
        assert!(Weights::load(&path, &identity()).is_err(), "{c}");
    }
    fs::write(&path, b"{broken").unwrap();
    assert!(Weights::load(&path, &identity()).is_err());
    fs::write(&path, vec![b' '; MAX_CACHE as usize + 1]).unwrap();
    assert!(Weights::load(&path, &identity()).is_err());
    fs::write(&path, serde_json::to_vec(&valid).unwrap()).unwrap();
    assert!(Weights::load(&path, &identity()).is_ok());
    assert!(Weights::load(
        &path,
        &Identity {
            recipe_sha256: "invalid".into(),
            ..identity()
        }
    )
    .is_err());
}
#[test]
fn concurrent_stale_writers_merge_only_new_observations_and_leave_no_partial_cache() {
    let temp = evidence::Temp::new().unwrap();
    let path = temp.path.join("memory.json");
    let i = item(64);
    let mut first = Weights::load(&path, &identity()).unwrap();
    let mut second = Weights::load(&path, &identity()).unwrap();
    first.learn(&i, &result(&i, 100 * MIB), Mode::Full).unwrap();
    second
        .learn(&i, &result(&i, 200 * MIB), Mode::Full)
        .unwrap();
    thread::scope(|scope| {
        let p = &path;
        scope.spawn(move || first.save_atomic(p).unwrap());
        second.save_atomic(p).unwrap();
    });
    let mut third = Weights::load(&path, &identity()).unwrap();
    let key = job_key(&i, Mode::Full).unwrap();
    assert_eq!(third.records[&key].peaks_rss_bytes.len(), 2);
    third.learn(&i, &result(&i, 50 * MIB), Mode::Full).unwrap();
    third.save_atomic(&path).unwrap();
    third.save_atomic(&path).unwrap();
    let loaded = Weights::load(&path, &identity()).unwrap();
    assert_eq!(loaded.records[&key].peaks_rss_bytes.len(), 3);
    assert!(fs::read_dir(&temp.path).unwrap().all(|e| !e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .ends_with(".tmp")));
}
#[test]
fn sampling_errors_and_no_samples_cannot_look_like_measured_zero() {
    let mut s = Sampler::new();
    assert!(!s.due(Duration::from_millis(199)));
    assert!(s.due(Duration::from_millis(200)));
    s.sample(Duration::from_millis(200), Ok(None));
    assert_eq!(s.finish(), Usage::default());
    let mut s = Sampler::new();
    s.sample(Duration::from_millis(200), Ok(Some(7 * MIB)));
    assert!(!s.due(Duration::from_millis(1199)));
    s.sample(Duration::from_millis(1200), Ok(Some(3 * MIB)));
    let u = s.finish();
    assert!(u.learnable());
    assert_eq!(u.peak_rss_bytes, Some(7 * MIB));
    let mut s = Sampler::new();
    s.sample(Duration::from_millis(200), Err(invalid("denied")));
    s.sample(Duration::from_millis(1200), Ok(Some(MIB)));
    let u = s.finish();
    assert!(!u.complete);
    assert!(!u.learnable());
    assert!(u.notes[0].contains("denied"));
    let i = item(20);
    let mut old = serde_json::to_value(result(&i, MIB)).unwrap();
    old.as_object_mut().unwrap().remove("memory");
    let r: ResultEntry = serde_json::from_value(old).unwrap();
    assert_eq!(r.memory, Usage::default());
}
#[test]
fn oversized_reservations_run_alone_and_invalid_weights_are_rejected() {
    let memory = Arc::new(Mutex::new(0));
    let large = reserve_memory(&memory, 150, 100).unwrap().unwrap();
    assert!(reserve_memory(&memory, 10, 100).unwrap().is_none());
    assert!(reserve_memory(&memory, 150, 100).unwrap().is_none());
    drop(large);
    let small = reserve_memory(&memory, 10, 100).unwrap().unwrap();
    assert!(reserve_memory(&memory, 150, 100).unwrap().is_none());
    let another = reserve_memory(&memory, 10, 100).unwrap().unwrap();
    assert_eq!(*memory.lock().unwrap(), 20);
    drop(small);
    drop(another);
    assert!(reserve_memory(&memory, 150, 100).unwrap().is_some());
    for (signature, weight) in [
        ("a".repeat(20), 0),
        ("a".repeat(64), usize::MAX),
        ("invalid".into(), 1),
    ] {
        assert!(validate_weights(&BTreeMap::from([(signature, weight)])).is_err());
    }
    assert!(validate_weights(&BTreeMap::from([
        ("a".repeat(20), 42),
        ("b".repeat(64), 43)
    ]))
    .is_ok());
}
struct Owned(Child);
impl Drop for Owned {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn spawn_probe(mode: &str, ready: Option<&Path>) -> Owned {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args([
        "--exact",
        "check_runner::memory::tests::resident_memory_child_probe",
        "--nocapture",
    ])
    .env("BENTOO_MEMORY_PROBE", mode)
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    if let Some(p) = ready {
        c.env("BENTOO_MEMORY_READY", p);
    }
    Owned(c.spawn().unwrap())
}
#[test]
fn resident_memory_child_probe() {
    let Ok(mode) = std::env::var("BENTOO_MEMORY_PROBE") else {
        return;
    };
    if mode == "fork" {
        let child = spawn_probe("leaf", None);
        // This owned helper exits before the first 200ms tick. Its child
        // remains alive and must not disappear from the observed tree.
        std::mem::forget(child);
        std::process::exit(0);
    }
    // Spawn descendants immediately. The runner must assign the root to its
    // Windows JobObject before resuming its initially suspended primary thread.
    let mut child = if mode == "tree" || mode == "child" {
        Some(spawn_probe(
            if mode == "tree" { "child" } else { "leaf" },
            None,
        ))
    } else if mode == "reparent" {
        let mut helper = spawn_probe("fork", None);
        assert!(helper.0.wait().unwrap().success());
        None
    } else {
        None
    };
    let mb = if mode == "unrelated" { 128 } else { 24 };
    let mut allocation = vec![0u8; mb * 1024 * 1024];
    for page in allocation.chunks_mut(4096) {
        page[0] = 0xa5;
    }
    if mode == "unrelated" {
        fs::write(std::env::var_os("BENTOO_MEMORY_READY").unwrap(), b"ready").unwrap();
        thread::sleep(Duration::from_secs(20));
    } else if let Some(child) = child.as_mut() {
        assert!(child.0.wait().unwrap().success());
    } else {
        thread::sleep(Duration::from_millis(1400));
    }
    std::hint::black_box(&allocation);
}
#[test]
#[cfg(any(windows, target_os = "linux"))]
fn real_owned_tree_counts_grandchildren_and_excludes_unrelated_processes() {
    let temp = evidence::Temp::new().unwrap();
    let ready = temp.path.join("ready");
    let unrelated = spawn_probe("unrelated", Some(&ready));
    let began = Instant::now();
    while !ready.exists() {
        assert!(began.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(10));
    }
    let log = temp.path.join("tree.log");
    let args = vec![
        "--exact".into(),
        "check_runner::memory::tests::resident_memory_child_probe".into(),
        "--nocapture".into(),
    ];
    let run = process::execute(
        &std::env::current_exe().unwrap(),
        &args,
        &temp.path,
        &BTreeMap::from([("BENTOO_MEMORY_PROBE".into(), "tree".into())]),
        &log,
        10_000,
        &AtomicBool::new(false),
    )
    .unwrap();
    drop(unrelated);
    assert_eq!(
        run.status,
        Status::Passed,
        "{}",
        fs::read_to_string(log).unwrap()
    );
    #[cfg(windows)]
    assert!(run.memory.complete, "{:?}", run.memory);
    #[cfg(target_os = "linux")]
    assert!(
        !run.memory.complete
            && run
                .memory
                .notes
                .iter()
                .any(|n| n.contains("observation-only")),
        "{:?}",
        run.memory
    );
    assert!(run.memory.samples >= 2, "{:?}", run.memory);
    let peak = run.memory.peak_rss_bytes.unwrap();
    assert!(
        peak >= 65 * MIB,
        "grandchildren absent from sampled peak: {peak}"
    );
    assert!(
        peak < 180 * MIB,
        "unrelated resident process was counted: {peak}"
    );
    let reparented = process::execute(
        &std::env::current_exe().unwrap(),
        &args,
        &temp.path,
        &BTreeMap::from([("BENTOO_MEMORY_PROBE".into(), "reparent".into())]),
        &temp.path.join("reparent.log"),
        10_000,
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(reparented.status, Status::Passed);
    assert!(
        reparented
            .memory
            .peak_rss_bytes
            .is_some_and(|v| v >= 42 * MIB),
        "early orphan disappeared from observed RSS: {:?}",
        reparented.memory
    );
    let cancelled = process::execute(
        &std::env::current_exe().unwrap(),
        &args,
        &temp.path,
        &BTreeMap::new(),
        &temp.path.join("cancelled.log"),
        1000,
        &AtomicBool::new(true),
    )
    .unwrap();
    assert_eq!(cancelled.memory, Usage::default());
}
