// SPDX-License-Identifier: MIT
use super::*;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn registry_keeps_previous_baselines_and_only_frozen_measured_new_minima() {
    assert_eq!(TESTS.len(), 117);
    assert_eq!(
        TESTS[..78].iter().map(|rig| rig.minimum).sum::<usize>(),
        18_205
    );
    assert_eq!(TESTS.iter().map(|rig| rig.minimum).sum::<usize>(), 88_413);
    assert!(TESTS.iter().all(|rig| rig.minimum > 1));
    assert_eq!(
        TESTS
            .iter()
            .map(|rig| rig.name)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        TESTS.len()
    );
    assert!(TESTS.iter().all(|rig| rig.name != "audience-projection"));
}

#[test]
fn reviewed_original_generators_accept_crlf_but_reject_any_body_drift() {
    assert_eq!(FIXTURES.len(), 3);
    for fixture in FIXTURES {
        let bytes = fs::read(root().join(fixture.path)).unwrap();
        validate(fixture, &bytes).unwrap();
        let lf = String::from_utf8(bytes).unwrap().replace("\r\n", "\n");
        validate(fixture, lf.replace('\n', "\r\n").as_bytes()).unwrap();
        assert!(validate(
            fixture,
            format!("// changed mutation schedule\n{lf}").as_bytes()
        )
        .is_err());
        assert!(validate(fixture, &vec![b'x'; MAX_FIXTURE as usize + 1]).is_err());
    }
}

#[test]
fn selected_fixture_bytes_join_the_existing_bundle_and_final_source_seals() {
    let input = frontend::Stage::new().unwrap();
    let output = frontend::Stage::new().unwrap();
    let fixture = &FIXTURES[0];
    let source = input.path.join(fixture.path);
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    let bytes = fs::read(root().join(fixture.path)).unwrap();
    fs::write(&source, &bytes).unwrap();
    let mut copied = BTreeMap::new();
    stage(&input.path, &output.path, &[rig("sync", 2)], &mut copied).unwrap();
    assert_eq!(copied.len(), 1);
    let target = output.path.join(fixture.path);
    assert_eq!(fs::read(&target).unwrap(), bytes);
    assert!(!output.path.join(FIXTURES[1].path).exists());
    let hash = format!("{:x}", Sha256::digest(&bytes));
    assert_eq!(copied[&source], hash);
    let allowed = BTreeMap::from([(target.canonicalize().unwrap(), hash)]);
    let meta = json!({"inputs":{fixture.path:{}}});
    validate_inputs(&meta, &output.path, &allowed).unwrap();
    fs::write(&target, b"altered copied generator").unwrap();
    assert!(validate_inputs(&meta, &output.path, &allowed).is_err());
}

#[test]
fn unrelated_rigs_do_not_read_helpers_and_needed_drift_never_gets_healed() {
    let input = frontend::Stage::new().unwrap();
    let output = frontend::Stage::new().unwrap();
    let mut copied = BTreeMap::new();
    stage(
        &input.path,
        &output.path,
        &[rig("type-model", 33)],
        &mut copied,
    )
    .unwrap();
    assert!(copied.is_empty());
    let source = input.path.join(FIXTURES[0].path);
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::write(&source, b"changed original helper").unwrap();
    assert!(stage(&input.path, &output.path, &[rig("sync", 2)], &mut copied).is_err());
    assert_eq!(fs::read(&source).unwrap(), b"changed original helper");
    assert!(!output.path.join(FIXTURES[0].path).exists());
    assert!(copied.is_empty());
}

#[test]
fn entry_facades_bind_full_original_sources_and_only_import_the_instrumented_entry() {
    assert_eq!(ENTRY_FACADES.len(), 2);
    for (entry, body) in ENTRY_FACADES {
        let output = frontend::Stage::new().unwrap();
        fs::create_dir(output.path.join("scripts")).unwrap();
        let source = fs::read_to_string(root().join(entry.path)).unwrap();
        let mut allowed = BTreeMap::new();
        let facade = entry_facade(entry.rig, &source, &output.path, &mut allowed)
            .unwrap()
            .unwrap();
        assert_eq!(fs::read_to_string(&facade).unwrap(), *body);
        assert_eq!(*body, format!("import './test-{}.ts';\n", entry.rig));
        assert!(!body.contains("__bentooDone"));
        assert!(!body.contains("export"));
        assert_eq!(allowed.len(), 1);
        assert_eq!(
            allowed[&facade.canonicalize().unwrap()],
            format!("{:x}", Sha256::digest(body.as_bytes()))
        );
        let meta = json!({"inputs":{format!("scripts/native-facade-{}.ts",entry.rig):{}}});
        validate_inputs(&meta, &output.path, &allowed).unwrap();
        fs::write(&facade, "export const forged = true;").unwrap();
        assert!(validate_inputs(&meta, &output.path, &allowed).is_err());
        fs::remove_file(&facade).unwrap();
        allowed.clear();
        assert!(entry_facade(
            entry.rig,
            &format!("// body drift\n{source}"),
            &output.path,
            &mut allowed
        )
        .is_err());
        assert!(allowed.is_empty());
        assert!(!facade.exists());
        let crlf = source.replace("\r\n", "\n").replace('\n', "\r\n");
        assert!(entry_facade(entry.rig, &crlf, &output.path, &mut allowed).is_ok());
    }
}

#[test]
fn facade_admission_does_not_change_other_entry_export_guards() {
    let output = frontend::Stage::new().unwrap();
    let mut allowed = BTreeMap::new();
    assert!(entry_facade(
        "some-other-rig",
        "export const unsupported = true;",
        &output.path,
        &mut allowed
    )
    .unwrap()
    .is_none());
    assert!(allowed.is_empty());
    assert!(facade_evidence("some-other-rig").is_none());
    let exported = json!({"outputs":{"bundle.js":{"imports":[],"exports":["unsupported"]}}});
    assert!(validate_metadata(&exported).is_err());
}
