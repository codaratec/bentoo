// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Shared pinned oracles for the native bento/mail browser rigs.
use crate::browser::Page;
use base64::{engine::general_purpose::STANDARD, Engine};
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

pub const MIME_REFERENCE: &str = "mail/src/mime-reference.ts";
pub const MIME_REFERENCE_PIN: &str =
    "ced6f05c86571c6bae55aed01878c93cb88e923601adb3ac7a896d882f030441";
pub const HOSTILE: &str = "scripts/lib/mail-hostile.mjs";
pub const HOSTILE_PIN: &str = "db3cac223b26510ad0e430ddd893cf03f5ba7353f3689f535fd9ab7a5d24b041";

pub fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

pub fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}

/// Strip the pinned pure-TypeScript MIME reference into a page-world oracle.
pub fn reference_oracle(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(MIME_REFERENCE))?;
    if pin(&source) != MIME_REFERENCE_PIN {
        return Err(invalid(
            "mail MIME reference oracle changed; review its body before updating the pin",
        ));
    }
    let imports =
        Regex::new(r##"(?m)^import\b[\s\S]*?from\s*['"][^'"]+['"];?\s*"##).map_err(invalid)?;
    let stripped = crate::webext_id::strip::erase(&source, MIME_REFERENCE)?;
    let cleaned = imports.replace_all(&stripped, "");
    let cleaned = cleaned
        .lines()
        .filter(|line| !line.starts_with("export type ") && !line.starts_with("export {"))
        .map(|line| line.replacen("export ", "", 1))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(format!(
        "(()=>{{{cleaned}\nwindow.__mailRef={{summarize,parseMessage,splitMbox,buildMessage}}}})();"
    ))
}

/// Build the hostile RFC822 message defined by the pinned mail-hostile fixture.
pub fn hostile_raw(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(HOSTILE))?;
    if pin(&source) != HOSTILE_PIN {
        return Err(invalid(
            "mail hostile fixture changed; review its body before updating the pin",
        ));
    }
    let pwn = source
        .split_once("export const PWN = (n) => `")
        .and_then(|(_, rest)| rest.split_once('`'))
        .ok_or_else(|| invalid("mail hostile fixture has no PWN template"))?
        .0;
    let mut html = source
        .split_once("export const HOSTILE_HTML = `")
        .and_then(|(_, rest)| rest.split_once('`'))
        .ok_or_else(|| invalid("mail hostile fixture has no HOSTILE_HTML template"))?
        .0
        .to_string();
    for n in 1..=11 {
        let marker = format!("${{PWN({n})}}");
        if html.contains(&marker) {
            html = html.replace(&marker, &pwn.replace("${n}", &n.to_string()));
        }
    }
    if html.contains("${PWN(") {
        return Err(invalid("unexpanded PWN marker in hostile message"));
    }
    let b64 = STANDARD.encode(html.as_bytes());
    let wrapped = b64
        .as_bytes()
        .chunks(76)
        .map(|chunk| std::str::from_utf8(chunk).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\r\n");
    let subject = "<img src=x onerror=window.PWNED=20>";
    let sender = "<script>window.PWNED=21</script>";
    let filename = "<img src=x onerror=window.PWNED=23>.txt";
    Ok([
        format!(
            "From: \"{}\" <mallory@evil.example>",
            sender.replace('"', "")
        ),
        "To: you@example.com".into(),
        "Reply-To: other@evil.example".into(),
        format!("Subject: {subject}"),
        "Date: Mon, 30 Nov 2026 10:00:00 +0000".into(),
        "Message-ID: <hostile@evil.example>".into(),
        "MIME-Version: 1.0".into(),
        "Content-Type: multipart/mixed; boundary=\"mix\"".into(),
        String::new(),
        "--mix".into(),
        "Content-Type: text/html; charset=utf-8".into(),
        "Content-Transfer-Encoding: base64".into(),
        String::new(),
        wrapped,
        "--mix".into(),
        format!("Content-Type: text/plain; name=\"{filename}\""),
        format!("Content-Disposition: attachment; filename=\"{filename}\""),
        String::new(),
        "attached".into(),
        "--mix--".into(),
        String::new(),
    ]
    .join("\r\n"))
}

/// Count the green block's pixels in a PNG screenshot (data URL or base64).
pub fn green_pixels(page: &mut Page, png_base64: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        r#"(async()=>{{
          const img=new Image();img.src="data:image/png;base64,{}";await img.decode();
          const c=document.createElement('canvas');c.width=img.width;c.height=img.height;
          const g=c.getContext('2d');g.drawImage(img,0,0);
          const d=g.getImageData(0,0,c.width,c.height).data;
          let n=0;for(let i=0;i<d.length;i+=4)if(Math.abs(d[i]-12)<12&&Math.abs(d[i+1]-200)<12&&Math.abs(d[i+2]-90)<12)n++;
          return n;
        }})()"#,
        png_base64
    ))
}
