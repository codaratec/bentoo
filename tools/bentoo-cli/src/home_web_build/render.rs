// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::{
    compiler::{Bundle, Compiler},
    inputs::{hash, invalid, Snapshot},
    policy,
};
use crate::{browser::Page, release_artifacts::payload_json};
use base64::{engine::general_purpose::STANDARD, Engine};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io};
pub struct Rendered {
    pub files: BTreeMap<String, Vec<u8>>,
    pub info: Value,
    pub bundles: Vec<Bundle>,
}
fn s<'a>(model: &'a Value, key: &str) -> io::Result<&'a str> {
    model[key]
        .as_str()
        .ok_or_else(|| invalid(format!("home policy missing {key}")))
}
fn b(model: &Value, key: &str) -> io::Result<bool> {
    model[key]
        .as_bool()
        .ok_or_else(|| invalid(format!("home policy missing {key}")))
}
fn sha(text: &str) -> String {
    format!(
        "'sha256-{}'",
        STANDARD.encode(Sha256::digest(text.as_bytes()))
    )
}
fn replace(source: &str, from: &str, to: &str) -> String {
    source.replacen(from, to, 1)
}
fn common() -> Vec<(String, String)> {
    vec![
        ("X-Content-Type-Options".into(), "nosniff".into()),
        ("Referrer-Policy".into(), "no-referrer".into()),
        ("Cache-Control".into(), "no-cache".into()),
    ]
}
fn policy_headers(policy: &str) -> Vec<(String, String)> {
    let mut v = vec![("Content-Security-Policy".into(), policy.into())];
    v.extend(common());
    v
}
fn headers(rules: &[(String, Vec<(String, String)>)]) -> String {
    let mut out = String::new();
    for (path, values) in rules {
        out.push_str(path);
        out.push('\n');
        for (k, v) in values {
            out.push_str(&format!("  {k}: {v}\n"));
        }
    }
    out
}
/// Use the actual pinned gate-1 tokenizer and the complete original oneScript
/// wrapper. It is an independent check of the emitted bytes, not a new parser.
fn gate(
    page: &mut Page,
    snapshot: &Snapshot,
    verifier: &str,
    html: &str,
    js: &str,
    what: &str,
) -> io::Result<()> {
    let original = snapshot.source("home/web/build.mjs")?.replace("\r\n", "\n");
    let from = original
        .find("const oneScript =")
        .ok_or_else(|| invalid("home gate wrapper missing"))?;
    let to = original
        .find("\noneScript(libHtml")
        .ok_or_else(|| invalid("home gate call boundary missing"))?;
    let source=format!("const denied=[],send=__homeSend;try{{const {{scanBlocks,markupProblems,startTags}}=await import(URL.createObjectURL(new Blob([{}],{{type:'text/javascript'}})));const die=m=>{{throw Error(m)}};{};oneScript({},{},{});send({{ok:true,denied}})}}catch(e){{send({{ok:false,denied,error:String(e.message??e)}})}}",json!(verifier),&original[from..to],json!(html),json!(js),json!(what));
    let result = policy::execute(page, &source)?;
    if result["ok"] != true {
        return Err(invalid(format!(
            "home emitted markup refused: {}",
            result["error"]
        )));
    }
    Ok(())
}
/// Match JSON.stringify(value,null,2), including JavaScript finite number
/// spelling and integer property enumeration, by pretty-printing its compact
/// payload while leaving every quoted token and number byte unchanged.
pub fn pretty(value: &Value) -> io::Result<String> {
    let compact = payload_json(value)?;
    let bytes = compact.as_bytes();
    let mut out = String::new();
    let (mut quoted, mut escape, mut level) = (false, false, 0usize);
    for (i, &c) in bytes.iter().enumerate() {
        if quoted {
            out.push(c as char);
            if escape {
                escape = false
            } else if c == b'\\' {
                escape = true
            } else if c == b'"' {
                quoted = false
            }
            continue;
        }
        match c {
            b'"' => {
                quoted = true;
                out.push('"')
            }
            b'{' | b'[' => {
                out.push(c as char);
                level += 1;
                if bytes.get(i + 1) != Some(&if c == b'{' { b'}' } else { b']' }) {
                    out.push('\n');
                    out.push_str(&"  ".repeat(level));
                }
            }
            b'}' | b']' => {
                level -= 1;
                if bytes.get(i.wrapping_sub(1)) != Some(&if c == b'}' { b'{' } else { b'[' }) {
                    out.push('\n');
                    out.push_str(&"  ".repeat(level));
                }
                out.push(c as char)
            }
            b',' => {
                out.push_str(",\n");
                out.push_str(&"  ".repeat(level));
            }
            b':' => out.push_str(": "),
            _ => out.push(c as char),
        }
    }
    // Byte-oriented punctuation must retain UTF-8 verbatim inside strings.
    let mut raw = Vec::with_capacity(out.len());
    for c in out.chars() {
        if (c as u32) <= 255 {
            raw.push(c as u8)
        } else {
            return Err(invalid("invalid pretty JSON byte transition"));
        }
    }
    String::from_utf8(raw).map_err(invalid)
}
pub fn render(
    snapshot: &Snapshot,
    model: &Value,
    history_paths: &[String],
    compiler: &mut Compiler,
    page: &mut Page,
    verifier: &str,
    brand: bool,
) -> io::Result<Rendered> {
    let library = s(model, "libraryOrigin")?;
    let frame = s(model, "frameOrigin")?;
    let release = s(model, "releaseBase")?;
    let identity = b(model, "identity")?;
    let live = b(model, "live")?;
    let defines = json!({"__LIBRARY_ORIGIN__":library,"__FRAME_URL__":format!("{frame}/frame.html"),"__RELEASE_BASE__":release,"__SIGNED_BASE__":"https://bento.page/releases/","__SAVE_CAP__":model["saveCap"],"__IDENTITY_PORT__":model["identityPort"]});
    let mut lib_def = defines.clone();
    lib_def["__RELEASE_KEY__"] = model["key"].clone();
    lib_def["__HISTORIES__"] = model["historyTexts"].clone();
    if identity {
        lib_def["__DIRECTORY_KEYS__"] = model["directoryKeys"].clone();
    }
    let entry = if b(model, "identityPort")? {
        "main-identity-port.ts"
    } else if identity {
        "main-identity.ts"
    } else {
        "library.ts"
    };
    let lib = compiler.bundle(&format!("home/web/src/{entry}"), &lib_def, false)?;
    let mut frame_def = defines.clone();
    frame_def["__HOST_RELAY__"] = if live {
        model["syncOrigins"]["ws"].clone()
    } else {
        Value::Null
    };
    let frame_js = compiler.bundle("home/web/src/frame.ts", &frame_def, false)?;
    let mut lib_html = snapshot.template("home/web/library.html")?;
    let frag = if identity {
        snapshot.template("home/web/identity.html")?
    } else {
        String::new()
    };
    let style_re = Regex::new(r"<style>([\s\S]*?)</style>").map_err(invalid)?;
    let css = style_re
        .captures(&frag)
        .map(|m| m[1].to_string())
        .unwrap_or_default();
    let fragment_re = Regex::new(r"<style>[\s\S]*?</style>\n?").map_err(invalid)?;
    lib_html = replace(
        &lib_html,
        "<!--IDENTITY-->\n",
        &fragment_re.replace(&frag, ""),
    );
    lib_html = replace(
        &lib_html,
        concat!("</sty", "le>"),
        &format!(
            "{}{}",
            css.strip_prefix('\n').unwrap_or(&css),
            concat!("</sty", "le>")
        ),
    );
    let style = style_re
        .captures(&lib_html)
        .ok_or_else(|| invalid("library.html has no <style>"))?[1]
        .to_string();
    // DIRECTORY_ORIGIN is extracted from the approved authority, rather than
    // silently inventing a second independently maintained origin.
    let origin_source = snapshot.source("scripts/lib/id-origins.mjs")?;
    let directory_re = Regex::new(r"export const DIRECTORY_ORIGIN = '([^']+)'").map_err(invalid)?;
    let directory = directory_re
        .captures(&origin_source)
        .ok_or_else(|| invalid("directory origin authority changed"))?[1]
        .to_string();
    let library_policy = [
        "default-src 'none'".into(),
        format!("script-src {}", sha(&lib.javascript)),
        format!("style-src {}", sha(&style)),
        "img-src data:".into(),
        format!(
            "connect-src {release}{}",
            if identity {
                format!(" {directory}")
            } else {
                String::new()
            }
        ),
        format!("frame-src {frame}"),
        "object-src 'none'".into(),
        "base-uri 'none'".into(),
        "form-action 'none'".into(),
        format!("worker-src {library}/sw.js"),
        format!("manifest-src {library}/manifest.webmanifest"),
        "require-trusted-types-for 'script'".into(),
        "trusted-types bento-sw".into(),
    ]
    .join("; ");
    lib_html = replace(
        &lib_html,
        "<!--LIBRARY_CSP-->",
        &format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{library_policy}\">"),
    );
    lib_html = replace(
        &lib_html,
        "<!--LIBRARY_SCRIPT-->",
        &format!("<script>{}{}", lib.javascript, concat!("</scr", "ipt>")),
    );
    gate(
        page,
        snapshot,
        verifier,
        &lib_html,
        &lib.javascript,
        "library page",
    )?;
    let frame_html = replace(
        &snapshot.template("home/web/frame.html")?,
        "<!--FRAME_SCRIPT-->",
        &format!(
            "<script>{}{}",
            frame_js.javascript,
            concat!("</scr", "ipt>")
        ),
    );
    gate(
        page,
        snapshot,
        verifier,
        &frame_html,
        &frame_js.javascript,
        "frame page",
    )?;
    let frame_policy = [
        "sandbox allow-scripts allow-popups allow-modals".into(),
        "default-src 'none'".into(),
        format!(
            "script-src {} blob: 'wasm-unsafe-eval'",
            sha(&frame_js.javascript)
        ),
        "style-src 'unsafe-inline'".into(),
        "img-src data: blob: https:".into(),
        "media-src data: blob: https:".into(),
        "font-src data: blob:".into(),
        format!(
            "connect-src {release}{}",
            if live {
                format!(
                    " {} {}",
                    s(&model["syncOrigins"], "ws")?,
                    s(&model["syncOrigins"], "http")?
                )
            } else {
                String::new()
            }
        ),
        "frame-src https:".into(),
        "object-src 'none'".into(),
        "base-uri 'none'".into(),
        "form-action 'none'".into(),
        "worker-src 'none'".into(),
        "manifest-src 'none'".into(),
        format!("frame-ancestors {library}"),
    ]
    .join("; ");
    let mut files = BTreeMap::new();
    files.insert("library/index.html".into(), lib_html.as_bytes().to_vec());
    for (to, from) in [
        ("manifest.webmanifest", "manifest.webmanifest"),
        ("icon-192.png", "icons/icon-192.png"),
        ("icon-512.png", "icons/icon-512.png"),
    ] {
        files.insert(
            format!("library/{to}"),
            snapshot.files[&format!("home/web/{from}")].clone(),
        );
    }
    let precache = Value::Array(
        [
            ("/", "index.html"),
            ("/manifest.webmanifest", "manifest.webmanifest"),
            ("/icon-192.png", "icon-192.png"),
            ("/icon-512.png", "icon-512.png"),
        ]
        .into_iter()
        .map(|(path, file)| json!({"path":path,"sha256":hash(&files[&format!("library/{file}")])}))
        .collect(),
    );
    let cache = format!(
        "bento-home-{}",
        hash(
            precache
                .as_array()
                .unwrap()
                .iter()
                .map(|v| format!(
                    "{} {}\n",
                    v["path"].as_str().unwrap(),
                    v["sha256"].as_str().unwrap()
                ))
                .collect::<String>()
        )
    );
    let mut sw_def = defines;
    sw_def["__CACHE__"] = json!(cache);
    sw_def["__PRECACHE__"] = precache.clone();
    let sw = compiler.bundle("home/web/src/sw.ts", &sw_def, false)?;
    files.insert(
        "library/sw.js".into(),
        format!("{}\n", sw.javascript).into_bytes(),
    );
    let not_found_policy = "default-src 'none'; base-uri 'none'; form-action 'none'";
    let name = if brand { "bentoo/home" } else { "bento/home" };
    let not_found=format!("<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"{not_found_policy}\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Not found · {name}</title>\n<h1>Not found</h1>\n<p>There is no page at this address.</p>\n<p><a href=\"/\">Open {name}</a></p>\n");
    files.insert("library/404.html".into(), not_found.into_bytes());
    let mut lib_headers = vec![
        (
            "Content-Security-Policy".into(),
            format!("{library_policy}; frame-ancestors 'none'"),
        ),
        (
            "Cross-Origin-Opener-Policy".into(),
            "same-origin-allow-popups".into(),
        ),
        ("Origin-Agent-Cluster".into(), "?1".into()),
    ];
    lib_headers.extend(common());
    let mut rules = vec![
        ("/".into(), lib_headers.clone()),
        ("/index.html".into(), lib_headers),
        (
            "/sw.js".into(),
            policy_headers("default-src 'none'; connect-src 'self'"),
        ),
    ];
    for path in ["/manifest.webmanifest", "/icon-192.png", "/icon-512.png"] {
        rules.push((path.into(), common()));
    }
    rules.push((
        "/404.html".into(),
        policy_headers(&format!("{not_found_policy}; frame-ancestors 'none'")),
    ));
    files.insert("library/_headers".into(),format!("# bento/home library: every path it serves. Generated by home/web/build.mjs.\n# Unknown paths: serve 404.html with status 404 (never index.html).\n{}",headers(&rules)).into_bytes());
    files.insert("frame/frame.html".into(), frame_html.as_bytes().to_vec());
    let fh = policy_headers(&frame_policy);
    files.insert("frame/_headers".into(),format!("# bento/home frame site: ONE static path. Generated by home/web/build.mjs.\n# Serve nothing else on this site, and never a service worker. /frame is listed\n# too: a host that serves frame.html without its extension must still send these.\n{}",headers(&[("/frame.html".into(),fh.clone()),("/frame".into(),fh)])).into_bytes());
    let history_bytes = model["historyTexts"]
        .as_array()
        .ok_or_else(|| invalid("missing verified history texts"))?
        .iter()
        .map(|v| payload_json(v).map(|s| s.len()))
        .collect::<io::Result<Vec<_>>>()?
        .iter()
        .sum::<usize>();
    let mut info = json!({"libraryOrigin":library,"frameOrigin":frame,"releaseBase":release,"dev":model["dev"],"testKey":model["testKey"],"saveCap":model["saveCap"],"mutant":null,"identity":identity,"identityPort":model["identityPort"]});
    if identity {
        info["directoryKeySource"] = model["directoryKeySource"].clone();
        info["directoryKids"] = json!(model["directoryKeys"]
            .as_object()
            .ok_or_else(|| invalid("missing verified directory pins"))?
            .keys()
            .collect::<Vec<_>>());
    }
    for (k, v) in [
        ("live", json!(live)),
        (
            "syncOrigin",
            if live {
                model["syncOrigins"]["ws"].clone()
            } else {
                Value::Null
            },
        ),
        ("histories", json!(history_paths)),
        (
            "bytes",
            json!({"library":lib_html.len(),"libraryWithoutHistories":lib_html.len().checked_sub(history_bytes).ok_or_else(||invalid("home history byte accounting underflow"))?,"frame":frame_html.len(),"sw":sw.javascript.len()}),
        ),
        ("libraryPolicy", json!(library_policy)),
        ("framePolicy", json!(frame_policy)),
        (
            "offline",
            json!({"build":hash(&lib.javascript),"cache":cache,"precache":precache}),
        ),
        ("serviceWorkers", json!(["/sw.js"])),
    ] {
        info[k] = v;
    }
    files.insert(
        "build.json".into(),
        format!("{}\n", pretty(&info)?).into_bytes(),
    );
    Ok(Rendered {
        files,
        info,
        bundles: vec![lib, frame_js, sw],
    })
}
