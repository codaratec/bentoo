// SPDX-License-Identifier: MIT
use super::*;
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::{EsVersion, ExportSpecifier, ImportSpecifier, ModuleDecl, ModuleItem};
use swc_ecma_parser::{lexer::Lexer, EsSyntax, Parser, StringInput, Syntax, TsSyntax};
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |p| p.0)
}
fn image(name: &str) -> &'static str {
    let base = name.rsplit('/').next().unwrap_or(name);
    if base == "node" || base.starts_with("node:") || base.starts_with("node@") {
        "node-bound"
    } else if base == "nginx" || base.starts_with("nginx:") || base.starts_with("nginx@") {
        "declared-native"
    } else {
        "unreviewed"
    }
}
pub(super) fn docker(path: &str, source: &str, out: &mut Collector<'_>) -> io::Result<()> {
    let mut logical = String::new();
    let mut start = 0;
    for (i, line) in source.lines().enumerate() {
        if logical.is_empty() {
            start = i + 1;
            if line.trim_start().starts_with('#') || line.trim().is_empty() {
                continue;
            }
        }
        let line = line.trim_end();
        let continued = line.ends_with('\\');
        logical.push_str(if continued {
            line.trim_end_matches('\\')
        } else {
            line
        });
        if continued {
            logical.push(' ');
            continue;
        }
        let (instruction, body) = logical
            .trim()
            .split_once(char::is_whitespace)
            .unwrap_or((&logical, ""));
        let location = format!("line:{start}");
        let upper = instruction.to_ascii_uppercase();
        let body = body.trim();
        match upper.as_str() {
            "FROM" => {
                let name = body
                    .split_whitespace()
                    .find(|w| !w.starts_with("--"))
                    .unwrap_or("");
                out.declaration(path,&location,"container-image",json!(name),image(name),"literal image declaration only; no image pull, digest or container execution proof");
            }
            "RUN" | "CMD" | "ENTRYPOINT" | "SHELL" => {
                let command = if body.starts_with('[') {
                    serde_json::from_str(body)
                        .map_err(|e| invalid(format!("{path}:{start}: {e}")))?
                } else {
                    json!(body)
                };
                out.command(
                    path,
                    &location,
                    &format!("docker-{}", upper.to_ascii_lowercase()),
                    command,
                    parent(path),
                );
                if upper == "RUN"
                    && body.contains("! command -v node")
                    && body.contains("! command -v npm")
                {
                    let row = out.entries.last_mut().unwrap();
                    row["denial_probe"] = json!(true);
                    row["reason"]=json!("negative command-v Node absence probes are not Node executable invocations; remaining shell syntax is unreviewed");
                }
            }
            _ => {}
        }
        logical.clear();
    }
    if !logical.is_empty() {
        return Err(invalid(format!("{path}: unterminated Docker continuation")));
    }
    Ok(())
}
pub(super) fn compose(path: &str, source: &str, out: &mut Collector<'_>) -> io::Result<()> {
    let doc = crate::ci_catalog::parse_bounded_yaml(source, path)?;
    let Some(services) = doc.get("services").and_then(Value::as_object) else {
        out.declaration(
            path,
            "/services",
            "compose",
            json!("<unreviewed services structure; see source>"),
            "unreviewed",
            "literal services mapping missing",
        );
        return Ok(());
    };
    for (name, service) in services {
        let prefix = format!("/services/{}", pointer(name));
        if let Some(img) = service.get("image") {
            out.declaration(
                path,
                &format!("{prefix}/image"),
                "container-image",
                img.clone(),
                img.as_str().map_or("unreviewed", image),
                "literal image declaration; no image or deployment verification",
            );
        }
        for field in ["entrypoint", "command"] {
            if let Some(command) = service.get(field) {
                out.command(
                    path,
                    &format!("{prefix}/{field}"),
                    "compose-command",
                    command.clone(),
                    parent(path),
                );
            }
        }
        if let Some(build) = service.get("build") {
            out.declaration(
                path,
                &format!("{prefix}/build"),
                "compose-build",
                json!({"context":build.as_str().or_else(||build.get("context").and_then(Value::as_str)),"other_build_fields":"unreviewed and omitted"}),
                "unreviewed",
                "build context is a declaration; external/inherited Docker inputs are not resolved",
            );
        }
    }
    Ok(())
}
pub(super) fn procfile(path: &str, source: &str, out: &mut Collector<'_>) {
    for (i, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((_, cmd)) = line.split_once(':') {
            out.command(
                path,
                &format!("line:{}", i + 1),
                "procfile-command",
                json!(cmd.trim()),
                parent(path),
            );
        } else {
            out.declaration(
                path,
                &format!("line:{}", i + 1),
                "procfile-command",
                json!(line),
                "unreviewed",
                "missing process-name separator",
            );
        }
    }
}
pub(super) fn launch(path: &str, source: &str, out: &mut Collector<'_>) -> io::Result<()> {
    let doc: Value = match serde_json::from_str(source) {
        Ok(v) => v,
        Err(_) => {
            out.declaration(
                path,
                "/",
                "launch-config",
                json!("<unparsed launch source; see file receipt>"),
                "unreviewed",
                "non-JSON/JSONC launch syntax is not interpreted",
            );
            return Ok(());
        }
    };
    let Some(configurations) = doc.get("configurations").and_then(Value::as_array) else {
        out.declaration(
            path,
            "/configurations",
            "launch-config",
            json!("<unreviewed configurations structure; see source>"),
            "unreviewed",
            "literal configurations array missing",
        );
        return Ok(());
    };
    for (i, config) in configurations.iter().enumerate() {
        let location = format!("/configurations/{i}");
        let cwd = config.get("cwd").and_then(Value::as_str).unwrap_or("");
        let executable = config.get("runtimeExecutable").and_then(Value::as_str);
        let args = config
            .get("runtimeArgs")
            .or_else(|| config.get("args"))
            .and_then(Value::as_array);
        if let Some(executable) = executable {
            let mut argv = vec![json!(executable)];
            if let Some(args) = args {
                argv.extend(args.clone())
            }
            out.command(path, &location, "launch-command", json!(argv), cwd);
        } else if matches!(
            config.get("type").and_then(Value::as_str),
            Some("node" | "pwa-node")
        ) {
            out.declaration(
                path,
                &location,
                "launch-command",
                json!({"type":config.get("type"),"program":config.get("program")}),
                "node-bound",
                "explicit Node debugger host declaration",
            );
        } else {
            out.declaration(
                path,
                &location,
                "launch-command",
                json!({"type":config.get("type"),"program":config.get("program"),"runtime":"unresolved"}),
                "unreviewed",
                "implicit launch runtime is not resolved",
            );
        }
        let row = out.entries.last_mut().unwrap();
        row["name"] = config.get("name").cloned().unwrap_or(Value::Null);
        if config.get("env").is_some() || config.get("envFile").is_some() {
            row["unreviewed_launch_environment"] = json!(true);
            if row["classification"] == "declared-native" {
                row["classification"] = json!("unreviewed");
                row["reason"] =
                    json!("launch environment controls were not reviewed; values are omitted");
            }
        }
    }
    Ok(())
}
fn runtime_imports(source: &str, path: &str) -> io::Result<Vec<String>> {
    GLOBALS.set(&Globals::new(), || {
        let cm: Lrc<SourceMap> = Default::default();
        let file = cm.new_source_file(FileName::Custom(path.into()).into(), source.to_string());
        let syntax = if path.ends_with(".ts") {
            Syntax::Typescript(TsSyntax {
                decorators: true,
                ..Default::default()
            })
        } else {
            Syntax::Es(EsSyntax::default())
        };
        let lexer = Lexer::new(syntax, EsVersion::latest(), StringInput::from(&*file), None);
        let mut parser = Parser::new_from(lexer);
        let module = parser
            .parse_module()
            .map_err(|e| invalid(format!("{e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("recovered tooling parser error"));
        }
        let mut found = vec![];
        for item in module.body {
            let source = match item {
                ModuleItem::ModuleDecl(ModuleDecl::Import(n))
                    if !n.type_only
                        && (n.specifiers.is_empty()
                            || !n.specifiers.iter().all(
                                |s| matches!(s,ImportSpecifier::Named(s) if s.is_type_only),
                            )) =>
                {
                    Some(n.src)
                }
                ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(n))
                    if !n.type_only
                        && (n.specifiers.is_empty()
                            || !n.specifiers.iter().all(
                                |s| matches!(s,ExportSpecifier::Named(s) if s.is_type_only),
                            )) =>
                {
                    n.src
                }
                ModuleItem::ModuleDecl(ModuleDecl::ExportAll(n)) if !n.type_only => Some(n.src),
                _ => None,
            };
            if let Some(source) = source {
                let name = source.value.to_string_lossy().into_owned();
                if name.starts_with("node:") {
                    found.push(name)
                }
            }
        }
        found.sort();
        found.dedup();
        Ok(found)
    })
}
fn node_shebang(source: &str) -> bool {
    let Some(header) = source.lines().next().and_then(|l| l.strip_prefix("#!")) else {
        return false;
    };
    let mut words = header.split_whitespace();
    let Some(first) = words.next() else {
        return false;
    };
    let base = first.rsplit('/').next().unwrap_or(first);
    if matches!(base, "node" | "nodejs" | "tsx" | "ts-node") {
        return true;
    }
    base == "env"
        && words
            .find(|w| !w.starts_with('-') && !w.contains('='))
            .is_some_and(|w| matches!(w, "node" | "nodejs" | "tsx" | "ts-node"))
}
pub(super) fn source(path: &str, source: &str, out: &mut Collector<'_>) {
    let extension = path.rsplit('.').next().unwrap_or("");
    if matches!(extension, "sh" | "ps1" | "cmd" | "bat") {
        out.declaration(
            path,
            "line:1",
            "shell-tool-source",
            json!(path),
            "unreviewed",
            "shell source is not executed or given transitive Node-free credit",
        );
        return;
    }
    let shebang = node_shebang(source);
    let imports = runtime_imports(source, path);
    let imported = matches!(&imports,Ok(v) if !v.is_empty());
    if !shebang && !imported {
        if imports.is_err() {
            out.declaration(
                path,
                "/",
                "tool-source",
                json!(path),
                "unreviewed",
                "native AST inspection could not read this tooling module",
            );
        }
        return;
    }
    let role = if path.starts_with("scripts/test-") || path.starts_with("runtime/tests/") {
        "legacy-oracle"
    } else if path.starts_with("scripts/lib/") {
        "legacy-support-module"
    } else {
        "tooling-source"
    };
    out.declaration(path,"line:1",if shebang{"node-shebang"}else{"node-tool-module"},json!(path),"node-bound","Node shebang or actual AST runtime node:* dependency declaration; source marker is not proof the legacy entry is still selected");
    let row = out.entries.last_mut().unwrap();
    row["role"] = json!(role);
    row["runtime_imports"] = json!(imports.unwrap_or_default());
    row["native_equivalent_available"] = json!(out.native_sources.contains(path));
    row["active_workflow_requirement_inferred"] = json!(false);
}
