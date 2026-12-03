// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native equivalents of slides/reveal-lite.ts and trimMoveableAbles.
use super::{invalid, json, rx};
use serde_json::Value;
use std::{collections::BTreeMap, fs, io, path::Path};

const KEEP: &[&str] = &[
    "BeforeRenderable",
    "Default",
    "Snappable",
    "Draggable",
    "Resizable",
    "Rotatable",
    "Groupable",
    "Clickable",
    "DragArea",
    "Renderable",
];
fn noop(names: &[&str]) -> String {
    names.iter().map(|n| format!("{n}(){{}} ")).collect()
}
fn stub(body: String) -> String {
    format!("export default class{{constructor(r){{this.Reveal=r}}{body}}}")
}
fn stubs() -> BTreeMap<&'static str, String> {
    BTreeMap::from([
        ("controllers/autoanimate.js", stub(noop(&["run", "reset"]))),
        ("controllers/scrollview.js", stub("isActive(){return false}".to_string() + noop(&["activate", "deactivate", "layout", "toggle", "next", "prev", "getSlideByIndices", "scrollToSlide"]).as_str())),
        ("controllers/printview.js", stub("isActive(){return false}".to_string() + noop(&["activate"]).as_str())),
        ("controllers/touch.js", stub(noop(&["bind", "unbind"]))),
        ("controllers/notes.js", stub("getSlideNotes(){return null}isSpeakerNotesWindow(){return false}".to_string() + noop(&["configure", "render", "update", "updateVisibility", "destroy"]).as_str())),
        ("controllers/location.js", stub(concat!(
            "getIndicesFromHash(s=window.location.hash,o={}){const b=s.replace(/^#\\/?/,\"\").split(\"/\");if(!/^[0-9]*$/.test(b[0]))return null;const k=o.oneBasedIndex?1:0;return{h:parseInt(b[0],10)-k||0,v:parseInt(b[1],10)-k||0}}",
            "readURL(){const R=this.Reveal,c=R.getIndices(),n=this.getIndicesFromHash();n?(n.h!==c.h||n.v!==c.v)&&R.slide(n.h,n.v):R.slide(c.h||0,c.v||0)}getHash(){return\"/\"}",
            "bind(){this.h=this.h||(()=>this.readURL());window.addEventListener(\"hashchange\",this.h)}unbind(){window.removeEventListener(\"hashchange\",this.h)}writeURL(){}"
        ).into())),
        ("controllers/backgrounds.js", stub("element=Object.assign(document.createElement(\"div\"),{className:\"backgrounds\",hidden:true});".to_string() + noop(&["render", "create", "sync", "update", "updateParallax", "destroy", "bubbleSlideContrastClassToElement"]).as_str())),
        ("controllers/fragments.js", stub("sort(){return[]}sync(){return[]}update(){return{shown:[],hidden:[]}}goto(){return false}next(){return false}prev(){return false}availableRoutes(){return{prev:false,next:false}}".to_string() + noop(&["configure", "sortAll"]).as_str())),
        ("controllers/plugins.js", stub("load(){return Promise.resolve()}hasPlugin(){return false}getRegisteredPlugins(){return{}}".to_string() + noop(&["destroy", "registerPlugin", "getPlugin"]).as_str())),
        ("controllers/overlay.js", stub(concat!(
            "isOpen(){return!!this.dom}getState(){return{}}destroy(){this.close()}close(){if(!this.dom)return false;this.dom.remove();this.dom=null;this.Reveal.dispatchEvent({type:\"closeoverlay\"});return true}",
            "toggleHelp(o){(typeof o==\"boolean\"?o:!this.dom)?this.showHelp():this.close()}showHelp(){const R=this.Reveal;if(!R.getConfig().help)return;this.close();",
            "const d=this.dom=document.createElement(\"div\");d.className=\"r-overlay r-overlay-help\";const k=R.keyboard,s=k.getShortcuts(),b=k.getBindings();let h=\"\";",
            "for(const i in s)h+=`<tr><td>${i}</td><td>${s[i]}</td></tr>`;for(const i in b)if(b[i].key&&b[i].description)h+=`<tr><td>${b[i].key}</td><td>${b[i].description}</td></tr>`;",
            "d.innerHTML=`<div class=\"r-overlay-viewport\"><header class=\"r-overlay-header\"><button class=\"r-overlay-button r-overlay-close\">Esc <span class=\"icon\"></span></button></header><div class=\"r-overlay-content\"><div class=\"r-overlay-help-content\"><p class=\"title\">Keyboard Shortcuts</p><table><th>KEY</th><th>ACTION</th>${h}</table></div></div></div>`;",
            "d.querySelector(\".r-overlay-close\").addEventListener(\"click\",e=>{this.close();e.preventDefault()});R.getRevealElement().appendChild(d);R.dispatchEvent({type:\"showhelp\"})}",
            "update(){}setState(){}previewIframe(){}previewImage(){}previewVideo(){}"
        ).into())),
        ("components/playback.js", "export default class{on(){}off(){}setPlaying(){}destroy(){}}".into()),
    ])
}
const DROP: &[&str] = &[
    r"\.fragment\b",
    r"\.r-(stretch|fit-text|stack|hstack|vstack)\b|\.stretch\b|\.items-|\.justify-",
    r"data-transition~?=(linear|default|convex|concave)\b|\.reveal\.(linear|default|convex|concave)\b",
    r"\.reveal(\.center)?\.(cube|page)\b",
    r"\.backgrounds\b|\.slide-background|has-parallax-background|has-(dark|light)-background|data-background-interactive",
    r"data-auto-animate",
    r"data-preview-|\.r-overlay-(preview|spinner|external|error|content-inner)\b|\.x-frame-error",
    r"\.playback\b",
    r"\.hljs",
    r"\.roll\b",
    r"\.zoomed\b",
    r"\.speaker-notes|\.show-notes",
    r"\.reveal-scroll\b|\.loading-scroll-mode",
    r"html\.reveal-print|\.print-pdf",
    r"html\.reveal-full-page",
    r"\.reveal\.center\b",
    r"\.reveal\.rtl\b",
];
fn split_top(
    source: &str,
    open: char,
    close: char,
    separator: Option<char>,
) -> io::Result<Vec<&str>> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (at, c) in source.char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if separator.is_none() && depth == 0 {
                out.push(&source[start..at + c.len_utf8()]);
                start = at + c.len_utf8();
            }
        } else if separator == Some(c) && depth == 0 {
            out.push(&source[start..at]);
            start = at + c.len_utf8();
        }
        if depth < 0 {
            return Err(invalid("reveal.css: unbalanced source delimiters"));
        }
    }
    if separator.is_some() {
        out.push(&source[start..]);
    } else if !source[start..].trim().is_empty() || depth != 0 {
        return Err(invalid("reveal.css: unbalanced braces"));
    }
    Ok(out)
}
fn trim_css(source: &str) -> io::Result<String> {
    // Match exactly the existing audited selector groups and first-match rules.
    let patterns: Vec<_> = DROP.iter().map(|s| rx(s)).collect();
    let mut hits = vec![false; patterns.len()];
    let mut print = false;
    fn trim(
        source: &str,
        patterns: &[regex::Regex],
        hits: &mut [bool],
        print: &mut bool,
    ) -> io::Result<String> {
        let clean = rx(r"/\*[\s\S]*?\*/").replace_all(source, "");
        let mut out = String::new();
        for rule in split_top(&clean, '{', '}', None)? {
            let at = rule
                .find('{')
                .ok_or_else(|| invalid("reveal.css: missing rule body"))?;
            let head = rule[..at].trim();
            let body = &rule[at + 1..rule.len() - 1];
            if head.starts_with('@') {
                if rx(r"^@media print\b").is_match(head) {
                    *print = true;
                    continue;
                }
                if !head.starts_with("@media") {
                    out.push_str(rule);
                    continue;
                }
                let inner = trim(body, patterns, hits, print)?;
                if !inner.is_empty() {
                    out.push_str(&format!("{head}{{{inner}}}"));
                }
                continue;
            }
            let mut keep = Vec::new();
            for selector in split_top(head, '(', ')', Some(','))? {
                if let Some(index) = patterns.iter().position(|p| p.is_match(selector)) {
                    hits[index] = true;
                } else {
                    keep.push(selector);
                }
            }
            if !keep.is_empty() {
                out.push_str(&format!("{}{{{body}}}", keep.join(",")));
            }
        }
        Ok(out)
    }
    let result = trim(source, &patterns, &mut hits, &mut print)?;
    if hits.iter().any(|hit| !hit) || !print {
        return Err(invalid(
            "reveal.js changed: audited CSS selectors no longer all match",
        ));
    }
    Ok(result)
}
pub(super) fn stage(modules: &Path) -> io::Result<()> {
    let reveal = modules.join("reveal.js");
    let package_path = reveal.join("package.json");
    let mut package = json(&package_path)?;
    if package["version"] != "5.2.1" {
        return Err(invalid("reveal.js is not the audited 5.2.1 source"));
    }
    for (name, code) in stubs() {
        let path = reveal.join("js").join(name);
        if !path.is_file() {
            return Err(invalid(format!("reveal.js changed: no js/{name}")));
        }
        fs::write(path, code)?;
    }
    package["module"] = "js/index.js".into();
    package["main"] = "js/index.js".into();
    fs::write(
        package_path,
        serde_json::to_vec(&package).map_err(|e| invalid(e.to_string()))?,
    )?;
    let path = reveal.join("js/controllers/slidecontent.js");
    let mut source = fs::read_to_string(&path)?;
    let iframe = "else if( backgroundIframe && options.excludeIframes !== true ) {";
    if source.matches(iframe).count() != 1 || source.matches("from 'fitty'").count() != 1 {
        return Err(invalid(
            "reveal.js changed: audited iframe/fitty edits no longer match exactly once",
        ));
    }
    source = source
        .replace(iframe, "else if( false ) {")
        .replace("from 'fitty'", "from '../__bentoo_fit_stub.js'");
    fs::write(path, source)?;
    fs::write(
        reveal.join("js/__bentoo_fit_stub.js"),
        "export default function(){}",
    )?;
    let css = reveal.join("dist/reveal.css");
    fs::write(&css, trim_css(&fs::read_to_string(&css)?)?)?;
    let path = modules.join("croact-moveable/dist/moveable.esm.js");
    let mut source = fs::read_to_string(&path)?;
    let list = rx(r"var MOVEABLE_ABLES =\s*\[[^\]]*\];");
    if list.find_iter(&source).count() != 1 {
        return Err(invalid(
            "moveable changed: cannot narrow MOVEABLE_ABLES exactly once",
        ));
    }
    for name in KEEP {
        if !rx(&format!(r"(?m)^var {name} = ")).is_match(&source) {
            return Err(invalid(format!(
                "moveable changed: missing audited able {name}"
            )));
        }
    }
    source = list
        .replace(
            &source,
            format!("var MOVEABLE_ABLES = /*#__PURE__*/ [{}];", KEEP.join(",")).as_str(),
        )
        .into_owned();
    source = rx(r"(?m)^var (\w+) = makeAble\(")
        .replace_all(&source, "var $1 = /*#__PURE__*/ makeAble(")
        .into_owned();
    fs::write(path, source)
}
pub(super) fn check_inputs(meta: &Value) -> io::Result<()> {
    let inputs = meta["inputs"]
        .as_object()
        .ok_or_else(|| invalid("no slides source graph"))?;
    for name in stubs().keys() {
        let suffix = format!("node_modules/reveal.js/js/{name}");
        if !inputs
            .keys()
            .any(|path| path.replace('\\', "/").ends_with(&suffix))
        {
            return Err(invalid(format!(
                "reveal.js changed: never imported audited stub {name}"
            )));
        }
    }
    if inputs.keys().any(|path| {
        path.replace('\\', "/")
            .contains("reveal.js/dist/reveal.esm")
    }) {
        return Err(invalid(
            "slides unexpectedly bundled the untrimmed Reveal distribution",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn security_stubs_omit_preview_and_iframe_builders() {
        let values = stubs();
        let overlay = &values["controllers/overlay.js"];
        assert!(overlay.contains("showHelp()") && overlay.contains("previewIframe(){}"));
        assert!(!overlay.contains("createElement(\"iframe\")"));
        assert!(values["controllers/location.js"].contains("hashchange"));
    }
    #[test]
    fn css_upgrade_refuses_incomplete_input() {
        assert!(trim_css(".reveal{color:red}").is_err());
    }
    #[test]
    fn controller_stubs_preserve_audited_method_contracts() {
        // The optimized build's audited controller API is authoritative. In
        // particular, Reveal binds plugins.getPlugin during construction,
        // before initialize() can dispatch ready. Omitting an otherwise inert
        // method breaks presenting even when the editor starts successfully.
        let audited = include_str!("../../../../slides/reveal-lite.ts");
        let audited = audited.split("/** bare imports").next().unwrap();
        let header = rx(r"(?m)^\s*'([^']+\.js)':");
        let sections: Vec<_> = header.captures_iter(audited).collect();
        let methods = rx(r#"\b([A-Za-z_$][A-Za-z0-9_$]*)\([^()'\"]*\)\{"#);
        let noops = rx(r"noop\(([^)]*)\)");
        let quoted = rx(r"'([A-Za-z_$][A-Za-z0-9_$]*)'");
        let values = stubs();
        assert_eq!(sections.len(), values.len());
        for (index, section) in sections.iter().enumerate() {
            let name = section.get(1).unwrap().as_str();
            let start = section.get(0).unwrap().end();
            let end = sections
                .get(index + 1)
                .map_or(audited.len(), |next| next.get(0).unwrap().start());
            let source = &audited[start..end];
            let mut expected: Vec<_> = methods
                .captures_iter(source)
                .map(|method| method[1].to_owned())
                .filter(|name| !["if", "for", "while"].contains(&name.as_str()))
                .collect();
            for group in noops.captures_iter(source) {
                expected.extend(
                    quoted
                        .captures_iter(group.get(1).unwrap().as_str())
                        .map(|method| method[1].to_owned()),
                );
            }
            for method in expected {
                assert!(
                    values[name].contains(&format!("{method}(")),
                    "{name} must retain the audited {method} method"
                );
            }
        }
    }
}
