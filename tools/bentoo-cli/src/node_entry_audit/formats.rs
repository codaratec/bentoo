// SPDX-License-Identifier: MIT
use super::*;
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::{EsVersion, ExportSpecifier, ImportSpecifier, ModuleDecl, ModuleItem};
use swc_ecma_parser::{lexer::Lexer, EsSyntax, Parser, StringInput, Syntax, TsSyntax};
// Complete local shell sources reviewed as Node-free declarations. The pins are
// CRLF-normalized full bodies; no shell body is executed or given credit here.
const REVIEWED_SHELL_TOOLS: &[(&str, &str)] = &[
    (
        "home/android/gradlew.bat",
        "59328c7a17f673b1a63040bfb380a0c749e5d6df3406f7f18641060314cd9aa1",
    ),
    (
        "home/desktop/agent/fido-rig.sh",
        "2dd63a16d178c18d81bafb1b9e1378acf9f2e9b7047f005ee9264a7875635812",
    ),
    (
        "home/desktop/agent/keyring-rig.sh",
        "8a947934bca65c8fc4e3573c30c08ba86f9d67af3ef73ba69466bd2d0719bc7d",
    ),
    (
        "home/desktop/agent/supply-chain-check.sh",
        "f92c0e2c406c7b02e1c2f43946b971a0eef35c5239611906d7a495190d5131b7",
    ),
    (
        "home/desktop/agent/tpm-rig.sh",
        "a908ab4351956cfc124d156adc87e46dc669f48e8c24b09cb1fee67453e80022",
    ),
    (
        "home/desktop/host/gate-binary.sh",
        "b61a6793001c0e914d733c800f764fd5a8d2737704b564fc3731e2d3cb77c435",
    ),
    (
        "home/desktop/host/release-check.sh",
        "661c31c0da18da6d155c2290bdf25b35471b636b316219b6e30e18b7603f6a6e",
    ),
    (
        "home/desktop/host/rig/fakebus.sh",
        "e022b2408e47fd27a1efd4abee9bf1fae4713ac81b1e05c02501fc0196f67e49",
    ),
    (
        "home/desktop/host/rig/lock-rig.sh",
        "e3593bc96400ed606f3b241ae7242d0170000edbef1cf4d45e2f87f49f5ccf65",
    ),
    (
        "home/desktop/host/rig/run.sh",
        "3cf3424e35c64ddad10e679df387ca50c1f8025b0f6fc8919e5f1ef102cc4377",
    ),
    (
        "home/desktop/host/rig/wv2version.ps1",
        "27f6e39491bca5fc264e470b178526b4bee1959a9eed28251c52afd11b282ee5",
    ),
];
// The complete static-host Dockerfile was reviewed: its RUN assertion proves
// Node/npm absence and the eight published app entries, and invokes neither.
const REVIEWED_DENIAL_PROBE: (&str, &str) = (
    "deploy/static/Dockerfile",
    "68ad9071a60e3662c037de9fa4cde8719824f19b2e8684ab682fd258962268fc",
);
fn reviewed_denial_pin(path: &str, source: &str) -> Option<&'static str> {
    let normalized = source.replace("\r\n", "\n");
    let actual = format!("{:x}", Sha256::digest(normalized.as_bytes()));
    (path == REVIEWED_DENIAL_PROBE.0 && actual == REVIEWED_DENIAL_PROBE.1)
        .then_some(REVIEWED_DENIAL_PROBE.1)
}
#[cfg(test)]
pub(super) fn reviewed_shell_paths() -> impl Iterator<Item = &'static str> {
    REVIEWED_SHELL_TOOLS.iter().map(|(path, _)| *path)
}
pub(super) fn reviewed_shell_pin(path: &str, source: &str) -> Option<&'static str> {
    let normalized = source.replace("\r\n", "\n");
    let actual = format!("{:x}", Sha256::digest(normalized.as_bytes()));
    REVIEWED_SHELL_TOOLS
        .iter()
        .find(|(candidate, _)| *candidate == path)
        .and_then(|(_, pin)| (actual == *pin).then_some(*pin))
}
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
                    if let Some(pin) = reviewed_denial_pin(path, source) {
                        row["classification"] = json!("declared-native");
                        row["reason"] = json!("complete static-host Dockerfile reviewed: Node/npm absence and published app entries are asserted; no Node executable is invoked");
                        row["reviewed_sha256"] = json!(pin);
                    } else {
                        row["reason"]=json!("negative command-v Node absence probes are not Node executable invocations; remaining shell syntax is unreviewed");
                    }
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
        if let Some(pin) = reviewed_shell_pin(path, source) {
            out.declaration(
                path,
                "line:1",
                "shell-tool-source",
                json!(path),
                "declared-native",
                "complete local shell source reviewed as Node-free; not executed by this inventory",
            );
            out.entries.last_mut().unwrap()["reviewed_sha256"] = json!(pin);
        } else {
            out.declaration(
                path,
                "line:1",
                "shell-tool-source",
                json!(path),
                "unreviewed",
                "shell source is not executed or given transitive Node-free credit",
            );
        }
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
