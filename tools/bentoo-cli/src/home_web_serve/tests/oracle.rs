// SPDX-License-Identifier: MIT
use super::*;
use serde_json::{json, Value};

#[test]
#[ignore = "requires native Chrome/esbuild; complete original serve functions versus real TCP responses"]
fn complete_original_server_source_runs_under_chrome_io_capabilities() {
    let root = root();
    verify_source(&root).unwrap();
    let tools = crate::deps::prepare(&root).unwrap();
    let chrome = crate::browser::Browser::launch().unwrap();
    let f = fixture();
    let mut s = start(&root, &Options::new(&f.path)).unwrap();
    s.files
        .set("/releases/slides/history.json", b"{\"v\":1}".to_vec())
        .unwrap();
    s.files
        .set("/releases/opener.html", b"<p>release</p>".to_vec())
        .unwrap();
    let rows = vec![
        (0, "GET", "/"),
        (0, "GET", "/index.html?x=1"),
        (0, "HEAD", "/index.html"),
        (0, "GET", "/asked"),
        (0, "HEAD", "/asked"),
        (0, "GET", "/_headers"),
        (0, "GET", "/dir"),
        (0, "POST", "/"),
        (1, "GET", "/"),
        (1, "GET", "/frame.html"),
        (1, "HEAD", "/frame.html"),
        (1, "GET", "/absent"),
        (1, "OPTIONS", "/frame.html"),
        (2, "GET", "/releases/slides/history.json?x=1"),
        (2, "HEAD", "/releases/slides/history.json"),
        (2, "POST", "/releases/slides/history.json"),
        (2, "DELETE", "/releases/slides/history.json"),
        (2, "GET", "/releases/opener.html"),
        (2, "GET", "/releases/missing.json"),
        (2, "OPTIONS", "/releases/missing.json"),
    ];
    let origins = [s.library.clone(), s.frame.clone(), s.release.clone()];
    let ports = origins
        .each_ref()
        .map(|o| reqwest::Url::parse(o).unwrap().port().unwrap());
    let mut expected = vec![];
    for (site, method, path) in &rows {
        let reply = ask(&origins[*site], method, path);
        expected.push(reply);
    }
    let stage = frontend::Stage::new().unwrap();
    fs::write(
        stage.path.join("adapter.mjs"),
        include_str!("oracle_adapter.js"),
    )
    .unwrap();
    for (file, export) in [("http.mjs", "http"), ("fs.mjs", "fs"), ("path.mjs", "path")] {
        fs::write(
            stage.path.join(file),
            format!("export {{{export} as default}} from './adapter.mjs';"),
        )
        .unwrap();
    }
    fs::write(
        stage.path.join("url.mjs"),
        "export {fileURLToPath} from './adapter.mjs';",
    )
    .unwrap();
    let mut fixture_files = serde_json::Map::new();
    for name in [
        "library/index.html",
        "library/404.html",
        "library/_headers",
        "frame/frame.html",
        "frame/_headers",
    ] {
        fixture_files.insert(
            format!("/fixture/{name}"),
            json!(fs::read(f.path.join(name)).unwrap()),
        );
    }
    fixture_files.insert(
        "/release-dir/slides/history.json".into(),
        json!(b"{\"v\":1}".to_vec()),
    );
    fixture_files.insert("/release-dir/ignored-root".into(), json!([1]));
    let rows_json=rows.iter().map(|(site,method,path)|json!({"site":site,"method":method,"url":path,"headers":{"host":origins[*site].strip_prefix("http://").unwrap()}})).collect::<Vec<_>>();
    let mut parser_inputs = vec![
        "/*\r\n  X-Test: nonempty\r\n  X-Empty: \r\n".to_string(),
        "  Orphan: ignored\n/*\n  X: a:b\n  No colon\n".into(),
        "\u{85}/not-js-whitespace\n  X: y\n".into(),
        "/*\n : x\n".into(),
    ];
    for space in [
        '\t', '\u{b}', '\u{c}', '\r', ' ', '\u{a0}', '\u{1680}', '\u{2000}', '\u{2001}',
        '\u{2002}', '\u{2003}', '\u{2004}', '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}',
        '\u{2009}', '\u{200a}', '\u{2028}', '\u{2029}', '\u{202f}', '\u{205f}', '\u{3000}',
        '\u{feff}',
    ] {
        parser_inputs.push(format!("/*\n{space}X-Whitespace: value\n"));
    }
    for end in ["\r", "\u{2028}", "\u{2029}", "\r\u{2028}"] {
        parser_inputs.push(format!("/*\n  X-Value: text{end}\n"));
    }
    fs::write(
        stage.path.join("entry.mjs"),
        include_str!("oracle_harness.js"),
    )
    .unwrap();
    fs::write(stage.path.join("data.mjs"),format!("export default {};",json!({"files":Value::Object(fixture_files),"ports":ports,"origins":origins,"rows":rows_json,"parserInputs":parser_inputs}))).unwrap();
    let output = stage.path.join("bundle.mjs");
    let mut cmd = std::process::Command::new(&tools.esbuild);
    cmd.arg(stage.path.join("entry.mjs")).args([
        "--bundle",
        "--format=esm",
        "--platform=browser",
        "--tree-shaking=false",
        "--log-level=warning",
        "--define:process.argv=[]",
    ]);
    cmd.arg(format!(
        "--alias:__original_home_server={}",
        root.join(SOURCE).display()
    ));
    for name in ["http", "fs", "path", "url"] {
        cmd.arg(format!(
            "--alias:node:{name}={}",
            stage.path.join(format!("{name}.mjs")).display()
        ));
    }
    cmd.arg(format!(
        "--define:import.meta.url={}",
        serde_json::to_string("file:///original/home/web/serve.mjs").unwrap()
    ))
    .arg(format!("--outfile={}", output.display()));
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bundle = fs::read_to_string(output).unwrap();
    let (result, verdict) = crate::script_tests::execute_worker_with_terminal(
        &chrome,
        &stage.path,
        &bundle,
        3,
        false,
        "UTC",
        None,
    )
    .unwrap();
    verdict.unwrap();
    let original = &result["results"][0];
    fs::write(f.path.join("library/index.html"), "hot bytes").unwrap();
    fs::write(f.path.join("library/_headers"), "/\n  X-Deploy: hot\n").unwrap();
    expected.push(ask(&s.library, "GET", "/"));
    fs::write(f.path.join("frame/probe.html"), "probe bytes").unwrap();
    expected.push(ask(&s.frame, "GET", "/probe.html"));
    s.files
        .set_handler(
            "/releases/slow.json",
            Arc::new(|r| {
                Ok(ResponsePlan::delayed(
                    format!("{} {}", r.method, r.target),
                    Duration::from_millis(10),
                ))
            }),
        )
        .unwrap();
    expected.push(ask(&s.release, "PUT", "/releases/slow.json"));
    s.files.remove("/releases/slides/history.json").unwrap();
    expected.push(ask(&s.release, "GET", "/releases/slides/history.json"));
    assert_eq!(
        original["responses"].as_array().unwrap().len(),
        expected.len()
    );
    for (actual, expected) in original["responses"]
        .as_array()
        .unwrap()
        .iter()
        .zip(expected)
    {
        assert_eq!(actual["status"], expected.status);
        assert_eq!(actual["body"], json!(expected.body));
        let mut headers = expected.headers;
        headers.remove("content-length");
        headers.remove("connection");
        assert_eq!(actual["headers"], json!(headers));
    }
    let parsed=parse_headers("  Orphan: ignored\r\n/*\r\n  X-Test: a\r\n\u{feff}X-Other: b\r\n/index.html\r\n  x-TEST: c\r\n  X-Test: d\r\n").unwrap();
    assert_eq!(original["parsed"], json!(parsed));
    let parsed = parser_inputs
        .iter()
        .map(|input| parse_headers(input).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(original["parserResults"], json!(parsed));
    // Separate explicit hardening case, NOT part of the 24 parity responses:
    // the original inherits constructor and swallows the __proto__ setter.
    assert_eq!(original["reserved"]["status"], 200);
    assert!(original["reserved"]["headers"].get("__proto__").is_none());
    let inherited = original["reserved"]["headers"]["constructor"]
        .as_str()
        .unwrap();
    assert!(inherited.contains("[native code]") && inherited.ends_with(", x, y"));
    fs::write(
        f.path.join("library/_headers"),
        "/*\n  __proto__: x\n  Constructor: x\n  CONSTRUCTOR: y\n",
    )
    .unwrap();
    assert_eq!(ask(&s.library, "GET", "/").status, 500);
    assert!(original["reads"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p == "/fixture/frame/probe.html"));
    assert_eq!(
        original["seen"].as_array().unwrap().len(),
        s.observations().unwrap().len()
    );
    verify_source(&root).unwrap();
    s.stop().unwrap();
}
