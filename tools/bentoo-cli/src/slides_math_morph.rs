// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides math-morph browser rig.
//! The original wrapper is pinned; spliced deck, manual animation clock and
//! per-symbol geometry measurements come from Rust/CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-math-morph-browser.mjs";
const PIN: &str = "8a6dc76a227356e35efe42db796c4bbe9482341eb0315c54fa17e75f08e787ee";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const INIT: &str = "(()=>{try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-reduce-motion','off')}catch{};return true})()";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-sidebar .ed-thumb')";
const A: (f64, f64, f64, f64) = (100.0, 80.0, 400.0, 100.0);
const B: (f64, f64, f64, f64) = (160.0, 260.0, 1000.0, 300.0);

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

fn approve(root: &Path) -> io::Result<(String, String, String)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides math-morph original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_bytes = fs::read(&shell)?;
    let shell_hash = format!("{:x}", Sha256::digest(&shell_bytes));
    let url = reqwest::Url::from_file_path(&shell)
        .map(|url| url.to_string())
        .map_err(|_| invalid("invalid packaged shell path"))?;
    Ok((
        url,
        shell_hash,
        String::from_utf8_lossy(&shell_bytes).into_owned(),
    ))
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

fn spring_ease(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(2)
        * ((std::f64::consts::PI * t).cos() + 0.625 * (std::f64::consts::PI * t).sin())
}

fn p2inv(q: f64) -> f64 {
    if q < 0.5 {
        (2.0 * q).cbrt() / 2.0
    } else {
        1.0 - (2.0 - 2.0 * q).cbrt() / 2.0
    }
}

fn tick(page: &mut Page, secs: f64) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{let left={secs};while(left>1e-9){{const d=Math.min(0.05,left);window.bento.anim.tick(d);left-=d}}return true}})()"
    ))?;
    Ok(())
}

fn read(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>{const host=[...document.querySelectorAll('.bento-present-overlay [data-flip-id=\"eq\"]')].find((n)=>n.closest('section.present'));if(!host)return null;const h=host.getBoundingClientRect();const syms={};for(const s of host.querySelectorAll('[data-sym]')){const r=s.getBoundingClientRect();syms[s.dataset.sym]={x:r.left-h.left,y:r.top-h.top}}return {w:h.width,h:h.height,syms}})()",
    )
}

fn sym(value: &Value, id: &str, k: f64) -> Option<(f64, f64)> {
    let s = &value["syms"][id];
    Some((s["x"].as_f64()? / k, s["y"].as_f64()? / k))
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
    command == "test-slides-math-morph-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let (shell_url, shell_hash, shell) = approve(root)?;
    let doc = json!({
        "format":"bento/slides","version":1,"docId":"math-morph-rig","title":"math morph",
        "size":{"width":1280,"height":720},
        "theme":{"background":"#ffffff","color":"#1E2A3A","accent":"#f7a600","fontFamily":"system-ui"},
        "present":{"morphSeconds":1},
        "slides":[
            {"id":"s1","background":"#ffffff","transition":"none","notes":"",
             "elements":[{"id":"title","type":"text","x":100,"y":100,"w":800,"h":120,"html":"<p>start</p>"}]},
            {"id":"s2","background":"#ffffff","transition":"none","notes":"",
             "elements":[{"id":"eq","type":"text","x":A.0,"y":A.1,"w":A.2,"h":A.3,"fontSize":48,
                          "align":"left","valign":"top","color":"#1E2A3A","html":"<p>$x + 3 = 7$</p>"}]},
            {"id":"s3","background":"#ffffff","transition":"morph","notes":"",
             "elements":[{"id":"eq","type":"text","x":B.0,"y":B.1,"w":B.2,"h":B.3,"fontSize":48,
                          "align":"left","valign":"top","color":"#1E2A3A","html":"<p>$3 + x = 7$</p>"}]}
        ]
    });
    let at = shell
        .find(OPEN)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc block"))?
        + OPEN.len();
    let close_at = shell[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc close"))?
        + at;
    let json_text = serde_json::to_string(&doc)
        .map_err(invalid)?
        .replace('<', "\\u003c");
    let file = std::env::temp_dir().join(format!(
        "bentoo-math-morph-{}.bento.html",
        std::process::id()
    ));
    fs::write(
        &file,
        format!("{}{}{}", &shell[..at], json_text, &shell[close_at..]),
    )?;
    let deck_url = reqwest::Url::from_file_path(&file)
        .map(|url| url.to_string())
        .map_err(|_| invalid("invalid spliced deck path"))?;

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
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Page.navigate", json!({"url":deck_url}))?;
    page.wait(BOOT)?;
    thread::sleep(Duration::from_millis(800));
    if page.evaluate(
        "(()=>{document.querySelectorAll('.ed-sidebar .ed-thumb')[0].click();window.bento.anim.setManual(true);return true})()",
    )? != true {
        return Err(invalid("could not arm the manual animation clock"));
    }
    thread::sleep(Duration::from_millis(200));
    key(&mut page, "F5", "F5", 116, None)?;
    page.wait("!!document.querySelector('.bento-present-overlay .reveal .slides > section')")?;
    thread::sleep(Duration::from_millis(500));
    let next = |page: &mut Page| -> io::Result<()> {
        key(page, "ArrowRight", "ArrowRight", 39, None)?;
        thread::sleep(Duration::from_millis(150));
        Ok(())
    };

    next(&mut page)?;
    tick(&mut page, 1.5)?;
    let from = read(&mut page)?;
    let ids = from["syms"].as_object().map(|o| o.len()).unwrap_or(0);
    check(
        &mut results,
        ids >= 4,
        format!(
            "the formula renders as symbols on the from slide ({})",
            from["syms"]
                .as_object()
                .map(|o| o.keys().cloned().collect::<Vec<_>>().join(" "))
                .unwrap_or_default()
        ),
    );
    if from.is_null() {
        return Err(invalid("no formula host on the from slide"));
    }
    let k = from["w"].as_f64().unwrap_or(0.0) / A.2;

    next(&mut page)?;
    let mut samples = Vec::new();
    for dt in [0.2, 0.12, 0.13, 0.2] {
        tick(&mut page, dt)?;
        samples.push(read(&mut page)?);
    }
    tick(&mut page, 2.0)?;
    let rest = read(&mut page)?;
    check(
        &mut results,
        (rest["w"].as_f64().unwrap_or(0.0) / k - B.2).abs() < 1.0
            && (rest["h"].as_f64().unwrap_or(0.0) / k - B.3).abs() < 1.0,
        format!(
            "the box lands on the to frame ({:.1}x{:.1})",
            rest["w"].as_f64().unwrap_or(0.0) / k,
            rest["h"].as_f64().unwrap_or(0.0) / k
        ),
    );
    let mut moving = Vec::new();
    if let Some(dst) = rest["syms"].as_object() {
        for (id, dv) in dst {
            if let Some(sv) = from["syms"].get(id) {
                let dx = sv["x"].as_f64().unwrap_or(0.0) - dv["x"].as_f64().unwrap_or(0.0);
                let dy = sv["y"].as_f64().unwrap_or(0.0) - dv["y"].as_f64().unwrap_or(0.0);
                if dx.hypot(dy) / k > 20.0 {
                    moving.push(id.clone());
                }
            }
        }
    }
    check(
        &mut results,
        moving.len() >= 2,
        format!(
            "terms trade places: {} symbols travel ({})",
            moving.len(),
            moving.join(" ")
        ),
    );

    let tolerance = 2.0;
    for (i, sample) in samples.iter().enumerate() {
        let sx = sample["w"].as_f64().unwrap_or(0.0) / k / B.2;
        let sy = sample["h"].as_f64().unwrap_or(0.0) / k / B.3;
        let qx = (sample["w"].as_f64().unwrap_or(0.0) / k - A.2) / (B.2 - A.2);
        let qy = (sample["h"].as_f64().unwrap_or(0.0) / k - A.3) / (B.3 - A.3);
        check(
            &mut results,
            qx > 0.02 && qx < 0.98 && (qx - qy).abs() < 0.01,
            format!(
                "sample {}: the box is mid-morph (q={:.3} across, {:.3} down)",
                i + 1,
                qx,
                qy
            ),
        );
        let t = p2inv(qx);
        let ps = spring_ease(t);
        let (mut worst, mut worst_old, mut travel) = (0.0_f64, 0.0_f64, 0.0_f64);
        for id in &moving {
            let (Some((gx, gy)), Some(src), Some(dst)) =
                (sym(sample, id, k), sym(&from, id, k), sym(&rest, id, k))
            else {
                continue;
            };
            let dx = src.0 - dst.0;
            let dy = src.1 - dst.1;
            let want = (sx * dst.0 + dx * (1.0 - ps), sy * dst.1 + dy * (1.0 - ps));
            worst = worst.max((gx - want.0).hypot(gy - want.1));
            let osx = (A.2 + (B.2 - A.2) * ps) / B.2;
            let osy = (A.3 + (B.3 - A.3) * ps) / B.3;
            let old = (
                sx * dst.0 + (sx / osx) * dx * (1.0 - ps),
                sy * dst.1 + (sy / osy) * dy * (1.0 - ps),
            );
            worst_old = worst_old.max((old.0 - want.0).hypot(old.1 - want.1));
            travel = travel.max((gx - sx * dst.0).hypot(gy - sy * dst.1));
        }
        check(
            &mut results,
            worst < tolerance,
            format!(
                "sample {} (t={:.3}, spring p={:.3}): every travelling symbol is within {}px of box + spring travel (worst {:.2}px)",
                i + 1, t, ps, tolerance, worst
            ),
        );
        if i < 2 {
            check(
                &mut results,
                travel > 10.0 && worst_old > 3.0 * tolerance,
                format!(
                    "sample {}: positive control — symbols are {:.1}px off their scaled rest spot, and the spring-scale counter-scale would miss by {:.1}px",
                    i + 1, travel, worst_old
                ),
            );
        }
    }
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
    let _ = fs::remove_file(&file);

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-math-morph-browser",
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
            "{failed} slides math-morph browser checks failed"
        )));
    }
    println!("slides math morph: per-symbol spring travel counter-scaled by the measured box");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_math_morph_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-math-morph-browser"));
        assert!(!handles("test-slides-measure-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(CLOSE == concat!("</scr", "ipt>"));
        assert!((spring_ease(0.5) - 0.84375).abs() < 1e-9);
    }
}
