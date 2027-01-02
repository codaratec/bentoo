// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Independent adversarial probes of the frozen text updater/save contract.
//! Escaping is restated here deliberately, never imported from the writer.
use super::{error, scan, BTreeMap, BTreeSet, CLOSE, DOC_OPEN};
use regex::Regex;

const SEAL: &str = "__bentoTestSeal";
fn escaped(value: &serde_json::Value) -> String {
    value.to_string().replace('<', "\\u003c")
}
fn extracted(html: &str) -> Result<&str, String> {
    let start = html
        .find(DOC_OPEN)
        .ok_or_else(|| error("frozen updater cannot find its document opening"))?;
    let end = html[start + DOC_OPEN.len()..]
        .find(CLOSE)
        .ok_or_else(|| error("frozen updater cannot find its document closing"))?
        + start
        + DOC_OPEN.len()
        + CLOSE.len();
    Ok(&html[start..end])
}
fn splice(html: &str) -> Result<String, String> {
    let block = extracted(html)?;
    let start = html.find(DOC_OPEN).unwrap();
    let fake = escaped(&serde_json::json!({"format":"bento/slides","probe":"<tag> & </close>"}));
    let out = format!(
        "{}{DOC_OPEN}\n{fake}\n{CLOSE}{}",
        &html[..start],
        &html[start + block.len()..]
    );
    if !out.contains(&fake) {
        return Err(error("frozen document replacement failed"));
    }
    balance(&out)?;
    Ok(out)
}
fn balance(html: &str) -> Result<(), String> {
    let opens = Regex::new(r"<script[\s>]").unwrap().find_iter(html).count();
    let closes = html.matches(CLOSE).count();
    if opens != closes {
        return Err(error(
            "literal script tag balance violates the frozen updater contract",
        ));
    }
    Ok(())
}
fn data(html: &str) -> Result<(), String> {
    let parsed = scan(html)?;
    let mut ids = BTreeSet::new();
    let mut docs = 0;
    for s in parsed
        .elements
        .iter()
        .filter(|s| s.name == "script" && s.attr("type").starts_with("application/bento+"))
    {
        if s.attr("id") == "bento-doc" {
            docs += 1
        }
        if !s.attr("id").is_empty() && !ids.insert(s.attr("id")) {
            return Err(error("duplicate plaintext block id"));
        }
        if s.body(html).contains('<') {
            return Err(error("unescaped less-than in plaintext block"));
        }
        if !s.body(html).trim().is_empty() {
            serde_json::from_str::<serde_json::Value>(s.body(html))
                .map_err(|_| error("plaintext block is not JSON"))?;
        }
    }
    if docs != 1 {
        return Err(error("expected exactly one plaintext document"));
    }
    Ok(())
}
fn basic(html: &str) -> Result<String, String> {
    extracted(html)?;
    balance(html)?;
    data(html)?;
    splice(html)
}
fn before_head_end(html: &str, block: &str) -> Result<String, String> {
    if !html.contains("</head>") {
        return Err(error("missing head insertion point"));
    }
    Ok(html.replacen("</head>", &format!("{block}\n</head>"), 1))
}
fn attribute(value: &str) -> String {
    value.replace('&', "&amp;").replace('"', "&quot;")
}
fn pack_probes(html: &str) -> Result<(), String> {
    let real = extracted(html)?;
    let pack = serde_json::json!({"app":"slides","version":"9.9.9","lang":"zz-Adv&\"ersarial","label":"한국어 · 日本語 · Ελληνικά · «Z» 🎌","strings":{
    "Save":CLOSE,"Open":format!("{DOC_OPEN}{{\"format\":\"bento/slides\",\"hijacked\":true}}{CLOSE}"),"Close":"</SCRIPT\t> </script/ <script> <!-- --> <![CDATA[","Quotes":"\"'`\\ & &amp; &quot; \u{0000}\u{001f}","Separators":"a\u{2028}b\u{2029}c","RTL":"مرحبا — שלום"}});
    let id = attribute(&format!("bento-lang-{}", pack["lang"].as_str().unwrap()));
    let wrap = |body: &str| {
        format!("<script type=\"application/bento+lang\" id=\"{id}\" data-lang=\"{}\">\n{body}\n{CLOSE}",attribute(pack["lang"].as_str().unwrap()))
    };
    let block = wrap(&escaped(&pack));
    let raw = wrap(&pack.to_string());
    for candidate in [
        before_head_end(html, &block)?,
        html.replacen(DOC_OPEN, &format!("{block}\n{DOC_OPEN}"), 1),
    ] {
        let spliced = basic(&candidate)?;
        if extracted(&candidate)? != real || !spliced.contains(&block) {
            return Err(error(
                "language pack hijacked or did not survive the frozen splice",
            ));
        }
        let parsed = scan(&candidate)?;
        let got = parsed
            .elements
            .iter()
            .find(|s| s.attr("id") == id)
            .ok_or_else(|| error("adversarial pack id was not preserved"))?;
        if got.body(&candidate).trim() != escaped(&pack)
            || serde_json::from_str::<serde_json::Value>(got.body(&candidate))
                .map_err(|_| error("adversarial pack is not JSON"))?
                != pack
        {
            return Err(error("language pack round-trip changed its data"));
        }
        data(&spliced)?;
    }
    for bad in [
        before_head_end(html, &raw)?,
        html.replacen(DOC_OPEN, &format!("{raw}\n{DOC_OPEN}"), 1),
    ] {
        if basic(&bad).is_ok() && extracted(&bad).ok() == Some(real) {
            return Err(error("unescaped language-pack negative control passed"));
        }
    }
    Ok(())
}
fn preview_probes(html: &str) -> Result<(), String> {
    let real = extracted(html)?;
    let safe=format!("<div data-bento-preview=\"1\"><div style=\"position:fixed;left:0;top:0;background:#0D1B2E\"><div>&lt;/script&gt; &lt;script&gt;alert(1)&lt;/script&gt; &lt;script type=\"application/bento+json\" id=\"bento-doc\"&gt;{{\"hijacked\":true}}&lt;/script&gt; &lt;/noscript&gt; &lt;!-- --&gt; &lt;![CDATA[ &amp; &quot; ' ` \\ مرحبا שלום 🎌 a\u{2028}b\u{2029}c</div></div></div><script data-bento-preview=\"1\">/* remover */{CLOSE}");
    let unsafe_=format!("<div data-bento-preview=\"1\"><div>{CLOSE} {DOC_OPEN}{{\"hijacked\":true}}{CLOSE}</div></div>");
    let insert = |preview: &str| -> Result<String, String> {
        if html.contains("<div id=\"bento-splash\"") && html.contains("<div id=\"app\">") {
            Ok(html.replacen(
                "<div id=\"app\">",
                &format!("{preview}\n<div id=\"app\">"),
                1,
            ))
        } else if html.contains("</body>") {
            Ok(html.replacen("</body>", &format!("{preview}\n</body>"), 1))
        } else {
            Err(error("missing preview insertion point"))
        }
    };
    let candidate = insert(&safe)?;
    let spliced = basic(&candidate)?;
    if extracted(&candidate)? != real || !spliced.contains(&safe) {
        return Err(error(
            "preview hijacked or did not survive the frozen splice",
        ));
    }
    data(&spliced)?;
    if basic(&insert(&unsafe_)?).is_ok() {
        return Err(error("unsafe-preview negative control passed"));
    }
    Ok(())
}
fn compressed_only(html: &str, payloads: &BTreeMap<&str, String>) -> Result<(), String> {
    let parsed = scan(html)?;
    for value in payloads.values() {
        for s in &parsed.elements {
            if (s.name == "style"
                || s.name == "script" && !super::carriers::TYPES.contains(&s.attr("type")))
                && s.body(html).contains(value)
            {
                return Err(error("compressed runtime also occurs as plaintext"));
            }
        }
    }
    Ok(())
}
pub(super) fn check_mode(
    html: &str,
    payloads: &BTreeMap<&str, String>,
    sealtest: bool,
) -> Result<(), String> {
    let carries_seal = html.contains(SEAL) || payloads.values().any(|s| s.contains(SEAL));
    if sealtest && !carries_seal {
        return Err(error("sealed-test build is missing the key handoff"));
    }
    if !sealtest && carries_seal {
        return Err(error("sealed-test key handoff in release shell"));
    }
    let parsed = scan(html)?;
    let doc = parsed
        .elements
        .iter()
        .find(|s| s.attr("id") == "bento-doc")
        .ok_or_else(|| error("document missing"))?;
    if extracted(html)? != &html[doc.span()] {
        return Err(error("frozen document extraction was hijacked"));
    }
    basic(html)?;
    pack_probes(html)?;
    preview_probes(html)?;
    compressed_only(html, payloads)?;
    if let Some(css) = payloads.get("bento-rt-css") {
        let bad = before_head_end(html, &format!("<style>{css}</style>"))?;
        if compressed_only(&bad, payloads).is_ok() {
            return Err(error("plaintext-runtime negative control passed"));
        }
    }
    Ok(())
}
