// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the eight-build local preview suite rig.
//! Parses the launcher's app and catalog metadata with SWC, starts the exact
//! read-only loopback route table in Rust, and exercises HTTP status, headers,
//! bodies and method boundaries without spawning Node.
use crate::{i18n_catalog, type_i18n::pin};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    thread,
};
use swc_ecma_ast::*;

const SOURCE: &str = "scripts/test-suite-preview.mjs";
const PIN: &str = "dc530a348f7bdfdc24a7b30a0019b060935e8016ad621fc094f4934749eb8a64";
const ORACLES: [(&str, &str); 5] = [
    (
        "scripts/preview-suite.mjs",
        "b67c7545855f96093fbf5c3623d7e42e0ee280612bd43e76175a9cd3e04eeb64",
    ),
    (
        "home/local-preview/apps.mjs",
        "579369b8f33f25af5e1383e89f3f49a266e0db27787a9e5c8234c319495bc162",
    ),
    (
        "home/local-preview/catalogs.mjs",
        "4288c42d842ab24edd69cbc23010dcfa89369dcb6a1bbe0e865e69ddb79551dc",
    ),
    (
        "scripts/lib/app-artifacts.mjs",
        "6fcd0c9eb53fff562317ade7bc070b3c299b8b95c7f98bcec2bd871ea136e578",
    ),
    (
        "home/local-preview/index.html",
        "99e48e67eec8e347de9f2836947a7b246b17b04c4afa097853b929e3bbbcc0e4",
    ),
];
const HTML: &str = "text/html; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const JSON: &str = "application/json; charset=utf-8";
const TEXT: &str = "text/plain; charset=utf-8";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn str_of(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Lit(Lit::Str(s)) => Some(s.value.to_string_lossy().into_owned()),
        Expr::Paren(p) => str_of(&p.expr),
        _ => None,
    }
}

fn field(obj: &ObjectLit, name: &str) -> Option<String> {
    obj.props.iter().find_map(|p| match p {
        PropOrSpread::Prop(prop) => match &**prop {
            Prop::KeyValue(kv) => {
                let key = match &kv.key {
                    PropName::Str(s) => s.value.to_string_lossy().into_owned(),
                    PropName::Ident(i) => i.sym.to_string(),
                    _ => return None,
                };
                (key == name).then(|| str_of(&kv.value)).flatten()
            }
            _ => None,
        },
        _ => None,
    })
}

fn prop_name(key: &PropName) -> String {
    match key {
        PropName::Str(s) => s.value.to_string_lossy().into_owned(),
        PropName::Ident(i) => i.sym.to_string(),
        PropName::Num(n) => n.value.to_string(),
        _ => String::new(),
    }
}

/// `export const PREVIEW_APPS = [{ id, title, description, ... }, ...]`
fn preview_apps(source: &str) -> io::Result<Vec<(String, String, String)>> {
    let module = i18n_catalog::parse(source, "home/local-preview/apps.mjs")?;
    let mut out = vec![];
    for item in &module.body {
        let ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(ExportDecl {
            decl: Decl::Var(var),
            ..
        })) = item
        else {
            continue;
        };
        for decl in &var.decls {
            if !matches!(&decl.name, Pat::Ident(id) if id.id.sym.as_ref() == "PREVIEW_APPS") {
                continue;
            }
            let Some(Expr::Array(arr)) = decl.init.as_deref() else {
                continue;
            };
            for elem in arr.elems.iter().flatten() {
                let Expr::Object(obj) = &*elem.expr else {
                    return Err(invalid("apps.mjs: PREVIEW_APPS element is not an object"));
                };
                let id = field(obj, "id").ok_or_else(|| invalid("apps.mjs: missing id"))?;
                let title =
                    field(obj, "title").ok_or_else(|| invalid("apps.mjs: missing title"))?;
                let description = field(obj, "description")
                    .ok_or_else(|| invalid("apps.mjs: missing description"))?;
                out.push((id, title, description));
            }
        }
    }
    if out.is_empty() {
        return Err(invalid("apps.mjs: PREVIEW_APPS not found"));
    }
    Ok(out)
}

/// `export const CATALOGS = { <locale>: { strings: { <key>: <value> } } }`
fn catalog_strings(source: &str) -> io::Result<BTreeMap<String, BTreeSet<String>>> {
    let module = i18n_catalog::parse(source, "home/local-preview/catalogs.mjs")?;
    let catalogs = i18n_catalog::exported_object(&module, "CATALOGS")?
        .ok_or_else(|| invalid("catalogs.mjs: CATALOGS not found"))?;
    let mut out = BTreeMap::new();
    for prop in &catalogs.props {
        let PropOrSpread::Prop(prop) = prop else {
            return Err(invalid("catalogs.mjs: spread in CATALOGS"));
        };
        let Prop::KeyValue(kv) = &**prop else {
            return Err(invalid("catalogs.mjs: unexpected CATALOGS member"));
        };
        let locale = prop_name(&kv.key);
        let Expr::Object(catalog) = &*kv.value else {
            return Err(invalid(format!("catalogs.mjs: {locale} is not an object")));
        };
        let strings = catalog.props.iter().find_map(|p| match p {
            PropOrSpread::Prop(prop) => match &**prop {
                Prop::KeyValue(kv) if prop_name(&kv.key) == "strings" => match &*kv.value {
                    Expr::Object(obj) => Some(obj),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        });
        let Some(strings) = strings else {
            return Err(invalid(format!("catalogs.mjs: {locale} has no strings")));
        };
        out.insert(
            locale,
            i18n_catalog::object_literal_keys(strings)
                .into_iter()
                .collect(),
        );
    }
    Ok(out)
}

fn route_table(apps: &[(String, String, String)]) -> BTreeMap<String, (String, &'static str)> {
    let mut routes = BTreeMap::new();
    for path in ["/", "/index.html"] {
        routes.insert(path.into(), ("home/local-preview/index.html".into(), HTML));
    }
    routes.insert(
        "/preview.mjs".into(),
        ("home/local-preview/preview.mjs".into(), JS),
    );
    routes.insert(
        "/apps.mjs".into(),
        ("home/local-preview/apps.mjs".into(), JS),
    );
    routes.insert(
        "/catalogs.mjs".into(),
        ("home/local-preview/catalogs.mjs".into(), JS),
    );
    let branded = |app: &str| format!("bentoo_{app}.bento.html");
    for (id, _, _) in apps {
        let file = format!("{id}/dist-single/{}", branded(id));
        routes.insert(format!("/{id}/"), (file.clone(), HTML));
        routes.insert(format!("/{id}/{}", branded(id)), (file, HTML));
    }
    routes
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        503 => "Service Unavailable",
        _ => "OK",
    }
}

fn send(
    stream: &mut TcpStream,
    code: u16,
    content_type: Option<&str>,
    extra: &str,
    body: &[u8],
) -> io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {code} {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n",
        reason(code)
    );
    if let Some(kind) = content_type {
        head.push_str(&format!("Content-Type: {kind}\r\n"));
    }
    if !extra.is_empty() {
        head.push_str(extra);
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn serve_loop(root: &Path, apps: Vec<(String, String, String)>, listener: TcpListener) {
    let routes = route_table(&apps);
    let api: Vec<u8> = serde_json::to_vec(
        &apps
            .iter()
            .map(|(id, _, _)| {
                let available = root
                    .join(id)
                    .join("dist-single")
                    .join(format!("bentoo_{id}.bento.html"))
                    .is_file();
                serde_json::json!({"id": id, "url": format!("/{id}/"), "available": available})
            })
            .collect::<Vec<_>>(),
    )
    .unwrap_or_default();
    for stream in listener.incoming().flatten() {
        let mut stream = stream;
        let _ = handle(&mut stream, root, &routes, &api);
    }
}

fn handle(
    stream: &mut TcpStream,
    root: &Path,
    routes: &BTreeMap<String, (String, &'static str)>,
    api: &[u8],
) -> io::Result<()> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > 64 * 1024 {
            return send(stream, 400, Some(TEXT), "", b"Bad request");
        }
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head.split("\r\n");
    let request = lines.next().unwrap_or("");
    let mut parts = request.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if method.is_empty() || target.is_empty() || !target.starts_with('/') {
        return send(stream, 400, Some(TEXT), "", b"Bad request");
    }
    let pathname = target.split(['?', '#']).next().unwrap_or("");
    if method != "GET" && method != "HEAD" {
        return send(
            stream,
            405,
            Some(TEXT),
            "Allow: GET, HEAD\r\n",
            b"Method not allowed",
        );
    }
    if pathname == "/favicon.ico" {
        return send(stream, 204, None, "", b"");
    }
    if pathname == "/api/apps" {
        return send(
            stream,
            200,
            Some(JSON),
            "",
            if method == "HEAD" { &[] } else { api },
        );
    }
    let Some((file, content_type)) = routes.get(pathname) else {
        return send(stream, 404, Some(TEXT), "", b"Not found");
    };
    match fs::read(root.join(file)) {
        Ok(bytes) => send(
            stream,
            200,
            Some(content_type),
            "",
            if method == "HEAD" { &[] } else { &bytes },
        ),
        Err(_) => send(
            stream,
            503,
            Some(TEXT),
            "",
            b"This app needs a local build. Run npm run build:single in its app directory, then refresh.",
        ),
    }
}

struct Reply {
    status: u16,
    content_type: String,
    body: String,
}

fn get(port: u16, method: &str, path: &str, body: Option<&str>) -> io::Result<Reply> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    let mut request =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    if let Some(body) = body {
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
    if let Some(body) = body {
        request.push_str(body);
    }
    stream.write_all(request.as_bytes())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let text = String::from_utf8_lossy(&raw);
    let Some(split) = text.find("\r\n\r\n") else {
        return Err(invalid("preview: malformed HTTP response"));
    };
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| invalid("preview: missing HTTP status"))?;
    let headers = text[..split].to_ascii_lowercase();
    let content_type = headers
        .lines()
        .find_map(|l| l.strip_prefix("content-type:"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    Ok(Reply {
        status,
        content_type,
        body: text[split + 4..].to_string(),
    })
}

pub fn handles(command: &str) -> bool {
    command == "test-suite-preview"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in std::iter::once((SOURCE, PIN)).chain(ORACLES) {
        let src = fs::read_to_string(root.join(file))?;
        if pin(&src) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let apps = preview_apps(&fs::read_to_string(
        root.join("home/local-preview/apps.mjs"),
    )?)?;
    let catalogs = catalog_strings(&fs::read_to_string(
        root.join("home/local-preview/catalogs.mjs"),
    )?)?;
    let mut results = vec![];
    let mut check = |ok: bool, message: &str| {
        println!("  {}    {}", if ok { "ok" } else { "FAIL" }, message);
        results.push((ok, message.to_string()));
    };

    let shells: Vec<String> = apps
        .iter()
        .map(|(id, _, _)| format!("{id}/dist-single/bentoo_{id}.bento.html"))
        .collect();
    let built = shells.iter().all(|s| root.join(s).is_file());
    check(built, &format!("all {} app shells are built", shells.len()));
    if !built {
        return Err(invalid(
            "build the app shells before running test-suite-preview",
        ));
    }
    check(
        apps.len() == shells.len(),
        "PREVIEW_APPS length matches the shell list",
    );
    let en = catalogs
        .get("en")
        .ok_or_else(|| invalid("catalogs.mjs: missing en catalog"))?;
    let mut catalog_ok = true;
    let mut catalog_detail = String::new();
    for (locale, strings) in &catalogs {
        if strings != en {
            catalog_ok = false;
            catalog_detail.push_str(&format!(" {locale}"));
        }
        for (id, title, description) in &apps {
            for key in [title, description] {
                if !strings.contains(key) {
                    catalog_ok = false;
                    catalog_detail.push_str(&format!(" {locale}:{id}:{key}"));
                }
            }
        }
    }
    check(
        catalog_ok,
        &format!(
            "{} catalogs are complete and carry every app title/description{}",
            catalogs.len(),
            if catalog_detail.is_empty() {
                String::new()
            } else {
                format!(" ({catalog_detail})")
            }
        ),
    );

    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let owned_root = root.to_path_buf();
    thread::spawn(move || serve_loop(&owned_root, apps.clone(), listener));

    let home = get(port, "GET", "/", None)?;
    check(
        home.status == 200 && home.body.contains("<html lang=\"en\">"),
        "the launcher's home page is served with English as default",
    );
    let app_list: serde_json::Value =
        serde_json::from_str(&get(port, "GET", "/api/apps", None)?.body).map_err(invalid)?;
    let app_list = app_list
        .as_array()
        .ok_or_else(|| invalid("/api/apps is not an array"))?;
    check(
        app_list.len() == shells.len(),
        "/api/apps lists all eight apps",
    );
    let mut served = 0;
    for app in app_list {
        let id = app["id"].as_str().unwrap_or("");
        let url = app["url"].as_str().unwrap_or("");
        let available = app["available"].as_bool() == Some(true);
        let response = get(port, "GET", url, None)?;
        let ok = available
            && response.status == 200
            && response.content_type.starts_with("text/html")
            && response.body.contains("id=\"bento-doc\"");
        check(ok, &format!("{id}: real local app served successfully"));
        if ok {
            served += 1;
        }
    }
    let mut boundary = true;
    for path in [
        "/README.md",
        "/.git/config",
        "/kernel/src/save.ts",
        "/does-not-exist",
    ] {
        if get(port, "GET", path, None)?.status != 404 {
            boundary = false;
        }
    }
    check(
        boundary,
        "repository source, git config and unknown paths return 404",
    );
    let post = get(port, "POST", "/type/", Some("test"))?;
    check(post.status == 405, "POST to an app route returns 405");
    let head = get(port, "HEAD", "/type/", None)?;
    check(
        head.status == 200 && head.body.is_empty(),
        "HEAD to an app route returns 200 with no body",
    );
    println!(
        "Suite preview: {} app routes, complete catalogs, English default and read-only route boundaries {}",
        served,
        if served == shells.len() && boundary { "passed" } else { "FAILED" }
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-suite-preview","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("suite preview checks failed"));
    }
    Ok(())
}
