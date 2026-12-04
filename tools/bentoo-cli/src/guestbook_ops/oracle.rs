// SPDX-License-Identifier: MIT
//! Execute the whole original program. Only imports, shebang and import.meta
//! URL binding are adapter seams; its loops, branches and counters are intact.
use super::*;

fn script(root: &Path, input: &Value) -> io::Result<String> {
    source::Authorities::capture(root)?.verify()?;
    let bytes = crate::home_web_serve::read_verified_file(
        &root.join("scripts/guestbook-archive-pull.mjs"),
        1 << 20,
    )?
    .ok_or_else(|| invalid("original archive program missing"))?;
    let text = String::from_utf8(bytes)
        .map_err(invalid)?
        .replace("\r\n", "\n");
    let mut imports = 0;
    let original = text
        .lines()
        .filter(|line| {
            if line.starts_with("import ") {
                imports += 1;
                false
            } else {
                !line.starts_with("#!")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    if imports != 3 || original.matches("fileURLToPath(import.meta.url)").count() != 1 {
        return Err(invalid("original archive program adapter seam changed"));
    }
    let original = original.replace(
        "fileURLToPath(import.meta.url)",
        "fileURLToPath('file:///repo/scripts/guestbook-archive-pull.mjs')",
    );
    // Single-pass authored placeholders: fixture/source strings cannot become
    // additional replacement instructions.
    let template = include_str!("oracle.js");
    let (before, after) = template
        .split_once("__INPUT__")
        .ok_or_else(|| invalid("archive oracle input seam missing"))?;
    let (middle, end) = after
        .split_once("__ORIGINAL_PROGRAM__")
        .ok_or_else(|| invalid("archive oracle program seam missing"))?;
    Ok(format!(
        "{before}{}{middle}{original}{end}",
        serde_json::to_string(input)?
    ))
}
fn evaluate(page: &mut crate::browser::Page, root: &Path, input: &Value) -> Value {
    crate::home_web_build::bounded_worker(page, &script(root, input).unwrap()).unwrap()
}
fn response(status: u16, body: impl Into<Vec<u8>>) -> Value {
    json!({"status":status,"body":body.into()})
}

#[test]
#[ignore = "requires native Chrome; complete pinned original archive program versus real native HTTP/filesystem outcomes"]
fn archive_complete_original_program_and_native_http_agree() {
    let fixture = Fixture::new();
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let driver = fixture.stage.path.join("oracle.html");
    fs::write(
        &driver,
        "<!doctype html><meta charset=utf-8><title>owned archive oracle</title>",
    )
    .unwrap();
    let mut page = browser.page().unwrap();
    for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
        page.command(method, json!({})).unwrap();
    }
    page.command(
        "Page.navigate",
        json!({"url":reqwest::Url::from_file_path(&driver).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    let cases = [
        json!({"initial":{"already.bento.html":[9,0,255]},"status":response(200,br#"{"archives":["archives/already.bento.html","archives/new.bento.html","archives/new.bento.html","archives/gone.bento.html","archives/raw.bin"]}"#.to_vec()),"archives":{"new.bento.html":[response(200,vec![0,255,7]),response(200,vec![1,0,254,8])],"gone.bento.html":[response(404,b"not found".to_vec())],"raw.bin":[response(200,vec![0,17,255])]}}),
        json!({"initial":{},"status":response(200,b"\xef\xbb\xbf{\"archives\":null}".to_vec()),"archives":{}}),
        json!({"initial":{"keep.bento.html":[1]},"status":response(200,br#"{"unrelated":"metadata"}"#.to_vec()),"archives":{}}),
        json!({"initial":{},"status":response(401,format!("server reflects {TOKEN}").into_bytes()),"archives":{}}),
    ];
    for case in cases {
        let f = Fixture::new();
        fs::create_dir(&f.out).unwrap();
        for (name, value) in case["initial"].as_object().unwrap() {
            fs::write(
                f.out.join(name),
                serde_json::from_value::<Vec<u8>>(value.clone()).unwrap(),
            )
            .unwrap();
        }
        let server_case = case.clone();
        let mut counts = BTreeMap::<String, usize>::new();
        let server = Server::new(move |request| {
            let value = if request.target == "/guestbook-admin/status" {
                server_case["status"].clone()
            } else {
                let name = request
                    .target
                    .strip_prefix("/guestbook-admin/archives/")
                    .unwrap();
                let sequence = server_case["archives"][name].as_array().unwrap();
                let count = counts.entry(name.into()).or_default();
                let value = sequence[(*count).min(sequence.len() - 1)].clone();
                *count += 1;
                value
            };
            Reply::body(
                value["status"].as_u64().unwrap() as u16,
                serde_json::from_value::<Vec<u8>>(value["body"].clone()).unwrap(),
            )
        });
        let mut input = case;
        input["base"] = json!(server.base.as_str());
        input["key"] = json!(fs::read_to_string(&f.key).unwrap());
        input["keyPresent"] = json!(true);
        let original = evaluate(&mut page, &f.root, &input);
        assert!(
            original["legacyError"].is_null(),
            "unexpected original-program adapter exception: {}",
            original["legacyError"]
        );
        let native = execute(
            &f.root,
            &f.options(server.base.clone()),
            &mut Hooks::default(),
        );
        if original["legacyExit"] == 0 {
            let native = succeeded(native);
            assert!(native.operation_complete);
            assert_eq!(native.pulled, original["writes"].as_array().unwrap().len());
            assert_eq!(
                native.http_skipped.len(),
                original["logs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|log| log["kind"] == "warn")
                    .count()
            );
            let summary = original["logs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|log| log["kind"] == "log")
                .unwrap()["text"]
                .as_str()
                .unwrap();
            let pattern = regex::Regex::new(
                r"archive pull: (\d+) new · (\d+) on daemon · (\d+) total on disk",
            )
            .unwrap();
            let parsed = pattern.captures(summary).unwrap();
            assert_eq!(
                (
                    native.pulled,
                    native.daemon_archives,
                    native.total_archive_files
                ),
                (
                    parsed[1].parse().unwrap(),
                    parsed[2].parse().unwrap(),
                    parsed[3].parse().unwrap()
                )
            );
            for (name, bytes) in original["files"].as_object().unwrap() {
                assert_eq!(
                    fs::read(f.out.join(name)).unwrap(),
                    serde_json::from_value::<Vec<u8>>(bytes.clone()).unwrap()
                );
            }
        } else {
            let failure = failed(native);
            assert!(!failure.report.operation_complete);
            assert!(!failure.message.contains(TOKEN));
        }
        let actual = server.records().iter().map(|request| json!({"method":request.method,"target":request.target,"authorization":request.authorization})).collect::<Vec<_>>();
        assert_eq!(json!(actual), original["calls"]);
        assert_eq!(original["denied"], json!([]));
    }
    let missing = json!({"base":"https://owned-fixture.invalid/","keyPresent":false,"key":"unused","initial":{},"status":response(200,br#"{"archives":[]}"#.to_vec()),"archives":{}});
    let original = evaluate(&mut page, &fixture.root, &missing);
    assert_eq!(original["legacyExit"], 1);
    assert!(original["legacyError"].is_null());
    assert_eq!(original["calls"], json!([]));
    assert_eq!(original["writes"], json!([]));
    let missing_fixture = Fixture::new();
    fs::remove_file(&missing_fixture.key).unwrap();
    let trap = Server::new(|_| {
        Reply::body(
            500,
            b"must not fetch without an explicit readable key".to_vec(),
        )
    });
    let failure = failed(execute(
        &missing_fixture.root,
        &missing_fixture.options(trap.base.clone()),
        &mut Hooks::default(),
    ));
    assert!(!failure.report.operation_complete);
    assert!(trap.records().is_empty());
    let positive = json!({"base":"https://owned-fixture.invalid/","keyPresent":true,"key":TOKEN,"initial":{},"status":response(200,br#"{"archives":[]}"#.to_vec()),"archives":{}});
    for probe in ["try{readFileSync('/unknown','utf8')}catch{}", "try{Buffer.from('wrong brand')}catch{}", "try{await fetch(new URL('/guestbook-admin/owner',oracleInput.base).href,{headers:{Authorization:'Bearer owned-fixture'}})}catch{}"] {
        let trusted = script(&fixture.root, &positive).unwrap();
        let marker = "let legacyExit=0,legacyError=null;"; assert_eq!(trusted.matches(marker).count(),1);
        let controlled = trusted.replacen(marker, &format!("{probe}\n{marker}"),1);
        let refusal = crate::home_web_build::bounded_worker(&mut page,&controlled).expect_err("caught oracle capability violation must remain independently failed");
        assert!(refusal.to_string().contains("undeclared capability"), "unexpected negative-control failure: {refusal}");
    }
    println!("complete original archive program: five whole scenarios, ordered duplicate writes, binary bytes, BOM/null/missing metadata, HTTP failure and missing-key paths verified");
}
