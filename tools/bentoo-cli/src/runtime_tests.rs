// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native equivalents of runtime/tests/{abi,apps}.mjs and the complete shipped
//! bundle isolation rig, including its four negative controls per application.
//! This is deliberately not a replacement for the other historical test rigs.
use super::{constant, error, sha256, source_hash, RuntimeHost, APPS};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
};

#[derive(Debug, Default)]
pub struct TestReport {
    pub apps: Vec<String>,
    pub checks: usize,
    pub negative_controls: usize,
    pub abi_floats: usize,
    pub view_fixtures: usize,
}
impl TestReport {
    fn check(&mut self, pass: bool, message: impl AsRef<str>) -> io::Result<()> {
        self.checks += 1;
        if pass {
            Ok(())
        } else {
            Err(error(message.as_ref()))
        }
    }
    fn equal(&mut self, got: &Value, want: &Value, message: impl AsRef<str>) -> io::Result<()> {
        self.check(
            got == want,
            format!("{}: got {got}, expected {want}", message.as_ref()),
        )
    }
}
struct Embedded {
    binary: Vec<u8>,
    base64: String,
}
fn embedded(root: &Path, app: &str) -> io::Result<Embedded> {
    let path = root.join(app).join("src/runtime-bytes.generated.ts");
    if fs::metadata(&path)?.len() > 64 * 1024 * 1024 {
        return Err(error("embedded runtime source exceeds budget"));
    }
    let source = fs::read_to_string(path)?;
    if constant(&source, "APP_ID")? != app {
        return Err(error(format!("wrong app payload for {app}")));
    }
    let base64 = constant(&source, "WASM_BASE64")?.to_string();
    let binary = STANDARD.decode(&base64).map_err(|e| error(e.to_string()))?;
    if sha256(&binary) != constant(&source, "WASM_SHA256")?
        || source_hash(root, app)? != constant(&source, "SOURCE_SHA256")?
    {
        return Err(error(format!("stale or damaged {app} runtime payload")));
    }
    Ok(Embedded { binary, base64 })
}
fn selected(apps: &[String]) -> io::Result<Vec<String>> {
    let apps = if apps.is_empty() {
        APPS.iter().map(|s| s.to_string()).collect()
    } else {
        apps.to_vec()
    };
    let mut seen = BTreeSet::new();
    for app in &apps {
        if !APPS.contains(&app.as_str()) || !seen.insert(app) {
            return Err(error("test-runtime needs unique, known applications"));
        }
    }
    Ok(apps)
}
pub fn run(root: &Path, apps: &[String]) -> io::Result<TestReport> {
    run_with_artifacts(root, root, apps)
}
/// Source hashes/payloads come from `root`; every actual packed shell comes from
/// the explicitly supplied read-only artifact checkout. No old shell is built,
/// silently substituted or counted as tested when it is absent.
pub fn run_with_artifacts(
    root: &Path,
    artifact_root: &Path,
    apps: &[String],
) -> io::Result<TestReport> {
    let selected = selected(apps)?;
    let mut report = TestReport {
        apps: selected.clone(),
        ..TestReport::default()
    };
    let payloads = APPS
        .iter()
        .map(|app| Ok((app.to_string(), embedded(root, app)?)))
        .collect::<io::Result<BTreeMap<_, _>>>()?;
    app_modules(&payloads, &selected, &mut report)?;
    let abi_app = if selected.iter().any(|a| a == "slides") {
        "slides"
    } else {
        &selected[0]
    };
    abi(&payloads[abi_app].binary, abi_app, &mut report)?;
    for app in &selected {
        let path = artifact_root.join(format!("{app}/dist-single/bentoo_{app}.bento.html"));
        if fs::metadata(&path)?.len() > 64 * 1024 * 1024 {
            return Err(error("packed shell exceeds inspection budget"));
        }
        let html = fs::read_to_string(&path)
            .map_err(|e| error(format!("actual {} shell required: {e}", path.display())))?;
        let javascript = crate::pack::runtime_javascript(&html)
            .map_err(|e| error(format!("{app} packed runtime: {e}")))?;
        isolation(&javascript, app, &payloads, &mut report)?;
        println!(
            "bentoo/{app}: actual packed shell and four runtime-isolation negative controls passed"
        );
    }
    println!("native runtime tests: {} apps, {} assertions, {} bit-exact f64 values, {} frozen view fixtures, {} package mutants",report.apps.len(),report.checks,report.abi_floats,report.view_fixtures,report.negative_controls);
    Ok(report)
}
fn app_modules(
    payloads: &BTreeMap<String, Embedded>,
    apps: &[String],
    r: &mut TestReport,
) -> io::Result<()> {
    let engines = [
        (
            "dash",
            vec!["formula-engine"],
            json!({"op":"dash.formula.functions"}),
        ),
        (
            "dash",
            vec!["filter-engine"],
            json!({"op":"dash.filter.scalar","kind":"blank","a":null}),
        ),
        (
            "dash",
            vec!["pivot-engine"],
            json!({"op":"dash.pivot.default","n":0,"columns":[],"id":"source"}),
        ),
        (
            "spaces",
            vec!["spaces-query", "spaces-filter"],
            json!({"op":"spaces.query.meta","filter":{}}),
        ),
        (
            "spaces",
            vec!["notes-calculator"],
            json!({"op":"spaces.calc","mode":"evaluate","source":"2+2"}),
        ),
        (
            "mail",
            vec!["mail-search"],
            json!({"op":"mail.search.parse","source":"from:ana","host":[]}),
        ),
        (
            "mail",
            vec!["mime-engine"],
            json!({"op":"mail.mime.decodeWords","text":"ASCII"}),
        ),
        (
            "talk",
            vec!["message-text", "message-mentions", "message-search"],
            json!({"op":"talk.text.safeHref","source":"https://example.test"}),
        ),
        (
            "type",
            vec![
                "page-geometry",
                "paragraph-layout",
                "pagination",
                "footnote-pagination",
            ],
            json!({"op":"type.paginate.stats"}),
        ),
        (
            "type",
            vec!["math-parser", "math-layout"],
            json!({"op":"type.math.num","value":2}),
        ),
        (
            "draw",
            vec!["connector-routing-1", "connector-routing-2"],
            json!({"op":"draw.routing.distance","flat":[{"x":0,"y":0},{"x":1,"y":1}],"point":{"x":0,"y":0}}),
        ),
    ];
    let mut live = vec![];
    let mut fingerprints = BTreeSet::new();
    for app in apps {
        let bytes = &payloads[app].binary;
        let mut host = RuntimeHost::new(bytes)?;
        let caps = host.send(&json!({"op":"capabilities"}))?;
        r.equal(&caps["app"], &json!(app), format!("{app} independent app"))?;
        r.equal(
            &caps["name"],
            &json!(format!("bentoo/{app}/runtime")),
            "capability name",
        )?;
        r.equal(&caps["protocol"], &json!(1), "protocol")?;
        let features = caps["features"]
            .as_array()
            .ok_or_else(|| error("capability features missing"))?;
        for feature in ["document-state", "history"] {
            r.check(
                features.contains(&json!(feature)),
                format!("{app}: {feature}"),
            )?
        }
        for (owner, expected, request) in &engines {
            for feature in expected {
                r.check(
                    features.contains(&json!(feature)) == (app == owner),
                    format!("{app}: exclusive {feature}"),
                )?
            }
            let result = host.send(request)?;
            if app == owner {
                r.equal(
                    &result["ok"],
                    &json!(true),
                    format!("{app}: migrated engine callable"),
                )?
            } else {
                r.equal(
                    &result["error"]["code"],
                    &json!("unknown_op"),
                    format!("{app}: rejects {owner} engine"),
                )?
            }
        }
        for op in ["view", "navigate"] {
            let reply=host.send(&json!({"op":op,"doc":{"slides":[{"id":"a","elements":[]}]},"before":{"slideIds":["a"],"currentIndex":0,"currentId":"a"},"selection":[],"index":0}))?;
            if app == "slides" {
                r.equal(&reply["ok"], &json!(true), "slides operation")?
            } else {
                r.equal(
                    &reply["error"]["code"],
                    &json!("unknown_op"),
                    "non-slides operation guard",
                )?
            }
        }
        if app != "slides" {
            for feature in ["slide-view", "slide-navigation"] {
                r.check(
                    !features.contains(&json!(feature)),
                    "non-slides feature guard",
                )?
            }
            for marker in [
                "doc.slides must be an array",
                "slideIds and selection must be string arrays",
            ] {
                r.check(
                    !has(bytes, marker.as_bytes()),
                    format!("{app}: no linked slides validator"),
                )?
            }
        } else {
            r.check(
                has(bytes, b"doc.slides must be an array"),
                "slides validator linked",
            )?
        }
        if app != "draw" {
            r.equal(
                &host.send(&json!({"op":"draw.grid.create"}))?["error"]["code"],
                &json!("unknown_op"),
                "draw resource guard",
            )?;
            r.check(
                !has(bytes, b"spatial index does not exist"),
                "foreign draw index absent",
            )?
        }
        let original = json!({"docId":format!("{app}-identity"),"title":format!("{app} 中文 🦀"),"unknown":[null,112461.66913770139]});
        let created = host.send(&json!({"op":"create","doc":original}))?;
        let handle = created["handle"].clone();
        r.equal(&handle, &json!(1), "independent handle space starts at one")?;
        let mut next = original.clone();
        next["docId"] = json!("foreign");
        next["title"] = json!("changed");
        let replaced = host.send(&json!({"op":"replace","handle":handle,"doc":next}))?;
        r.equal(
            &replaced["doc"]["docId"],
            &original["docId"],
            "replace preserves identity",
        )?;
        r.equal(
            &host.send(&json!({"op":"undo","handle":handle}))?["doc"],
            &original,
            "independent undo",
        )?;
        r.equal(
            &host.send(&json!({"op":"redo","handle":handle}))?["doc"]["title"],
            &json!("changed"),
            "independent redo",
        )?;
        fingerprints.insert(sha256(bytes));
        live.push((app.clone(), host, handle));
    }
    r.check(
        fingerprints.len() == apps.len(),
        "different modules, not one renamed payload",
    )?;
    for (app, mut host, handle) in live {
        r.equal(
            &host.send(&json!({"op":"get","handle":handle}))?["doc"]["docId"],
            &json!(format!("{app}-identity")),
            "interleaved instances keep independent documents",
        )?;
        host.send(&json!({"op":"dispose","handle":handle}))?;
        r.equal(
            &host.send(&json!({"op":"get","handle":handle}))?["error"]["code"],
            &json!("unknown_handle"),
            "dispose invalidates only its own handle",
        )?
    }
    Ok(())
}
fn has(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|v| v == needle)
}
fn abi(binary: &[u8], app: &str, r: &mut TestReport) -> io::Result<()> {
    let mut h = RuntimeHost::new(binary)?;
    let initial_fuel = h.remaining_fuel();
    r.equal(
        &h.send(&json!({"op":"capabilities"}))?["name"],
        &json!(format!("bentoo/{app}/runtime")),
        "actual ABI capabilities",
    )?;
    let original = json!({"docId":"live","title":"中文 🦀👩‍💻","future":[null,{"arbitrary":"保留"}]});
    let created = h.send(&json!({"op":"create","doc":original}))?;
    r.equal(&created["ok"], &json!(true), "create")?;
    r.equal(
        &created["doc"],
        &original,
        "arbitrary document UTF8 fidelity",
    )?;
    let handle = created["handle"].clone();
    h.send(&json!({"op":"checkpoint","handle":handle}))?;
    let mut changed = original.clone();
    changed["title"] = json!("修改");
    h.send(&json!({"op":"commit","handle":handle,"doc":changed}))?;
    r.equal(
        &h.send(&json!({"op":"undo","handle":handle}))?["doc"],
        &original,
        "checkpoint/commit undo grouping",
    )?;
    r.equal(
        &h.send(&json!({"op":"redo","handle":handle}))?["doc"]["title"],
        &json!("修改"),
        "redo",
    )?;
    r.equal(
        &h.send_bytes(&[255])?["error"]["code"],
        &json!("invalid_json"),
        "invalid UTF8 is refused",
    )?;
    r.equal(
        &h.send(&json!({"op":"replace","handle":handle,"doc":null}))?["ok"],
        &json!(false),
        "invalid document is refused",
    )?;
    r.equal(
        &h.send(&json!({"op":"get","handle":handle}))?["doc"]["title"],
        &json!("修改"),
        "failed requests preserve existing state",
    )?;
    r.equal(
        &h.dispatch_buffer(0, 8)?["error"]["code"],
        &json!("invalid_buffer"),
        "zero pointer",
    )?;
    let input = br#"{"op":"capabilities"}"#;
    let ptr = h.alloc(input.len() as u32)?;
    r.check(ptr != 0, "allocated input")?;
    h.write(ptr, input)?;
    r.equal(
        &h.dispatch_buffer(ptr, input.len() as u32 - 1)?["error"]["code"],
        &json!("invalid_buffer"),
        "wrong dispatch length",
    )?;
    h.free(ptr, input.len() as u32 - 1)?;
    r.equal(
        &h.dispatch_buffer(ptr, input.len() as u32)?["protocol"],
        &json!(1),
        "wrong free did not consume input",
    )?;
    r.check(
        h.read(ptr, input.len() as u32)? == input,
        "dispatch did not consume or change input",
    )?;
    h.free(ptr, input.len() as u32)?;
    h.free(ptr, input.len() as u32)?;
    r.equal(
        &h.dispatch_buffer(ptr, input.len() as u32)?["error"]["code"],
        &json!("invalid_buffer"),
        "use-after-free rejected without a trap",
    )?;
    r.check(h.alloc(0)? == 0, "zero allocation refused")?;
    r.check(
        h.alloc(64 * 1024 * 1024 + 1)? == 0,
        "oversized allocation refused",
    )?;
    // A host-side size refusal happens before allocation or dispatch. It must
    // not reset the native module to pass the following live history checks.
    r.check(
        h.send_bytes(&vec![32; 16 * 1024 * 1024 + 1]).is_err(),
        "host input budget",
    )?;
    r.equal(
        &h.send(&json!({"op":"undo","handle":handle}))?["doc"],
        &original,
        "same instance undo survives ABI/host refusals",
    )?;
    r.equal(
        &h.send(&json!({"op":"redo","handle":handle}))?["doc"]["title"],
        &json!("修改"),
        "same instance redo survives refusals",
    )?;
    h.send(&json!({"op":"dispose","handle":handle}))?;
    r.equal(
        &h.send(&json!({"op":"get","handle":handle}))?["error"]["code"],
        &json!("unknown_handle"),
        "disposed handle",
    )?;
    let exported = h.send(&json!({"op":"create","doc":{"docId":"历史","n":0,"unknown":null}}))?
        ["handle"]
        .clone();
    for n in 1..=3 {
        h.send(&json!({"op":"replace","handle":exported,"doc":{"n":n}}))?;
    }
    h.send(&json!({"op":"undo","handle":exported}))?;
    let before = h.send(&json!({"op":"get","handle":exported}))?;
    for (index, n) in [(0, 0), (1, 1)] {
        r.equal(
            &h.send(&json!({"op":"history","handle":exported,"stack":"undo","index":index}))?
                ["doc"]["n"],
            &json!(n),
            "oldest-to-newest history export",
        )?
    }
    r.equal(
        &h.send(&json!({"op":"history","handle":exported,"stack":"redo","index":0}))?["doc"]["n"],
        &json!(3),
        "redo snapshot export",
    )?;
    r.equal(
        &h.send(&json!({"op":"history","handle":exported,"stack":"undo","index":0}))?["doc"],
        &json!({"docId":"历史","n":0,"unknown":null}),
        "snapshot retains unknown fields",
    )?;
    for (stack, index) in [
        ("bad", json!(0)),
        ("undo", json!(-1)),
        ("undo", json!(0.5)),
        ("undo", json!(2)),
        ("redo", json!(1)),
        ("redo", Value::Null),
    ] {
        r.equal(
            &h.send(&json!({"op":"history","handle":exported,"stack":stack,"index":index}))?["ok"],
            &json!(false),
            "invalid history stack/index refused",
        )?
    }
    r.equal(
        &h.send(&json!({"op":"get","handle":exported}))?,
        &before,
        "history export did not move either cursor",
    )?;
    r.equal(
        &h.send(&json!({"op":"redo","handle":exported}))?["doc"]["n"],
        &json!(3),
        "redo after read-only exports",
    )?;
    h.send(&json!({"op":"dispose","handle":exported}))?;
    float_history(&mut h, r)?;
    if app == "slides" {
        views(&mut h, r)?
    }
    r.check(
        h.remaining_fuel() < initial_fuel && h.remaining_fuel() > 0,
        "persistent ABI run is metered cumulatively without resetting the instance",
    )?;
    Ok(())
}
fn float_history(h: &mut RuntimeHost, r: &mut TestReport) -> io::Result<()> {
    let mut floats = vec![112461.66913770139];
    let mut seed = 0x9197139123814527u64;
    while floats.len() < 2000 {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let n = f64::from_bits(seed);
        if n.is_finite() {
            floats.push(n)
        }
    }
    let created = h.send(&json!({"op":"create","doc":{"values":floats}}))?;
    let handle = created["handle"].clone();
    assert_float_bits(&created["doc"], &floats, r)?;
    r.equal(
        &created["historyBytes"],
        &json!(0),
        "initial string snapshot bytes",
    )?;
    let checkpoint = h.send(&json!({"op":"checkpoint","handle":handle}))?;
    r.check(
        checkpoint["historyBytes"].as_u64().is_some_and(|n| n > 0),
        "string snapshot byte cost",
    )?;
    h.send(&json!({"op":"commit","handle":handle,"doc":{"values":[]}}))?;
    let history = h.send(&json!({"op":"history","handle":handle,"stack":"undo","index":0}))?;
    assert_float_bits(&history["doc"], &floats, r)?;
    r.equal(
        &history["historyBytes"],
        &checkpoint["historyBytes"],
        "history getter byte metadata",
    )?;
    assert_float_bits(
        &h.send(&json!({"op":"undo","handle":handle}))?["doc"],
        &floats,
        r,
    )?;
    h.send(&json!({"op":"redo","handle":handle}))?;
    assert_float_bits(
        &h.send(&json!({"op":"undo","handle":handle}))?["doc"],
        &floats,
        r,
    )?;
    h.send(&json!({"op":"dispose","handle":handle}))?;
    r.abi_floats = floats.len();
    Ok(())
}
fn assert_float_bits(doc: &Value, floats: &[f64], r: &mut TestReport) -> io::Result<()> {
    let values = doc["values"]
        .as_array()
        .ok_or_else(|| error("float array missing"))?;
    r.check(values.len() == floats.len(), "float array cardinality")?;
    for (i, (got, want)) in values.iter().zip(floats).enumerate() {
        r.check(
            got.as_f64().is_some_and(|n| n.to_bits() == want.to_bits()),
            format!("f64 bit fidelity {i}"),
        )?
    }
    Ok(())
}

struct Random(u32);
impl Random {
    fn next(&mut self, max: usize) -> usize {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0 as usize % max
    }
}
const IDS: [&str; 5] = ["首页", "second", "第三🦀", "duplicate", "tail"];
const ELEMENTS: [&str; 5] = ["标题", "x", "x", "emoji👩‍💻", "missing"];
fn snapshot(rng: &mut Random) -> Value {
    let ids = (0..rng.next(7))
        .map(|_| IDS[rng.next(IDS.len())])
        .collect::<Vec<_>>();
    let index = rng.next(ids.len().max(1));
    let mut out = json!({"slideIds":ids,"currentIndex":index});
    if let Some(id) = ids.get(index) {
        out["currentId"] = json!(id)
    }
    out
}
// The frozen pre-migration Store oracle from abi.mjs, intentionally independent
// of the linked Rust slides module. Map insertion keeps the last duplicate id.
fn reference_view(
    slides: &[Value],
    before: &Value,
    preferred: &Value,
    selection: &[&str],
) -> Value {
    let by_id = slides
        .iter()
        .enumerate()
        .map(|(i, s)| (s["id"].as_str().unwrap(), i))
        .collect::<BTreeMap<_, _>>();
    let index = preferred["currentIndex"].as_u64().unwrap() as usize;
    let ids = preferred["slideIds"].as_array().unwrap();
    let chosen = preferred["currentId"]
        .as_str()
        .and_then(|id| by_id.get(id).copied())
        .or_else(|| {
            ids.iter()
                .skip(index + 1)
                .chain(ids[..index.min(ids.len())].iter().rev())
                .find_map(|id| by_id.get(id.as_str().unwrap()).copied())
        })
        .unwrap_or(index.min(slides.len().saturating_sub(1)));
    let id = slides.get(chosen).and_then(|s| s["id"].as_str());
    let changed = id != before["currentId"].as_str();
    let next = if changed {
        vec![]
    } else {
        selection
            .iter()
            .copied()
            .filter(|id| {
                slides
                    .get(chosen)
                    .and_then(|s| s["elements"].as_array())
                    .is_some_and(|a| a.iter().any(|e| e["id"].as_str() == Some(id)))
            })
            .collect::<Vec<_>>()
    };
    json!({"currentIndex":chosen,"selection":next,"currentChanged":changed,"selectionChanged":changed||next!=selection,"clearHover":changed})
}
fn views(h: &mut RuntimeHost, r: &mut TestReport) -> io::Result<()> {
    let mut rng = Random(9197);
    for fixture in 0..250 {
        let mut slides = vec![];
        for _ in 0..rng.next(8) {
            let id = IDS[rng.next(IDS.len())];
            let elements = (0..rng.next(5))
                .map(|_| json!({"id":ELEMENTS[rng.next(ELEMENTS.len())]}))
                .collect::<Vec<_>>();
            let mut s = json!({"id":id,"elements":elements});
            if rng.next(3) == 0 {
                s["stateOf"] = json!(IDS[rng.next(IDS.len())])
            }
            if rng.next(3) == 0 {
                s["hidden"] = json!(true)
            }
            s["unnumbered"] = json!(rng.next(2) == 0);
            slides.push(s)
        }
        let before = snapshot(&mut rng);
        let preferred = if fixture % 2 == 0 {
            snapshot(&mut rng)
        } else {
            before.clone()
        };
        let selection = (0..rng.next(7))
            .map(|_| ELEMENTS[rng.next(ELEMENTS.len())])
            .collect::<Vec<_>>();
        let mut request = json!({"op":"view","doc":{"slides":slides},"before":before,"selection":selection,"hoverPreview":"hover"});
        if fixture % 2 == 0 {
            request["preferred"] = preferred.clone()
        }
        let out = h.send(&request)?;
        r.equal(&out["ok"], &json!(true), "view accepts fixture")?;
        r.equal(
            &out["view"],
            &reference_view(&slides, &before, &preferred, &selection),
            format!("frozen view fixture {fixture}"),
        )?;
        let index = rng.next(slides.len().max(1));
        for dir in [-1i32, 1] {
            let mut expected = index;
            let mut next = index as i32 + dir;
            while next >= 0 && (next as usize) < slides.len() {
                let s = &slides[next as usize];
                if s.get("stateOf").is_none() && s["hidden"] != true {
                    expected = next as usize;
                    break;
                }
                next += dir
            }
            r.equal(
                &h.send(&json!({"op":"navigate","doc":{"slides":slides},"index":index,"dir":dir}))?
                    ["index"],
                &json!(expected),
                format!("linear navigation {fixture}"),
            )?
        }
        r.equal(
            &h.send(&json!({"op":"navigate","doc":{"slides":slides},"index":200}))?["index"],
            &json!(slides.len().saturating_sub(1)),
            "navigation clamp",
        )?;
    }
    r.equal(
        &h.send(&json!({"op":"navigate","doc":{"slides":[]},"index":null}))?["ok"],
        &json!(false),
        "invalid navigation input",
    )?;
    r.view_fixtures = 250;
    Ok(())
}

fn occurrences(text: &str, value: &str) -> usize {
    text.matches(value).count()
}
fn valid_wasm(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\0asm\x01\0\0\0")
        && wasmparser::Validator::new_with_features(wasmparser::WasmFeatures::all())
            .validate_all(bytes)
            .is_ok()
}
fn literal_binary(encoded: &[u8]) -> Option<Vec<u8>> {
    // Buffer.from(base64) in the original gate accepts missing padding and
    // noncanonical unused bits. Keep its literal acceptance semantics.
    use base64::{
        alphabet,
        engine::{
            general_purpose::{GeneralPurpose, GeneralPurposeConfig},
            DecodePaddingMode,
        },
    };
    GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true),
    )
    .decode(encoded)
    .ok()
}
fn check_runtime(js: &str, app: &str, payloads: &BTreeMap<String, Embedded>) -> io::Result<()> {
    let own = &payloads[app];
    for (candidate, payload) in payloads {
        if occurrences(js, &payload.base64) != usize::from(candidate == app) {
            return Err(error(format!(
                "{app}: own complete WASM exactly once; no dormant {candidate} payload"
            )));
        }
    }
    // Rust regex has no backreferences. Scan precisely the same quoted full
    // base64 literals as the frozen JS regex, including matching quote type.
    let source = js.as_bytes();
    let mut at = 0;
    let mut binaries = 0;
    while at < source.len() {
        if !matches!(source[at], b'\'' | b'"' | b'`')
            || !source
                .get(at + 1..)
                .is_some_and(|s| s.starts_with(b"AGFzbQ"))
        {
            at += 1;
            continue;
        }
        let quote = source[at];
        let start = at + 1;
        let mut end = start;
        while end < source.len()
            && (source[end].is_ascii_alphanumeric() || matches!(source[end], b'+' | b'/'))
        {
            end += 1
        }
        for _ in 0..2 {
            if source.get(end) == Some(&b'=') {
                end += 1
            }
        }
        if source.get(end) == Some(&quote) {
            if let Some(bytes) = literal_binary(&source[start..end]) {
                if valid_wasm(&bytes) {
                    if bytes != own.binary {
                        return Err(error(format!(
                            "{app}: unexpected or stale dormant WASM binary"
                        )));
                    }
                    binaries += 1
                }
            }
            at = end + 1
        } else {
            at += 1
        }
    }
    if binaries != 1 {
        return Err(error(format!(
            "{app}: expected one complete WASM binary, found {binaries}"
        )));
    }
    Ok(())
}
pub fn verify_javascript(root: &Path, app: &str, js: &str) -> io::Result<()> {
    if !APPS.contains(&app) {
        return Err(error("unknown isolation application"));
    }
    let payloads = APPS
        .iter()
        .map(|a| Ok((a.to_string(), embedded(root, a)?)))
        .collect::<io::Result<BTreeMap<_, _>>>()?;
    check_runtime(js, app, &payloads)
}
fn isolation(
    js: &str,
    app: &str,
    payloads: &BTreeMap<String, Embedded>,
    r: &mut TestReport,
) -> io::Result<()> {
    check_runtime(js, app, payloads)?;
    r.check(true, "actual compressed runtime isolation")?;
    let own = &payloads[app];
    let other = &payloads[APPS.iter().find(|a| **a != app).unwrap().to_owned()];
    let append = |base64: &str| format!("{js}\n;const dormantAppRuntime={};", json!(base64));
    for kind in 0..3 {
        let (mutated, expected) = match kind {
            0 => (js.replacen(&own.base64, "", 1), "own complete WASM"),
            1 => (append(&own.base64), "own complete WASM"),
            _ => (append(&other.base64), "dormant"),
        };
        let failure = check_runtime(&mutated, app, payloads).err();
        r.check(
            failure.is_some_and(|e| e.to_string().contains(expected)),
            format!("{app}: missing/duplicate/dormant negative control"),
        )?;
        r.negative_controls += 1
    }
    let mut stale = other.binary[..8].to_vec();
    stale.extend([0, 1, 0]);
    stale.extend(&other.binary[8..]);
    r.check(
        valid_wasm(&stale),
        "custom section keeps stale foreign module valid",
    )?;
    r.check(
        check_runtime(&append(&STANDARD.encode(stale)), app, payloads)
            .is_err_and(|e| e.to_string().contains("unexpected or stale")),
        format!("{app}: stale foreign negative control"),
    )?;
    r.negative_controls += 1;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }
    fn payloads() -> BTreeMap<String, Embedded> {
        APPS.iter()
            .map(|a| (a.to_string(), embedded(&root(), a).unwrap()))
            .collect()
    }
    #[test]
    fn actual_eight_modules_keep_every_engine_feature_state_and_handle_isolated() {
        let payloads = payloads();
        let apps = APPS.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let mut report = TestReport::default();
        app_modules(&payloads, &apps, &mut report).unwrap();
        assert!(report.checks > 200);
    }
    #[test]
    fn actual_slides_owned_abi_snapshots_f64_and_frozen_navigation() {
        let p = embedded(&root(), "slides").unwrap();
        let mut r = TestReport::default();
        abi(&p.binary, "slides", &mut r).unwrap();
        assert_eq!(r.abi_floats, 2000);
        assert_eq!(r.view_fixtures, 250);
        assert!(r.checks > 9000);
    }
    #[test]
    fn all_thirty_two_isolation_negative_controls_are_required() {
        let p = payloads();
        let mut r = TestReport::default();
        for app in APPS {
            let js = format!("const own={};", json!(p[app].base64));
            isolation(&js, app, &p, &mut r).unwrap();
        }
        assert_eq!(r.negative_controls, 32);
    }
    #[test]
    fn unavailable_shells_invalid_selection_and_payload_metadata_fail_closed() {
        assert!(selected(&["slides".into(), "slides".into()]).is_err());
        assert!(selected(&["foreign".into()]).is_err());
        assert!(run_with_artifacts(
            &root(),
            &root().join("absent-artifact-fixture"),
            &["mail".into()]
        )
        .is_err());
    }
    #[test]
    fn unpadded_and_simd_foreign_modules_cannot_hide_from_literal_scanning() {
        let p = payloads();
        let app = "slides";
        let own = format!("const own={};", json!(p[app].base64));
        let empty = b"\0asm\x01\0\0\0";
        assert!(valid_wasm(empty));
        let unpadded = STANDARD.encode(empty).trim_end_matches('=').to_string();
        assert!(
            check_runtime(&format!("{own};const foreign='{unpadded}';"), app, &p)
                .unwrap_err()
                .to_string()
                .contains("unexpected or stale")
        );
        let mut simd = empty.to_vec();
        simd.extend([
            1, 5, 1, 0x60, 0, 1, 0x7b, 3, 2, 1, 0, 10, 22, 1, 20, 0, 0xfd, 0x0c,
        ]);
        simd.extend([0; 16]);
        simd.push(0x0b);
        assert!(valid_wasm(&simd));
        assert!(RuntimeHost::new(&simd).is_err());
        assert!(check_runtime(
            &format!("{own};const dormant={};", json!(STANDARD.encode(simd))),
            app,
            &p
        )
        .unwrap_err()
        .to_string()
        .contains("unexpected or stale"));
        assert!(
            check_runtime(&format!("{own};const plain='AGFzbQnot-a-module';"), app, &p).is_ok()
        );
    }
}
