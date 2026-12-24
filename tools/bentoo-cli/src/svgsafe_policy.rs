// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the kernel SVG-sanitizer policy rig.
//! The pinned `kernel/src/svgsafe.ts` source is erased with the native SWC
//! stripper and injected into a bare Chrome document; no Node or esbuild runs.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, path::Path};

const SOURCE: &str = "scripts/test-svgsafe-policy-browser.mjs";
const ORACLE: &str = "kernel/src/svgsafe.ts";
const PIN: &str = "23220d219d07d91ff210d58c63160bae8336a5289c48d9bb551eea31d3e51c22";
const ORACLE_PIN: &str = "b2211b3f1e1aa175611c44f1d01ec27f6cf4a252f9979af6acab5a8c87d0470f";
const SCOPED: &str = "identity";
const S: &str = "script";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}

fn approve(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(
            "svgsafe policy original source changed; review its complete body before updating the pin",
        ));
    }
    let oracle = fs::read_to_string(root.join(ORACLE))?;
    if pin(&oracle) != ORACLE_PIN {
        return Err(invalid(
            "kernel/src/svgsafe.ts changed; review its complete body before updating the pin",
        ));
    }
    let erased = crate::webext_id::strip::erase(&oracle, ORACLE)?;
    let cleaned = erased
        .lines()
        .map(|line| line.replacen("export ", "", 1))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(cleaned)
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn beyond(base: &[Value], tight: &[Value]) -> Vec<String> {
    let mut left: BTreeMap<&str, usize> = BTreeMap::new();
    for value in base {
        if let Some(key) = value.as_str() {
            *left.entry(key).or_default() += 1;
        }
    }
    tight
        .iter()
        .filter_map(Value::as_str)
        .filter(|key| match left.get_mut(key) {
            Some(count) if *count > 0 => {
                *count -= 1;
                false
            }
            _ => true,
        })
        .map(String::from)
        .collect()
}

fn values(page: &mut crate::browser::Page, expression: &str) -> io::Result<Vec<Value>> {
    let value = page.evaluate(expression)?;
    Ok(value.as_array().cloned().unwrap_or_default())
}

fn run_policy(
    page: &mut crate::browser::Page,
    markup: &str,
    option: &Value,
) -> io::Result<Vec<Value>> {
    values(
        page,
        &format!("window.__run({}, {})", json!(markup), json!(option)),
    )
}

fn options() -> Vec<(String, Value)> {
    vec![
        ("scopeStyle: null".into(), json!({"scopeStyle": null})),
        (
            "refuseTags: [a]".into(),
            json!({"scopeStyle": SCOPED, "refuseTags": ["a"]}),
        ),
        (
            "refuseAttrs: [cursor, title]".into(),
            json!({"scopeStyle": SCOPED, "refuseAttrs": ["cursor", "title"]}),
        ),
        (
            "dataAttrs: false".into(),
            json!({"scopeStyle": SCOPED, "dataAttrs": false}),
        ),
        (
            "remoteHref: false".into(),
            json!({"scopeStyle": SCOPED, "remoteHref": false}),
        ),
        (
            "strictValues: true".into(),
            json!({"scopeStyle": SCOPED, "strictValues": true}),
        ),
    ]
}

fn bites() -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            "scopeStyle: null".into(),
            "<svg><style>rect{fill:red}</style><rect width=\"5\" height=\"5\" style=\"fill:red\"/></svg>".to_string(),
        ),
        (
            "refuseTags: [a]".into(),
            "<svg><a href=\"#x\"><circle r=\"5\"/></a></svg>".into(),
        ),
        (
            "refuseAttrs: [cursor, title]".into(),
            "<svg><rect width=\"5\" height=\"5\" cursor=\"pointer\" title=\"t\"/></svg>".into(),
        ),
        (
            "dataAttrs: false".into(),
            "<svg><rect width=\"5\" height=\"5\" data-part=\"bar\"/></svg>".into(),
        ),
        (
            "remoteHref: false".into(),
            "<svg><image href=\"https://example.test/x.png\" width=\"5\" height=\"5\"/><image href=\"data:image/svg+xml;base64,PHN2Zy8+\" width=\"5\" height=\"5\"/></svg>".into(),
        ),
        (
            "strictValues: true".into(),
            "<svg><rect width=\"5\" height=\"5\" fill=\"url(data:image/png;base64,iVBORw0KGgo=)\" font-family=\"A\\42 C\"/></svg>".into(),
        ),
    ])
}

fn inputs() -> Vec<String> {
    vec![
        bites()["scopeStyle: null"].clone(),
        bites()["refuseTags: [a]"].clone(),
        bites()["refuseAttrs: [cursor, title]"].clone(),
        bites()["dataAttrs: false"].clone(),
        bites()["remoteHref: false"].clone(),
        bites()["strictValues: true"].clone(),
        "<svg viewBox=\"0 0 10 10\"><defs><linearGradient id=\"g\"><stop offset=\"0\" stop-color=\"#f00\"/></linearGradient></defs><rect width=\"10\" height=\"10\" fill=\"url(#g)\"/></svg>".into(),
        "<svg viewBox=\"0 0 10 10\"><symbol id=\"s\"><circle r=\"2\"/></symbol><use href=\"#s\"/><use href=\"https://example.test/s.svg#a\"/></svg>".into(),
        "<svg><circle r=\"5\"><animate attributeName=\"r\" from=\"2\" to=\"4\" dur=\"1s\"/><set attributeName=\"onclick\" to=\"x\"/></circle></svg>".into(),
        "<svg><a href=\"https://example.test\"><text>x</text></a><a href=\"javascript:alert(1)\"><text>y</text></a></svg>".into(),
        format!(
            "<svg><{S}>x()</{S}><foreignObject><img src=x onerror=x()></foreignObject><circle/onmouseover=\"x()\" r=\"1\"/></svg>"
        ),
        "<svg><style>@import \"https://example.test/x.css\"; rect{fill:url(https://example.test/p)}</style></svg>".into(),
        "<svg><rect width=\"5\" height=\"5\" data-el-id=\"x\" data-foo=\"y\" aria-label=\"f(x)\" tabindex=\"0\" style=\"fill:url(#g)\"/></svg>".into(),
        "<svg><feImage href=\"https://example.test/x.png\"/><image href=\"data:image/png;base64,iVBORw0KGgo=\"/></svg>".into(),
    ]
}

pub fn handles(command: &str) -> bool {
    command == "test-svgsafe-policy-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let erased = approve(root)?;
    let browser = crate::browser::Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    let harness = format!(
        r#"(()=>{{
{erased}
window.__run=(markup,policy)=>{{
  const p=Object.assign({{}},policy);
  p.scopeStyle=p.scopeStyle===null?null:(css=>css);
  const doc=new DOMParser().parseFromString(markup,'text/html');
  try{{cleanSvgChildren(doc.body,p)}}catch(e){{return ['THREW: '+e]}}
  const kept=[];
  const walk=(n,path)=>Array.from(n.children).forEach((c)=>{{
    const q=path+'/'+c.localName;
    kept.push(q);
    for(const a of Array.from(c.attributes)) kept.push(q+'@'+a.name.toLowerCase()+'='+a.value);
    walk(c,q);
  }});
  walk(doc.body,'');
  return kept;
}};
window.__sheetOf=(markup)=>{{
  const doc=new DOMParser().parseFromString(markup,'text/html');
  cleanSvgChildren(doc.body,{{scopeStyle:(css)=>css}});
  return doc.body.querySelector('style')?.textContent??null;
}};
return true;
}})()"#
    );
    page.evaluate(&harness)?;

    let options = options();
    let bites = bites();
    let default = json!({"scopeStyle": SCOPED});
    let mut results = vec![];

    println!("each option removes something the default keeps");
    for (name, option) in &options {
        let bite = &bites[name];
        let base = run_policy(&mut page, bite, &default)?;
        let tight = run_policy(&mut page, bite, option)?;
        let extra = beyond(&base, &tight);
        check(
            &mut results,
            tight.len() < base.len() && extra.is_empty(),
            format!(
                "{name}: {} kept item(s) fewer",
                base.len().saturating_sub(tight.len())
            ),
        );
    }

    println!("never looser: whatever an option keeps, the default kept too");
    let inputs = inputs();
    let mut all = serde_json::Map::new();
    for (_, option) in &options {
        if let Some(map) = option.as_object() {
            for (key, value) in map {
                all.insert(key.clone(), value.clone());
            }
        }
    }
    let mut cases = options.clone();
    cases.push(("all options at once".into(), Value::Object(all)));
    for (name, option) in &cases {
        let mut extra = vec![];
        for markup in &inputs {
            extra.extend(beyond(
                &run_policy(&mut page, markup, &default)?,
                &run_policy(&mut page, markup, option)?,
            ));
        }
        check(
            &mut results,
            extra.is_empty(),
            format!(
                "{name}, over {} inputs{}",
                inputs.len(),
                if extra.is_empty() {
                    String::new()
                } else {
                    format!(
                        " — kept beyond the default: {}",
                        extra[..extra.len().min(3)].join("; ")
                    )
                }
            ),
        );
    }

    println!("the style hook only scopes: the walk sanitizes every kept sheet itself (security)");
    let raw = "<svg><style>@import \"https://example.test/x.css\"; rect{fill:url(https://example.test/p)} @\\69mport \"https://example.test/y.css\";</style></svg>".to_string();
    let text = page
        .evaluate(&format!("window.__sheetOf({})", json!(raw)))?
        .as_str()
        .unwrap_or("")
        .to_string();
    let refused = text.matches("@bento-refused").count();
    check(
        &mut results,
        !text.is_empty()
            && !text.contains("@import")
            && !text.contains("@\\69")
            && refused == 2
            && !regex::Regex::new(r##"url\(\s*['"]?https"##)
                .unwrap()
                .is_match(&text)
            && text.contains("fill:none"),
        format!(
            "with css => css as the hook, the kept sheet is still sanitized: {}",
            serde_json::to_string(&text.chars().take(90).collect::<String>()).unwrap_or_default()
        ),
    );
    let no_hook = run_policy(
        &mut page,
        &bites["scopeStyle: null"],
        &json!({"scopeStyle": null}),
    )?;
    check(
        &mut results,
        !no_hook.iter().any(|k| {
            k.as_str()
                .is_some_and(|s| s.ends_with("/style") || s.contains("@style="))
        }),
        "scopeStyle: null drops <style> and style= alike",
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-svgsafe-policy-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
