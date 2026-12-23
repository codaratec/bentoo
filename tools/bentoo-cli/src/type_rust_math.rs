// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged type Rust-math fidelity rig.
//! Real CSS, offline fonts, a pinned TypeScript typesetter oracle erased with
//! SWC, WebAssembly.Instance instrumentation and save/reopen are all exercised
//! through Chrome DevTools Protocol without Node or Playwright.
use crate::browser::{Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-type-rust-math-browser.mjs";
const PIN: &str = "fa0c76e4670f996694723276b2acd2101793e6e5673b65e67cac3b91d6e6a219";
const ORACLES: &[(&str, &str)] = &[
    (
        "type/src/math/symbols-compat.ts",
        "a302b4a75eb7b3eab3489cab764be173a3b7f0f539cd735de1c5dc93f1a5e3d3",
    ),
    (
        "type/src/math/parse-compat.ts",
        "be86ac5f662c06024e831ddb288f1173e6466334c64144c23680bfa988559e33",
    ),
    (
        "type/src/math/layout-compat.ts",
        "1fbca4d549bcefef3665702742d28b5b3d1e7974f5954a45722a37372a3691d8",
    ),
];
const SHELL: &str = "type/dist-single/Bento_Type.bento.html";
const EXAMPLES: &[&str] = &[
    "\\frac{a_i}{\\sqrt{x^2+1}}",
    "\\sum_{i=1}^{n}\\frac{i}{2}",
    "\\begin{pmatrix}a&b\\\\c&d\\end{pmatrix}",
    "\\left[\\frac ab\\right]",
    "\\hat{x}+\\overline y+\\mathbb{R}",
    "\\unknown{x}",
];
const CHANGED: &str = "\\frac{x_1}{\\sqrt{a+b}}";
const INLINE: &str = "\\frac{a}{b} + x^2";
const INIT: &str = r##"(()=>{
  localStorage.setItem('bento-auto-check','off');localStorage.removeItem('bento-lang');
  window.__mathWrites=[];
  window.showSaveFilePicker=async()=>({name:'math.bento.html',async createWritable(){return{async write(blob){window.__mathWrites.push(await blob.text())},async close(){}}}});
  const probe=window.__mathProbe={instances:0,renderCalls:0,refused:[],lose:false,lost:false};
  if(UNAVAILABLE){window.WebAssembly=undefined;return}
  const Original=WebAssembly.Instance;
  WebAssembly.Instance=function(...args){
    const instance=Reflect.construct(Original,args),ex=instance.exports,decoder=new TextDecoder();
    probe.instances++;
    return {exports:{...ex,bentoo_dispatch(ptr,len){
      const req=JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer,ptr,len)));
      if(req.op==='type.math.render')probe.renderCalls++;
      const result=ex.bentoo_dispatch(ptr,len),size=ex.bentoo_result_len();
      const reply=JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer,result,size)));
      if(!reply.ok)probe.refused.push({op:req.op,error:reply.error});
      if(probe.lose&&req.op==='type.math.render'){
        probe.lose=false;probe.lost=true;ex.bentoo_free(result,size);
        throw new Error('test: lost real formula reply')
      }
      return result
    }}}
  };
  Object.setPrototypeOf(WebAssembly.Instance,Original);WebAssembly.Instance.prototype=Original.prototype
})()"##;
const COMPARE: &str = r##"window.__mathCompare=(selector,src,display)=>{
  const expected=window.__originalRenderMath(src,{display}),actual=document.querySelector(selector);
  if(!actual)return null;
  const probe=document.createElement('span');probe.className=actual.className;
  probe.setAttribute('data-bento-transient','');
  probe.innerHTML='\u200b'+expected.html;
  const canonical=probe.innerHTML;
  probe.style.cssText=`position:absolute;visibility:hidden;left:-10000px;width:${actual.getBoundingClientRect().width}px`;
  actual.parentElement.appendChild(probe);
  const a=actual.getBoundingClientRect(),b=probe.getBoundingClientRect();
  let at=0;while(at<canonical.length&&actual.innerHTML[at]===canonical[at])at++;
  const result={sameHtml:actual.innerHTML===canonical,actualHeight:a.height,referenceHeight:b.height,text:actual.textContent,detail:{class:actual.className,at,actual:actual.innerHTML.slice(at,at+180),expected:canonical.slice(at,at+180)}};
  probe.remove();return result
};"##;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn pin(content: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(content.replace("\r\n", "\n").as_bytes())
    )
}

fn oracle(root: &Path) -> io::Result<String> {
    let import_re = regex::Regex::new(r##"(?m)^import\b[\s\S]*?from\s*['"][^'"]+['"];?\s*"##)
        .map_err(invalid)?;
    let mut parts = vec!["(()=>{".to_string()];
    for (relative, expected) in ORACLES {
        let source = fs::read_to_string(root.join(relative))?;
        if pin(&source) != *expected {
            return Err(invalid(format!(
                "{relative}: pinned math typesetter oracle changed; review before updating its pin"
            )));
        }
        let stripped = crate::webext_id::strip::erase(&source, relative)?;
        let cleaned = import_re.replace_all(&stripped, "");
        let cleaned = cleaned
            .lines()
            .map(|line| line.replacen("export ", "", 1))
            .collect::<Vec<_>>()
            .join("\n");
        parts.push(cleaned);
    }
    parts.push("window.__originalRenderMath=renderMath})();".to_string());
    Ok(parts.join("\n"))
}

fn approve(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(
            "type Rust math original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("type packaged shell is missing; build it with bentoo build --app type")
    })?;
    let _ =
        reqwest::Url::from_file_path(&shell).map_err(|_| invalid("invalid packaged shell path"))?;
    oracle(root)
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn eq(results: &mut Vec<(bool, String)>, got: Value, want: Value, message: impl Into<String>) {
    let message = message.into();
    let ok = got == want;
    let note = if ok {
        message
    } else {
        format!("{message} (got {got}, want {want})")
    };
    check(results, ok, note);
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn wire(page: &mut Page, unavailable: bool) -> io::Result<()> {
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    let source = INIT.replace("UNAVAILABLE", if unavailable { "true" } else { "false" });
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":source}),
    )?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    Ok(())
}

fn click(page: &mut Page, selector: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const b=e.getBoundingClientRect();if(!b.width||!b.height)return null;return{{x:b.left+b.width/2,y:b.top+b.height/2}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing button {selector}")));
    };
    for (kind, button, buttons) in [
        ("mouseMoved", "none", 0),
        ("mousePressed", "left", 1),
        ("mouseReleased", "left", 0),
    ] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":y,"modifiers":0,"button":button,"buttons":buttons,
                "clickCount":1,"pointerType":"mouse"
            }),
        )?;
    }
    thread::sleep(Duration::from_millis(120));
    Ok(())
}

fn key(page: &mut Page, name: &str, code: &str, number: u32) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":name,"code":code,"windowsVirtualKeyCode":number,
                "nativeVirtualKeyCode":number,"modifiers":0
            }),
        )?;
    }
    thread::sleep(Duration::from_millis(100));
    Ok(())
}

fn fill(page: &mut Page, text: &str) -> io::Result<()> {
    let visible = page.evaluate("(()=>{const e=document.querySelector('.t-mathsrc');return !!(e&&e.getBoundingClientRect().width&&!e.disabled)})()")? == true;
    if !visible {
        return Err(invalid("formula source textarea is not visible"));
    }
    page.evaluate("document.querySelector('.t-mathsrc').focus();true")?;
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
    thread::sleep(Duration::from_millis(120));
    Ok(())
}

fn compare(
    results: &mut Vec<(bool, String)>,
    page: &mut Page,
    selector: &str,
    src: &str,
    display: bool,
) -> io::Result<()> {
    let result = page.evaluate(&format!(
        "window.__mathCompare({},{},{})",
        json!(selector),
        json!(src),
        json!(display)
    ))?;
    let detail = result["detail"].to_string();
    check(
        results,
        result["sameHtml"] == true,
        format!(
            "real formula HTML equals frozen typesetter: {} {}",
            &src[..src.len().min(40)],
            detail
        ),
    );
    eq(
        results,
        result["actualHeight"].clone(),
        result["referenceHeight"].clone(),
        "real font/CSS formula height equals original markup",
    );
    check(
        results,
        result["actualHeight"].as_f64().unwrap_or(0.0) > 0.0
            && !result["text"].as_str().unwrap_or("").is_empty(),
        "actual formula occupies a visible measured box",
    );
    Ok(())
}

fn caret(page: &mut Page, id: &str, at: usize) -> io::Result<()> {
    page.evaluate(&format!(
        "window.bento.editor.setCaret({{id:{},at:{}}});true",
        json!(id),
        at
    ))?;
    Ok(())
}

fn wait_source(page: &mut Page, expected: &str) -> io::Result<()> {
    page.wait(&format!(
        "document.querySelector('.t-mathsrc')?.value === {}",
        json!(expected)
    ))
}

fn tab_commit(page: &mut Page) -> io::Result<()> {
    key(page, "Tab", "Tab", 9)?;
    page.evaluate("(()=>{const a=document.querySelector('.t-mathsrc');if(a&&document.activeElement===a)a.blur();return true})()")?;
    thread::sleep(Duration::from_millis(80));
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-type-rust-math-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let oracle = approve(root)?;
    let url = reqwest::Url::from_file_path(root.join(SHELL))
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string();
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut all_errors = Vec::new();
    let mut network = Vec::new();
    for unavailable in [false, true] {
        let mut page = browser.page()?;
        wire(&mut page, unavailable)?;
        page.command("Page.navigate", json!({"url":url}))?;
        page.wait("!!window.bento?.doc")?;
        page.evaluate(&format!("{oracle}\n{COMPARE}"))?;
        let identity = page.evaluate("window.bento.doc.docId")?;
        page.evaluate(&format!(
            "(()=>{{const doc=JSON.parse(JSON.stringify(window.bento.doc));doc.title='Rust formula browser proof';doc.footnotes={{}};const inline={};doc.body=[{{id:'inline',kind:'para',text:`Inline ${{inline}} end`,marks:[{{t:'math',from:7,to:7+inline.length}}]}},...{}.map((text,i)=>({{id:`math-${{i}}`,kind:'math',text}})),{{id:'after',kind:'para',text:'Editable text after formula.'}}];window.bento.loadDoc(JSON.stringify(doc));return true}})()",
            json!(INLINE),
            json!(EXAMPLES)
        ))?;
        page.evaluate("document.fonts.ready.then(()=>true)")?;
        for (i, src) in EXAMPLES.iter().enumerate() {
            compare(
                &mut results,
                &mut page,
                &format!("#paper [data-id=\"math-{i}\"] .t-math"),
                src,
                true,
            )?;
        }
        compare(
            &mut results,
            &mut page,
            "#paper [data-id=\"inline\"] .t-math",
            INLINE,
            false,
        )?;
        eq(
            &mut results,
            page.evaluate("window.__mathProbe.instances")?,
            json!(if unavailable { 0 } else { 1 }),
            "only type WASM is instantiated, or full old-browser compatibility",
        );
        if !unavailable {
            check(
                &mut results,
                page.evaluate("window.__mathProbe.renderCalls")?
                    .as_u64()
                    .unwrap_or(0)
                    >= 7,
                "real editor formulas execute Rust combined parse/render",
            );
        }

        caret(&mut page, "math-0", 0)?;
        wait_source(&mut page, EXAMPLES[0])?;
        fill(&mut page, CHANGED)?;
        compare(
            &mut results,
            &mut page,
            ".t-mathprev .t-math",
            CHANGED,
            true,
        )?;
        tab_commit(&mut page)?;
        page.wait(&format!(
            "window.bento.doc.body.find(b=>b.id==='math-0').text === {}",
            json!(CHANGED)
        ))?;
        compare(
            &mut results,
            &mut page,
            "#paper [data-id=\"math-0\"] .t-math",
            CHANGED,
            true,
        )?;
        click(&mut page, "#undo")?;
        page.wait(&format!(
            "window.bento.doc.body.find(b=>b.id==='math-0').text === {}",
            json!(EXAMPLES[0])
        ))?;
        click(&mut page, "#redo")?;
        page.wait(&format!(
            "window.bento.doc.body.find(b=>b.id==='math-0').text === {}",
            json!(CHANGED)
        ))?;
        eq(
            &mut results,
            page.evaluate("window.bento.doc.docId")?,
            identity.clone(),
            "formula edit/undo/redo preserves document identity",
        );

        // Inline editing retains its resolved UTF16 range after focus leaves paper.
        caret(&mut page, "inline", 7)?;
        wait_source(&mut page, INLINE)?;
        let inline_changed = "\\sqrt{z}+1";
        fill(&mut page, inline_changed)?;
        compare(
            &mut results,
            &mut page,
            ".t-mathprev .t-math",
            inline_changed,
            false,
        )?;
        tab_commit(&mut page)?;
        page.wait("window.bento.doc.body[0].text === 'Inline \\\\sqrt{z}+1 end'")?;
        eq(
            &mut results,
            page.evaluate("window.bento.doc.body[0].marks.find(m=>m.t==='math').to")?,
            json!(7 + inline_changed.len()),
            "inline commit updates only its original formula range",
        );
        click(&mut page, "#undo")?;
        page.wait("window.bento.doc.body[0].text === 'Inline \\\\frac{a}{b} + x^2 end'")?;

        // Blurring commits to the resolved old target, never the newly selected text.
        caret(&mut page, "math-1", 0)?;
        wait_source(&mut page, EXAMPLES[1])?;
        fill(&mut page, "q^3")?;
        click(&mut page, "#paper [data-id=\"after\"]")?;
        page.wait("document.querySelector('.t-mathsrc').parentElement.hidden")?;
        eq(
            &mut results,
            page.evaluate("window.bento.doc.body.find(b=>b.id==='math-1').text")?,
            json!("q^3"),
            "blur commits to the source target",
        );
        eq(
            &mut results,
            page.evaluate("window.bento.doc.body.find(b=>b.id==='after').text")?,
            json!("Editable text after formula."),
            "selection change cannot redirect the source write",
        );
        click(&mut page, "#undo")?;
        page.wait(&format!(
            "window.bento.doc.body.find(b=>b.id==='math-1').text === {}",
            json!(EXAMPLES[1])
        ))?;

        for mode in ["readonly", "reader"] {
            page.evaluate(&format!(
                "(()=>{{window.bento.editor.setCaret({{id:'math-0',at:0}});window.bento.store.commit(d=>{{if({})d.readonly=true;else d.collab={{v:2,on:false,room:'offline-reader',key:'offline-key',role:'reader'}}}},{{system:true}});document.dispatchEvent(new Event('selectionchange'))}})()",
                json!(mode == "readonly")
            ))?;
            page.wait("document.querySelector('.t-mathsrc').disabled")?;
            let read_only = page.evaluate("(()=>{const before=JSON.stringify(window.bento.doc),input=document.querySelector('.t-mathsrc');input.value='blocked';input.dispatchEvent(new Event('change',{bubbles:true}));return JSON.stringify(window.bento.doc)===before})()")? == true;
            check(
                &mut results,
                read_only,
                format!("source textarea cannot write a newly {mode} document"),
            );
            page.evaluate("(()=>{window.bento.store.commit(d=>{delete d.collab;delete d.readonly},{system:true});window.bento.editor.setCaret({id:'math-0',at:0});document.dispatchEvent(new Event('selectionchange'))})()")?;
            page.wait(&format!(
                "document.querySelector('.t-mathsrc').value === {} && !document.querySelector('.t-mathsrc').disabled",
                json!(CHANGED)
            ))?;
        }

        // Removing a target during editing invalidates the pending source binding.
        page.evaluate("(()=>{window.bento.store.commit(d=>d.body.push({id:'temporary-math',kind:'math',text:'n^2'}));window.bento.editor.render();window.bento.editor.setCaret({id:'temporary-math',at:0})})()")?;
        wait_source(&mut page, "n^2")?;
        fill(&mut page, "pending^4")?;
        let removed = page.evaluate("(()=>{window.bento.store.commit(d=>{d.body=d.body.filter(b=>b.id!=='temporary-math')});window.bento.editor.render();document.dispatchEvent(new Event('selectionchange'));const before=JSON.stringify(window.bento.doc),input=document.querySelector('.t-mathsrc');input.dispatchEvent(new Event('change',{bubbles:true}));return{hidden:input.parentElement.hidden,unchanged:JSON.stringify(window.bento.doc)===before}})()")?;
        check(
            &mut results,
            removed["hidden"] == true && removed["unchanged"] == true,
            "deleted target clears the panel and a late change writes nothing",
        );

        let printed = page
            .evaluate("window.bento.printHtml()")?
            .as_str()
            .unwrap_or("")
            .to_string();
        let inline_html = page
            .evaluate(&format!(
                "window.__originalRenderMath({},{{display:false}}).html",
                json!(INLINE)
            ))?
            .as_str()
            .unwrap_or("")
            .to_string();
        let changed_html = page
            .evaluate(&format!(
                "window.__originalRenderMath({},{{display:true}}).html",
                json!(CHANGED)
            ))?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            printed.contains(&inline_html),
            "existing inline print export uses the exact same Rust typesetter",
        );
        check(
            &mut results,
            printed.contains(&changed_html),
            "display print exports the exact Rust typeset HTML",
        );
        let mut print_page = browser.page()?;
        wire_print(&mut print_page)?;
        print_page.command(
            "Page.navigate",
            json!({"url":format!("data:text/html;base64,{}", STANDARD.encode(printed.as_bytes()))}),
        )?;
        print_page.evaluate("document.fonts.ready.then(()=>true)")?;
        let print_rules = print_page.evaluate("(()=>{const formula=document.querySelector('[data-id=\"math-0\"] .t-math'),numerator=formula.querySelector('.t-mnum'),matrix=document.querySelector('[data-id=\"math-2\"] .t-mcell');const rect=formula.getBoundingClientRect(),block=formula.parentElement,error=document.querySelector('.t-merr');return{display:getComputedStyle(formula).display,height:rect.height,numerator:getComputedStyle(numerator).display,rule:parseFloat(getComputedStyle(numerator).borderBottomWidth),cell:getComputedStyle(matrix).display,align:getComputedStyle(block).textAlign,font:getComputedStyle(block).fontSize,error:getComputedStyle(error).color,scripts:document.scripts.length}})()")?;
        eq(
            &mut results,
            print_rules["display"].clone(),
            json!("block"),
            "printed display equation has a real centered block box",
        );
        eq(
            &mut results,
            print_rules["numerator"].clone(),
            json!("block"),
            "print CSS stacks the numerator instead of showing raw inline text",
        );
        check(
            &mut results,
            print_rules["rule"].as_f64().unwrap_or(0.0) > 0.0
                && print_rules["height"].as_f64().unwrap_or(0.0) > 25.0,
            "printed fraction rule and radical retain nonzero typeset geometry",
        );
        eq(
            &mut results,
            print_rules["cell"].clone(),
            json!("table-cell"),
            "print CSS preserves matrix geometry",
        );
        eq(
            &mut results,
            print_rules["align"].clone(),
            json!("center"),
            "printed display formula keeps editor alignment",
        );
        eq(
            &mut results,
            print_rules["font"].clone(),
            json!("18.02px"),
            "print formula keeps the editor display font scale",
        );
        eq(
            &mut results,
            print_rules["error"].clone(),
            json!("rgb(192, 57, 43)"),
            "unsupported print commands remain visible in the error color",
        );
        eq(
            &mut results,
            print_rules["scripts"].clone(),
            json!(0),
            "printing renders escaped formula markup without executable scripts",
        );
        all_errors.extend(exceptions(&mut print_page));
        network.extend(print_page.take_mock_log());
        print_page.command("Page.close", json!({}))?;

        if !unavailable {
            page.evaluate("window.__mathProbe.lose=true;true")?;
            caret(&mut page, "math-0", 0)?;
            wait_source(&mut page, CHANGED)?;
            fill(&mut page, "\\sqrt{x_i}")?;
            compare(
                &mut results,
                &mut page,
                ".t-mathprev .t-math",
                "\\sqrt{x_i}",
                true,
            )?;
            check(
                &mut results,
                page.evaluate("window.__mathProbe.lost")? == true,
                "lost result injected after actual Rust execution",
            );
            tab_commit(&mut page)?;
            page.wait("window.bento.doc.body.find(b=>b.id==='math-0').text === '\\\\sqrt{x_i}'")?;
            click(&mut page, "#undo")?;
            page.wait(&format!(
                "window.bento.doc.body.find(b=>b.id==='math-0').text === {}",
                json!(CHANGED)
            ))?;
            caret(&mut page, "math-0", 0)?;
            let deep = format!("{}{}", "\\sqrt ".repeat(180), "x");
            fill(&mut page, &deep)?;
            compare(&mut results, &mut page, ".t-mathprev .t-math", &deep, true)?;
            check(
                &mut results,
                page.evaluate("window.__mathProbe.refused.some(r=>r.op==='type.math.render')")?
                    == true,
                "real native resource refusal exercises complete compatibility path",
            );
            tab_commit(&mut page)?;
            page.wait(&format!(
                "window.bento.doc.body.find(b=>b.id==='math-0').text === {}",
                json!(deep)
            ))?;
            click(&mut page, "#undo")?;
            page.wait(&format!(
                "window.bento.doc.body.find(b=>b.id==='math-0').text === {}",
                json!(CHANGED)
            ))?;
            eq(
                &mut results,
                page.evaluate("window.bentoo.runtime.backend")?,
                json!("rust-wasm"),
                "same independent module still handles document history after refusal",
            );
        }

        click(&mut page, "#save")?;
        page.wait("window.__mathWrites.length > 0")?;
        let html = page
            .evaluate("window.__mathWrites.at(-1)")?
            .as_str()
            .unwrap_or("")
            .to_string();
        all_errors.extend(exceptions(&mut page));
        network.extend(page.take_mock_log());
        page.command("Page.close", json!({}))?;

        let file = std::env::temp_dir().join(format!(
            "bentoo-type-math-{}.bento.html",
            if unavailable { "compat" } else { "rust" }
        ));
        fs::write(&file, html)?;
        let reopen_url = reqwest::Url::from_file_path(&file)
            .map_err(|_| invalid("invalid reopened document path"))?
            .to_string();
        let mut reopened = browser.page()?;
        wire(&mut reopened, unavailable)?;
        reopened.command("Page.navigate", json!({"url":reopen_url}))?;
        reopened.wait("!!window.bento?.doc")?;
        reopened.evaluate(&format!("{oracle}\n{COMPARE}"))?;
        compare(
            &mut results,
            &mut reopened,
            "#paper [data-id=\"math-0\"] .t-math",
            CHANGED,
            true,
        )?;
        eq(
            &mut results,
            reopened.evaluate("window.bento.doc.docId")?,
            identity,
            "formula source and identity survive offline single-file reopen",
        );
        all_errors.extend(exceptions(&mut reopened));
        network.extend(reopened.take_mock_log());
        reopened.command("Page.close", json!({}))?;
    }
    eq(
        &mut results,
        json!(all_errors),
        json!([]),
        "normal and compatibility editing produce no uncaught error",
    );
    eq(
        &mut results,
        json!(network),
        json!([]),
        "formula rendering/printing/save/reopen use no network",
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-type-rust-math-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}

fn wire_print(page: &mut Page) -> io::Result<()> {
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])
}
