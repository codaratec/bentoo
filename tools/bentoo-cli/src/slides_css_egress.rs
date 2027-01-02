// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides CSS-egress browser rig.
//! Every string field of the slides schema carries a URL-bearing colour payload
//! in ten spellings; Rust-owned Fetch routes serve the decks over HTTPS and log
//! every request to the payload origin, which must stay empty.
use crate::browser::{Browser, Page};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-slides-css-egress-browser.mjs";
const PIN: &str = "d2de8e1d040c2e83b5b0798744863588f742ca7a5289aae776f5d0bde566478f";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const SCHEMA: &str = "schema/slides-1.3.0.json";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const O: &str = "https://h.t";
const DECK: &str = "https://deck.test/";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar')";
const INIT: &str = "(()=>{try{localStorage.setItem('bento-slideshow-started','1')}catch{};return true})()";
const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
const KINDS: &[&str] = &["text", "shape", "image", "svg", "chart", "table", "media", "embed", "code"];
const SKIP: &[&str] = &[
    "id", "type", "docId", "format", "collab", "blobs", "assets", "stateOf", "readonly",
    "template", "html", "markup", "code", "option", "rows", "columns", "comments", "notes",
];
const THEME0: &str = r##"{"background":"#ffffff","color":"#1E2A3A","accent":"#f7a600","fontFamily":"system-ui"}"##;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn normalized_hash(path: &Path) -> io::Result<String> {
    let source = fs::read_to_string(path)?;
    Ok(format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    ))
}

fn approve(root: &Path) -> io::Result<(PathBuf, String, Value)> {
    if normalized_hash(&root.join(SOURCE))? != PIN {
        return Err(invalid(
            "slides css-egress original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    let schema: Value = serde_json::from_str(&fs::read_to_string(root.join(SCHEMA))?)
        .map_err(invalid)?;
    Ok((shell, shell_hash, schema["$defs"].clone()))
}

fn spell_bare(u: &str) -> String { format!("url({u})") }
fn spell_red(u: &str) -> String { format!("red url({u})") }
fn spell_break(u: &str) -> String { format!("red;background:url({u})") }
fn spell_gradient(u: &str) -> String { format!("red),url({u})") }
fn spell_shadow(u: &str) -> String { format!("red) url({u}) blur(0") }
fn spell_proto(u: &str) -> String { format!("url({})", u.replacen("https:", "", 1)) }
fn spell_u_backslash_r(u: &str) -> String { format!(r"u\rl({u})") }
fn spell_u_75(u: &str) -> String { format!(r"\75rl({u})") }
fn spell_u_75_space(u: &str) -> String { format!(r"\75 rl({u})") }
fn spell_u_000075(u: &str) -> String { format!(r"\000075rl({u})") }

type Spelling = (&'static str, fn(&str) -> String);

fn spellings() -> Vec<Spelling> {
    vec![
        ("bare url()", spell_bare),
        ("colour then url()", spell_red),
        ("declaration break", spell_break),
        ("closes a gradient", spell_gradient),
        ("closes a drop-shadow", spell_shadow),
        ("protocol-relative url()", spell_proto),
        ("escaped u\\rl(", spell_u_backslash_r),
        ("escaped \\75rl(", spell_u_75),
        ("escaped \\75 rl(", spell_u_75_space),
        ("escaped \\000075rl(", spell_u_000075),
    ]
}

struct Payloads {
    defs: Value,
    tags: Vec<(String, String)>,
    by_tag: HashMap<String, String>,
    counter: usize,
    spell: fn(&str) -> String,
}

impl Payloads {
    fn new(defs: Value, spell: fn(&str) -> String) -> Self {
        Self {
            defs,
            tags: vec![],
            by_tag: HashMap::new(),
            counter: 0,
            spell,
        }
    }
    fn tag(&mut self, path: &str) -> String {
        let tag = format!("{:x}", self.counter);
        self.counter += 1;
        self.tags.push((tag.clone(), path.to_string()));
        self.by_tag.insert(tag.clone(), path.to_string());
        tag
    }
    fn raw(&mut self, path: &str) -> String {
        let tag = self.tag(path);
        format!("{O}/{tag}")
    }
    fn pay(&mut self, path: &str) -> String {
        let url = self.raw(path);
        (self.spell)(&url)
    }
    fn resolve(&self, s: &Value) -> Value {
        if let Some(reference) = s.get("$ref").and_then(Value::as_str) {
            let name = reference.rsplit('/').next().unwrap_or("");
            return self.defs.get(name).cloned().unwrap_or(Value::Null);
        }
        s.clone()
    }
    fn fill(&mut self, node: &Value, path: &str, depth: usize) -> Option<Value> {
        let s = self.resolve(node);
        if depth > 6 || s.is_null() {
            return None;
        }
        if let Some(enumeration) = s.get("enum").and_then(Value::as_array) {
            return enumeration.first().cloned();
        }
        if let Some(choices) = s.get("oneOf").or_else(|| s.get("anyOf")).and_then(Value::as_array) {
            return choices.first().and_then(|first| self.fill(first, path, depth + 1));
        }
        let t = match s.get("type") {
            Some(Value::String(text)) => text.as_str(),
            Some(Value::Array(items)) => items.first().and_then(Value::as_str).unwrap_or(""),
            _ => "",
        };
        match t {
            "string" => Some(Value::String(self.pay(path))),
            "number" | "integer" => {
                let lo = s.get("minimum").and_then(Value::as_f64).unwrap_or(0.0);
                let hi = s.get("maximum").and_then(Value::as_f64).unwrap_or(50.0);
                let v = hi.min(lo.max(40.0));
                Some(json!(v))
            }
            "boolean" => Some(Value::Bool(true)),
            "array" => {
                let item = s.get("items").and_then(|items| self.fill(items, &format!("{path}[]"), depth + 1));
                Some(Value::Array(item.into_iter().collect()))
            }
            "object" | "" => {
                if let Some(props) = s.get("properties").and_then(Value::as_object) {
                    let mut out = Map::new();
                    for (key, value) in props {
                        if SKIP.contains(&key.as_str()) {
                            continue;
                        }
                        if let Some(filled) = self.fill(value, &format!("{path}.{key}"), depth + 1) {
                            out.insert(key.clone(), filled);
                        }
                    }
                    Some(Value::Object(out))
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

fn geo(i: usize) -> Value {
    json!({"x":60 + (i % 4) * 290,"y":60 + (i / 4) * 200,"w":260,"h":160,"rotation":0,"opacity":1})
}

fn write_deck(dir: &Path, shell: &str, name: &str, doc: &Value) -> io::Result<Vec<u8>> {
    let at = shell
        .find(OPEN)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc block"))?
        + OPEN.len();
    let close_at = shell[at..]
        .find(CLOSE)
        .map(|position| at + position)
        .ok_or_else(|| invalid("packaged shell has no closing #bento-doc boundary"))?;
    let json_text = serde_json::to_string(doc)
        .map_err(invalid)?
        .replace('<', "\\u003c");
    let html = format!("{}{}{}", &shell[..at], json_text, &shell[close_at..]);
    fs::write(dir.join(name), html.as_bytes())?;
    Ok(html.into_bytes())
}

fn arrive(browser: &Browser, name: &str, html: &[u8], js: bool) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.addScriptToEvaluateOnNewDocument", json!({"source":INIT}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    if !js {
        page.command("Emulation.setScriptExecutionDisabled", json!({"value":true}))?;
    }
    page.set_auto_dismiss_dialogs(true);
    page.set_mock_routes(vec![
        (format!("{O}/"), 200, "image/png".into(), vec![]),
        (format!("{DECK}{name}"), 200, "text/html".into(), html.to_vec()),
    ])?;
    page.command("Page.navigate", json!({"url":format!("{DECK}{name}")}))?;
    if js {
        page.wait(BOOT)?;
        thread::sleep(Duration::from_millis(400));
    } else {
        thread::sleep(Duration::from_millis(700));
    }
    Ok(page)
}

fn mouse_click(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":y,
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":buttons,"clickCount":1,"pointerType":"mouse"
            }),
        )?;
    }
    Ok(())
}

fn key(page: &mut Page, name: &str, code: &str, vk: i32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":name,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0}),
        )?;
    }
    Ok(())
}

fn point_of(page: &mut Page, expression: &str) -> io::Result<Option<(f64, f64)>> {
    let value = page.evaluate(expression)?;
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Ok(None);
    };
    Ok(Some((x, y)))
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let expr = format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    );
    if let Some((x, y)) = point_of(page, &expr)? {
        mouse_click(page, x, y)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

fn click_menu(page: &mut Page, label: &str) -> io::Result<bool> {
    let expr = format!(
        "(()=>{{const e=[...document.querySelectorAll('.ed-present-pill .ed-menu *')].find(x=>x.textContent.trim()==={});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(label)
    );
    if let Some((x, y)) = point_of(page, &expr)? {
        mouse_click(page, x, y)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

fn control(page: &mut Page) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const d=document.createElement('div');d.style.cssText=`width:20px;height:20px;background-image:url({O}/CONTROL)`;document.body.appendChild(d);d.getBoundingClientRect()}})()"
    ))?;
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn hits(page: &mut Page, into: &mut BTreeSet<String>) -> io::Result<()> {
    // Pump the CDP socket so any Fetch.requestPaused events queued behind the
    // paint are fulfilled and recorded before the log is drained.
    let _ = page.evaluate("true")?;
    let prefix = format!("{O}/");
    for url in page.take_mock_log() {
        if let Some(path) = url.strip_prefix(&prefix) {
            into.insert(path.to_string());
        }
    }
    Ok(())
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn report(results: &mut Vec<(bool, String)>, label: &str, found: &BTreeSet<String>, tags: &HashMap<String, String>) {
    let leaked: Vec<String> = found
        .iter()
        .filter(|item| item.as_str() != "CONTROL")
        .map(|item| tags.get(item).cloned().unwrap_or_else(|| "?".into()))
        .collect();
    let unique: Vec<String> = {
        let mut seen = HashSet::new();
        leaked.into_iter().filter(|x| seen.insert(x.clone())).collect()
    };
    check(
        results,
        found.contains("CONTROL"),
        format!("{label}: positive control — a raw url() on this page IS fetched"),
    );
    check(
        results,
        unique.is_empty(),
        format!(
            "{label}: no document string fetched anything{}",
            if unique.is_empty() {
                String::new()
            } else {
                format!(" — {}", unique.join(", "))
            }
        ),
    );
}

fn svg_markup(raw_url: &mut dyn FnMut(&str) -> String) -> String {
    let style_attr = raw_url("svg style=\"\"");
    let style_rule = raw_url("svg <style> background");
    format!(
        r##"<svg viewBox="0 0 10 10" style="background-image:url({style_attr})"><style>rect{{fill:#88aaff}} svg{{background-image:url({style_rule})}}</style><rect width="10" height="10" fill="#88aaff"/></svg>"##
    )
}

fn fields_deck(p: &mut Payloads) -> Value {
    let d = p.defs.clone();
    let element = |p: &mut Payloads, kind: &str, i: usize| -> Value {
        let mut e = p.fill(&d[kind], kind, 0).unwrap_or_else(|| json!({}));
        if let Some(obj) = e.as_object_mut() {
            for (k, v) in geo(i).as_object().unwrap() {
                obj.insert(k.clone(), v.clone());
            }
            obj.insert("id".into(), json!(format!("e-{kind}")));
            obj.insert("type".into(), json!(kind));
            obj.remove("showOnHover");
            if let Some(fx) = obj.get_mut("fx").and_then(Value::as_object_mut) {
                fx.remove("step");
            }
        }
        match kind {
            "text" => {
                let u = p.raw("text.html style");
                e["html"] = json!(format!("<p style=\"background:url({u})\">x</p>"));
            }
            "shape" => { e["shape"] = json!("rect"); }
            "image" => { e["src"] = json!(PNG); }
            "svg" => {
                if let Some(obj) = e.as_object_mut() {
                    obj.remove("asset");
                }
                e["markup"] = json!(svg_markup(&mut |path| p.raw(path)));
            }
            "chart" => {
                e["option"] = json!({
                    "color": [p.pay("chart option.color[0]")],
                    "backgroundColor": p.pay("chart backgroundColor"),
                    "textStyle": {"color": p.pay("chart textStyle.color")},
                    "legend": {"show": true, "textStyle": {"color": p.pay("chart legend.textStyle.color")}},
                    "xAxis": {"type":"category","data":["a","b"],
                        "axisLabel": {"color": p.pay("chart axisLabel.color")},
                        "axisLine": {"lineStyle": {"color": p.pay("chart axisLine.color")}}},
                    "yAxis": {"type":"value","splitLine": {"lineStyle": {"color": p.pay("chart splitLine.color")}}},
                    "series": [
                        {"name":"s","type":"bar","data":[1,2],
                            "itemStyle": {"color": p.pay("chart series.itemStyle.color")},
                            "label": {"show": true, "color": p.pay("chart series.label.color")}},
                        {"name":"l","type":"line","data":[2,1],
                            "lineStyle": {"color": p.pay("chart series.lineStyle.color")},
                            "itemStyle": {"color": p.pay("chart line itemStyle.color")}}
                    ]
                });
            }
            "table" => {
                e["columns"] = json!([{"w":1},{"w":1}]);
                e["header"] = json!(true);
                e["rows"] = json!([
                    {"cells":[{"html":"a","color":p.pay("table cell.color"),"bg":p.pay("table cell.bg")},{"html":"b"}]},
                    {"cells":[{"html":"1"},{"html":"2"}]}
                ]);
            }
            "media" => {
                e["kind"] = json!("video");
                e["src"] = json!("x.mp4");
                if let Some(obj) = e.as_object_mut() { obj.remove("poster"); }
            }
            "embed" => {
                e["app"] = json!("web");
                e["url"] = json!("https://example.com/");
                e["live"] = json!(false);
            }
            "code" => {
                e["code"] = json!("let a = 1");
                e["lang"] = json!("js");
            }
            _ => {}
        }
        e
    };
    let elements: Vec<Value> = KINDS.iter().enumerate().map(|(i, kind)| element(p, kind, i)).collect();
    let mut slide = p.fill(&d["slide"], "slide", 0).unwrap_or_else(|| json!({}));
    if let Some(obj) = slide.as_object_mut() {
        obj.insert("id".into(), json!("s1"));
        obj.insert("transition".into(), json!("none"));
        obj.insert("notes".into(), json!(""));
        obj.insert("elements".into(), json!(elements));
        obj.remove("stateOf");
        obj.remove("comments");
    }
    let mut theme = p.fill(&d["theme"], "theme", 0).unwrap_or_else(|| json!({}));
    theme["fontFamily"] = json!("system-ui");
    json!({
        "format":"bento/slides","version":1,"docId":"egress-fields","title":"egress",
        "size":{"width":1280,"height":720},"theme":theme,
        "slides":[slide, {"id":"s2","background":p.pay("slide2.background"),"transition":"fade","notes":"","elements":[]}]
    })
}

fn morph_deck(p: &mut Payloads) -> Value {
    let shape = |fill: &str, stroke: &str, stops: Option<Value>| -> Value {
        let mut v = json!({"id":"m1","type":"shape","shape":"rect","x":60,"y":60,"w":260,"h":160,
            "rotation":0,"opacity":1,"fill":fill,"stroke":stroke,"strokeWidth":4});
        if let Some(stops) = stops {
            v["fillGradient"] = json!({"angle":90,"stops":stops});
        }
        v
    };
    let line = |fill: &str| -> Value {
        json!({"id":"m2","type":"shape","shape":"line","x":400,"y":400,"w":300,"h":4,
            "rotation":0,"opacity":1,"fill":fill,"strokeWidth":4})
    };
    let theme: Value = serde_json::from_str(THEME0).unwrap();
    json!({
        "format":"bento/slides","version":1,"docId":"egress-morph","title":"morph",
        "size":{"width":1280,"height":720},"theme":theme,
        "slides":[
            {"id":"s1","background":"#ffffff","transition":"none","notes":"","elements":[
                shape("#123456","#000000",Some(json!([{"at":0,"color":"#ff0000"},{"at":1,"color":"#0000ff"}]))),
                line("#222222")]},
            {"id":"s2","background":"#ffffff","transition":"morph","notes":"","elements":[
                shape(&p.pay("morph target fill"), &p.pay("morph target stroke"), None),
                line(&p.pay("morph line colour"))]},
            {"id":"s3","background":"#ffffff","transition":"morph","notes":"","elements":[
                shape("#00ff00","#000000",Some(json!([{"at":0,"color":p.pay("morph gradient stop")},{"at":1,"color":"#000000"}])))]}
        ]
    })
}

fn tier_deck(p: &mut Payloads, which: &str) -> Value {
    let big = format!("data:image/png;base64,{}", "A".repeat(90 * 1024));
    let els: Vec<Value> = if which == "tinted" {
        let mut e = geo(0).as_object().unwrap().clone();
        e.insert("id".into(), json!("big"));
        e.insert("type".into(), json!("image"));
        e.insert("src".into(), json!(big));
        vec![Value::Object(e)]
    } else {
        (0..40)
            .map(|i| {
                let mut e = geo(i % 8).as_object().unwrap().clone();
                e.insert("id".into(), json!(format!("t{i}")));
                e.insert("type".into(), json!("text"));
                e.insert("html".into(), json!(format!("<p>{}</p>", "words ".repeat(400))));
                Value::Object(e)
            })
            .collect()
    };
    let mut theme: Value = serde_json::from_str(THEME0).unwrap();
    theme["accent"] = json!(p.pay(&format!("theme.accent (preview {which})")));
    theme["color"] = json!(p.pay(&format!("theme.color (preview {which})")));
    json!({
        "format":"bento/slides","version":1,"docId":format!("egress-{which}"),
        "title":format!("tier {which}"),"size":{"width":1280,"height":720},"theme":theme,
        "slides":[{"id":"s1","background":"#ffffff","transition":"none","notes":"","elements":els}]
    })
}

fn peer_doc(color: &str) -> Value {
    let mut e = geo(0).as_object().unwrap().clone();
    e.insert("id".into(), json!("e1"));
    e.insert("type".into(), json!("shape"));
    e.insert("shape".into(), json!("rect"));
    e.insert("fill".into(), json!("#88aaff"));
    let theme: Value = serde_json::from_str(THEME0).unwrap();
    json!({
        "format":"bento/slides","version":1,"docId":"egress-peer","title":"peer",
        "size":{"width":1280,"height":720},"theme":theme,
        "slides":[{"id":"s1","background":"#ffffff","transition":"none","notes":"","elements":[Value::Object(e)]}],
        "peerColor": color
    })
}

fn thumbnail(browser: &Browser, saved: &str, found: &mut BTreeSet<String>, seq: &mut usize) -> io::Result<()> {
    *seq += 1;
    let name = format!("saved-{}.html", *seq);
    let html = saved.as_bytes().to_vec();
    let mut page = arrive(browser, &name, &html, false)?;
    hits(&mut page, found)?;
    page.command("Page.close", json!({}))?;
    Ok(())
}

fn surface_walk(browser: &Browser, dir: &Path, shell: &str, spell: fn(&str) -> String, seq: &mut usize, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let mut p = Payloads::new(serde_json::from_str(&fs::read_to_string(dir.join("defs.json"))?).map_err(invalid)?, spell);
    let doc = fields_deck(&mut p);
    *seq += 1;
    let name = format!("fields-{}.bento.html", seq);
    let html = write_deck(dir, shell, &name, &doc)?;
    let baseline = browser.page_target_urls()?;
    let mut page = arrive(browser, &name, &html, true)?;
    let errors = exceptions(&mut page);
    thread::sleep(Duration::from_millis(600));
    control(&mut page)?;
    let mut found = BTreeSet::new();
    hits(&mut page, &mut found)?;
    for i in [1, 0] {
        page.evaluate(&format!("document.querySelectorAll('.ed-sidebar .ed-thumb')[{i}]?.click()"))?;
        thread::sleep(Duration::from_millis(300));
    }
    for kind in KINDS {
        let expr = format!(
            "(()=>{{const e=document.querySelector('.ed-stage-scale [data-el-id=\"e-{kind}\"]');if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+8,y:r.y+8}}}})()"
        );
        if let Some((x, y)) = point_of(&mut page, &expr)? {
            mouse_click(&mut page, x, y)?;
            thread::sleep(Duration::from_millis(200));
            page.evaluate("for(const h of document.querySelectorAll('.ed-sec-toggle.closed'))h.click()")?;
            thread::sleep(Duration::from_millis(100));
        }
    }
    mouse_click(&mut page, 5.0, 880.0)?;
    let caret = click_selector(&mut page, ".ed-present-pill .ed-pill-caret")?;
    let mut sw = false;
    if caret {
        click_menu(&mut page, "Open speaker view")?;
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < until {
            if browser.page_target_urls()?.iter().any(|url| !baseline.contains(url)) {
                sw = true;
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        thread::sleep(Duration::from_millis(500));
        click_selector(&mut page, ".ed-present-pill .ed-pill-caret")?;
        click_menu(&mut page, "Present in this tab")?;
        thread::sleep(Duration::from_millis(1200));
        key(&mut page, "ArrowRight", "ArrowRight", 39)?;
        thread::sleep(Duration::from_millis(1200));
        key(&mut page, "Escape", "Escape", 27)?;
        thread::sleep(Duration::from_millis(500));
    }
    page.command("Emulation.setEmulatedMedia", json!({"media":"print"}))?;
    page.evaluate("window.dispatchEvent(new Event('beforeprint'))")?;
    thread::sleep(Duration::from_millis(600));
    page.command("Emulation.setEmulatedMedia", json!({"media":"screen"}))?;
    let saved = page.evaluate("window.bento.serialize()")?;
    hits(&mut page, &mut found)?;
    check(results, sw, "the speaker window opened");
    check(results, errors.is_empty() && page.take_events().into_iter().filter(|e| e["method"] == "Runtime.exceptionThrown").count() == 0,
        format!("no page error ({:?})", errors));
    page.command("Page.close", json!({}))?;
    thumbnail(browser, saved.as_str().unwrap_or(""), &mut found, seq)?;
    report(results, &format!("every field ({}) payloads, every surface", p.tags.len()), &found, &p.by_tag);
    Ok(())
}

fn morph_walk(browser: &Browser, dir: &Path, shell: &str, spell: fn(&str) -> String, seq: &mut usize, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let mut p = Payloads::new(serde_json::from_str(&fs::read_to_string(dir.join("defs.json"))?).map_err(invalid)?, spell);
    let doc = morph_deck(&mut p);
    *seq += 1;
    let name = format!("morph-{}.bento.html", seq);
    let html = write_deck(dir, shell, &name, &doc)?;
    let mut page = arrive(browser, &name, &html, true)?;
    let mut found = BTreeSet::new();
    control(&mut page)?;
    hits(&mut page, &mut found)?;
    page.evaluate("document.querySelectorAll('.ed-sidebar .ed-thumb')[0]?.click()")?;
    click_selector(&mut page, ".ed-present-pill .ed-pill-caret")?;
    click_menu(&mut page, "Present in this tab")?;
    thread::sleep(Duration::from_millis(800));
    key(&mut page, "ArrowRight", "ArrowRight", 39)?;
    thread::sleep(Duration::from_millis(1600));
    key(&mut page, "ArrowRight", "ArrowRight", 39)?;
    thread::sleep(Duration::from_millis(1600));
    key(&mut page, "Escape", "Escape", 27)?;
    thread::sleep(Duration::from_millis(300));
    hits(&mut page, &mut found)?;
    page.command("Page.close", json!({}))?;
    report(results, "present morph into payload paint", &found, &p.by_tag);
    Ok(())
}

fn tier_walk(browser: &Browser, dir: &Path, shell: &str, spell: fn(&str) -> String, which: &str, seq: &mut usize, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let mut p = Payloads::new(serde_json::from_str(&fs::read_to_string(dir.join("defs.json"))?).map_err(invalid)?, spell);
    let doc = tier_deck(&mut p, which);
    *seq += 1;
    let name = format!("tier-{which}-{}.bento.html", seq);
    let html = write_deck(dir, shell, &name, &doc)?;
    let mut page = arrive(browser, &name, &html, true)?;
    let mut found = BTreeSet::new();
    control(&mut page)?;
    let saved = page.evaluate("window.bento.serialize()")?;
    let saved = saved.as_str().unwrap_or("");
    let tier = if saved.contains("linear-gradient(135deg") { "tinted boxes" } else if saved.contains("data-bento-preview") { "written" } else { "none" };
    hits(&mut page, &mut found)?;
    page.command("Page.close", json!({}))?;
    thumbnail(browser, saved, &mut found, seq)?;
    report(results, &format!("saved preview, {} tier ({tier})", if which == "tinted" { "tinted-box" } else { "title-card" }), &found, &p.by_tag);
    Ok(())
}

fn peer_walk(browser: &Browser, dir: &Path, shell: &str, name: &str, spell: fn(&str) -> String, seq: &mut usize, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let mut p = Payloads::new(serde_json::from_str(&fs::read_to_string(dir.join("defs.json"))?).map_err(invalid)?, spell);
    let color = p.pay(&format!("peer.color ({name})"));
    let doc = peer_doc(&color);
    *seq += 1;
    let file = format!("peer-{}.bento.html", seq);
    let html = write_deck(dir, shell, &file, &doc)?;
    let mut page = arrive(browser, &file, &html, true)?;
    let mut found = BTreeSet::new();
    control(&mut page)?;
    hits(&mut page, &mut found)?;
    let send = format!(
        "(()=>{{const ch=new BroadcastChannel('bento-sync-egress-peer');ch.postMessage({{pv:2,t:'p',a:'zzpeer-actor-rig',p:{{name:'Rig Peer',color:{},slide:'s1',sel:['e1']}}}});ch.close()}})()",
        json!(color)
    );
    for _ in 0..2 {
        page.evaluate(&send)?;
        thread::sleep(Duration::from_millis(700));
    }
    let mut seen = false;
    let until = std::time::Instant::now() + Duration::from_secs(4);
    while std::time::Instant::now() < until {
        if page.evaluate("(window.bento.sync.peers()||[]).some(x=>x.name==='Rig Peer')")? == true {
            seen = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    check(results, seen, format!("{name}: the presence frame arrived — the peer is in the session"));
    let _ = click_selector(&mut page, ".ed-btn-share");
    thread::sleep(Duration::from_millis(700));
    page.evaluate(&send)?;
    thread::sleep(Duration::from_millis(500));
    hits(&mut page, &mut found)?;
    page.command("Page.close", json!({}))?;
    report(results, &format!("{name}: a peer's presence colour, all four places it is painted"), &found, &p.by_tag);
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-css-egress-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash, defs) = approve(root)?;
    let shell_html = fs::read_to_string(&shell)?;
    let dir = std::env::temp_dir().join(format!("bento-css-egress-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("defs.json"), serde_json::to_vec(&defs).map_err(invalid)?)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut seq = 0usize;

    println!("\nthe svg rows, unsanitized\n");
    {
        let mut p = Payloads::new(defs.clone(), spell_bare);
        let markup = svg_markup(&mut |path| p.raw(path));
        let tag_count = p.tags.len();
        let doc = json!({
            "format":"bento/slides","version":1,"docId":"egress-raw","title":"raw",
            "size":{"width":1280,"height":720},
            "theme":serde_json::from_str::<Value>(THEME0).unwrap(),
            "slides":[{"id":"s1","background":"#ffffff","transition":"none","notes":"","elements":[]}]
        });
        seq += 1;
        let name = format!("raw-{}.bento.html", seq);
        let html = write_deck(&dir, &shell_html, &name, &doc)?;
        let mut page = arrive(&browser, &name, &html, true)?;
        page.evaluate(&format!(
            "(()=>{{const d=document.createElement('div');d.style.cssText='position:fixed;left:0;top:0;width:40px;height:40px';d.innerHTML={};document.body.appendChild(d);d.getBoundingClientRect()}})()",
            json!(markup)
        ))?;
        thread::sleep(Duration::from_millis(700));
        let mut found = BTreeSet::new();
        hits(&mut page, &mut found)?;
        page.command("Page.close", json!({}))?;
        assert_eq!(tag_count, 2);
        for (tag, path) in &p.tags {
            check(&mut results, found.contains(tag), format!("{path}: fetches when unsanitized, so the row can see the sanitizer"));
        }
    }

    for (name, spell) in spellings() {
        println!("\n{name}\n");
        surface_walk(&browser, &dir, &shell_html, spell, &mut seq, &mut results)?;
        morph_walk(&browser, &dir, &shell_html, spell, &mut seq, &mut results)?;
        for which in ["tinted", "title"] {
            tier_walk(&browser, &dir, &shell_html, spell, which, &mut seq, &mut results)?;
        }
    }

    println!("\na collaborator's presence colour\n");
    for (name, spell) in spellings() {
        peer_walk(&browser, &dir, &shell_html, name, spell, &mut seq, &mut results)?;
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            json!({
                "command":"test-slides-css-egress-browser",
                "shell":shell,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
                "checks":results.len(),
                "passed":passed,
                "failed":failed
            })
        );
    }
    println!("\n{passed}/{} checks passed", results.len());
    if failed > 0 {
        return Err(invalid(format!("{failed} slides css-egress browser checks failed")));
    }
    println!("slides CSS egress: no document string fetched anything on any surface");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_css_egress_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-css-egress-browser"));
        assert!(!handles("test-slides-swatch-egress-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(OPEN, "<script type=\"application/bento+json\" id=\"bento-doc\">");
        assert_eq!(CLOSE, concat!("</scr", "ipt>"));
        assert_eq!(spellings().len(), 10);
    }
}
