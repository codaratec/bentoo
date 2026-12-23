// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged spaces Rust-query rig.
//! Regional calendar boundaries, real Filter UI clauses, WASM fault recovery,
//! undo/redo and offline save/reopen drive the one own spaces query module.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-spaces-rust-query-browser.mjs";
const PIN: &str = "42befe73e9d8d67eb3797beb93cbf88aff4efcfddfbd23c6f360cae144a4c13d";
const SHELL: &str = "spaces/dist-single/bentoo_spaces.bento.html";
const FIXTURE: &str = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const prop=(page,key,value)=>({id:`${page}-${key}`,type:'prop',key,value,html:`${key}: ${value}`});const issue=(n,state,estimate,text)=>({id:`p${n}`,title:`${state==='open'?'Open':'Done'} ${n===7?'seven':n===8?'eight':'nine'}`,blocks:[prop(`p${n}`,'status',state),prop(`p${n}`,'due',`2026-03-0${n}`),prop(`p${n}`,'estimate',estimate),prop(`p${n}`,'tags',['a']),prop(`p${n}`,'text',text)]});const view=(id,filter)=>({id,type:'view',html:id,layout:'table',filter});d.fields=[{key:'status',label:'Status',vt:'select',options:[{id:'open',label:'Open',group:'started'},{id:'done',label:'Done',group:'done'}]},{key:'due',label:'Due',vt:'date'},{key:'estimate',label:'Estimate',vt:'number'},{key:'tags',label:'Tags',vt:'labels',options:[{id:'a',label:'ΟΣ'}]},{key:'text',label:'Text',vt:'text'}];d.pages=[{id:'board',title:'Queries',blocks:[view('v-today',{where:[{key:'due',op:'in',v:'today'}]}),view('v-week',{where:[{key:'due',op:'in',v:'week'}]}),view('v-greek',{open:true,where:[{key:'tags',op:'contains',v:'ος'}]}),view('v-any',{any:true,is:{status:['open']},where:[{key:'estimate',op:'gt',v:1000},{key:'estimate',op:'newer-rule'}]}),view('v-all',{where:[{key:'estimate',op:'gt',v:2},{key:'text',op:'notContains',v:'draft'}]}),view('v-edit',{})]},issue(7,'open',1,'Published'),issue(8,'done',5,'draft'),issue(9,'open',10,'Published')];d.home='board';window.bento.loadDoc(JSON.stringify(d));location.hash='#p/board';return true})()"#;
const PROXY: &str = r#"const Original=WebAssembly.Instance;
WebAssembly.Instance=function(...args){
 const instance=Reflect.construct(Original,args),ex=instance.exports,decoder=new TextDecoder(),probe=window.__queryProbe;
 probe.instances++;
 probe.raw=request=>{
  const bytes=new TextEncoder().encode(JSON.stringify(request)),ptr=ex.bentoo_alloc(bytes.length);
  new Uint8Array(ex.memory.buffer,ptr,bytes.length).set(bytes);
  let result,len;
  try{result=ex.bentoo_dispatch(ptr,bytes.length);len=ex.bentoo_result_len();return JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer,result,len)))}
  finally{ex.bentoo_free(ptr,bytes.length);if(len)ex.bentoo_free(result,len)}
 };
 return{exports:{...ex,bentoo_dispatch(ptr,len){
  const request=JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer,ptr,len)));
  if(request.op==='spaces.query.start')probe.starts.push({mode:request.mode,rows:request.rows.length,keys:Object.keys(request),valueKeys:request.rows.map(r=>Object.keys(r))});
  const result=ex.bentoo_dispatch(ptr,len),size=ex.bentoo_result_len();
  const reply=JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer,result,size)));
  if(!reply.ok)probe.failed.push({op:request.op,error:reply.error});
  if(probe.loseAdvance&&request.op==='spaces.query.advance'){
   probe.loseAdvance=false;probe.lost=true;ex.bentoo_free(result,size);throw new Error('test: lost real query response')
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
        return Err(invalid("spaces Rust query original source changed; review its complete body before updating the pin"));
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

fn init(locale: &str, unavailable: bool) -> String {
    let body = if unavailable {
        "window.WebAssembly=undefined;return;"
    } else {
        PROXY
    };
    format!(
        "(()=>{{Object.defineProperty(navigator,'language',{{get:()=>{}}});Object.defineProperty(navigator,'languages',{{get:()=>[{}]}});localStorage.setItem('bento-auto-check','off');localStorage.removeItem('bento-lang');const OriginalDate=Date,fixed=OriginalDate.parse('2026-03-08T06:30:00Z');window.Date=new Proxy(OriginalDate,{{construct(target,args,NewTarget){{return Reflect.construct(target,args.length?args:[fixed],NewTarget)}},apply(){{return new OriginalDate(fixed).toString()}},get(target,key){{return key==='now'?()=>fixed:Reflect.get(target,key)}}}});window.__savedQueryFiles=[];window.showSaveFilePicker=async()=>({{name:'query.bento.html',async createWritable(){{return{{async write(blob){{window.__savedQueryFiles.push(await blob.text())}},async close(){{}}}}}}}});const probe=window.__queryProbe={{instances:0,starts:[],failed:[],loseAdvance:false,lost:false}};{}}})()",
        json!(locale),
        json!(locale),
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
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale":locale}))?;
    page.command(
        "Emulation.setTimezoneOverride",
        json!({"timezoneId":timezone}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":init(locale, unavailable)}),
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

fn select(page: &mut Page, index: usize, value: &str) -> io::Result<()> {
    let ok = page.evaluate(&format!(
        "(()=>{{const s=document.querySelectorAll('.sp-pop select')[{index}];if(!s)return false;s.value={};s.dispatchEvent(new Event('input',{{bubbles:true}}));s.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        json!(value)
    ))? == true;
    if !ok {
        return Err(invalid(format!("missing select {index}")));
    }
    thread::sleep(Duration::from_millis(80));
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

fn ids(page: &mut Page, id: &str) -> io::Result<Vec<String>> {
    let value = page.evaluate(&format!(
        "[...document.querySelectorAll('[data-block-id=\"{id}\"] .sp-view-cellink')].map(n=>n.dataset.page)"
    ))?;
    Ok(value
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

fn stats(page: &mut Page) -> io::Result<Value> {
    page.evaluate("window.__queryProbe.raw({op:'spaces.query.stats'})")
}

pub fn handles(command: &str) -> bool {
    command == "test-spaces-rust-query-browser"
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
        std::env::temp_dir().join(format!("bentoo-spaces-rust-query-{}", std::process::id()));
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
        (
            "en-US",
            "America/Los_Angeles",
            vec!["p7"],
            vec!["p7"],
            false,
        ),
        (
            "de-DE",
            "Europe/Berlin",
            vec!["p8"],
            vec!["p7", "p8"],
            false,
        ),
        (
            "en-US",
            "Pacific/Kiritimati",
            vec!["p8"],
            vec!["p8", "p9"],
            false,
        ),
        ("de-DE", "Europe/Berlin", vec!["p8"], vec!["p7", "p8"], true),
    ] {
        let (locale, timezone, today, week, unavailable) = scenario;
        println!("\n{locale} / {timezone} (unavailable={unavailable})");
        let mut page = open(&browser, &url, locale, timezone, unavailable)?;
        let identity = page.evaluate("window.bento.doc.docId")?;
        page.evaluate(&format!("{FIXTURE};true"))?;
        page.wait("!!document.querySelector('[data-block-id=\"v-edit\"] .sp-view-cellink')")?;
        eq(
            &mut results,
            json!(ids(&mut page, "v-today")?),
            json!(today),
            format!("{timezone}: local today at one global instant"),
        );
        eq(
            &mut results,
            json!(ids(&mut page, "v-week")?),
            json!(week),
            format!("{locale}/{timezone}: local weekday and regional week start"),
        );
        eq(
            &mut results,
            json!(ids(&mut page, "v-greek")?),
            json!(["p7", "p9"]),
            "readable option label + host final-sigma folding + independent open constraint",
        );
        eq(
            &mut results,
            json!(ids(&mut page, "v-any")?),
            json!(["p7", "p9"]),
            "unknown OR is a superset while is remains independent",
        );
        eq(
            &mut results,
            json!(ids(&mut page, "v-all")?),
            json!(["p9"]),
            "numeric AND case-insensitive negative contains",
        );
        let banner = page.evaluate("[...document.querySelectorAll('[data-block-id=\"v-any\"] *')].some(e=>e.textContent.trim()==='A filter here is newer than this build and was not applied.')")? == true;
        check(&mut results, banner, "unknown rule banner remains visible");
        eq(
            &mut results,
            page.evaluate("window.bento.doc.docId")?,
            identity.clone(),
            "view selection preserves document identity",
        );

        if !unavailable {
            let probe = page.evaluate("({instances:window.__queryProbe.instances,starts:window.__queryProbe.starts,sessions:window.__queryProbe.raw({op:'spaces.query.stats'}).sessions})")?;
            eq(
                &mut results,
                probe["instances"].clone(),
                json!(1),
                "spaces query shares only its own independent WASM",
            );
            let filtered = probe["starts"]
                .as_array()
                .map(|a| a.iter().any(|s| s["mode"] == "filter" && s["rows"] == 3))
                .unwrap_or(false);
            check(
                &mut results,
                filtered,
                "real view batches all rows in one Rust request",
            );
            let clean = probe["starts"]
                .as_array()
                .map(|a| {
                    a.iter().all(|s| {
                        let bad_key = s["keys"]
                            .as_array()
                            .map(|k| {
                                k.iter().any(|v| {
                                    ["doc", "pages", "blocks"].contains(&v.as_str().unwrap_or(""))
                                })
                            })
                            .unwrap_or(true);
                        let value_keys = s["valueKeys"]
                            .as_array()
                            .map(|rows| {
                                rows.iter().all(|r| {
                                    r.as_array().is_some_and(|keys| {
                                        keys.len() == 2 && keys[0] == "title" && keys[1] == "values"
                                    })
                                })
                            })
                            .unwrap_or(false);
                        !bad_key && value_keys
                    })
                })
                .unwrap_or(false);
            check(
                &mut results,
                clean,
                "no whole document or page body crosses query ABI",
            );
            eq(
                &mut results,
                probe["sessions"].clone(),
                json!(0),
                "all UI query handles disposed",
            );
        } else {
            eq(
                &mut results,
                page.evaluate("window.__queryProbe.instances")?,
                json!(0),
                "old browser compatibility uses no WASM",
            );
        }

        // The actual Filter menu writes a condition, not an API-injected result.
        click(
            &mut page,
            "document.querySelector('[data-block-id=\"v-edit\"] [data-view-filter]')",
        )?;
        click(&mut page, "[...document.querySelectorAll('[role=menuitem]')].find(e=>e.textContent.trim()==='Add condition')")?;
        select(&mut page, 0, ":title")?;
        select(&mut page, 1, "contains")?;
        fill(&mut page, "document.querySelector('.sp-pop input')", "nine")?;
        click(&mut page, "[...document.querySelectorAll('.sp-pop button')].find(e=>e.textContent.trim()==='Add condition')")?;
        eq(
            &mut results,
            json!(ids(&mut page, "v-edit")?),
            json!(["p9"]),
            "Filter popover clause applies in real rendered view",
        );
        page.evaluate("window.bento.undo();true")?;
        eq(
            &mut results,
            json!(ids(&mut page, "v-edit")?),
            json!(["p7", "p8", "p9"]),
            "one Undo removes the filter condition",
        );
        page.evaluate("window.bento.redo();true")?;
        eq(
            &mut results,
            json!(ids(&mut page, "v-edit")?),
            json!(["p9"]),
            "Redo restores the same query selection",
        );

        if !unavailable {
            page.evaluate("window.__queryProbe.loseAdvance=true;true")?;
            click(
                &mut page,
                "document.querySelector('[data-block-id=\"v-edit\"] [data-view-filter]')",
            )?;
            click(&mut page, "[...document.querySelectorAll('[role=menuitem]')].find(e=>e.textContent.trim()==='Clear filter')")?;
            eq(
                &mut results,
                json!(ids(&mut page, "v-greek")?),
                json!(["p7", "p9"]),
                "lost real advance result replays the complete legacy selection",
            );
            eq(
                &mut results,
                page.evaluate("window.__queryProbe.lost")?,
                json!(true),
                "lost response injected after real Rust state mutation",
            );
            eq(
                &mut results,
                stats(&mut page)?["sessions"].clone(),
                json!(0),
                "lost live response leaves no retained session",
            );
            page.evaluate("window.bento.undo();true")?;
            eq(
                &mut results,
                json!(ids(&mut page, "v-edit")?),
                json!(["p9"]),
                "subsequent query operation recovers Rust execution",
            );
            eq(
                &mut results,
                page.evaluate("window.__queryProbe.failed")?,
                json!([]),
                "ordinary query requests have no ABI error",
            );
        }
        if timezone == "America/Los_Angeles" {
            press(&mut page, "s", "KeyS", 83, Some("s"), 2)?;
            page.wait("window.__savedQueryFiles.length>0")?;
            let html = page
                .evaluate("window.__savedQueryFiles.at(-1)")?
                .as_str()
                .unwrap_or("")
                .to_string();
            let saved = dir.join("spaces-query-reopen.bento.html");
            fs::write(&saved, &html)?;
            errors.extend(exceptions(&mut page));
            network.extend(page.take_mock_log());
            page.command("Page.close", json!({}))?;
            let saved_url = reqwest::Url::from_file_path(&saved)
                .map_err(|_| invalid("invalid saved path"))?
                .to_string();
            let mut reopened = open(&browser, &saved_url, locale, timezone, unavailable)?;
            reopened
                .wait("!!document.querySelector('[data-block-id=\"v-edit\"] .sp-view-cellink')")?;
            eq(
                &mut results,
                json!(ids(&mut reopened, "v-edit")?),
                json!(["p9"]),
                "saved query survives single-file offline reopen",
            );
            eq(
                &mut results,
                reopened.evaluate("window.bento.doc.docId")?,
                identity,
                "save/reopen preserves original document identity",
            );
            errors.extend(exceptions(&mut reopened));
            network.extend(reopened.take_mock_log());
            reopened.command("Page.close", json!({}))?;
        } else {
            errors.extend(exceptions(&mut page));
            network.extend(page.take_mock_log());
            page.command("Page.close", json!({}))?;
        }
    }
    eq(
        &mut results,
        json!(errors),
        json!([]),
        "all browser flows have no uncaught errors",
    );
    eq(
        &mut results,
        json!(network),
        json!([]),
        "queries and reload remain offline",
    );

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-spaces-rust-query-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
