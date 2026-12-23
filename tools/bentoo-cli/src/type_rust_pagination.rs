// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged type Rust-pagination rig.
//! The pre-migration browser planner is erased from its pinned TypeScript
//! sources with the same SWC eraser as the legacy driver; its immutable DOM
//! geometry projection is compared against the packaged Rust WASM planner.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-type-rust-pagination-browser.mjs";
const PIN: &str = "0f62433b681cf615a7f2f9a97e263eac19942e60347e8fae91dc8db4099d51f2";
const ORACLES: &[(&str, &str)] = &[
    (
        "type/src/layout-compat.ts",
        "3916b28e0266e25b3ec134de70cd8ec0eafb34113cc3b80bc52f8f1e8b7162ba",
    ),
    (
        "type/src/paginate-compat.ts",
        "227ebb14fb58fdc69dff6b5410caace61cb0c530d277e695f679728ca4e99875",
    ),
];
const SHELL: &str = "type/dist-single/Bento_Type.bento.html";
const PROXY: &str = r##"const Original=WebAssembly.Instance;
const probe=window.__typeProbe={instances:0,counts:{},failures:[],lost:false,loseAdvance:false};
WebAssembly.Instance=function(...args){
 const instance=Reflect.construct(Original,args);
 probe.instances++;
 const ex=instance.exports,text=new TextDecoder();
 const exports={...ex,bentoo_dispatch(ptr,len){
  const request=JSON.parse(text.decode(new Uint8Array(ex.memory.buffer,ptr,len)));
  probe.counts[request.op]=(probe.counts[request.op]||0)+1;
  const result=ex.bentoo_dispatch(ptr,len),size=ex.bentoo_result_len();
  const reply=JSON.parse(text.decode(new Uint8Array(ex.memory.buffer,result,size)));
  if(!reply.ok)probe.failures.push({op:request.op,error:reply.error});
  if(probe.loseAdvance&&request.op==='type.paginate.advance'){
   probe.loseAdvance=false;probe.lost=true;ex.bentoo_free(result,size);
   throw new Error('test: lost pagination advance response')
  }
  return result
 }};
 probe.raw=request=>{
  const bytes=new TextEncoder().encode(JSON.stringify(request)),ptr=ex.bentoo_alloc(bytes.length);
  new Uint8Array(ex.memory.buffer,ptr,bytes.length).set(bytes);
  let result,size;
  try{result=ex.bentoo_dispatch(ptr,bytes.length);size=ex.bentoo_result_len();
   return JSON.parse(text.decode(new Uint8Array(ex.memory.buffer,result,size)))}
  finally{ex.bentoo_free(ptr,bytes.length);if(size)ex.bentoo_free(result,size)}
 };
 return{exports}
};
WebAssembly.Instance.prototype=Original.prototype;
Object.setPrototypeOf(WebAssembly.Instance,Original);"##;
const DEFINE_COMPARE: &str = r##"window.__comparePagination=()=>{
  window.bento.paginate();
  const doc=window.bento.doc,host=document.getElementById('paper'),page=doc.page;
  const top0=host.getBoundingClientRect().top+page.marginTop;
  const boxes=[],marks=[];
  const walker=document.createTreeWalker(host,NodeFilter.SHOW_TEXT,{acceptNode:n=>n.nodeValue?.trim().length?NodeFilter.FILTER_ACCEPT:NodeFilter.FILTER_REJECT});
  const range=document.createRange();
  let node;
  while((node=walker.nextNode())){
    let owner=node.parentElement;
    while(owner&&owner!==host&&!owner.dataset.id)owner=owner.parentElement;
    range.selectNodeContents(node);
    for(const rect of range.getClientRects())if(rect.height)boxes.push({top:rect.top-top0,bottom:rect.bottom-top0,id:owner?.dataset.id})
  }
  for(const el of host.querySelectorAll('[data-atomic]')){
    const rect=el.getBoundingClientRect();
    if(rect.height)boxes.push({top:rect.top-top0,bottom:rect.bottom-top0,id:el.dataset.id})
  }
  for(const sup of host.querySelectorAll('sup.t-note'))marks.push({y:sup.getBoundingClientRect().top-top0,id:sup.dataset.note});
  const probe=document.createElement('div');
  probe.setAttribute('data-bento-transient','');
  probe.style.cssText='position:absolute;left:-10000px;top:0;visibility:hidden;contain:strict';
  probe.style.width=`${page.width-page.marginX*2}px`;
  document.body.appendChild(probe);
  const esc=text=>text.replace(/[&<>]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;'})[c]);
  let expected;
  try{
    expected=window.__oldPlan({body:doc.body,boxes,marks,height:page.height-page.marginTop-page.marginBottom},ids=>{
      probe.innerHTML='<div class="t-fnarea">'+ids.map((id,i)=>`<p><b>${i+1}</b>${esc(doc.footnotes[id]??'')}</p>`).join('')+'</div>';
      return probe.firstElementChild.getBoundingClientRect().height+10
    })
  }finally{probe.remove()}
  const before=window.__typeProbe.counts['type.paginate.start']||0;
  const actual=window.bento.paginate();
  const after=window.__typeProbe.counts['type.paginate.start']||0;
  return {expected,actual,boxes:boxes.length,marks:marks.length,starts:after-before,sessions:window.__typeProbe.raw({op:'type.paginate.stats'}).sessions}
};"##;
const LONG_DOC: &str = r##"(()=>{
  const doc=JSON.parse(window.bento.serialize());
  doc.title='Rust pagination browser fidelity';
  doc.type={family:'Georgia, serif',size:17};
  doc.layout={align:'left',lh:1.4,sa:8,ind:0};
  doc.body=[];doc.footnotes={};
  for(let i=0;i<650;i++){
    const b={id:`real-${i}`,kind:i%37===0?'h2':'para',text:`Paragraph ${i}. `+'Real font geometry keeps measured words and wrapped lines together. '.repeat(7)};
    if(i%37===0)b.keepNext=true;
    if(i%29===0)b.keepTogether=true;
    if(i%71===0)b.breakBefore=true;
    if(i%4===0){const id=`fn-${i}`;b.notes=[{id,at:20}];doc.footnotes[id]=`Exact note ${i}: `+'A real multi-line footnote changes the page reserve. '.repeat(5)}
    doc.body.push(b)
  }
  window.bento.loadDoc(JSON.stringify(doc));
  return true
})()"##;
const IMAGE_DOC: &str = r##"(()=>{
  const doc=JSON.parse(window.bento.serialize());
  doc.page={width:816,height:1056,marginX:104,marginTop:104,marginBottom:104};
  doc.body=[
    {id:'selection',kind:'para',text:'Editable paragraph remains in the same DOM during pagination.',notes:[{id:'dense',at:8}],keepNext:true},
    {id:'keep',kind:'para',text:'Kept paragraph. '.repeat(90),keepTogether:true},
    {id:'atomic-image',kind:'image',text:'',image:{src:'data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="640" height="1700"><rect width="640" height="1700" fill="royalblue"/></svg>'),w:1}},
    {id:'forced',kind:'para',text:'A forced boundary follows the oversized image.',breakBefore:true}
  ];
  doc.footnotes={dense:'The full exact height. '.repeat(50)};
  window.bento.loadDoc(JSON.stringify(doc));
  return true
})()"##;
const SELECTION: &str = r##"(()=>{
  window.bento.editor.setCaret({id:'selection',at:5});
  const sel=getSelection(),anchor=sel.anchorNode,focus=sel.focusNode,start=sel.anchorOffset,end=sel.focusOffset;
  const host=document.getElementById('paper'),html=host.innerHTML,model=window.bento.serialize();
  const element=host.querySelector('[data-id="selection"]');
  element.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true,data:'中'}));
  window.bento.paginate();
  const stable=sel.anchorNode===anchor&&sel.focusNode===focus&&sel.anchorOffset===start&&sel.focusOffset===end;
  element.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true,data:''}));
  return {stable,dom:host.innerHTML===html,model:window.bento.serialize()===model}
})()"##;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn pin(content: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(content.replace("\r\n", "\n").as_bytes())
    )
}

fn old_source(root: &Path) -> io::Result<String> {
    let mut parts = Vec::new();
    for (relative, expected) in ORACLES {
        let source = fs::read_to_string(root.join(relative))?;
        if pin(&source) != *expected {
            return Err(invalid(format!(
                "{relative}: original pagination oracle changed; review before updating its pin"
            )));
        }
        let stripped = crate::webext_id::strip::erase(&source, relative)?;
        let cleaned = stripped
            .lines()
            .filter(|line| !line.starts_with("import "))
            .map(|line| line.replacen("export ", "", 1))
            .collect::<Vec<_>>()
            .join("\n");
        parts.push(cleaned);
    }
    Ok(parts.join("\n"))
}

fn approve(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(
            "type Rust pagination original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("type packaged shell is missing; build it with bentoo build --app type")
    })?;
    let _ =
        reqwest::Url::from_file_path(&shell).map_err(|_| invalid("invalid packaged shell path"))?;
    old_source(root)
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

fn errors_and_egress(page: &mut Page) -> (Vec<String>, Vec<String>) {
    let errors = page
        .take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect();
    let egress = page.take_mock_log();
    (errors, egress)
}

fn key(page: &mut Page, name: &str, code: &str, number: u32, modifiers: i32) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":name,"code":code,"windowsVirtualKeyCode":number,
                "nativeVirtualKeyCode":number,"modifiers":modifiers
            }),
        )?;
    }
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-type-rust-pagination-browser"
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
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":PROXY}),
    )?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait("!!window.bento?.doc")?;
    let define = format!("{oracle}\nwindow.__oldPlan=paginateCompat;\n{DEFINE_COMPARE}");
    page.evaluate(&define)?;
    eq(
        &mut results,
        page.evaluate("window.__typeProbe.instances")?,
        json!(1),
        "packaged type editor instantiates only its own WASM",
    );
    page.evaluate(LONG_DOC)?;
    page.evaluate("document.fonts.ready.then(()=>true)")?;
    let long = page.evaluate("window.__comparePagination()")?;
    eq(
        &mut results,
        long["actual"]["pages"].clone(),
        long["expected"].clone(),
        "120+ real-font pages and dense footnotes match original algorithm exactly",
    );
    let pages = long["actual"]["pages"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0);
    let boxes = long["boxes"].as_u64().unwrap_or(0);
    let marks = long["marks"].as_u64().unwrap_or(0);
    check(
        &mut results,
        pages >= 120 && marks >= 160 && boxes > 3000,
        format!("long real DOM exercised ({pages} pages, {boxes} line boxes)"),
    );
    eq(
        &mut results,
        long["starts"].clone(),
        json!(1),
        "long real document actually uses Rust pagination",
    );
    eq(
        &mut results,
        long["sessions"].clone(),
        json!(0),
        "long real document disposes its Rust session",
    );
    let ms = long["actual"]["ms"].as_f64().unwrap_or(f64::NAN);
    check(
        &mut results,
        ms.is_finite() && ms >= 0.0,
        "host retains measured pagination timing",
    );

    page.evaluate(IMAGE_DOC)?;
    page.wait(
        "[...document.querySelectorAll('#paper img')].every(img=>img.complete&&img.naturalHeight>0)",
    )?;
    let image = page.evaluate("window.__comparePagination()")?;
    eq(
        &mut results,
        image["actual"]["pages"].clone(),
        image["expected"].clone(),
        "oversized actual image, keeps, breaks and wrapped notes match old DOM algorithm",
    );
    eq(
        &mut results,
        image["starts"].clone(),
        json!(1),
        "image document uses Rust",
    );
    eq(
        &mut results,
        image["sessions"].clone(),
        json!(0),
        "image planning session is released",
    );

    let selection = page.evaluate(SELECTION)?;
    check(
        &mut results,
        selection["stable"] == true && selection["dom"] == true && selection["model"] == true,
        "pagination leaves the selection, composition DOM and document unchanged",
    );
    page.command("Input.insertText", json!({"text":"X"}))?;
    page.wait("window.bento.doc.body[0].text.includes('X')")?;
    let edited =
        page.evaluate("({text:window.bento.doc.body[0].text,source:window.bento.doc.docId})")?;
    key(&mut page, "z", "KeyZ", 90, 2)?;
    page.wait("!window.bento.doc.body[0].text.includes('X')")?;
    check(
        &mut results,
        edited["text"].as_str().is_some_and(|s| s.contains('X')),
        "trusted editor input still commits after pagination/composition",
    );
    eq(
        &mut results,
        page.evaluate("window.bento.doc.docId")?,
        edited["source"].clone(),
        "undo preserves document identity",
    );

    page.evaluate("window.__typeProbe.loseAdvance=true;true")?;
    let recovered = page.evaluate("window.__comparePagination()")?;
    eq(
        &mut results,
        recovered["actual"]["pages"].clone(),
        recovered["expected"].clone(),
        "lost live advance response atomically replays the old planner",
    );
    eq(
        &mut results,
        page.evaluate("window.__typeProbe.lost")?,
        json!(true),
        "failure injected after real WASM advanced its state",
    );
    eq(
        &mut results,
        recovered["sessions"].clone(),
        json!(0),
        "lost live response still disposes client-owned handle",
    );
    let next = page.evaluate("window.__comparePagination()")?;
    eq(
        &mut results,
        next["actual"]["pages"].clone(),
        next["expected"].clone(),
        "next real pagination recovers the Rust path",
    );
    eq(
        &mut results,
        next["starts"].clone(),
        json!(1),
        "recovery uses Rust rather than permanently abandoning the module",
    );
    eq(
        &mut results,
        page.evaluate("window.__typeProbe.failures")?,
        json!([]),
        "real application ABI reported no invalid request",
    );
    let (errors, egress) = errors_and_egress(&mut page);
    eq(
        &mut results,
        json!(errors),
        json!([]),
        "packaged editor has no uncaught browser error",
    );
    eq(
        &mut results,
        json!(egress),
        json!([]),
        "pagination remains fully offline",
    );
    page.command("Page.close", json!({}))?;
    thread::sleep(Duration::from_millis(50));

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-type-rust-pagination-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
