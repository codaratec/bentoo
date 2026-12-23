// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides SVG export browser rig.
//! The original wrapper is pinned; export panel settings, real clicks,
//! private download directory and SVG/PNG pixel comparison come from Rust/CDP.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-svg-export-browser.mjs";
const PIN: &str = "c3f46583ffc9f882c5b0979f697d8e9ecc3cfbbc46e28f8d0ed948b73521aa01";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')";
const INIT: &str = "(()=>{try{localStorage.setItem('bento-panel-open',JSON.stringify({Export:true}));localStorage.setItem('bento-slideshow-started','1')}catch{};return true})()";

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

fn approve(root: &Path) -> io::Result<(String, String)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides svg-export original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    let url = reqwest::Url::from_file_path(&shell)
        .map(|url| url.to_string())
        .map_err(|_| invalid("invalid packaged shell path"))?;
    Ok((url, shell_hash))
}

fn key(page: &mut Page, name: &str, code: &str, vk: u32, text: Option<&str>) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
        });
        if kind == "rawKeyDown" {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn click_xy(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":y,"modifiers":0,
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":if kind == "mousePressed" { 1 } else { 0 },
                "clickCount":1,"pointerType":"mouse"
            }),
        )?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {selector}")));
    };
    click_xy(page, x, y)
}

fn select_option(page: &mut Page, selector: &str, value: &str) -> io::Result<()> {
    if page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;e.value={};e.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        json!(selector),
        json!(value)
    ))? != true {
        return Err(invalid(format!("missing select {selector}")));
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn snapshot_files(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_file()
            && !name.ends_with(".crdownload")
            && (name.ends_with(".svg") || name.ends_with(".png") || name.ends_with(".jpg"))
        {
            files.push(path);
        }
    }
    files.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
    Ok(files)
}

fn download(page: &mut Page, dir: &Path, label: &str) -> io::Result<Vec<u8>> {
    let (fmt, scale) = match label {
        "SVG" => ("svg", "1"),
        "JPG" => ("jpeg", "1"),
        "PNG 2×" => ("png", "2"),
        _ => ("png", "1"),
    };
    let fmt_selector = ".ed-props .ed-export-row select[aria-label=\"Format\"]";
    let scale_selector = ".ed-props .ed-export-row select[aria-label=\"Scale\"]";
    select_option(page, fmt_selector, fmt)?;
    if fmt != "svg" {
        select_option(page, scale_selector, scale)?;
    }
    let before = snapshot_files(dir)?.len();
    click_selector(page, ".ed-props .ed-export-rows .ed-export-btn")?;
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        let files = snapshot_files(dir)?;
        if files.len() > before {
            let candidate = &files[files.len() - 1];
            if let Ok(bytes) = fs::read(candidate) {
                if !bytes.is_empty() {
                    return Ok(bytes);
                }
            }
        }
        if Instant::now() >= until {
            return Err(invalid(format!("no download produced for {label}")));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn png_size(buf: &[u8]) -> (u32, u32) {
    let read = |at: usize| {
        buf.get(at..at + 4)
            .and_then(|s| <[u8; 4]>::try_from(s).ok())
            .map(u32::from_be_bytes)
            .unwrap_or(0)
    };
    (read(16), read(20))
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

pub fn handles(command: &str) -> bool {
    command == "test-slides-svg-export-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let (shell_url, shell_hash) = approve(root)?;
    let dir = std::env::temp_dir().join(format!("bentoo-svg-export-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dir}),
    )?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1600,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Page.navigate", json!({"url":shell_url}))?;
    page.wait(BOOT)?;
    let loaded = page.evaluate(
        r##"(()=>{
            const base={rotation:0,opacity:1};
            const shape=(id,shape,x,y,w,h,extra={})=>({...base,id,type:'shape',shape,x,y,w,h,fill:'#2266cc',stroke:'transparent',strokeWidth:0,radius:0,...extra});
            const text=(id,x,y,w,h,html,extra={})=>({...base,id,type:'text',x,y,w,h,html,fontSize:28,fontFamily:'Arial, sans-serif',fontWeight:400,color:'#1e2a3a',align:'left',valign:'top',lineHeight:1.25,...extra});
            const c=document.createElement('canvas');c.width=4;c.height=4;
            const g=c.getContext('2d');g.fillStyle='#ff8800';g.fillRect(0,0,2,4);g.fillStyle='#008888';g.fillRect(2,0,2,4);
            const els=[
                shape('card','rect',60,60,320,200,{radius:16,stroke:'#1e2a3a',strokeWidth:4,fillGradient:{angle:90,stops:[{at:0,color:'#ffcc00'},{at:1,color:'#ff3366'}]},shadow:{x:0,y:12,blur:24,color:'rgba(0,0,0,0.35)'}}),
                shape('oval','ellipse',460,80,240,140,{rotation:30,fill:'#22aa66'}),
                shape('tri','triangle',760,60,160,160,{fill:'#8844cc',flipX:true}),
                text('title',60,320,420,160,'<b>Native vectors</b> for every design tool, wrapped over lines',{align:'center',color:'#a03010'}),
                text('list',560,320,360,160,'<ul><li>First point</li><li>Second point</li></ul>',{fontSize:24}),
                text('formula',980,440,260,60,'$E = mc^2$',{fontSize:32}),
                text('turned',700,520,360,60,'Turned <i>text</i>',{rotation:-12,fontSize:32,color:'#225588'}),
                {...base,id:'logo',type:'svg',x:980,y:240,w:160,h:160,markup:'<svg viewBox="0 0 100 100"><circle cx="50" cy="50" r="40" fill="#cc2244"/><rect x="30" y="30" width="40" height="40" fill="#ffffff"/></svg>'},
                {...base,id:'tab',type:'table',x:60,y:520,w:520,h:120,columns:[{w:1},{w:1}],header:true,rows:[{cells:[{html:'Region'},{html:'Sales'}]},{cells:[{html:'North'},{html:'42'}]}],style:{headerBg:'#1e2a3a',headerColor:'#ffffff',borderColor:'#999999',borderWidth:1,fontSize:20}}
            ];
            els.push({id:'pic',type:'image',x:980,y:60,w:200,h:120,rotation:0,opacity:1,src:c.toDataURL('image/png'),fit:'fill',radius:0});
            const d=JSON.parse(JSON.stringify(window.bento.doc));
            d.slides=[{id:'s1',background:'#f4f1ea',notes:'',transition:'none',elements:els}];
            window.bento.loadDoc(JSON.stringify(d));
            return true
        })()"##,
    )?;
    if loaded != true {
        return Err(invalid("svg-export rig could not load its deck"));
    }
    thread::sleep(Duration::from_millis(500));

    println!("\n1. native, well-formed\n");
    key(&mut page, "Escape", "Escape", 27, None)?;
    thread::sleep(Duration::from_millis(200));
    let svg = String::from_utf8_lossy(&download(&mut page, &dir, "SVG")?).into_owned();
    let parsed = page.evaluate(&format!(
        "(()=>{{const d=new DOMParser().parseFromString({},'image/svg+xml');const count=(sel)=>d.querySelectorAll(sel).length;return {{error:d.querySelector('parsererror')?.textContent??null,root:d.documentElement.localName,foreign:count('foreignObject'),html:[...d.querySelectorAll('*')].filter((e)=>e.namespaceURI==='http://www.w3.org/1999/xhtml').length,texts:[...d.querySelectorAll('text')].map((t)=>t.textContent),images:count('image'),gradients:count('linearGradient'),filters:count('filter feGaussianBlur'),groups:[...d.querySelectorAll('g[data-el-id]')].map((g)=>[g.getAttribute('data-el-id'),g.getAttribute('transform')]),flips:[...d.querySelectorAll('g[transform*=\"scale(-1 1)\"]')].length,shapes:count('path, rect, ellipse, circle, polygon, line')}}}})()",
        json!(svg)
    ))?;
    let error = parsed["error"].as_str().unwrap_or("");
    check(
        &mut results,
        error.is_empty() && parsed["root"] == "svg",
        format!(
            "the file parses as SVG ({})",
            if error.is_empty() {
                "no parser error"
            } else {
                error
            }
        ),
    );
    check(
        &mut results,
        parsed["foreign"] == 0 && parsed["html"] == 0,
        format!(
            "no <foreignObject>, no HTML ({}, {})",
            parsed["foreign"], parsed["html"]
        ),
    );
    check(
        &mut results,
        parsed["images"] == 2,
        format!("the picture and the formula are the two <image>s — MathML has no vector form a design tool reads ({})", parsed["images"]),
    );
    check(
        &mut results,
        !svg.contains("<math"),
        "no MathML is left in the file",
    );
    check(
        &mut results,
        parsed["gradients"].as_i64().unwrap_or(0) >= 1
            && parsed["filters"].as_i64().unwrap_or(0) >= 1,
        format!(
            "the gradient fill and the shadow are SVG defs ({} gradient, {} blur)",
            parsed["gradients"], parsed["filters"]
        ),
    );
    check(
        &mut results,
        parsed["shapes"].as_i64().unwrap_or(0) >= 8,
        format!(
            "shapes, the svg element and the table's boxes are vector primitives ({})",
            parsed["shapes"]
        ),
    );

    println!("\n2. groups, transforms, words\n");
    let groups: std::collections::BTreeMap<String, String> = parsed["groups"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|pair| {
                    Some((
                        pair[0].as_str()?.to_string(),
                        pair[1].as_str().unwrap_or("").to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let all_groups = groups.keys().cloned().collect::<Vec<_>>().join(", ");
    check(
        &mut results,
        [
            "card", "oval", "tri", "title", "list", "turned", "pic", "logo", "tab",
        ]
        .iter()
        .all(|id| groups.contains_key(*id)),
        format!("every element is a group of its own ({all_groups})"),
    );
    let oval = groups.get("oval").map(String::as_str).unwrap_or("");
    check(
        &mut results,
        regex::Regex::new(r"translate\(460 80\) rotate\(30 120 70\)")
            .map_err(invalid)?
            .is_match(oval),
        format!("the ellipse turns about its own centre in slide coordinates ({oval})"),
    );
    check(
        &mut results,
        parsed["flips"].as_i64().unwrap_or(0) >= 1,
        "the mirrored triangle carries its mirror as a transform",
    );
    let words = parsed["texts"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    check(
        &mut results,
        [
            "Turned", "text", "Native", "vectors", "design", "wrapped", "lines", "First", "Second",
            "Region", "Sales", "North", "42",
        ]
        .iter()
        .all(|w| words.contains(w)),
        "every word is in a <text>, the table's too",
    );
    let title_runs = page.evaluate(&format!(
        "(()=>{{const d=new DOMParser().parseFromString({},'image/svg+xml');return [...d.querySelectorAll('g[data-el-id=\"title\"] text')].map((t)=>+t.getAttribute('y'))}})()",
        json!(svg)
    ))?;
    let baselines = title_runs
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_f64().map(|n| n.round() as i64))
                .collect::<std::collections::BTreeSet<_>>()
        })
        .unwrap_or_default();
    check(
        &mut results,
        baselines.len() >= 2,
        format!(
            "the wrapped title keeps its line breaks ({:?} as baselines)",
            baselines
        ),
    );
    let bullets = parsed["texts"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|v| v.as_str().unwrap_or("").trim() == "•")
                .count()
        })
        .unwrap_or(0);
    check(
        &mut results,
        bullets == 2,
        format!("the list keeps both bullets ({bullets})"),
    );
    check(
        &mut results,
        svg.contains("font-weight=\"700\""),
        "the bold run stays bold",
    );
    check(
        &mut results,
        svg.contains("font-style=\"italic\""),
        "the italic run stays italic",
    );
    let turned = groups.get("turned").map(String::as_str).unwrap_or("");
    check(
        &mut results,
        regex::Regex::new(r"translate\(700 520\) rotate\(-12 180 30\)")
            .map_err(invalid)?
            .is_match(turned),
        format!("a turned text is measured unturned and turned back as a transform ({turned})"),
    );

    println!("\n3. it looks like the slide\n");
    let png = download(&mut page, &dir, "PNG 1×")?;
    let cmp = page.evaluate(&format!(
        "(async()=>{{const load=async(src)=>{{const i=new Image();i.src=src;await i.decode();return i}};const draw=(img,w,h)=>{{const c=document.createElement('canvas');c.width=w;c.height=h;const g=c.getContext('2d');g.drawImage(img,0,0,w,h);return g.getImageData(0,0,w,h).data}};const ref=await load('data:image/png;base64,{}');const W=ref.width,H=ref.height;const a=draw(ref,W,H);const b=draw(await load('data:image/svg+xml;charset=utf-8,'+encodeURIComponent({})),W,H);let off=0,blankOff=0;const bg=[0xf4,0xf1,0xea];for(let i=0;i<a.length;i+=4){{const d=Math.max(Math.abs(a[i]-b[i]),Math.abs(a[i+1]-b[i+1]),Math.abs(a[i+2]-b[i+2]));if(d>48)off++;if(Math.max(Math.abs(a[i]-bg[0]),Math.abs(a[i+1]-bg[1]),Math.abs(a[i+2]-bg[2]))>48)blankOff++}}return {{off:off/(W*H),blank:blankOff/(W*H),W,H}}}})()",
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &png),
        json!(svg)
    ))?;
    let blank = cmp["blank"].as_f64().unwrap_or(0.0);
    let off = cmp["off"].as_f64().unwrap_or(1.0);
    check(
        &mut results,
        blank > 0.12,
        format!("the slide is far from blank — {:.1}% of it differs from its background, so the comparison has teeth", blank * 100.0),
    );
    check(
        &mut results,
        off < 0.005,
        format!("the SVG drawn as an <img> matches the slide's render: {:.2}% of {}×{} pixels differ (glyph and hairline edges), under 0.5%", off * 100.0, cmp["W"], cmp["H"]),
    );

    println!("\n4. what spills past an element's box\n");
    let point = page.evaluate(
        "(()=>{const e=document.querySelector('.ed-stage-scale [data-el-id=\"card\"]');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()",
    )?;
    let (Some(cx), Some(cy)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid("missing card element"));
    };
    click_xy(&mut page, cx, cy)?;
    thread::sleep(Duration::from_millis(250));
    let (cw, ch) = png_size(&download(&mut page, &dir, "PNG 1×")?);
    check(
        &mut results,
        cw >= 320 + 2 * 72 && ch >= 200 + 60 + 84,
        format!(
            "the shadowed card's PNG frames its shadow and stroke ({}×{}, box 320×200)",
            cw, ch
        ),
    );
    let card_svg = String::from_utf8_lossy(&download(&mut page, &dir, "SVG")?).into_owned();
    let viewbox = regex::Regex::new(r##"viewBox="([^"]+)""##)
        .map_err(invalid)?
        .captures(&card_svg)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();
    let vb = viewbox
        .split(' ')
        .filter_map(|v| v.parse::<f64>().ok())
        .collect::<Vec<_>>();
    check(
        &mut results,
        vb.get(2).copied().map(|v| v.round() as u32) == Some(cw)
            && vb.get(3).copied().map(|v| v.round() as u32) == Some(ch),
        format!("the SVG frames the same spill ({viewbox})"),
    );
    let found = exceptions(&mut page);
    check(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", found.join(" | "))
        },
    );
    page.command("Page.close", json!({}))?;
    let _ = fs::remove_dir_all(&dir);

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-svg-export-browser",
                "shell":shell_url,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
                "checks":results.len(),
                "passed":passed,
                "failed":failed
            }))
            .map_err(invalid)?
        );
    }
    println!("\n{passed}/{} checks passed", results.len());
    if failed > 0 {
        return Err(invalid(format!(
            "{failed} slides svg-export browser checks failed"
        )));
    }
    println!(
        "slides SVG export: native vectors, transforms, pixel parity with PNG and shadow spill"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_svg_export_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-svg-export-browser"));
        assert!(!handles("test-slides-save-copy-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(
            png_size(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0]),
            (256, 512)
        );
    }
}
