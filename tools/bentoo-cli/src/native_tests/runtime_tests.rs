// SPDX-License-Identifier: MIT
use super::*;

pub(super) fn fixture() -> (crate::deck_assets::Stage, Value) {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let root = &stage.path;
    let mut packages = Vec::new();
    let mut members = Vec::new();
    for (relative, name, _) in MEMBERS {
        let directory = root.join("runtime").join(relative);
        fs::create_dir_all(directory.join("src")).unwrap();
        fs::write(directory.join("Cargo.toml"), "[package]\n").unwrap();
        let source = directory.join("src/lib.rs");
        fs::write(&source, "pub fn fixture() {}\n").unwrap();
        let kinds = if *relative == "core" {
            json!(["rlib"])
        } else {
            json!(["cdylib", "rlib"])
        };
        let id = format!("path+file:///fixture/{relative}#{name}@0.1.0");
        members.push(id.clone());
        packages.push(json!({"name":name,"id":id,"edition":"2021","manifest_path":directory.join("Cargo.toml"),"targets":[{"name":name.replace('-',"_"),"src_path":source,"kind":kinds,"crate_types":kinds,"test":true,"doc":true,"doctest":true,"edition":"2021"}]}));
    }
    let result = json!({"workspace_root":root.join("runtime"),"workspace_members":members,"packages":packages});
    (stage, result)
}

#[test]
fn runtime_metadata_requires_all_nine_real_unit_and_rustdoc_targets() {
    let (stage, metadata_value) = fixture();
    let encoded = serde_json::to_vec(&metadata_value).unwrap();
    let targets = metadata(&encoded, &stage.path).unwrap();
    assert_eq!(targets.len(), 9);
    let reject = |value: &Value| {
        assert!(metadata(&serde_json::to_vec(value).unwrap(), &stage.path).is_err())
    };
    for key in ["test", "doc", "doctest"] {
        let mut changed = metadata_value.clone();
        changed["packages"][0]["targets"][0][key] = json!(false);
        reject(&changed);
    }
    let mut changed = metadata_value.clone();
    changed["packages"].as_array_mut().unwrap().remove(0);
    reject(&changed);
    let mut changed = metadata_value.clone();
    changed["workspace_members"].as_array_mut().unwrap().pop();
    reject(&changed);
    let mut changed = metadata_value.clone();
    changed["packages"][0]["targets"][0]["edition"] = json!("2024");
    reject(&changed);
    let mut changed = metadata_value.clone();
    changed["packages"][0]["targets"][0]["name"] = json!("fake");
    reject(&changed);
    let mut changed = metadata_value.clone();
    changed["packages"][0]["targets"][0]["kind"] = json!(["cdylib"]);
    reject(&changed);
    let mut changed = metadata_value.clone();
    changed["packages"][0]["targets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":["custom-build"]}));
    reject(&changed);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    assert_eq!(manifests(&root).unwrap().as_array().unwrap().len(), 10);
}

#[test]
fn workspace_cargo_frames_cannot_omit_or_duplicate_a_unit_image() {
    let (stage, value) = fixture();
    let targets = metadata(&serde_json::to_vec(&value).unwrap(), &stage.path).unwrap();
    let directory = stage.path.join("target");
    fs::create_dir(&directory).unwrap();
    let mut events = Vec::new();
    for target in &targets {
        let path = directory.join(format!("{}.exe", target.name));
        fs::write(&path, b"MZnative unit fixture").unwrap();
        events.push(json!({"reason":"compiler-artifact","package_id":target.id,"target":{"name":target.name,"kind":target.kinds,"src_path":target.source},"filenames":[path],"executable":path,"profile":{"test":true}}));
    }
    let dependency = directory.join("libserde_json.rlib");
    fs::write(&dependency, b"registry dependency library fixture").unwrap();
    events.push(json!({"reason":"compiler-artifact","package_id":"registry+https://github.com/rust-lang/crates.io-index#serde_json@1.0.0","target":{"name":"serde_json","kind":["lib"]},"filenames":[dependency],"executable":null,"profile":{"test":false}}));
    let encode = |events: &[Value]| {
        let mut text = events
            .iter()
            .map(|event| serde_json::to_string(event).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        text.push_str("\n{\"reason\":\"build-finished\",\"success\":true}\n");
        text
    };
    let sealed = frames(encode(&events).as_bytes(), &targets, &directory).unwrap();
    assert_eq!(sealed.units.len(), 9);
    assert_eq!(
        sealed.files[&dependency],
        hash(b"registry dependency library fixture")
    );
    fs::write(&dependency, b"tampered registry dependency").unwrap();
    assert!(verify_artifacts(&sealed.files).is_err());
    let rebaselined = frames(encode(&events).as_bytes(), &targets, &directory).unwrap();
    assert!(same_artifacts(&sealed.files, &rebaselined.files).is_err());
    fs::write(&dependency, b"registry dependency library fixture").unwrap();
    for index in 0..9 {
        let mut changed = events.clone();
        changed.remove(index);
        assert!(frames(encode(&changed).as_bytes(), &targets, &directory).is_err());
    }
    let mut changed = events.clone();
    changed.push(events[0].clone());
    assert!(frames(encode(&changed).as_bytes(), &targets, &directory).is_err());
    let mut changed = events;
    changed[0]["target"]["name"] = json!("foreign");
    assert!(frames(encode(&changed).as_bytes(), &targets, &directory).is_err());
    assert!(frames(
        b"{\"reason\":\"build-finished\",\"success\":true}\n",
        &targets,
        &directory
    )
    .is_err());
    assert!(frames(b"human compiler output", &targets, &directory).is_err());
}

#[test]
fn actual_rustdoc_names_counts_and_ignored_cases_are_not_inferred_from_comments() {
    let a = "src/lib.rs - Example::first (line 12)";
    let b = "src/lib.rs - Example::second (line 30)";
    let all = doc_listing(&format!("{a}: test\n{b}: test\n\n2 tests, 0 benchmarks\n")).unwrap();
    let ignored = doc_listing(&format!("{b}: test\n\n1 test, 0 benchmarks\n")).unwrap();
    let transcript=format!("running 2 tests\ntest {a} ... ok\ntest {b} ... ignored, explicit source annotation\ntest result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s\n");
    let proof = doc_proof(&all, &ignored, &transcript).unwrap();
    assert_eq!(proof["passed"], 1);
    assert_eq!(proof["executed"], json!([a]));
    for changed in [
        transcript.replace("1 passed", "0 passed"),
        transcript.replace(&format!("test {a} ... ok\n"), ""),
        transcript.replace("... ok", "... FAILED"),
        transcript.replace(a, "forged name"),
        format!("{transcript}{transcript}"),
    ] {
        assert!(doc_proof(&all, &ignored, &changed).is_err());
    }
    assert!(doc_listing("fake: test\nfake: test\n2 tests, 0 benchmarks\n").is_err());
    assert!(doc_listing("0 tests, 0 benchmarks\nforged: test\n").is_err());
    let zero="running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
    assert_eq!(doc_proof(&[], &[], zero).unwrap()["passed"], 0);
    assert!(doc_proof(&all, &ignored, zero).is_err());
    assert!(normalized_block("").is_err());
    assert_eq!(blocks(&format!("{zero}{zero}")).unwrap().len(), 2);
}

#[test]
fn libraries_cannot_be_mutated_or_rebaselined_between_cargo_and_rustdoc_phases() {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let path = stage.path.join("libruntime.rlib");
    fs::write(&path, b"original library bytes").unwrap();
    let initial = BTreeMap::from([(path.clone(), hash(b"original library bytes"))]);
    verify_artifacts(&initial).unwrap();
    same_artifacts(&initial, &initial).unwrap();
    fs::write(&path, b"changed library bytes").unwrap();
    assert!(verify_artifacts(&initial).is_err());
    let rebaselined = BTreeMap::from([(path.clone(), hash(b"changed library bytes"))]);
    assert!(same_artifacts(&initial, &rebaselined).is_err());
    fs::write(&path, b"original library bytes").unwrap();
    let mut enlarged = initial.clone();
    let extra = stage.path.join("extra.rlib");
    fs::write(&extra, b"extra library bytes").unwrap();
    enlarged.insert(extra, hash(b"extra library bytes"));
    assert!(same_artifacts(&initial, &enlarged).is_err());
    assert!(same_artifacts(&initial, &BTreeMap::new()).is_err());
    same_artifacts(&initial, &initial).unwrap();
}
