// SPDX-License-Identifier: MIT
use super::*;
fn options(input: PathBuf) -> Options {
    Options {
        input,
        shell: None,
        png: None,
        fail_warning: false,
        machine: true,
    }
}
// The root as the CLI derives it (`run`), not as the test binary receives it:
// under cargo the default is spelled `<crate>/../..`, which the verified reads
// refuse by spelling.
fn root() -> PathBuf {
    crate::canonical_root(crate::default_root().unwrap()).unwrap()
}
fn fixture(stage: &deck_assets::Stage, name: &str, document: &Value) -> PathBuf {
    let path = stage.path.join(name);
    fs::write(&path, serde_json::to_vec(document).unwrap()).unwrap();
    path
}
// The original CLI rig's complete full-document fixture, including its hidden
// and state slides. This is input data, not a second validation implementation.
fn full() -> Value {
    json!({
        "format":"bento/slides","version":1,"title":"Check me","size":{"width":1280,"height":720},
        "theme":{"background":"#0f1724","color":"#fff","accent":"#f7a600","fontFamily":"system-ui, sans-serif"},
        "slides":[{"id":"s1","background":"#0f1724","transition":"fade","notes":"","elements":[
            {"id":"t1","type":"text","x":96,"y":80,"w":600,"h":40,"rotation":0,"opacity":1,"html":"This is a paragraph of text that is far too long for a box that is only forty pixels tall, so it overflows by several lines.","fontSize":32,"fontFamily":"system-ui, sans-serif","fontWeight":400,"color":"#fff","align":"left","valign":"top","lineHeight":1.3},
            {"id":"r1","type":"shape","shape":"rect","x":1200,"y":600,"w":300,"h":300,"rotation":0,"opacity":1,"fill":"#f7a600","stroke":"none","strokeWidth":0}
        ]},{"id":"s2","background":"#0f1724","transition":"fade","notes":"","hidden":true,"elements":[]},{"id":"s3","background":"#0f1724","transition":"fade","notes":"","stateOf":"s1","elements":[]}]
    })
}
#[test]
fn arguments_refuse_unknown_repeated_and_ambiguous_inputs() {
    let root = root();
    for args in [
        vec!["deck-check"],
        vec!["deck-check", "a", "b"],
        vec!["deck-check", "a", "--fail-on", "maybe"],
        vec!["deck-check", "a", "--png"],
        vec!["deck-check", "a", "--json", "--json"],
        vec!["deck-check", "a", "--unknown"],
    ] {
        assert!(parse(
            &args.into_iter().map(str::to_string).collect::<Vec<_>>(),
            &root
        )
        .is_err());
    }
    let (_, result) = parse(
        &["deck-check", "doc.json", "--fail-on", "warning", "--json"].map(str::to_string),
        &root,
    )
    .unwrap();
    assert!(result.fail_warning && result.machine && result.input.is_absolute());
}
#[test]
fn report_exit_rules_keep_warning_and_error_distinct() {
    let mut opt = options(PathBuf::from("doc.json"));
    let report = json!({"title":"X","findings":[{"severity":"warning","code":"text-overflow"}],"load":{"dropped":[{"path":"/typo"}],"expanded":7},"written_pages":[],"written_contact":null});
    let (out, code) = summary(report.clone(), &opt, 2).unwrap();
    assert_eq!(code, 0);
    assert_eq!(out["overflow"].as_array().unwrap().len(), 1);
    assert_eq!(out["expanded"], 7);
    opt.fail_warning = true;
    assert_eq!(summary(report, &opt, 2).unwrap().1, 1);
    assert_eq!(
        summary(
            json!({"findings":[{"severity":"error"}]}),
            &options(PathBuf::new()),
            0
        )
        .unwrap()
        .1,
        1
    );
    assert!(summary(json!({"fatal":"bad"}), &opt, 0).is_err());
    assert!(summary(json!({"ok":true}), &opt, 0).is_err());
}
#[test]
fn input_errors_are_early_and_snapshot_changes_are_refused() {
    let root = root();
    let stage = new_stage().unwrap();
    assert!(Inputs::capture(&root, &options(stage.path.join("absent.json"))).is_err());
    let input = fixture(&stage, "doc.json", &full());
    let mut opt = options(input.clone());
    opt.shell = Some(stage.path.join("missing.html"));
    assert!(Inputs::capture(&root, &opt)
        .unwrap_err_string()
        .contains("missing.html"));
    fs::write(&input, "broken").unwrap();
    assert!(Inputs::capture(&root, &opt).is_err());
    let shell = stage.path.join("shell.html");
    fs::write(&shell, "<html>no document</html>").unwrap();
    assert!(Inputs::capture(&root, &options(shell.clone())).is_err());
    fs::write(
        &shell,
        "<script id=\"bento-doc\" type=\"application/bento+json\">{}</script-placeholder>",
    )
    .unwrap();
    let snapshot = Inputs::capture(&root, &options(shell.clone())).unwrap();
    fs::write(&shell, "changed").unwrap();
    assert!(snapshot.verify().is_err());
}
trait ErrorString {
    fn unwrap_err_string(self) -> String;
}
impl<T> ErrorString for io::Result<T> {
    fn unwrap_err_string(self) -> String {
        match self {
            Ok(_) => panic!("expected refusal"),
            Err(e) => e.to_string(),
        }
    }
}
#[test]
fn probe_keeps_complete_original_algorithm_and_escapes_document_text() {
    let root = root();
    let probe = probe::source(
        &root,
        Some(concat!("{\"title\":\"</scr", "ipt>😀\"}")),
        true,
    )
    .unwrap();
    for marker in [
        "rasterizeSlide(doc, slide, 'png', 1)",
        "bento.validate()",
        "bento.loadDoc(DOC_JSON)",
        "exportableSlides(doc)",
        "contact = c.toDataURL('image/png')",
    ] {
        assert!(probe.contains(marker));
    }
    assert!(!probe.contains("${"));
    assert!(!probe.contains(concat!("</scr", "ipt>")));
    assert!(probe.contains("\\u003c"));
    let input = r#"{"title":"cost ${amount}","text":"${JSON.stringify(docJson)}"}"#;
    assert!(probe::source(&root, Some(input), false)
        .unwrap()
        .contains("cost ${amount}"));
}

#[test]
fn cleanup_preserves_replacement_directory_and_its_contents() {
    let container = new_stage().unwrap();
    let stage = deck_assets::owned_stage(&container.path).unwrap();
    let old = stage.path.clone();
    let renamed = container.path.join("original");
    fs::rename(&old, &renamed).unwrap();
    fs::create_dir(&old).unwrap();
    fs::write(old.join("sentinel"), b"retain").unwrap();
    drop(stage);
    assert_eq!(fs::read(old.join("sentinel")).unwrap(), b"retain");
    assert!(renamed.is_dir());
}
#[test]
fn image_urls_require_real_png_headers() {
    for invalid_url in [
        json!(null),
        json!("data:image/jpeg;base64,aGVsbG8="),
        json!("data:image/png;base64,aGVsbG8="),
        json!("data:image/png;base64,!!!"),
    ] {
        assert!(png_bytes(&invalid_url).is_err());
    }
}
#[test]
#[ignore = "requires native source compiler and actual Chrome"]
fn actual_original_probe_finds_layout_errors_and_exports_real_pages() {
    let root = root();
    let stage = new_stage().unwrap();
    let mut opt = options(fixture(&stage, "full.json", &full()));
    opt.fail_warning = true;
    let (report, exit) = check(&root, &opt).unwrap();
    assert_eq!(exit, 1);
    assert_eq!(report["slides"], 3);
    assert_eq!(report["shown"], 1);
    assert_eq!(report["measured"], true);
    let findings = report["findings"].as_array().unwrap();
    assert!(findings.iter().any(|f| f["code"] == "text-overflow"
        && f["element"] == "t1"
        && f["slide"] == "s1"
        && f["message"].as_str().unwrap().contains("needs ")));
    assert!(findings
        .iter()
        .any(|f| f["code"] == "out-of-canvas" && f["element"] == "r1" && f["slide"] == "s1"));
    assert_eq!(report["overflow"].as_array().unwrap().len(), 1);
    opt.fail_warning = false;
    opt.png = Some(stage.path.join("png"));
    let (report, exit) = check(&root, &opt).unwrap();
    assert_eq!(exit, 0);
    assert_eq!(report["pages"].as_array().unwrap().len(), 1);
    let page = fs::read(stage.path.join("png/page-01.png")).unwrap();
    assert!(page.len() > 5000);
    assert_eq!(u32::from_be_bytes(page[16..20].try_into().unwrap()), 1280);
    assert_eq!(u32::from_be_bytes(page[20..24].try_into().unwrap()), 720);
    assert!(!stage.path.join("png/page-02.png").exists());
    let contact = fs::read(stage.path.join("png/contact.png")).unwrap();
    assert!(u32::from_be_bytes(contact[16..20].try_into().unwrap()) > 300);
    assert!(u32::from_be_bytes(contact[20..24].try_into().unwrap()) > 150);
    let old = page.clone();
    check(&root, &opt).unwrap();
    assert_eq!(fs::read(stage.path.join("png/page-01.png")).unwrap(), old);
    let archive = stage.path.join("png/.bentoo-artifact-history");
    assert!(archive.is_dir());
}
#[test]
#[ignore = "requires native source compiler and actual Chrome"]
fn real_starter_compact_and_all_agent_fixtures_keep_load_reports() {
    let root = root();
    let stage = new_stage().unwrap();
    let (report, exit) = check(
        &root,
        &options(root.join("slides/dist-single/bentoo_slides.bento.html")),
    )
    .unwrap();
    assert_eq!(exit, 0);
    assert_eq!(report["slides"], 19);
    assert_eq!(report["shown"], 15);
    assert_eq!(report["counts"]["error"], 0);
    assert_eq!(report["measured"], true);
    let compact = json!({"compact":true,"format":"bento/slides","version":1,"title":"C 😀 cost ${amount}","slides":[{"id":"s1","elements":[{"id":"t1","type":"text","x":96,"y":80,"w":600,"h":80,"html":"Hi","fontSize":32}]}]});
    let input = fixture(&stage, "compact.json", &compact);
    let (report, exit) = check(&root, &options(input)).unwrap();
    assert_eq!(exit, 0);
    assert!(report["expanded"].as_u64().unwrap() > 0);
    assert_eq!(report["dropped"], json!([]));
    assert_eq!(report["title"], "C 😀 cost ${amount}");
    let mut paths = fs::read_dir(root.join("scripts/fixtures/agent-decks"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect::<Vec<_>>();
    paths.sort();
    assert!(!paths.is_empty());
    for path in paths {
        let (report, exit) = check(&root, &options(path.clone())).unwrap();
        assert_eq!(exit, 0, "{}: {report}", path.display());
        assert_eq!(report["dropped"], json!([]));
        assert!(report["expanded"].as_u64().unwrap() > 0);
    }
    let non_deck = fixture(&stage, "bad.json", &json!({"hello":"world"}));
    assert!(check(&root, &options(non_deck)).is_err());
}

#[test]
#[ignore = "requires actual Chrome"]
fn report_transfer_keeps_astral_text_across_chunk_boundaries() {
    let value = json!({"before":"a".repeat(65_510),"boundary":"😀😁","after":"b".repeat(70_000)});
    let script =
        format!("Object.defineProperty(globalThis,__deckKey,{{value:JSON.stringify({value})}});");
    let html = "<!doctype html><script type=\"application/bento+json\" id=\"bento-doc\">{}</scr"
        .to_owned()
        + "ipt>";
    assert_eq!(inspect(&html, &script).unwrap(), value);
}

#[test]
#[ignore = "requires native source compiler and actual Chrome"]
fn real_rounded_and_square_tables_report_only_overflowing_rows() {
    let root = root();
    let stage = new_stage().unwrap();
    let table = |id: &str, y: u32, h: u32, n: u32, radius: u32| json!({"id":id,"type":"table","x":96,"y":y,"w":400,"h":h,"rotation":0,"opacity":1,"columns":[{"w":1},{"w":1}],"header":false,"rows":(0..n).map(|i|json!({"cells":[{"html":format!("Row {}",i+1)},{"html":(i*10).to_string()}]})).collect::<Vec<_>>(),"style":{"fontSize":16,"cellPadX":10,"cellPadY":8,"borderWidth":1,"borderColor":"#ccc","radius":radius}});
    let mut doc = full();
    doc["slides"] = json!([{"id":"s1","background":"#ffffff","transition":"fade","notes":"","elements":[table("round-over",40,80,10,12),table("round-fits",40,400,3,12),table("square-over",460,60,8,0)]}]);
    let (report, exit) = check(&root, &options(fixture(&stage, "tables.json", &doc))).unwrap();
    assert_eq!(exit, 0);
    let findings = report["findings"].as_array().unwrap();
    let over = |id: &str| {
        findings
            .iter()
            .find(|f| f["code"] == "table-overflow" && f["element"] == id)
    };
    let rounded = over("round-over").unwrap();
    assert_eq!(rounded["path"], "h");
    assert_eq!(rounded["severity"], "warning");
    assert!(rounded["message"].as_str().unwrap().contains("need "));
    assert!(over("square-over").is_some());
    assert!(over("round-fits").is_none());
    assert!(report["overflow"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["element"] == "round-over"));
}

#[test]
fn entry_refuses_a_root_that_cannot_be_resolved() {
    let absent = std::env::temp_dir().join(format!(
        "bentoo-deck-check-absent-root-{}",
        std::process::id()
    ));
    let args = ["deck-check".to_owned(), "deck.json".to_owned()];
    assert_eq!(run(&args, &absent), 2);
}
#[test]
#[ignore = "requires native source compiler, actual Chrome and the built slides shell"]
fn entry_resolves_the_default_root_spelled_with_parent_components() {
    // cargo runs this binary in the crate directory, so the dispatcher's
    // default root is spelled `<repository>/tools/bentoo-cli/../..`. The
    // entry must read through it exactly as through the repository itself.
    let root = crate::default_root().unwrap();
    assert!(
        root.components()
            .any(|c| c == std::path::Component::ParentDir),
        "this control needs a root spelled with ..: {}",
        root.display()
    );
    let args = [
        "deck-check".to_owned(),
        root.join("slides/dist-single/bentoo_slides.bento.html")
            .display()
            .to_string(),
        "--json".to_owned(),
    ];
    assert_eq!(run(&args, &root), 0);
}
