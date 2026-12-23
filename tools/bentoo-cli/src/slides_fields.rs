// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides fields-look rig.
//! The original wrapper is pinned; every visible field across all element
//! panels and dialogs is measured in light and dark theme over CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-fields-browser.mjs";
const PIN: &str = "c20a4f89d8a7348083b1e348741f19036ab91217d26e49766836dcec4df99af2";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar .ed-logo')";
const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

const MEASURE: &str = r#"((scope)=>{
  const root=getComputedStyle(document.documentElement);
  const probe=document.createElement('div');document.body.appendChild(probe);
  const resolve=(v)=>{probe.style.color=v;return getComputedStyle(probe).color};
  const tok={line:resolve(root.getPropertyValue('--field-line')),field:resolve(root.getPropertyValue('--field')),ring:resolve(root.getPropertyValue('--accent-ink'))};
  probe.remove();
  const out=[];
  for(const el of document.querySelectorAll('input, textarea, select')){
    const r=el.getBoundingClientRect(),s=getComputedStyle(el);
    if(!r.width||!r.height||s.visibility==='hidden')continue;
    const type=el.tagName==='INPUT'?el.type:el.tagName.toLowerCase();
    if(['checkbox','radio','range','file','hidden'].includes(type))continue;
    if(el.matches('.ed-title, .ed-pwcard input'))continue;
    const sides=['Top','Right','Bottom','Left'];
    const name=(el.className&&`.${String(el.className).trim().split(/\s+/)[0]}`)||el.closest('[class]')?.className.split(' ')[0]||'';
    out.push({
      id:`${type} ${name}${el.placeholder?` "${el.placeholder}"`:''}`.trim(),
      type,styles:sides.map(x=>s[`border${x}Style`]),widths:sides.map(x=>s[`border${x}Width`]),
      colors:sides.map(x=>s[`border${x}Color`]),bg:s.backgroundColor,radius:s.borderTopLeftRadius,
      h:+r.height.toFixed(1),planted:el.hasAttribute('data-planted'),inScope:!scope||!!el.closest(scope)
    });
  }
  const problems=(f)=>{
    const p=[];
    if(f.styles.some(x=>x==='inset'||x==='outset'))p.push(`${f.styles[0]} border (browser default)`);
    else if(f.styles.some(x=>x!=='solid'))p.push(`border ${f.styles.join('/')}`);
    if(f.widths.some(w=>w!=='1px'))p.push(`border ${f.widths.join('/')}`);
    if(f.colors.some(c=>c!==tok.line))p.push(`border ${f.colors[0]} ≠ --field-line ${tok.line}`);
    if(f.bg!==tok.field)p.push(`fill ${f.bg} ≠ --field ${tok.field}`);
    if(f.radius!=='6px')p.push(`radius ${f.radius}`);
    if(f.type!=='textarea'&&Math.abs(f.h-26)>0.5)p.push(`height ${f.h}`);
    return p;
  };
  return {tok,total:out.length,own:out.filter(f=>f.inScope).length,
    bad:out.map(f=>[f,problems(f)]).filter(([,p])=>p.length).map(([f,p])=>`${f.id}: ${p.join('; ')}`),
    planted:out.filter(f=>f.planted).map(f=>problems(f))};
})"#;

const KINDS: &[(&str, &str)] = &[
    ("text", "text"),
    ("rect", "shape"),
    ("line", "shape"),
    ("image", "image"),
    ("chart", "chart"),
    ("pie", "chart"),
    ("table", "table"),
    ("media", "media"),
    ("svg", "svg"),
    ("code", "code"),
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
        return Err(invalid("slides fields original source changed; review its complete body before updating the pin"));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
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

fn mouse(page: &mut Page, kind: &str, x: f64, y: f64, buttons: i32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":0,
            "button":if buttons > 0 || kind == "mouseReleased" { "left" } else { "none" },
            "buttons":buttons,"clickCount":1,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {selector}")));
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(page, kind, x, y, if kind == "mousePressed" { 1 } else { 0 })?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn click_text(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll({})].find((x)=>x.textContent.includes({}));if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector),
        json!(text)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing text {text} in {selector}")));
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(page, kind, x, y, if kind == "mousePressed" { 1 } else { 0 })?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn fixture() -> Value {
    let base = |id: &str, type_: &str| -> Value {
        json!({"id":format!("e-{id}"),"type":type_,"x":300,"y":200,"w":500,"h":260,
               "rotation":0,"opacity":1,"fill":"#88aaff","stroke":"transparent","strokeWidth":0,"radius":0})
    };
    let mut slides = Vec::new();
    for (i, (name, type_)) in KINDS.iter().enumerate() {
        let mut el = base(name, type_);
        let obj = el.as_object_mut().unwrap();
        match *name {
            "text" => {
                obj.insert("html".into(), json!("Hello"));
            }
            "rect" => {
                obj.insert("shape".into(), json!("rect"));
            }
            "line" => {
                obj.insert("shape".into(), json!("line"));
                obj.insert("h".into(), json!(4));
            }
            "image" => {
                obj.insert("src".into(), json!(PNG));
            }
            "chart" => {
                obj.insert("option".into(), json!({"xAxis":{"type":"category","data":["a","b"]},"yAxis":{"type":"value"},"series":[{"type":"bar","data":[1,2]}]}));
            }
            "pie" => {
                obj.insert("option".into(), json!({"series":[{"type":"pie","data":[{"name":"a","value":1},{"name":"b","value":2}]}]}));
            }
            "table" => {
                obj.insert("columns".into(), json!([{"w":1},{"w":1}]));
                obj.insert("header".into(), json!(true));
                obj.insert(
                    "style".into(),
                    json!({"borderColor":"#d0d7e2","borderWidth":1}),
                );
                obj.insert("rows".into(), json!([{"cells":[{"html":"a"},{"html":"b"}]},{"cells":[{"html":"1"},{"html":"2"}]}]));
            }
            "media" => {
                obj.insert("kind".into(), json!("video"));
                obj.insert("src".into(), json!("x.mp4"));
            }
            "svg" => {
                obj.insert(
                    "svg".into(),
                    json!("<svg viewBox=\"0 0 10 10\"><rect width=\"10\" height=\"10\"/></svg>"),
                );
            }
            "code" => {
                obj.insert("code".into(), json!("let a = 1"));
                obj.insert("lang".into(), json!("js"));
            }
            _ => {}
        }
        let mut slide = json!({"id":format!("s{i}"),"background":"#ffffff","elements":[el]});
        if i == 0 {
            slide["comments"] =
                json!([{"id":"c1","author":"A","at":"2026-10-01T00:00:00Z","text":"hi"}]);
        }
        slides.push(slide);
    }
    json!(slides)
}

#[derive(Clone)]
struct Surface {
    name: &'static str,
    scope: &'static str,
    min: usize,
    action: &'static str,
}

const SURFACES: &[Surface] = &[
    Surface {
        name: "slide panel",
        scope: ".ed-props",
        min: 4,
        action: "",
    },
    Surface {
        name: "panel: text",
        scope: ".ed-props",
        min: 6,
        action: "kind:0",
    },
    Surface {
        name: "panel: rect",
        scope: ".ed-props",
        min: 6,
        action: "kind:1",
    },
    Surface {
        name: "panel: line",
        scope: ".ed-props",
        min: 6,
        action: "kind:2",
    },
    Surface {
        name: "panel: image",
        scope: ".ed-props",
        min: 6,
        action: "kind:3",
    },
    Surface {
        name: "panel: chart",
        scope: ".ed-props",
        min: 6,
        action: "kind:4",
    },
    Surface {
        name: "panel: pie",
        scope: ".ed-props",
        min: 6,
        action: "kind:5",
    },
    Surface {
        name: "panel: table",
        scope: ".ed-props",
        min: 6,
        action: "kind:6",
    },
    Surface {
        name: "panel: media",
        scope: ".ed-props",
        min: 6,
        action: "kind:7",
    },
    Surface {
        name: "panel: svg",
        scope: ".ed-props",
        min: 6,
        action: "kind:8",
    },
    Surface {
        name: "panel: code",
        scope: ".ed-props",
        min: 6,
        action: "kind:9",
    },
    Surface {
        name: "Document properties",
        scope: ".ed-about",
        min: 5,
        action: "file:doc-props",
    },
    Surface {
        name: "Preferences",
        scope: ".ed-about",
        min: 1,
        action: "prefs",
    },
    Surface {
        name: "Replace from JSON",
        scope: ".ed-about",
        min: 1,
        action: "file:replace-json",
    },
    Surface {
        name: "Export images",
        scope: ".bkd-card",
        min: 3,
        action: "file:export-images",
    },
    Surface {
        name: "Save with password",
        scope: "dialog.ed-pwdialog",
        min: 2,
        action: "save-pwd",
    },
    Surface {
        name: "Share popover",
        scope: ".ed-share-pop",
        min: 1,
        action: "share",
    },
    Surface {
        name: "comment popover",
        scope: ".ed-comment-pop",
        min: 1,
        action: "comment",
    },
];

fn fresh(browser: &Browser, url: &str, theme: &str, doc: &Value) -> io::Result<Page> {
    let init = format!("try{{localStorage.setItem('bento-theme',{});localStorage.setItem('bento-slideshow-started','1')}}catch{{}}", json!(theme));
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":init}),
    )?;
    page.set_accept_dialogs(false);
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    let loaded = page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides={};return !!window.bento.loadDoc(JSON.stringify(d))}})()",
        json!(doc)
    ))?;
    if loaded != true {
        return Err(invalid("fixture deck did not load"));
    }
    thread::sleep(Duration::from_millis(150));
    Ok(page)
}

fn open_surface(page: &mut Page, action: &str) -> io::Result<()> {
    if let Some(index) = action.strip_prefix("kind:") {
        let i: usize = index.parse().map_err(invalid)?;
        page.evaluate(&format!(
            "document.querySelectorAll('.ed-sidebar .ed-thumb')[{}].click();true",
            i
        ))?;
        thread::sleep(Duration::from_millis(150));
        let kind = KINDS[i].0;
        let point = page.evaluate(&format!(
            "(()=>{{const r=document.querySelector({}).getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+Math.min(r.height/2,20)}}}})()",
            json!(format!(".ed-stage-scale [data-el-id=\"e-{kind}\"]"))
        ))?;
        let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
            return Err(invalid(format!("missing element e-{kind}")));
        };
        for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
            mouse(page, kind, x, y, if kind == "mousePressed" { 1 } else { 0 })?;
        }
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            if page.evaluate(&format!(
                "window.bento.selection.includes({})",
                json!(format!("e-{kind}"))
            ))? == true
            {
                break;
            }
            if Instant::now() >= until {
                return Err(invalid(format!("element e-{kind} was not selected")));
            }
            thread::sleep(Duration::from_millis(50));
        }
    } else if let Some(cmd) = action.strip_prefix("file:") {
        click_selector(page, ".ed-topbar .ed-logo")?;
        click_selector(page, &format!(".ed-file-menu [data-cmd=\"{cmd}\"]"))?;
    } else {
        match action {
            "prefs" => click_selector(page, ".ed-topbar [data-cmd=\"preferences\"]")?,
            "save-pwd" => {
                click_selector(page, ".ed-split-caret")?;
                click_text(page, ".ed-save-menu .ed-btn", "Save with password")?;
            }
            "share" => click_selector(page, ".ed-btn-share")?,
            "comment" => click_selector(
                page,
                ".ed-stage-scale .ed-comment-marker, .ed-comment-marker",
            )?,
            _ => {}
        }
    }
    Ok(())
}

fn measure(page: &mut Page, scope: &str) -> io::Result<Value> {
    page.evaluate(&format!("({MEASURE})({})", json!(scope)))
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-fields-browser"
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
    let doc = fixture();
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    for theme in ["light", "dark"] {
        println!("\n{theme} theme");
        let mut t0 = fresh(&browser, &url, theme, &doc)?;
        let actual_theme = t0
            .evaluate("document.documentElement.dataset.theme")?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            actual_theme == theme,
            format!("the page is in {theme} theme"),
        );
        let mut errors = exceptions(&mut t0);
        t0.command("Page.close", json!({}))?;

        let mut total = 0;
        let mut focus_page: Option<Page> = None;
        for surface in SURFACES {
            let mut page = fresh(&browser, &url, theme, &doc)?;
            let res = (|| -> io::Result<Value> {
                open_surface(&mut page, surface.action)?;
                thread::sleep(Duration::from_millis(250));
                let expand = "for(const h of document.querySelectorAll('.ed-sec-toggle.closed'))h.click();true";
                page.evaluate(expand)?;
                thread::sleep(Duration::from_millis(80));
                page.evaluate(expand)?;
                measure(&mut page, surface.scope)
            })();
            errors.extend(exceptions(&mut page));
            match res {
                Ok(value) => {
                    let bad = value["bad"]
                        .as_array()
                        .map(|a| a.iter().map(|v| v.to_string()).collect::<Vec<_>>())
                        .unwrap_or_default();
                    total += value["total"].as_u64().unwrap_or(0) as usize;
                    let own = value["own"].as_u64().unwrap_or(0) as usize;
                    let note = if bad.is_empty() {
                        String::new()
                    } else {
                        format!("\n          {}", bad.join("\n          "))
                    };
                    check(&mut results, own >= surface.min && bad.is_empty(), format!("{}: {own} field(s) of its own (floor {}), all {} on the page in the field look{note}", surface.name, surface.min, value["total"]));
                }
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
                }
            }
            if surface.name == "panel: chart" {
                focus_page = Some(page);
            } else {
                page.command("Page.close", json!({}))?;
            }
        }
        check(
            &mut results,
            total >= 60,
            format!("{total} fields measured across {} surfaces", SURFACES.len()),
        );

        let mut focus_page = focus_page.ok_or_else(|| invalid("missing chart panel page"))?;
        for sel in [
            "input[type=\"text\"]",
            "input[type=\"number\"]",
            "select",
            "textarea",
        ] {
            let ring = focus_page.evaluate(&format!(
                "(()=>{{const q={};const el=[...document.querySelectorAll('.ed-props '+q+', .ed-panel '+q+', '+q)].find((e)=>e.getBoundingClientRect().width&&!e.matches('.ed-title'));if(!el)return null;el.focus({{focusVisible:true}});const s=getComputedStyle(el);const probe=document.createElement('div');probe.style.color=getComputedStyle(document.documentElement).getPropertyValue('--accent-ink');document.body.appendChild(probe);const want=getComputedStyle(probe).color;probe.remove();return {{style:s.outlineStyle,width:s.outlineWidth,color:s.outlineColor,want,focusVisible:el.matches(':focus-visible')}}}})()",
                json!(sel)
            ))?;
            let ok_ring = ring["focusVisible"] == true
                && ring["style"] == "solid"
                && ring["width"] == "2px"
                && ring["color"] == ring["want"];
            check(
                &mut results,
                ok_ring,
                format!(
                    "focused {sel} shows the amber ring ({})",
                    if ring.is_null() {
                        "none found".into()
                    } else {
                        format!(
                            "{} {} {}, want {}",
                            ring["width"], ring["style"], ring["color"], ring["want"]
                        )
                    }
                ),
            );
        }

        let planted = focus_page.evaluate(&format!("(()=>{{const el=document.createElement('input');el.setAttribute('data-planted','');el.style.all='revert';document.querySelector('.ed-props, .ed-panel, body').appendChild(el);return ({MEASURE})(null)}})()"))?;
        let flagged = planted["planted"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .unwrap_or_default();
        check(
            &mut results,
            planted["planted"].as_array().is_some_and(|a| {
                a.iter().any(|p| {
                    p.as_array().is_some_and(|x| {
                        x.iter().any(|v| {
                            v.to_string().contains("browser default")
                                || v.to_string().contains("fill")
                                || v.to_string().contains("radius")
                        })
                    })
                })
            }),
            format!("a browser-dressed field is flagged ({flagged})"),
        );
        errors.extend(exceptions(&mut focus_page));
        focus_page.command("Page.close", json!({}))?;
        let note = if errors.is_empty() {
            String::new()
        } else {
            format!(": {}", errors.join(" | "))
        };
        check(
            &mut results,
            errors.is_empty(),
            format!("{theme}: no page errors{note}"),
        );
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-fields-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
