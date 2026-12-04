// SPDX-License-Identifier: MIT
//! Whole original entry and helper bodies; no production matcher/splice adapter.
use super::*;

fn module(root: &Path, path: &str, imports_expected: usize) -> io::Result<String> {
    let bytes = crate::home_web_serve::read_verified_file(&root.join(path), 1 << 20)?
        .ok_or_else(|| invalid("original reseed source missing"))?;
    let text = String::from_utf8(bytes)
        .map_err(invalid)?
        .replace("\r\n", "\n");
    let mut imports = 0;
    let mut output = Vec::new();
    for line in text.lines() {
        if line.starts_with("import ") {
            imports += 1;
        } else if !line.starts_with("#!") {
            output.push(line.strip_prefix("export ").unwrap_or(line));
        }
    }
    if imports != imports_expected {
        return Err(invalid("original reseed import binding seam changed"));
    }
    Ok(output.join("\n"))
}
fn script(root: &Path, input: &Value) -> io::Result<String> {
    let sources = source::Authorities::capture(root)?;
    let mut entry = module(root, "scripts/reseed-guestbook.mjs", 5)?;
    if entry.matches("fileURLToPath(import.meta.url)").count() != 1 {
        return Err(invalid("original reseed entry URL binding changed"));
    }
    entry = entry.replace(
        "fileURLToPath(import.meta.url)",
        "fileURLToPath('file:///repo/scripts/reseed-guestbook.mjs')",
    );
    let parts = [
        ("__INPUT__", serde_json::to_string(input)?),
        (
            "__PAYLOAD_MODULE__",
            module(root, "scripts/lib/payload.mjs", 6)?,
        ),
        (
            "__DECK_MODULE__",
            module(root, "scripts/guestbook-deck.mjs", 0)?,
        ),
        (
            "__HASH_MODULE__",
            module(root, "scripts/lib/apphash.mjs", 2)?,
        ),
        ("__ORIGINAL_PROGRAM__", entry),
    ];
    // Only authored template text is searched, never source or fixture values.
    let mut remaining = include_str!("oracle.js");
    let mut output = String::new();
    for (marker, value) in parts {
        let (before, after) = remaining
            .split_once(marker)
            .ok_or_else(|| invalid("reseed oracle template seam missing"))?;
        output.push_str(before);
        output.push_str(&value);
        remaining = after;
    }
    output.push_str(remaining);
    sources.verify()?;
    Ok(output)
}
fn response(status: u16, body: impl Into<Vec<u8>>) -> Value {
    json!({"status":status,"body":body.into()})
}
fn case(fresh: &str, current: &str) -> Value {
    json!({"base":"https://owned-fixture.invalid/","shell":fresh,"shellPresent":true,"key":format!("\u{feff}\u{00a0}{TOKEN}\r\n"),"keyPresent":true,"dry":false,"current":response(200,current.as_bytes().to_vec()),"seed":response(200,b"{\"seeded\":true}".to_vec())})
}
fn eval(page: &mut crate::browser::Page, value: &Value) -> Value {
    crate::home_web_build::bounded_worker(page, &script(&root(), value).unwrap()).unwrap_or_else(|error| {
        panic!("complete reseed oracle failed (dry={}, shellPresent={}, keyPresent={}, GET={}, PUT={}): {error}",value["dry"],value["shellPresent"],value["keyPresent"],value["current"]["status"],value["seed"]["status"])
    })
}
fn native_calls(server: &Server) -> Value {
    json!(server.calls().iter().map(|r| json!({"method":r.method,"target":r.target,"authorization":r.headers.get("authorization"),"contentType":r.headers.get("content-type"),"cacheControl":r.headers.get("cache-control"),"body":if r.method=="PUT"{Some(r.body.clone())}else{None}})).collect::<Vec<_>>())
}

#[test]
#[ignore = "requires native Chrome; whole pinned reseed entry and helpers versus actual loopback HTTP and guarded files"]
fn reseed_complete_original_program_helpers_and_native_http_agree() {
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let fixture = Fixture::new();
    let driver = fixture.stage.path.join("reseed-oracle.html");
    fs::write(
        &driver,
        "<!doctype html><meta charset=utf-8><title>owned reseed oracle</title>",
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
    let fresh = fs::read_to_string(&fixture.fresh).unwrap();
    let old = shell(&doc(), "old");
    let base_case = case(&fresh, &old);
    let mut cases = Vec::new();
    cases.push((base_case.clone(), Outcome::Seeded));
    let mut current = base_case.clone();
    let current_invalid_doc = shell(&doc(), "fresh").replace(
        &crate::release_artifacts::payload_json(&doc())
            .unwrap()
            .replace('<', "\\u003c"),
        "not valid JSON",
    );
    current["current"] = response(200, current_invalid_doc.into_bytes());
    cases.push((current, Outcome::AlreadyCurrent));
    let mut dry = base_case.clone();
    dry["dry"] = json!(true);
    cases.push((dry, Outcome::DryRun));
    let current_no_payload = format!(
        "<script type=\"application/bento+json\" id=\"bento-doc\">{}{}</body>",
        crate::release_artifacts::payload_json(&doc())
            .unwrap()
            .replace('<', "\\u003c"),
        concat!("</scr", "ipt>")
    );
    let mut no_hash = base_case.clone();
    no_hash["current"] = response(200, current_no_payload.into_bytes());
    cases.push((no_hash, Outcome::Seeded));
    let mut get_error = base_case.clone();
    get_error["current"] = response(503, format!("reflected {TOKEN}").into_bytes());
    cases.push((get_error, Outcome::Skipped));
    let mut put_error = base_case.clone();
    put_error["seed"] = response(
        403,
        format!("reflected {TOKEN} room owned-fixture-room").into_bytes(),
    );
    cases.push((put_error, Outcome::Unknown));
    let mut malformed = base_case.clone();
    malformed["current"] = response(200, b"malformed current deck".to_vec());
    cases.push((malformed, Outcome::Skipped));
    for invalid_doc in [
        Value::Null,
        json!({"collab":{"room":18}}),
        json!({"guestbookEpoch":{"toString":"not callable"}}),
    ] {
        let mut malformed = base_case.clone();
        malformed["current"] = response(200, shell(&invalid_doc, "old").into_bytes());
        cases.push((malformed, Outcome::Skipped));
    }
    let mut empty = base_case.clone();
    empty["key"] = json!("\u{feff} \r\n");
    cases.push((empty, Outcome::Skipped));
    let mut missing = base_case.clone();
    missing["keyPresent"] = json!(false);
    cases.push((missing, Outcome::Skipped));
    let mut missing = base_case.clone();
    missing["shellPresent"] = json!(false);
    cases.push((missing, Outcome::Skipped));
    let mut no_payload = base_case.clone();
    no_payload["shell"] = json!("fresh has no runtime payload");
    cases.push((no_payload, Outcome::Skipped));
    let mut bom = base_case.clone();
    let mut bytes = b"\xef\xbb\xbf".to_vec();
    bytes.extend(old.as_bytes());
    bom["current"] = response(200, bytes);
    cases.push((bom, Outcome::Seeded));
    let mut dollar_doc = doc();
    dollar_doc["unknown"]["dollar"] = json!("$&");
    let mut dollar = base_case.clone();
    dollar["current"] = response(200, shell(&dollar_doc, "old").into_bytes());
    cases.push((dollar, Outcome::Refused));
    for (mut input, expected) in cases {
        let f = Fixture::new();
        if input["shellPresent"] == false {
            fs::remove_file(&f.fresh).unwrap();
        } else {
            fs::write(&f.fresh, input["shell"].as_str().unwrap()).unwrap();
        }
        if input["keyPresent"] == false {
            fs::remove_file(&f.key).unwrap();
        } else {
            fs::write(&f.key, input["key"].as_str().unwrap()).unwrap();
        }
        let data = input.clone();
        let server = Server::new(move |r| {
            let reply = if r.method == "GET" {
                &data["current"]
            } else {
                &data["seed"]
            };
            Reply::new(
                reply["status"].as_u64().unwrap() as u16,
                serde_json::from_value::<Vec<u8>>(reply["body"].clone()).unwrap(),
            )
        });
        input["base"] = json!(server.base.as_str());
        let original = eval(&mut page, &input);
        assert_eq!(original["legacyExit"], 0);
        assert!(
            original["legacyError"].is_null(),
            "{}",
            original["legacyError"]
        );
        assert_eq!(original["denied"], json!([]));
        let native = execute(
            &root(),
            &f.options(server.base.clone(), input["dry"] == true),
            &mut Hooks::default(),
        );
        let report = if expected == Outcome::Refused {
            match native {
                Err(failure) => *failure.report,
                Ok(_) => panic!("legacy dollar mutation must be an explicit native safety refusal"),
            }
        } else {
            completed(native)
        };
        assert_eq!(report.outcome, expected);
        assert_eq!(native_calls(&server), original["calls"]);
        let warnings = original["logs"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|l| l["kind"] == "warn")
            .count();
        assert_eq!(
            warnings,
            usize::from(matches!(
                expected,
                Outcome::Skipped | Outcome::Unknown | Outcome::Refused
            ))
        );
        assert_eq!(
            report.operation_complete,
            matches!(
                expected,
                Outcome::Seeded | Outcome::AlreadyCurrent | Outcome::DryRun
            )
        );
        assert_eq!(report.seed_acknowledged, expected == Outcome::Seeded);
        let public = serde_json::to_string(&report).unwrap();
        for secret in [
            TOKEN,
            "owned-room-secret",
            "owned-fixture-room",
            "owned-reseed-fixture-18",
        ] {
            assert!(!public.contains(secret));
        }
    }
    // Preserve the exact legacy dollar-replacement wart, including its flawed
    // substring success test. Refuse its changed document rather than fixing it.
    let mut hostile_doc = doc();
    hostile_doc["unknown"]["dollar"] = json!("$$");
    let encoded = crate::release_artifacts::payload_json(&hostile_doc)
        .unwrap()
        .replace('<', "\\u003c");
    let hostile_fresh = fresh.replacen("<body>", &format!("<body><!--{encoded}-->"), 1);
    let mut hostile = case(&hostile_fresh, &shell(&hostile_doc, "old"));
    let f = Fixture::new();
    fs::write(&f.fresh, &hostile_fresh).unwrap();
    let served = hostile["current"].clone();
    let server = Server::new(move |_| {
        Reply::new(
            200,
            serde_json::from_value::<Vec<u8>>(served["body"].clone()).unwrap(),
        )
    });
    hostile["base"] = json!(server.base.as_str());
    let original = eval(&mut page, &hostile);
    assert_eq!(original["legacyExit"], 0);
    assert!(original["legacyError"].is_null());
    assert_eq!(original["calls"].as_array().unwrap().len(), 2);
    let original_put =
        serde_json::from_value::<Vec<u8>>(original["calls"][1]["body"].clone()).unwrap();
    assert_ne!(
        document::extract(std::str::from_utf8(&original_put).unwrap()).unwrap(),
        hostile_doc
    );
    assert!(execute(
        &root(),
        &f.options(server.base.clone(), false),
        &mut Hooks::default()
    )
    .is_err());
    assert_eq!(server.calls().len(), 1);
    assert_eq!(server.calls()[0].method, "GET");
    for probe in [
        "try{readFileSync('/unknown','utf8')}catch{}",
        "try{createHash('sha1')}catch{}",
        "try{createHash('sha256')[0]}catch{}",
        "try{createHash('sha256').unknown()}catch{}",
        "try{const h=createHash('sha256').update(captured);h.digest('hex');h.digest('hex')}catch{}",
        "try{const h=createHash('sha256');h.update('a');h.update('b')}catch{}",
        "try{createHash('sha256').update('uncaptured primitive input').digest('hex')}catch{}",
        "try{await fetch(new URL('/guestbook-admin/owner',oracleInput.base).href,{headers:{'cache-control':'no-cache'}})}catch{}",
    ] {
        let trusted=script(&root(),&base_case).unwrap();let marker="let legacyExit=0,legacyError=null;";assert_eq!(trusted.matches(marker).count(),1);
        let controlled=trusted.replacen(marker,&format!("{probe}\n{marker}"),1);
        let error=crate::home_web_build::bounded_worker(&mut page,&controlled).expect_err("caught undeclared capability must remain a sticky independent refusal");
        assert!(error.to_string().contains("undeclared capability"),"unexpected negative control error: {error}");
    }
    let marker = "let legacyExit=0,legacyError=null;";
    let trusted = script(&root(), &base_case).unwrap();
    let exit_probe="let caughtExit;try{process.exit(0)}catch(e){caughtExit=e}try{console.warn('forbidden after exit')}catch(e){if(e!==caughtExit)throw Error('private exit identity changed')}";
    let exited = crate::home_web_build::bounded_worker(
        &mut page,
        &trusted.replacen(marker, &format!("{exit_probe}\n{marker}"), 1),
    )
    .unwrap();
    assert_eq!(exited["legacyExit"], 0);
    assert!(exited["legacyError"].is_null());
    assert_eq!(exited["calls"], json!([]));
    assert_eq!(exited["logs"], json!([]));
    assert_eq!(exited["reads"], json!([]));
    let exception=trusted.replacen("try{\n// SPDX-License-Identifier: MIT", "try{\nthrow Error('explicit unexpected reseed oracle exception');\n// SPDX-License-Identifier: MIT",1);
    // The entry begins with its original SPDX comment after shebang removal.
    assert_ne!(exception, trusted);
    let unexpected = crate::home_web_build::bounded_worker(&mut page, &exception).unwrap();
    assert_eq!(unexpected["legacyExit"], 1);
    assert!(unexpected["legacyError"]
        .as_str()
        .unwrap()
        .contains("explicit unexpected reseed oracle exception"));
    assert_eq!(unexpected["calls"], json!([]));
    println!("complete original reseed entry/full helpers: 15 matching whole scenarios + 2 explicit dollar safety boundaries + 8 sticky capability controls + private-exit/unexpected-exception controls; real Chrome WebCrypto SHA256");
}
