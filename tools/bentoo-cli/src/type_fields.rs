// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged type fields-look rig.
//! Every visible field across all type panels and dialogs is measured in light
//! and dark theme over CDP, including focus rings and a planted browser field.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-type-fields-browser.mjs";
const PIN: &str = "935317ae0afa6401655bae4806f5a70bef01541a0a888d547b1e19cbfef1a952";
const SHELL: &str = "type/dist-single/Bento_Type.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('#paper p[data-kind=para]')";
const DASH: &str = r##"{"format":"bento/dash","version":1,"policy":"bento-dash-1","docId":"doc-115b3d47","title":"Two sheets","sheets":[{"id":"s-a","name":"Recipients","kind":"table","rids":[[1,2]],"columns":[{"id":"name","name":"Name","type":"text"},{"id":"owed","name":"Owed","type":"number","parsed":"dot"}],"data":{"name":{"enc":"raw","v":["Ada","Grace"]},"owed":{"enc":"raw","v":[1,2]}},"steps":[{"op":"import","from":"pasted","at":"","rows":2}]},{"id":"s-b","name":"Others","kind":"table","rids":[[1,1]],"columns":[{"id":"name","name":"Name","type":"text"},{"id":"plan","name":"Plan","type":"text"}],"data":{"name":{"enc":"raw","v":["Alan"]},"plan":{"enc":"raw","v":["Gold"]}},"steps":[{"op":"import","from":"pasted","at":"","rows":1}]}],"measures":{"Weighted pipeline":{"name":"Weighted pipeline","expr":"SUM(value * prob)","grain":"sheet-pipeline","additive":true,"unit":"GBP","desc":"Open value discounted by probability. Won counts in full; lost counts nothing."}},"theme":{"background":"#FFFFFF","color":"#1E2A3A","accent":"#F7A600","fontFamily":"ui-sans-serif, system-ui, -apple-system, 'Segoe UI', sans-serif"}}"##;
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
const MEASURE: &str = r#"((scope)=>{
  const root=getComputedStyle(document.documentElement);
  const probe=document.createElement('div');document.body.appendChild(probe);
  const resolve=(v)=>{probe.style.color=v;return getComputedStyle(probe).color};
  const tok={line:resolve(root.getPropertyValue('--line')),field:resolve(root.getPropertyValue('--field')),ring:resolve(root.getPropertyValue('--accent-text'))};
  probe.remove();
  const out=[];
  for(const el of document.querySelectorAll('input, textarea, select')){
    const r=el.getBoundingClientRect(),s=getComputedStyle(el);
    if(!r.width||!r.height||s.visibility==='hidden')continue;
    const type=el.tagName==='INPUT'?el.type:el.tagName.toLowerCase();
    if(['checkbox','radio','range','file','hidden'].includes(type))continue;
    if(el.matches('.t-doctitle')||el.closest('#paper'))continue;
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
  return {tok,fields:out,bad:out.map(f=>[f.id,problems(f)]).filter(([,p])=>p.length).map(([id,p])=>`${id}: ${p.join('; ')}`),planted:out.filter(f=>f.planted).map(f=>problems(f))};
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
            "type fields original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("type packaged shell is missing; build it with bentoo build --app type")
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

fn errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .filter(|message| !message.contains("Cannot use 'import.meta' outside a module"))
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

fn click_expr(page: &mut Page, expression: &str, clicks: i32) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e={};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        expression
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {expression}")));
    };
    mouse(page, "mouseMoved", x, y, "none", 0, 1)?;
    mouse(page, "mousePressed", x, y, "left", 1, clicks)?;
    mouse(page, "mouseReleased", x, y, "left", 0, clicks)?;
    thread::sleep(Duration::from_millis(140));
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelector({})", json!(selector)),
        1,
    )
}

fn click_role(page: &mut Page, role: &str, label: &str, exact: bool) -> io::Result<()> {
    let match_text = if exact {
        format!(
            "(e.getAttribute('aria-label')==={label}||e.textContent.trim()==={label})",
            label = json!(label)
        )
    } else {
        format!(
            "((e.getAttribute('aria-label')||'').includes({label})||e.textContent.trim().includes({label}))",
            label = json!(label)
        )
    };
    let expr = format!(
        "[...document.querySelectorAll('.t-menu button, [role={role}], [role=menuitem], button')].find(e=>e.getBoundingClientRect().width&&(e.getAttribute('role')==={role}||e.tagName==='BUTTON'||e.getAttribute('role')==='menuitem')&&{match_text})",
        role = json!(role)
    );
    click_expr(page, &expr, 1)
}

fn key(
    page: &mut Page,
    name: &str,
    code: &str,
    number: u32,
    modifiers: i32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,"windowsVirtualKeyCode":number,
            "nativeVirtualKeyCode":number,"modifiers":modifiers
        });
        if kind == "keyDown" {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn select_text(page: &mut Page) -> io::Result<()> {
    click_expr(
        page,
        "document.querySelector('#paper p[data-kind=para]')",
        1,
    )?;
    key(page, "Home", "Home", 36, 0, None)?;
    for _ in 0..8 {
        key(page, "ArrowRight", "ArrowRight", 39, 8, None)?;
    }
    Ok(())
}

fn menu(page: &mut Page, button_id: &str, label: &str) -> io::Result<()> {
    click_selector(page, &format!("#{button_id}"))?;
    thread::sleep(Duration::from_millis(150));
    click_role(page, "menuitem", label, false).or_else(|_| click_role(page, "button", label, false))
}

fn choose_file(
    page: &mut Page,
    action: &dyn Fn(&mut Page) -> io::Result<()>,
    file: &Path,
) -> io::Result<()> {
    page.command(
        "Page.setInterceptFileChooserDialog",
        json!({"enabled":true}),
    )?;
    page.clear_file_chooser();
    action(page)?;
    let until = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(node) = page.take_file_chooser() {
            page.command(
                "DOM.setFileInputFiles",
                json!({"backendNodeId":node,"files":[file]}),
            )?;
            return Ok(());
        }
        page.evaluate("true")?;
        if std::time::Instant::now() >= until {
            return Err(invalid("type file chooser did not open"));
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn fresh(browser: &Browser, url: &str, theme: &str) -> io::Result<Page> {
    let init = format!(
        "try{{localStorage.setItem('bento-theme',{})}}catch{{}}",
        json!(theme)
    );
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
    page.set_accept_prompt("Probe");
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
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
        name: "properties panel (Review, page layout)",
        scope: "#propsPanel",
        min: 8,
        action: "none",
    },
    Surface {
        name: "paragraph styles",
        scope: ".t-sty-row",
        min: 2,
        action: "select",
    },
    Surface {
        name: "image panel",
        scope: "#propsPanel",
        min: 2,
        action: "image",
    },
    Surface {
        name: "About",
        scope: ".t-dlg",
        min: 2,
        action: "about",
    },
    Surface {
        name: "find and replace",
        scope: ".t-find",
        min: 2,
        action: "find",
    },
    Surface {
        name: "link popover",
        scope: ".t-link-pop",
        min: 1,
        action: "link",
    },
    Surface {
        name: "comment box",
        scope: ".acts",
        min: 1,
        action: "comment",
    },
    Surface {
        name: "live-session name",
        scope: ".tc-name-row",
        min: 1,
        action: "share",
    },
    Surface {
        name: "Insert a field",
        scope: ".t-dlg",
        min: 1,
        action: "field",
    },
    Surface {
        name: "Import BibTeX",
        scope: ".t-dlg",
        min: 1,
        action: "bibtex",
    },
    Surface {
        name: "Insert citation",
        scope: ".t-dlg",
        min: 2,
        action: "citation",
    },
    Surface {
        name: "mail merge, two sheets",
        scope: ".t-dlg",
        min: 2,
        action: "merge",
    },
];

fn open_surface(page: &mut Page, action: &str, png: &Path, dash: &Path) -> io::Result<()> {
    match action {
        "none" => Ok(()),
        "select" => select_text(page),
        "image" => {
            choose_file(
                page,
                &|p| {
                    select_text(p)?;
                    menu(p, "insertMenuBtn", "Picture")?;
                    thread::sleep(Duration::from_millis(400));
                    Ok(())
                },
                png,
            )?;
            page.wait("!!document.querySelector('#paper [data-kind=image]')")?;
            {
                let point = page.evaluate(
                    "(()=>{const e=document.querySelector('#paper [data-kind=image]');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()"
                )?;
                let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
                    return Err(invalid("picture insert drew no image"));
                };
                mouse(page, "mouseMoved", x, y, "none", 0, 1)?;
                mouse(page, "mousePressed", x, y, "left", 1, 1)?;
                mouse(page, "mouseReleased", x, y, "left", 0, 1)?;
            }
            page.wait("[...document.querySelectorAll('#propsPanel input')].some(i=>/Alt/.test(i.previousElementSibling?.textContent||''))")
        }
        "about" => click_selector(page, "#mark"),
        "find" => {
            click_selector(page, ".t-tabs button[data-tab=\"navigate\"]")?;
            click_selector(page, "button[data-view=\"results\"]")
        }
        "link" => {
            select_text(page)?;
            click_selector(page, "#tool-link")
        }
        "comment" => {
            select_text(page)?;
            click_selector(page, "#tool-comment")
        }
        "share" => click_selector(page, ".tc-share-btn"),
        "field" => {
            select_text(page)?;
            menu(page, "insertMenuBtn", "Field")
        }
        "bibtex" => menu(page, "more", "Import BibTeX"),
        "citation" => {
            menu(page, "more", "Import BibTeX")?;
            let escaped = serde_json::to_string(
                "@article{knuth84, author={Donald Knuth}, title={Literate Programming}, year={1984}, journal={The Computer Journal}}",
            )?;
            page.evaluate(&format!(
                "(()=>{{const e=document.querySelector('.t-cite-paste');if(!e)return false;e.value={};e.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()",
                escaped
            ))?;
            click_role(page, "button", "Import", true)?;
            thread::sleep(Duration::from_millis(200));
            select_text(page)?;
            key(page, "ArrowRight", "ArrowRight", 39, 0, None)?;
            menu(page, "insertMenuBtn", "Citation")
        }
        "merge" => choose_file(page, &|p| menu(p, "more", "Mail merge"), dash),
        other => Err(invalid(format!("unknown surface action {other}"))),
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-type-fields-browser"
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
    let work = std::env::temp_dir().join(format!("bentoo-type-fields-{}", std::process::id()));
    fs::create_dir_all(&work)?;
    let png = work.join("px.png");
    fs::write(
        &png,
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, PNG).map_err(invalid)?,
    )?;
    let dash = work.join("two-sheets.bento.html");
    fs::write(
        &dash,
        format!(
            "<!DOCTYPE html>\n<html><head><script type=\"application/bento+json\" id=\"bento-doc\">\n{}\n</scr{}></head><body></body></html>",
            DASH.replace('<', "\\u003c"),
            "ipt>"
        ),
    )?;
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
        let mut errs = errors(&mut t0);
        t0.command("Page.close", json!({}))?;

        let mut total = 0usize;
        let mut focus_page: Option<Page> = None;
        for surface in SURFACES {
            let mut page = fresh(&browser, &url, theme)?;
            let res = (|| -> io::Result<Value> {
                open_surface(&mut page, surface.action, &png, &dash)?;
                thread::sleep(Duration::from_millis(250));
                page.evaluate("for(const h of document.querySelectorAll('#propsPanel details:not([open])'))h.open=true;true")?;
                page.evaluate(&format!("({MEASURE})({})", json!(surface.scope)))
            })();
            errs.extend(errors(&mut page));
            match res {
                Ok(value) => {
                    let fields = value["fields"].as_array().map(|a| a.len()).unwrap_or(0);
                    let own = value["fields"]
                        .as_array()
                        .map(|a| a.iter().filter(|f| f["inScope"] == true).count())
                        .unwrap_or(0);
                    let bad = value["bad"]
                        .as_array()
                        .map(|a| a.iter().map(|v| v.to_string()).collect::<Vec<_>>())
                        .unwrap_or_default();
                    total += fields;
                    let note = if bad.is_empty() {
                        String::new()
                    } else {
                        format!("\n          {}", bad.join("\n          "))
                    };
                    check(
                        &mut results,
                        own >= surface.min && bad.is_empty(),
                        format!(
                            "{}: {own} field(s) of its own (floor {}), all {fields} on the page in the field look{note}",
                            surface.name, surface.min
                        ),
                    );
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
            if surface.name == "comment box" {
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

        let mut focus_page = focus_page.ok_or_else(|| invalid("missing comment-box page"))?;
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
        for sel in [
            "input[type=\"text\"]",
            "input[type=\"number\"]",
            "select",
            "textarea",
        ] {
            let ring = focus_page.evaluate(&format!(
                "(()=>{{const el=[...document.querySelectorAll({})].find(e=>e.getBoundingClientRect().width&&!e.matches('.t-doctitle')&&!e.closest('#paper'));if(!el)return null;el.focus({{focusVisible:true}});const s=getComputedStyle(el);const probe=document.createElement('div');probe.style.color=getComputedStyle(document.documentElement).getPropertyValue('--accent-text');document.body.appendChild(probe);const want=getComputedStyle(probe).color;probe.remove();return {{style:s.outlineStyle,width:s.outlineWidth,color:s.outlineColor,want,focusVisible:el.matches(':focus-visible')}}}})()",
                json!(sel)
            ))?;
            check(
                &mut results,
                ring["focusVisible"] == true
                    && ring["style"] == "solid"
                    && ring["width"] == "2px"
                    && ring["color"] == ring["want"],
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
        let planted = focus_page.evaluate(&format!(
            "(()=>{{const el=document.createElement('select');el.setAttribute('data-planted','');el.style.all='revert';el.innerHTML='<option>x</option>';document.querySelector('#propsPanel, body').appendChild(el);return ({MEASURE})(null)}})()"
        ))?;
        let problems = planted["planted"]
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
                                || s.contains("border")
                        })
                    })
                })
            }),
            format!("a browser-dressed field is flagged ({problems})"),
        );
        errs.extend(errors(&mut focus_page));
        focus_page.command("Page.close", json!({}))?;
        check(
            &mut results,
            errs.is_empty(),
            format!("{theme}: no page errors ({})", errs.join(" | ")),
        );
    }
    let _ = fs::remove_dir_all(&work);

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-type-fields-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
