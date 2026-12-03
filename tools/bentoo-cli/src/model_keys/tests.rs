// SPDX-License-Identifier: MIT
use super::*;
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn authority() -> String {
    fs::read_to_string(root().join(AUTHORITY)).unwrap()
}
#[test]
fn real_model_matches_the_original_committed_generator_bytes() {
    let root = root();
    let model = fs::read_to_string(root.join(MODEL)).unwrap();
    let result = generate(&authority(), &model).unwrap();
    assert_eq!(result.body, fs::read_to_string(root.join(OUTPUT)).unwrap());
    assert_eq!(result.element_types, 9);
    assert!(result.element_keys > 300);
}
#[test]
fn windows_bom_input_preserves_actual_raw_property_spans() {
    let model="interface TextElement { readonly [ /*key*/ Symbol.iterator ]:string; 'raw':string } interface BentoDoc { size:{x:number} }";
    let expected = generate(&authority(), model).unwrap().body;
    for prefix in ["\u{feff}", "\u{feff}\u{feff}"] {
        assert_eq!(
            generate(&authority(), &format!("{prefix}{model}"))
                .unwrap()
                .body,
            expected
        );
    }
}
#[test]
fn original_declaration_member_and_inheritance_semantics_remain_exact() {
    let source = r#"
    interface Base { inherited?: string; method(): void; [key: number]: string }
    interface Left extends Base { left: string }
    interface Right extends Base { right: string }
    interface Cycle extends Child { cycle: string }
    interface Child extends Cycle { child: string }
    interface Duplicate { abandoned: string }
    interface Duplicate { winner: string }
    namespace Hidden { export interface Base { invisible: string } }
    export interface TextElement extends Left, Right, Cycle, Duplicate { own: string; get size(): number; set size(v:number); }
    "#;
    let model = Model::parse(source).unwrap();
    assert_eq!(
        uniq(model.keys("TextElement", &mut BTreeSet::new(), 0).unwrap()),
        [
            "child",
            "cycle",
            "inherited",
            "left",
            "own",
            "right",
            "winner"
        ]
    );
    assert!(model
        .keys("Hidden.Base", &mut BTreeSet::new(), 0)
        .unwrap()
        .is_empty());
    assert!(model
        .keys("Missing", &mut BTreeSet::new(), 0)
        .unwrap()
        .is_empty());
}
#[test]
fn nested_queries_follow_only_the_original_direct_property_rules() {
    let source = r#"
    interface Ref { ref: string }
    type Alias = { aliased: string };
    interface Parent { inherited: { ghost: string } }
    interface BentoDoc extends Parent {
      size: ({ a:string } | Ref | Partial<{ b:string }> | Array<{ c:string }> | { d:string }[]);
      meta: Alias;
      theme: { palette: { red:string } | { blue:string }; codePalette: Partial<Ref> };
      present: Readonly<{ excluded:string }>;
      fonts: { x:string } & { y:string };
    }
    interface ElementBase { fx: Partial<{ ken: { hidden:string } }> }
    "#;
    let model = Model::parse(source).unwrap();
    let query = |owner: &str, path: &[&str]| {
        uniq(
            model
                .nested(
                    owner,
                    &path.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                )
                .unwrap(),
        )
    };
    assert_eq!(query("BentoDoc", &["size"]), ["a", "b", "c", "d", "ref"]);
    assert_eq!(query("BentoDoc", &["theme", "palette"]), ["blue", "red"]);
    assert_eq!(query("BentoDoc", &["theme", "codePalette"]), ["ref"]);
    for path in [
        vec!["meta"],
        vec!["inherited"],
        vec!["present"],
        vec!["fonts"],
        vec!["theme", "missing"],
    ] {
        assert!(query("BentoDoc", &path).is_empty());
    }
    assert!(query("ElementBase", &["fx", "ken"]).is_empty());
    assert!(query("BentoDoc", &[]).is_empty());
}
#[test]
fn raw_property_spelling_trivia_and_utf16_order_are_preserved() {
    let source = r#"interface TextElement { readonly /*before*/ [ /*inside*/ Symbol.iterator /*after*/ ]?: string; 'single':number; "double":number; \u0061:string; 0x10:string; 😀?:string; }"#;
    // Emoji is not a valid identifier. Syntax errors are refused rather than
    // producing the partial table that a tolerant compiler could return.
    assert!(Model::parse(source).is_err());
    let valid = source.replace("😀?:string;", "");
    let model = Model::parse(&valid).unwrap();
    assert_eq!(
        model
            .props(&model.interfaces["TextElement"].body.body)
            .unwrap(),
        [
            "[ /*inside*/ Symbol.iterator /*after*/ ]",
            "'single'",
            "\"double\"",
            r"\u0061",
            "0x10"
        ]
    );
    assert_eq!(
        uniq(vec!["\u{e000}".into(), "😀".into(), "😀".into()]),
        ["😀", "\u{e000}"]
    );
}
#[test]
fn strict_syntax_source_pin_and_nested_budget_refuse() {
    assert!(generate(&(authority() + "\n// changed\n"), "interface BentoDoc{}").is_err());
    assert!(generate(&authority(), "interface BentoDoc { broken: }").is_err());
    let mut source = String::new();
    for i in 0..132 {
        source.push_str(&format!(
            "interface I{i} extends I{} {{ p{i}:string }}\n",
            i + 1
        ));
    }
    source.push_str("interface TextElement extends I0 {}\n");
    assert!(generate(&authority(), &source).is_err());
}

#[test]
fn model_data_is_never_reinterpreted_as_a_generator_template() {
    let source = r#"interface TextElement { "${lit(tables)}":string; "__TABLES__":number; "😀":string; "\uE000":string }"#;
    let result = generate(&authority(), source).unwrap();
    for name in ["${lit(tables)}", "__TABLES__", "😀", r"\uE000"] {
        assert!(result.body.contains(name), "{name}");
    }
    let inputs = Inputs::capture(&root()).unwrap();
    inputs.verify().unwrap();
    let stage = fixture();
    let captured = Inputs::capture(&stage.path).unwrap();
    fs::write(
        stage.path.join(MODEL),
        "interface BentoDoc { changed:string }",
    )
    .unwrap();
    assert!(captured.verify().is_err());
}
fn fixture() -> crate::deck_assets::Stage {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    for dir in [
        "scripts",
        "slides",
        "slides/src",
        "tools",
        "tools/bentoo-cli",
    ] {
        fs::create_dir(stage.path.join(dir)).unwrap();
    }
    fs::write(stage.path.join(AUTHORITY), authority()).unwrap();
    fs::write(
        stage.path.join(MODEL),
        "export interface TextElement { x:number }; interface BentoDoc { title:string }",
    )
    .unwrap();
    stage
}
#[test]
fn checking_workspace_and_retained_explicit_write_have_distinct_effects() {
    let stage = fixture();
    let output = stage.path.join(OUTPUT);
    fs::write(&output, b"old bytes\n").unwrap();
    let before = fs::read(&output).unwrap();
    let report = materialize(&stage.path, &Mode::Check).unwrap();
    assert!(report.stale);
    assert_eq!(fs::read(&output).unwrap(), before);
    let report = materialize(&stage.path, &Mode::Workspace("candidate".into())).unwrap();
    let candidate = fs::read(report.output.unwrap()).unwrap();
    assert_eq!(fs::read(&output).unwrap(), before);
    assert!(materialize(&stage.path, &Mode::Workspace("candidate".into())).is_err());
    for name in ["../escape", "", "a/b", "a:b"] {
        assert!(materialize(&stage.path, &Mode::Workspace(name.into())).is_err());
    }
    let written = materialize(&stage.path, &Mode::Write(PathBuf::from(OUTPUT))).unwrap();
    assert_eq!(fs::read(&output).unwrap(), candidate);
    assert!(written.retained_previous.is_some());
    assert!(!materialize(&stage.path, &Mode::Check).unwrap().stale);
}
#[test]
fn protected_source_and_hardlink_targets_are_refused_without_changes() {
    let stage = fixture();
    let original = fs::read(stage.path.join(MODEL)).unwrap();
    assert!(materialize(&stage.path, &Mode::Write(PathBuf::from(MODEL))).is_err());
    let alias = stage.path.join("alias.ts");
    fs::hard_link(stage.path.join(MODEL), &alias).unwrap();
    assert!(materialize(&stage.path, &Mode::Write(alias)).is_err());
    assert_eq!(fs::read(stage.path.join(MODEL)).unwrap(), original);
}

#[path = "oracle.rs"]
mod oracle;
