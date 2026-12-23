// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged spaces fields-look rig.
//! Every visible field across all spaces panels, dialogs and the password gate
//! is measured in light, dark and OS-dark theme over Chrome DevTools Protocol.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-spaces-fields-browser.mjs";
const PIN: &str = "7ff306636622c109995bd7056b7ed0b1aabaef677a91e6cf46ccf508a7202902";
const SHELL: &str = "spaces/dist-single/Bento_Spaces.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.sp-mark')";
const MEASURE: &str = r#"((scope)=>{
  const probeAt=(parent)=>{
    const probe=document.createElement('span');
    probe.style.cssText='position:absolute;visibility:hidden';
    parent.appendChild(probe);
    const resolve=(v)=>{probe.style.color=`var(${v})`;return getComputedStyle(probe).color};
    const tok={line:resolve('--line'),field:resolve('--field'),ring:resolve('--accent-ink')};
    probe.remove();return tok
  };
  const words=(n)=>{const c=n.cloneNode(true);for(const x of c.querySelectorAll('input, select, textarea, output'))x.remove();return c.textContent.trim().replace(/\s+/g,' ')};
  const nameOf=(f)=>{
    const aria=f.getAttribute('aria-label');if(aria)return aria;
    if(f.labels?.length&&words(f.labels[0]))return words(f.labels[0]);
    const row=f.closest('.sp-insp-row')?.querySelector('.sp-insp-lbl');if(row)return row.textContent.trim();
    const lbl=f.closest('.sp-field')?.querySelector('.sp-field-lbl');if(lbl)return lbl.textContent.trim();
    if(f.placeholder)return `"${f.placeholder}"`;
    const near=f.closest('.sp-ab-field, .sp-dsg-row, .sp-row, label');
    if(near&&words(near))return words(near).slice(0,40);
    return ''
  };
  const rootTok=probeAt(document.body),out=[];
  for(const el of document.querySelectorAll('input, textarea, select')){
    const r=el.getBoundingClientRect(),s=getComputedStyle(el);
    if(!r.width||!r.height||s.visibility==='hidden')continue;
    const type=el.tagName==='INPUT'?el.type:el.tagName.toLowerCase();
    if(['checkbox','radio','range','file','hidden'].includes(type))continue;
    if(el.matches('.sp-doctitle'))continue;
    const sides=['Top','Right','Bottom','Left'];
    const cls=el.className&&`.${String(el.className).trim().split(/\s+/).join('.')}`;
    out.push({
      id:`${type}${cls||''} ${nameOf(el)}`.trim(),
      type,styles:sides.map(x=>s[`border${x}Style`]),widths:sides.map(x=>s[`border${x}Width`]),
      colors:sides.map(x=>s[`border${x}Color`]),bg:s.backgroundColor,radius:s.borderTopLeftRadius,
      h:+r.height.toFixed(1),tok:el.parentElement?probeAt(el.parentElement):rootTok,
      planted:el.hasAttribute('data-planted'),inScope:!scope||!!el.closest(scope)
    })
  }
  return {tok:rootTok,fields:out}
})"#;

struct Surface {
    name: &'static str,
    scope: &'static str,
    min: usize,
    must: Option<&'static str>,
    action: &'static str,
}

const SURFACES: &[Surface] = &[
    Surface {
        name: "page inspector",
        scope: ".sp-insp",
        min: 2,
        must: Some("Also known as"),
        action: "show-inspector",
    },
    Surface {
        name: "inspector: link block",
        scope: ".sp-insp",
        min: 5,
        must: None,
        action: "link-block",
    },
    Surface {
        name: "inspector: image block",
        scope: ".sp-insp",
        min: 2,
        must: None,
        action: "image-block",
    },
    Surface {
        name: "About",
        scope: "[role=dialog]",
        min: 2,
        must: None,
        action: "about",
    },
    Surface {
        name: "Customise (design panel)",
        scope: ".sp-dsg-panel",
        min: 20,
        must: None,
        action: "customise",
    },
    Surface {
        name: "Replace from JSON",
        scope: "[role=dialog]",
        min: 1,
        must: None,
        action: "save-as:Replace from JSON",
    },
    Surface {
        name: "Encrypt with password",
        scope: "[role=dialog]",
        min: 2,
        must: None,
        action: "save-as:Encrypt with password",
    },
    Surface {
        name: "Import Markdown",
        scope: "[role=dialog]",
        min: 1,
        must: None,
        action: "save-as:Import Markdown",
    },
    Surface {
        name: "Export page as a space",
        scope: "[role=dialog]",
        min: 1,
        must: None,
        action: "save-as:Export page as a space",
    },
    Surface {
        name: "Export page as slides",
        scope: "[role=dialog]",
        min: 1,
        must: None,
        action: "save-as:Export page as slides",
    },
    Surface {
        name: "Save as template",
        scope: "[role=dialog]",
        min: 1,
        must: None,
        action: "save-template",
    },
    Surface {
        name: "search",
        scope: "[role=dialog]",
        min: 1,
        must: None,
        action: "search",
    },
    Surface {
        name: "find & replace",
        scope: ".sp-findbar",
        min: 2,
        must: None,
        action: "find-replace",
    },
    Surface {
        name: "view: filter → Add condition",
        scope: ".sp-pop",
        min: 3,
        must: None,
        action: "add-condition",
    },
    Surface {
        name: "link card",
        scope: "[role=dialog]",
        min: 5,
        must: None,
        action: "add-image:Link card",
    },
    Surface {
        name: "page picker",
        scope: "[role=dialog]",
        min: 1,
        must: None,
        action: "add-image:Link to page",
    },
    Surface {
        name: "callout icon",
        scope: ".sp-tonerow",
        min: 1,
        must: None,
        action: "callout-icon",
    },
    Surface {
        name: "format bar link",
        scope: ".sp-fmt",
        min: 1,
        must: None,
        action: "format-link",
    },
    Surface {
        name: "comment reply",
        scope: ".sp-cm-pop",
        min: 1,
        must: None,
        action: "comment-reply",
    },
    Surface {
        name: "Share",
        scope: ".sp-share-name",
        min: 1,
        must: None,
        action: "share",
    },
    Surface {
        name: "designed space (Ledger): filter → Add condition",
        scope: ".sp-pop",
        min: 3,
        must: None,
        action: "ledger-condition",
    },
];
const RING_SELECTORS: &[&str] = &[
    "input[type=\"text\"]",
    "input[type=\"number\"]",
    "input[type=\"url\"]",
    "input[type=\"password\"]",
    "select",
    "textarea",
];

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<()> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "spaces fields original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("spaces packaged shell is missing; build it with bentoo build --app spaces")
    })?;
    let _ =
        reqwest::Url::from_file_path(&shell).map_err(|_| invalid("invalid packaged shell path"))?;
    Ok(())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn problems(f: &Value) -> Vec<String> {
    let tok = &f["tok"];
    let mut p = Vec::new();
    let styles = f["styles"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
        .unwrap_or_default();
    let widths = f["widths"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
        .unwrap_or_default();
    let colors = f["colors"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
        .unwrap_or_default();
    let line = tok["line"].as_str().unwrap_or("");
    let field = tok["field"].as_str().unwrap_or("");
    if styles.iter().any(|s| *s == "inset" || *s == "outset") {
        p.push(format!(
            "{} border (browser default)",
            styles.first().copied().unwrap_or("")
        ));
    } else if styles.iter().any(|s| *s != "solid") {
        p.push(format!("border {}", styles.join("/")));
    }
    if widths.iter().any(|w| *w != "1px") {
        p.push(format!("border {}", widths.join("/")));
    }
    if colors.iter().any(|c| *c != line) {
        p.push(format!(
            "border {} ≠ --line {line}",
            colors.first().copied().unwrap_or("")
        ));
    }
    if f["bg"].as_str().unwrap_or("") != field {
        p.push(format!(
            "fill {} ≠ --field {field}",
            f["bg"].as_str().unwrap_or("")
        ));
    }
    if f["radius"].as_str().unwrap_or("") != "6px" {
        p.push(format!("radius {}", f["radius"].as_str().unwrap_or("")));
    }
    if f["type"].as_str() != Some("textarea") && (f["h"].as_f64().unwrap_or(0.0) - 26.0).abs() > 0.5
    {
        p.push(format!("height {}", f["h"]));
    }
    p
}

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    button: &str,
    buttons: i32,
    clicks: i32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":0,"button":button,"buttons":buttons,
            "clickCount":clicks,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_expr(page: &mut Page, expression: &str, button: &str, clicks: i32) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e={};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();if(!r.width||!r.height)return null;return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        expression
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {expression}")));
    };
    mouse(page, "mouseMoved", x, y, "none", 0, 1)?;
    mouse(
        page,
        "mousePressed",
        x,
        y,
        button,
        if button == "right" { 2 } else { 1 },
        clicks,
    )?;
    mouse(page, "mouseReleased", x, y, button, 0, clicks)?;
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelector({})", json!(selector)),
        "left",
        1,
    )
}

fn click_text(page: &mut Page, text: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!("[...document.querySelectorAll('button, [role=menuitem], .dxs-item')].find(e=>e.getBoundingClientRect().width&&e.textContent.includes({}))", json!(text)),
        "left",
        1,
    )
}

fn key(page: &mut Page, name: &str, code: &str, number: u32, modifiers: i32) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,"windowsVirtualKeyCode":number,
            "nativeVirtualKeyCode":number,"modifiers":modifiers
        });
        if kind == "keyDown" {
            if name == "Enter" {
                params["text"] = json!("\r");
                params["unmodifiedText"] = json!("\r");
            } else if name.len() == 1 {
                params["text"] = json!(name);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    thread::sleep(Duration::from_millis(120));
    Ok(())
}

fn menu(page: &mut Page, trigger: &str, label: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!(
            "[...document.querySelectorAll({})].find(e=>e.getBoundingClientRect().width)",
            json!(trigger)
        ),
        "left",
        1,
    )?;
    click_expr(
        page,
        &format!("[...document.querySelectorAll('[role=menuitem], button')].find(e=>e.getBoundingClientRect().width&&e.textContent.includes({}))", json!(label)),
        "left",
        1,
    )
}

fn save_as(page: &mut Page, label: &str) -> io::Result<()> {
    menu(page, "button[aria-label^=\"Save as\"]", label)
}

fn open_page(page: &mut Page, title: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!(
            "[...document.querySelectorAll('.sp-treelink')].find(e=>e.textContent.includes({}))",
            json!(title)
        ),
        "left",
        1,
    )
}

fn show_inspector(page: &mut Page) -> io::Result<()> {
    let show = page.evaluate("(()=>{const b=[...document.querySelectorAll('button[aria-label^=\"Show properties\"]')].find(e=>e.getBoundingClientRect().width);if(!b)return false;b.click();return true})()")? == true;
    let _ = show;
    page.wait("(()=>{const e=document.querySelector('.sp-insp');return !!(e&&e.getBoundingClientRect().width)})()")
}

fn add_condition(page: &mut Page) -> io::Result<()> {
    open_page(page, "Tracker")?;
    click_selector(page, "[data-view-filter]")?;
    click_text(page, "Add condition")?;
    page.wait("(()=>{const e=document.querySelector('.sp-pop select');return !!(e&&e.getBoundingClientRect().width)})()")
}

fn fresh(browser: &Browser, url: &str, theme: &str) -> io::Result<Page> {
    let init = if theme == "os-dark" {
        "try{localStorage.removeItem('bento-theme')}catch{}".to_string()
    } else {
        format!(
            "try{{localStorage.setItem('bento-theme',{})}}catch{{}}",
            json!(theme)
        )
    };
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Emulation.setEmulatedMedia",
        json!({"features":[{"name":"prefers-color-scheme","value":if theme == "light" {"light"} else {"dark"}}]}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":init}),
    )?;
    page.set_accept_prompt("Field probe");
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    thread::sleep(Duration::from_millis(250));
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(
            &mut page,
            kind,
            10.0,
            10.0,
            if kind == "mouseMoved" { "none" } else { "left" },
            if kind == "mousePressed" { 1 } else { 0 },
            1,
        )?;
    }
    page.evaluate("(()=>{const a=document.activeElement;if(a&&/^(INPUT|SELECT|TEXTAREA)$/.test(a.tagName))a.blur();return true})()")?;
    Ok(page)
}

fn open_gate(browser: &Browser, url: &str, theme: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Emulation.setEmulatedMedia",
        json!({"features":[{"name":"prefers-color-scheme","value":if theme == "light" {"light"} else {"dark"}}]}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":format!("try{{localStorage.setItem('bento-theme',{})}}catch{{}}", json!(theme))}),
    )?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait("(()=>{const e=document.querySelector('.sp-gate-card input[type=password]');return !!(e&&e.getBoundingClientRect().width)})()")?;
    Ok(page)
}

fn open_surface(page: &mut Page, action: &str) -> io::Result<()> {
    if let Some(label) = action.strip_prefix("save-as:") {
        return save_as(page, label);
    }
    if let Some(label) = action.strip_prefix("add-image:") {
        return menu(page, "button[aria-label^=\"Add an image\"]", label);
    }
    match action {
        "show-inspector" => show_inspector(page)?,
        "link-block" => {
            open_page(page, "Tables, pictures and clips")?;
            show_inspector(page)?;
            click_selector(
                page,
                ".sp-page [data-block-type=\"link\"], .sp-page .sp-linkcard",
            )?;
            page.wait("(()=>{const e=document.querySelector('.sp-insp .sp-insp-txt');return !!(e&&e.getBoundingClientRect().width)})()")?;
        }
        "image-block" => {
            open_page(page, "Tables, pictures and clips")?;
            show_inspector(page)?;
            click_selector(page, ".sp-page [data-block-id] img")?;
            page.wait("(()=>{const e=document.querySelector('.sp-insp .sp-insp-num');return !!(e&&e.getBoundingClientRect().width)})()")?;
        }
        "about" => {
            click_selector(page, ".sp-mark")?;
            page.wait("(()=>{const e=document.querySelector('[role=dialog] select');return !!(e&&e.getBoundingClientRect().width)})()")?;
        }
        "customise" => {
            click_selector(page, ".sp-mark")?;
            click_text(page, "Customise…")?;
            page.wait("(()=>{const e=document.querySelector('.sp-dsg-panel select');return !!(e&&e.getBoundingClientRect().width)})()")?;
        }
        "save-template" => {
            menu(page, ".sp-rowmore", "Save as template")?;
            page.wait("!!document.querySelector('#sp-tpl-name')")?;
        }
        "search" => {
            click_selector(page, "button[aria-label^=\"Search all pages\"]")?;
            page.wait("(()=>{const e=document.querySelector('.sp-find');return !!(e&&e.getBoundingClientRect().width)})()")?;
        }
        "find-replace" => {
            click_selector(page, ".sp-page [contenteditable=\"true\"]")?;
            key(
                page,
                "f",
                "KeyF",
                70,
                if cfg!(target_os = "macos") { 4 } else { 2 },
            )?;
            page.wait("(()=>{const e=document.querySelector('.sp-findbar .sp-find');return !!(e&&e.getBoundingClientRect().width)})()")?;
        }
        "add-condition" => add_condition(page)?,
        "callout-icon" => {
            open_page(page, "Writing")?;
            click_selector(page, ".sp-callout-chip")?;
            page.wait("(()=>{const e=document.querySelector('.sp-toneicon');return !!(e&&e.getBoundingClientRect().width)})()")?;
        }
        "format-link" => {
            click_selector(page, ".sp-page [data-block-id] [contenteditable=\"true\"]")?;
            page.evaluate("(()=>{const n=document.querySelector('.sp-page [data-block-id] [contenteditable=\"true\"]');const r=document.createRange();r.selectNodeContents(n);getSelection().removeAllRanges();getSelection().addRange(r);return true})()")?;
            thread::sleep(Duration::from_millis(150));
            key(
                page,
                "k",
                "KeyK",
                75,
                if cfg!(target_os = "macos") { 4 } else { 2 },
            )?;
            page.wait("(()=>{const e=document.querySelector('.sp-fmt-url');return !!(e&&e.getBoundingClientRect().width)})()")?;
        }
        "comment-reply" => {
            menu(page, ".sp-rowmore", "Comment on this page")?;
            click_selector(page, ".sp-cm-mark")?;
            page.wait("(()=>{const e=document.querySelector('.sp-cm-reply');return !!(e&&e.getBoundingClientRect().width)})()")?;
        }
        "share" => {
            click_selector(page, ".sp-live")?;
            page.wait("(()=>{const e=document.querySelector('.sp-share-name input');return !!(e&&e.getBoundingClientRect().width)})()")?;
        }
        "ledger-condition" => {
            click_selector(page, ".sp-mark")?;
            click_selector(page, "[role=dialog] [data-design=\"ledger\"]")?;
            key(page, "Escape", "Escape", 27, 0)?;
            page.wait("!!document.querySelector('[data-sp-design]')")?;
            add_condition(page)?;
        }
        other => return Err(invalid(format!("unknown surface action {other}"))),
    }
    Ok(())
}

fn measure(page: &mut Page, scope: &str) -> io::Result<Value> {
    page.evaluate(&format!("({MEASURE})({})", json!(scope)))
}

fn focus_ring(page: &mut Page, selector: &str, scope: &str) -> io::Result<Value> {
    page.command("Page.bringToFront", json!({}))?;
    page.evaluate(&format!(
        "(()=>{{const el=[...document.querySelectorAll({}+' '+{})].find(e=>e.getBoundingClientRect().width&&!e.matches('.sp-doctitle'));if(!el)return null;el.focus({{focusVisible:true}});const s=getComputedStyle(el),probe=document.createElement('span');probe.style.color='var(--accent-ink)';el.parentElement.appendChild(probe);const want=getComputedStyle(probe).color;probe.remove();return {{style:s.outlineStyle,width:s.outlineWidth,color:s.outlineColor,want,focusVisible:el.matches(':focus-visible')}}}})()",
        json!(scope),
        json!(selector)
    ))
}

pub fn handles(command: &str) -> bool {
    command == "test-spaces-fields-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    approve(root)?;
    let url = reqwest::Url::from_file_path(root.join(SHELL))
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string();
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut errors = Vec::new();
    for theme in ["light", "dark", "os-dark"] {
        println!("\n{theme} theme");
        let mut t0 = fresh(&browser, &url, theme)?;
        let dark = t0.evaluate("(()=>{const p=document.createElement('span');p.style.color='var(--field)';document.body.append(p);const c=getComputedStyle(p).color;p.remove();return c!=='rgb(255, 255, 255)'})()")? == true;
        check(
            &mut results,
            dark == (theme != "light"),
            format!(
                "the page is in {theme} theme (--field {})",
                if dark { "dark" } else { "white" }
            ),
        );
        errors.extend(exceptions(&mut t0));
        t0.command("Page.close", json!({}))?;

        let mut total = 0usize;
        let mut ring_done = std::collections::BTreeSet::new();
        for surface in SURFACES {
            let mut page = fresh(&browser, &url, theme)?;
            let res = (|| -> io::Result<Value> {
                open_surface(&mut page, surface.action)?;
                thread::sleep(Duration::from_millis(250));
                page.evaluate("(()=>{const a=document.activeElement;if(a&&/^(INPUT|SELECT|TEXTAREA)$/.test(a.tagName))a.blur();return true})()")?;
                measure(&mut page, surface.scope)
            })();
            errors.extend(exceptions(&mut page));
            let value = match res {
                Ok(value) => value,
                Err(error) => {
                    check(
                        &mut results,
                        false,
                        format!(
                            "{}: opens ({})",
                            surface.name,
                            error.to_string().split('\n').next().unwrap_or("")
                        ),
                    );
                    page.command("Page.close", json!({}))?;
                    continue;
                }
            };
            let fields = value["fields"].as_array().cloned().unwrap_or_default();
            let bad = fields
                .iter()
                .flat_map(|f| problems(f).into_iter().map(|p| format!("{}: {p}", f["id"])))
                .collect::<Vec<_>>();
            let own = fields.iter().filter(|f| f["inScope"] == true).count();
            total += fields.len();
            let note = if bad.is_empty() {
                String::new()
            } else {
                format!("\n          {}", bad.join("\n          "))
            };
            check(&mut results, own >= surface.min && bad.is_empty(),
                format!("{}: {own} field(s) of its own (floor {}), all {} on the page in the field look{note}", surface.name, surface.min, fields.len()));
            if let Some(must) = surface.must {
                check(
                    &mut results,
                    fields.iter().any(|f| {
                        f["inScope"] == true
                            && f["id"]
                                .as_str()
                                .unwrap_or("")
                                .ends_with(&format!(" {must}"))
                    }),
                    format!("{}: the \"{must}\" field is among them", surface.name),
                );
            }
            for sel in RING_SELECTORS {
                if ring_done.contains(sel) {
                    continue;
                }
                let ring = focus_ring(&mut page, sel, surface.scope)?;
                if !ring.is_null() {
                    ring_done.insert(*sel);
                    check(
                        &mut results,
                        ring["focusVisible"] == true
                            && ring["style"] == "solid"
                            && ring["width"] == "2px"
                            && ring["color"] == ring["want"],
                        format!(
                            "focused {sel} shows the amber ring ({} {} {}, want {})",
                            ring["width"], ring["style"], ring["color"], ring["want"]
                        ),
                    );
                }
            }
            page.command("Page.close", json!({}))?;
        }

        // THE PASSWORD GATE: an encrypted copy boots into a password card.
        {
            let mut page = fresh(&browser, &url, theme)?;
            let gate_res = (|| -> io::Result<(usize, Vec<String>)> {
                save_as(&mut page, "Encrypt with password")?;
                page.wait("(()=>{const e=document.querySelector('[role=dialog] input[type=password]');return !!(e&&e.getBoundingClientRect().width)})()")?;
                page.evaluate("(()=>{const ps=[...document.querySelectorAll('[role=dialog] input[type=password]')];for(const p of ps){p.value='correct horse battery';p.dispatchEvent(new Event('input',{bubbles:true}));p.dispatchEvent(new Event('change',{bubbles:true}))}ps.at(-1)?.focus();return true})()")?;
                key(&mut page, "Enter", "Enter", 13, 0)?;
                page.wait("![...document.querySelectorAll('[role=dialog] input[type=password]')].some(e=>e.getBoundingClientRect().width)")?;
                let html = page
                    .evaluate("window.bento.serializeAuto()")?
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                let file =
                    std::env::temp_dir().join(format!("bentoo-sp-fields-enc-{theme}.bento.html"));
                fs::write(&file, html)?;
                let gate_url = reqwest::Url::from_file_path(&file)
                    .map_err(|_| invalid("invalid encrypted document path"))?
                    .to_string();
                let mut gate = open_gate(&browser, &gate_url, theme)?;
                let res = measure(&mut gate, ".sp-gate-card")?;
                let fields = res["fields"].as_array().cloned().unwrap_or_default();
                let bad = fields
                    .iter()
                    .flat_map(|f| problems(f).into_iter().map(|p| format!("{}: {p}", f["id"])))
                    .collect::<Vec<_>>();
                let own = fields.iter().filter(|f| f["inScope"] == true).count();
                errors.extend(exceptions(&mut gate));
                gate.command("Page.close", json!({}))?;
                Ok((own, bad))
            })();
            match gate_res {
                Ok((own, bad)) => {
                    total += 1;
                    let note = if bad.is_empty() {
                        String::new()
                    } else {
                        format!("\n          {}", bad.join("\n          "))
                    };
                    check(&mut results, own >= 1 && bad.is_empty(), format!("password gate: {own} field(s) of its own (floor 1), all in the field look{note}"));
                }
                Err(error) => check(
                    &mut results,
                    false,
                    format!(
                        "password gate: opens ({})",
                        error.to_string().split('\n').next().unwrap_or("")
                    ),
                ),
            }
            errors.extend(exceptions(&mut page));
            page.command("Page.close", json!({}))?;
        }
        check(
            &mut results,
            total >= 90,
            format!(
                "{total} fields measured across {} surfaces",
                SURFACES.len() + 1
            ),
        );
        for sel in [
            "input[type=\"text\"]",
            "input[type=\"number\"]",
            "select",
            "textarea",
        ] {
            check(
                &mut results,
                ring_done.contains(sel),
                format!("the focus ring was checked on a {sel}"),
            );
        }

        // THE CHECK CATCHES THE BROWSER'S DRESS.
        let mut page = fresh(&browser, &url, theme)?;
        show_inspector(&mut page)?;
        let planted = page.evaluate(&format!("(()=>{{const el=document.createElement('input');el.setAttribute('data-planted','');el.style.all='revert';document.querySelector('.sp-insp, body').appendChild(el);return ({MEASURE})(null)}})()"))?;
        let pf = planted["fields"]
            .as_array()
            .and_then(|a| a.iter().find(|f| f["planted"] == true));
        let pr = pf.map(problems).unwrap_or_default();
        check(
            &mut results,
            pf.is_some()
                && pr.iter().any(|x| {
                    x.contains("browser default") || x.contains("fill") || x.contains("radius")
                }),
            format!(
                "a browser-dressed field is flagged ({})",
                if pr.is_empty() {
                    "not flagged".into()
                } else {
                    pr.join("; ")
                }
            ),
        );
        errors.extend(exceptions(&mut page));
        page.command("Page.close", json!({}))?;
    }
    let note = if errors.is_empty() {
        String::new()
    } else {
        format!(": {}", errors.join(" | "))
    };
    check(
        &mut results,
        errors.is_empty(),
        format!("no page errors{note}"),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-spaces-fields-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
