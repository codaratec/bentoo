// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged dash fields-look rig.
//! The original wrapper is pinned; every visible field across all dash panels
//! and dialogs is measured in light and dark theme over CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-dash-fields-browser.mjs";
const PIN: &str = "3c0879c0ace5a5e20b1471868cd6b515c611b520d9fc134511cf4a6723c830ba";
const SHELL: &str = "dash/dist-single/Bento_Dash.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.dg-cell')";
const MEASURE: &str = r#"((scope)=>{
  const root=getComputedStyle(document.documentElement);
  const probe=document.createElement('div');document.body.appendChild(probe);
  const resolve=(v)=>{probe.style.color=v;return getComputedStyle(probe).color};
  const tok={line:resolve(root.getPropertyValue('--line')),field:resolve(root.getPropertyValue('--field')),ring:resolve(root.getPropertyValue('--accent-ink'))};
  probe.remove();
  const out=[];
  for(const el of document.querySelectorAll('input, textarea, select')){
    const r=el.getBoundingClientRect(),s=getComputedStyle(el);
    if(!r.width||!r.height||s.visibility==='hidden')continue;
    const type=el.tagName==='INPUT'?el.type:el.tagName.toLowerCase();
    if(['checkbox','radio','range','file','hidden'].includes(type))continue;
    if(el.matches('.dx-title'))continue;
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
    if(f.colors.some(c=>c!==tok.line))p.push(`border ${f.colors[0]} ≠ --line ${tok.line}`);
    if(f.bg!==tok.field)p.push(`fill ${f.bg} ≠ --field ${tok.field}`);
    if(f.radius!=='6px')p.push(`radius ${f.radius}`);
    if(f.type!=='textarea'&&Math.abs(f.h-26)>0.5)p.push(`height ${f.h}`);
    return p;
  };
  return {tok,total:out.length,own:out.filter(f=>f.inScope).length,
    bad:out.map(f=>[f,problems(f)]).filter(([,p])=>p.length).map(([f,p])=>`${f.id}: ${p.join('; ')}`),
    planted:out.filter(f=>f.planted).map(f=>problems(f))};
})"#;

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
            "dash fields original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("dash packaged shell is missing; build it with bentoo build --app dash")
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
        "(()=>{{const e={};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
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
    click_expr(page, &format!("[...document.querySelectorAll('*')].find(e=>e.children.length===0&&e.textContent.trim()==={})", json!(text)), "left", 1)
}

fn click_nth(
    page: &mut Page,
    selector: &str,
    index: usize,
    button: &str,
    clicks: i32,
) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelectorAll({})[{index}]", json!(selector)),
        button,
        clicks,
    )
}

fn fresh(browser: &Browser, url: &str, theme: &str) -> io::Result<Page> {
    let init = format!(
        "try{{localStorage.setItem('bento-theme',{});localStorage.setItem('bento-dash-dev-3d','on')}}catch{{}}",
        json!(theme)
    );
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":960,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":init}),
    )?;
    page.set_accept_dialogs(false);
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    thread::sleep(Duration::from_millis(250));
    Ok(page)
}

struct Surface {
    name: &'static str,
    scope: &'static str,
    min: usize,
    action: &'static str,
}

const SURFACES: &[Surface] = &[
    Surface {
        name: "formula bar",
        scope: ".dx-formula",
        min: 1,
        action: "cell12",
    },
    Surface {
        name: "properties panel (dataset)",
        scope: ".dp-panel",
        min: 6,
        action: "cell12",
    },
    Surface {
        name: "About",
        scope: ".dx-about",
        min: 2,
        action: "[data-act=\"about\"]",
    },
    Surface {
        name: "Replace from JSON",
        scope: ".dx-about",
        min: 1,
        action: "replace-json",
    },
    Surface {
        name: "Settings",
        scope: ".dx-about",
        min: 2,
        action: "settings",
    },
    Surface {
        name: "find",
        scope: ".dx-find",
        min: 1,
        action: "find",
    },
    Surface {
        name: "column filter",
        scope: ".dx-pop",
        min: 1,
        action: ".dg-filter",
    },
    Surface {
        name: "formula column",
        scope: ".dx-about, .dx-pop, .dx-ask, .dp-panel",
        min: 1,
        action: "[data-act=\"formula\"]",
    },
    Surface {
        name: "chart",
        scope: ".dp-panel",
        min: 4,
        action: "[data-act=\"chart\"]",
    },
    Surface {
        name: "pivot",
        scope: ".dp-panel",
        min: 4,
        action: "[data-act=\"pivot\"]",
    },
    Surface {
        name: "3D",
        scope: ".dp-panel",
        min: 4,
        action: "[data-act=\"viz3d\"]",
    },
    Surface {
        name: "story step",
        scope: ".ds-step",
        min: 1,
        action: "story-step",
    },
    Surface {
        name: "comment composer",
        scope: "[class^=\"dxc\"]",
        min: 1,
        action: "comment",
    },
    Surface {
        name: "tab rename",
        scope: ".dx-tab-rename, .dx-tab",
        min: 1,
        action: "dblclick-tab",
    },
    Surface {
        name: "conditional formatting",
        scope: ".dp-panel",
        min: 4,
        action: "ctx:More conditional formatting…",
    },
    Surface {
        name: "split into columns",
        scope: ".dx-ask",
        min: 1,
        action: "ctx:Split into columns…",
    },
    Surface {
        name: "print",
        scope: ".dx-print-card",
        min: 1,
        action: "print",
    },
    Surface {
        name: "spreadsheet sheet + panel",
        scope: ".dp-panel",
        min: 4,
        action: "sheet2",
    },
];

fn open_surface(page: &mut Page, action: &str) -> io::Result<()> {
    if let Some(label) = action.strip_prefix("ctx:") {
        click_nth(page, ".dg-cell", 12, "right", 1)?;
        click_text(page, label)?;
    } else if action.starts_with('[') || action.starts_with('.') {
        click_selector(page, action)?;
    } else {
        match action {
            "cell12" => click_nth(page, ".dg-cell", 12, "left", 1)?,
            "replace-json" => {
                click_selector(page, ".dxs-caret")?;
                click_expr(page, "[...document.querySelectorAll('.dxs-item')].find(e=>e.textContent.includes('Replace from JSON…'))", "left", 1)?;
            }
            "settings" => {
                click_selector(page, "[data-act=\"about\"]")?;
                click_expr(page, "[...document.querySelectorAll('.dx-about-foot .dx-btn')].find(e=>e.textContent.includes('Settings'))", "left", 1)?;
            }
            "find" => {
                click_nth(page, ".dg-cell", 12, "left", 1)?;
                for kind in ["keyDown", "keyUp"] {
                    let mut params = json!({
                        "type":kind,"key":"f","code":"KeyF","windowsVirtualKeyCode":70,
                        "nativeVirtualKeyCode":70,"modifiers":2
                    });
                    if kind == "keyDown" {
                        params["text"] = json!("f");
                        params["unmodifiedText"] = json!("f");
                    }
                    page.command("Input.dispatchKeyEvent", params)?;
                }
            }
            "story-step" => {
                click_selector(page, "[data-act=\"story\"]")?;
                click_selector(page, "[data-act=\"capture\"]")?;
            }
            "comment" => {
                click_nth(page, ".dg-cell", 12, "left", 1)?;
                click_selector(page, "[data-act=\"comment\"]")?;
            }
            "dblclick-tab" => click_nth(page, ".dx-tab", 0, "left", 2)?,
            "print" => {
                click_expr(page, "[...document.querySelectorAll('.dx-dd-trig')].find(e=>e.textContent.includes('Data'))", "left", 1)?;
                click_text(page, "Print…")?;
            }
            "sheet2" => {
                click_nth(page, ".dx-tab", 1, "left", 1)?;
                thread::sleep(Duration::from_millis(200));
                click_nth(page, ".dg-cell", 30, "left", 1)?;
            }
            other => return Err(invalid(format!("unknown surface action {other}"))),
        }
    }
    Ok(())
}

fn measure(page: &mut Page, scope: &str) -> io::Result<Value> {
    page.evaluate(&format!("({MEASURE})({})", json!(scope)))
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-fields-browser"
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

    for theme in ["light", "dark"] {
        println!("\n{theme} theme");
        let mut t0 = fresh(&browser, &url, theme)?;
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

        let mut total = 0usize;
        let mut focus_page: Option<Page> = None;
        for surface in SURFACES {
            let mut page = fresh(&browser, &url, theme)?;
            let res = (|| -> io::Result<Value> {
                open_surface(&mut page, surface.action)?;
                thread::sleep(Duration::from_millis(300));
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
                    check(&mut results, own >= surface.min && bad.is_empty(),
                        format!("{}: {own} field(s) of its own (floor {}), all {} on the page in the field look{note}", surface.name, surface.min, value["total"]));
                }
                Err(error) => check(
                    &mut results,
                    false,
                    format!(
                        "{}: opens ({})",
                        surface.name,
                        error.to_string().split('\n').next().unwrap_or("")
                    ),
                ),
            }
            if surface.name == "properties panel (dataset)" {
                focus_page = Some(page);
            } else {
                page.command("Page.close", json!({}))?;
            }
        }
        check(
            &mut results,
            total >= 150,
            format!("{total} fields measured across {} surfaces", SURFACES.len()),
        );

        let mut focus_page = focus_page.ok_or_else(|| invalid("missing dataset panel page"))?;
        focus_page.command("Page.bringToFront", json!({}))?;
        for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
            focus_page.command(
                "Input.dispatchMouseEvent",
                json!({
                    "type":kind,"x":10,"y":10,"modifiers":0,
                    "button":if kind == "mouseMoved" { "none" } else { "left" },
                    "buttons":if kind == "mousePressed" { 1 } else { 0 },
                    "clickCount":1,"pointerType":"mouse"
                }),
            )?;
        }
        thread::sleep(Duration::from_millis(100));
        for sel in ["input[type=\"text\"]", "input[type=\"number\"]", "select"] {
            let ring = focus_page.evaluate(&format!(
                "(()=>{{const q={};const el=[...document.querySelectorAll('.dp-panel '+q)].find(e=>e.getBoundingClientRect().width);if(!el)return null;el.focus({{focusVisible:true}});const s=getComputedStyle(el);const probe=document.createElement('div');probe.style.color=getComputedStyle(document.documentElement).getPropertyValue('--accent-ink');document.body.appendChild(probe);const want=getComputedStyle(probe).color;probe.remove();return {{style:s.outlineStyle,width:s.outlineWidth,color:s.outlineColor,want,focusVisible:el.matches(':focus-visible')}}}})()",
                json!(sel)
            ))?;
            check(
                &mut results,
                ring["focusVisible"] == true
                    && ring["style"] == "solid"
                    && ring["width"] == "2px"
                    && ring["color"] == ring["want"],
                format!(
                    "focused {sel} shows the ring ({})",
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
        {
            let mut tp = fresh(&browser, &url, theme)?;
            open_surface(&mut tp, "replace-json")?;
            thread::sleep(Duration::from_millis(200));
            let ring = tp.evaluate("(()=>{const el=document.querySelector('.dx-about textarea');if(!el)return null;el.focus({focusVisible:true});const s=getComputedStyle(el);const probe=document.createElement('div');probe.style.color=getComputedStyle(document.documentElement).getPropertyValue('--accent-ink');document.body.appendChild(probe);const want=getComputedStyle(probe).color;probe.remove();return {style:s.outlineStyle,width:s.outlineWidth,color:s.outlineColor,want,focusVisible:el.matches(':focus-visible')}})()")?;
            check(
                &mut results,
                ring["focusVisible"] == true
                    && ring["style"] == "solid"
                    && ring["width"] == "2px"
                    && ring["color"] == ring["want"],
                format!(
                    "focused textarea shows the ring ({})",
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
            errors.extend(exceptions(&mut tp));
            tp.command("Page.close", json!({}))?;
        }
        let planted = focus_page.evaluate(&format!("(()=>{{const el=document.createElement('input');el.setAttribute('data-planted','');el.style.all='revert';document.querySelector('.dp-panel, body').appendChild(el);return ({MEASURE})(null)}})()"))?;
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
                            let s = v.to_string();
                            s.contains("browser default")
                                || s.contains("fill")
                                || s.contains("radius")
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
            json!({"command":"test-dash-fields-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
