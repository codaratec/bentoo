// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged spaces Rust-calculator rig.
//! Three browser locales/timezones drive derived answers, trusted edits,
//! ghost preview, scoped undo/redo, WASM fault recovery and offline reopen.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-spaces-rust-calc-browser.mjs";
const PIN: &str = "bada127d0ce65a468277a2fa261c9e7f46ce7cb566eb2e6e0777de4a8cd33d92";
const SHELL: &str = "spaces/dist-single/bentoo_spaces.bento.html";
const SEED: &str = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.pages=[{id:'notes',title:'Rust calculator',blocks:[['def','budget = 5000'],['percent','budget * 0.3 ='],['a','120'],['b','45'],['c','350'],['sum','sum above ='],['unit','2 km in m ='],['clock','9:30 + 45 min ='],['date','2026-03-08 + 1 week ='],['ghost','2 * 3']].map(([id,html])=>({id,type:'p',html}))}];d.home='notes';window.bento.loadDoc(JSON.stringify(d));location.hash='#p/notes';return true})()"#;
const PROXY: &str = r#"const Original=WebAssembly.Instance;
WebAssembly.Instance=function(...args){
 const instance=Reflect.construct(Original,args),ex=instance.exports,decoder=new TextDecoder(),probe=window.__calcProbe;
 probe.instances++;
 return{exports:{...ex,bentoo_dispatch(ptr,len){
  const request=JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer,ptr,len)));
  const result=ex.bentoo_dispatch(ptr,len),size=ex.bentoo_result_len();
  if(request.op==='spaces.calc'){
   probe.requests++;
   const reply=JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer,result,size)));
   if(!reply.ok)probe.failed.push(reply.error);
   if(probe.lose){probe.lose=false;probe.lost=true;ex.bentoo_free(result,size);throw new Error('test: lost calculator reply')}
  }
  return result
 }}}
};
Object.setPrototypeOf(WebAssembly.Instance,Original);WebAssembly.Instance.prototype=Original.prototype;"#;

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
        return Err(invalid("spaces Rust calculator original source changed; review its complete body before updating the pin"));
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

fn eq(results: &mut Vec<(bool, String)>, got: Value, want: Value, message: impl Into<String>) {
    check(
        results,
        got == want,
        format!("{} (got {}, want {})", message.into(), got, want),
    );
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn init(unavailable: bool) -> String {
    let body = if unavailable {
        "window.WebAssembly=undefined;return;"
    } else {
        PROXY
    };
    format!(
        "(()=>{{localStorage.setItem('bento-auto-check','off');localStorage.removeItem('bento-lang');window.__calcFiles=[];window.showSaveFilePicker=async()=>({{name:'calc.bento.html',async createWritable(){{return{{async write(blob){{window.__calcFiles.push(await blob.text())}},async close(){{}}}}}}}});window.__calcProbe={{instances:0,requests:0,failed:[],lose:false,lost:false}};{}}})()",
        body
    )
}

fn open(
    browser: &Browser,
    url: &str,
    locale: &str,
    timezone: &str,
    unavailable: bool,
) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Emulation.setLocaleOverride", json!({"locale":locale}))?;
    page.command(
        "Emulation.setTimezoneOverride",
        json!({"timezoneId":timezone}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":init(unavailable)}),
    )?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait("!!window.bento?.doc")?;
    Ok(page)
}

fn center(page: &mut Page, expression: &str) -> io::Result<(f64, f64)> {
    let point = page.evaluate(&format!(
        "(()=>{{const e={};if(!e)return null;e.scrollIntoView({{block:'nearest',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        expression
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element: {expression}")));
    };
    Ok((x, y))
}

fn click(page: &mut Page, expression: &str) -> io::Result<()> {
    let (x, y) = center(page, expression)?;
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
    thread::sleep(Duration::from_millis(120));
    Ok(())
}

fn press(
    page: &mut Page,
    key: &str,
    code: &str,
    number: u32,
    text: Option<&str>,
    modifiers: u32,
) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":key,"code":code,
            "windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number,"modifiers":modifiers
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

fn fill(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    click(page, selector)?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"rawKeyDown","key":"a","code":"KeyA","windowsVirtualKeyCode":65,
            "nativeVirtualKeyCode":65,"modifiers":2
        }),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp","key":"a","code":"KeyA","windowsVirtualKeyCode":65,
            "nativeVirtualKeyCode":65,"modifiers":0
        }),
    )?;
    page.command("Input.insertText", json!({"text":text}))?;
    thread::sleep(Duration::from_millis(80));
    Ok(())
}

fn answer(page: &mut Page, id: &str) -> io::Result<String> {
    let value = page.evaluate(&format!(
        "document.querySelector('[data-block-id=\"{id}\"] .sp-ans')?.textContent??''"
    ))?;
    Ok(value.as_str().unwrap_or("").to_string())
}

pub fn handles(command: &str) -> bool {
    command == "test-spaces-rust-calc-browser"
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
    let dir: PathBuf =
        std::env::temp_dir().join(format!("bentoo-spaces-rust-calc-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let shell = root.join(SHELL);
    let url = reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string();
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut errors = Vec::new();
    let mut network = Vec::new();

    for scenario in [
        ("zh-CN", "Asia/Shanghai", false),
        ("en-US", "America/Los_Angeles", false),
        ("de-DE", "Europe/Berlin", true),
    ] {
        let (locale, timezone, unavailable) = scenario;
        println!("\n{locale} / {timezone} (unavailable={unavailable})");
        let mut page = open(&browser, &url, locale, timezone, unavailable)?;
        let identity = page.evaluate("window.bento.doc.docId")?;
        page.evaluate(&format!("{SEED};true"))?;
        page.wait("!!document.querySelector('[data-block-id=\"percent\"] .sp-ans')")?;
        eq(
            &mut results,
            page.evaluate("window.bento.i18n.locale()")?,
            json!("en"),
            "English app locale in foreign browser",
        );
        eq(
            &mut results,
            json!(answer(&mut page, "percent")?),
            json!("1,500"),
            "Rust variable/percent answer",
        );
        eq(
            &mut results,
            json!(answer(&mut page, "sum")?),
            json!("515"),
            "contiguous figures",
        );
        eq(
            &mut results,
            json!(answer(&mut page, "unit")?),
            json!("2,000 m"),
            "unit conversion",
        );
        eq(
            &mut results,
            json!(answer(&mut page, "clock")?),
            json!("10:15"),
            "clock math",
        );
        eq(
            &mut results,
            json!(answer(&mut page, "date")?),
            json!("2026-03-15"),
            "local-calendar date math",
        );
        eq(
            &mut results,
            page.evaluate("window.bento.calc('budget * 0.3','notes')")?,
            json!({"value":1500,"text":"1,500"}),
            "public API uses same native page context",
        );

        fill(
            &mut page,
            "document.querySelector('[data-edit=\"def\"]')",
            "budget = 6000",
        )?;
        press(&mut page, "Tab", "Tab", 9, None, 0)?;
        eq(
            &mut results,
            page.evaluate("window.bento.calc('budget * 0.3','notes')")?,
            json!({"value":1800,"text":"1,800"}),
            "trusted edit updates native context immediately",
        );
        click(&mut page, "document.querySelector('.sp-readtoggle')")?;
        eq(
            &mut results,
            json!(answer(&mut page, "percent")?),
            json!("1,800"),
            "reading view derives downstream answers",
        );
        click(&mut page, "document.querySelector('.sp-readtoggle')")?;
        page.evaluate("window.bento.undo();true")?;
        eq(
            &mut results,
            json!(answer(&mut page, "percent")?),
            json!("1,500"),
            "existing scoped undo restores definition",
        );
        page.evaluate("window.bento.redo();true")?;
        eq(
            &mut results,
            json!(answer(&mut page, "percent")?),
            json!("1,800"),
            "redo recalculates answer",
        );

        fill(
            &mut page,
            "document.querySelector('[data-edit=\"ghost\"]')",
            "2 * 4",
        )?;
        page.wait("!!document.querySelector('.sp-preview')")?;
        let preview = page
            .evaluate("document.querySelector('.sp-preview')?.textContent??''")?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            preview.contains('8'),
            format!("native ghost preview ({preview})"),
        );
        press(&mut page, "Tab", "Tab", 9, None, 0)?;
        page.wait("!!document.querySelector('[data-block-id=\"ghost\"] .sp-ans')")?;
        eq(
            &mut results,
            json!(answer(&mut page, "ghost")?),
            json!("8"),
            "Tab commits the expression",
        );
        let source = page.evaluate("(()=>{const b=window.bento.doc.pages[0].blocks.find(b=>b.id==='ghost');return {eq:b.html.includes('='),derived:b.html.includes('8')}})()")?;
        check(
            &mut results,
            source["eq"] == true && source["derived"] == false,
            "document retains source, not derived result",
        );

        if !unavailable {
            let probe =
                page.evaluate("({...window.__calcProbe,stats:window.bento.calcRuntime()})")?;
            eq(
                &mut results,
                probe["instances"].clone(),
                json!(1),
                "exactly one own application module",
            );
            check(
                &mut results,
                probe["requests"].as_u64().unwrap_or(0) > 50,
                "actual UI calls enter Rust",
            );
            eq(
                &mut results,
                probe["stats"]["compatibility"].clone(),
                json!(0),
                "ordinary UI has no compatibility calls",
            );
            eq(
                &mut results,
                probe["failed"].clone(),
                json!([]),
                "no native refusal",
            );
            page.evaluate("window.__calcProbe.lose=true;true")?;
            eq(
                &mut results,
                page.evaluate("window.bento.calc('2^10')")?,
                json!({"value":1024,"text":"1,024"}),
                "lost native reply recovers complete original expression",
            );
            eq(
                &mut results,
                page.evaluate("window.__calcProbe.lost")?,
                json!(true),
                "real reply fault injected",
            );
            eq(
                &mut results,
                page.evaluate("window.bento.calc('2^11')")?,
                json!({"value":2048,"text":"2,048"}),
                "same native instance remains usable",
            );
        } else {
            eq(
                &mut results,
                page.evaluate("window.__calcProbe.instances")?,
                json!(0),
                "unsupported browser preserves features",
            );
        }
        eq(
            &mut results,
            page.evaluate("window.bento.doc.docId")?,
            identity.clone(),
            "identity never changes",
        );
        press(&mut page, "s", "KeyS", 83, Some("s"), 2)?;
        page.wait("window.__calcFiles.length>0")?;
        let html = page
            .evaluate("window.__calcFiles.at(-1)")?
            .as_str()
            .unwrap_or("")
            .to_string();
        let saved = dir.join(format!(
            "spaces-calc-{}.bento.html",
            timezone.replace('/', "-")
        ));
        fs::write(&saved, &html)?;
        errors.extend(exceptions(&mut page));
        network.extend(page.take_mock_log());
        page.command("Page.close", json!({}))?;

        let saved_url = reqwest::Url::from_file_path(&saved)
            .map_err(|_| invalid("invalid saved path"))?
            .to_string();
        let mut reopened = open(&browser, &saved_url, locale, timezone, unavailable)?;
        reopened.wait("!!document.querySelector('[data-block-id=\"percent\"] .sp-ans')")?;
        eq(
            &mut results,
            json!(answer(&mut reopened, "percent")?),
            json!("1,800"),
            "single file save/reopen recalculates",
        );
        eq(
            &mut results,
            reopened.evaluate("window.bento.doc.docId")?,
            identity,
            "saved identity preserved",
        );
        errors.extend(exceptions(&mut reopened));
        network.extend(reopened.take_mock_log());
        reopened.command("Page.close", json!({}))?;
    }
    eq(&mut results, json!(errors), json!([]), "no uncaught errors");
    eq(
        &mut results,
        json!(network),
        json!([]),
        "no network/Node runtime",
    );

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-spaces-rust-calc-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
