// SPDX-License-Identifier: MIT
use super::*;
fn packages() -> Packages {
    let mut p = Packages::default();
    p.insert(
        "app/package.json",
        json!({"scripts":{},"devDependencies":{"vite":"7.3.6","typescript":"5.8.3"}}),
    );
    p.insert("app/package-lock.json",json!({"lockfileVersion":3,"packages":{
        "":{"name":"app"},
        "node_modules/vite":{"version":"7.3.6","bin":{"vite":"bin/vite.js"},"engines":{"node":">=20.19.0"},"integrity":"sha512-fixture-vite","resolved":"https://registry.npmjs.org/vite/-/vite-7.3.6.tgz"},
        "node_modules/typescript":{"version":"5.8.3","bin":{"tsc":"bin/tsc"},"engines":{"node":">=14.17"},"integrity":"sha512-fixture-ts"}
    }}));
    p
}
#[test]
fn literal_commands_distinguish_executable_words_from_quotes_and_expansion() {
    let p = packages();
    for command in [
        "vite --host 127.0.0.1",
        "SINGLEFILE=1 node ../scripts/build-app.mjs --single",
        "\"C:\\Program Files\\nodejs\\node.exe\" file.mjs",
        "node_modules/.bin/tsc -b",
        "echo 'node is data' && npx --yes playwright test",
    ] {
        let r = commands::classify(&json!(command), "app", &p);
        assert_eq!(r["classification"], "node-bound", "{command}");
    }
    for command in [
        "echo 'node script.mjs'",
        "printf vite",
        "test -f node",
        "! command -v node && ! command -v npm",
        "C:/owned/esbuild.exe --bundle entry.ts",
        "$(npm run choose)",
        "echo x | node y",
        "node ${ENTRY}",
        "PATH=/unreviewed tools/bentoo-cli/target/release/bentoo build --all",
        "RUSTC_WRAPPER=unreviewed cargo test --locked --manifest-path runtime/Cargo.toml --workspace",
        "env node server.mjs",
        "node \"unterminated",
    ] {
        let r = commands::classify(&json!(command), "app", &p);
        assert_eq!(r["classification"], "unreviewed", "{command}");
        assert_eq!(r["execution_credit"], false);
    }
    assert_eq!(
        commands::classify(&json!(["X=1", "node", "server.mjs"]), "app", &p)["classification"],
        "unreviewed"
    );
    assert_eq!(
        commands::classify(&json!(["node", "X=1"]), "app", &p)["classification"],
        "node-bound"
    );
    assert_eq!(
        commands::classify(&json!("echo \"\\\"; node is text\""), "app", &p)["classification"],
        "unreviewed"
    );
}
#[test]
fn every_bare_npm_cli_carries_its_own_actual_lock_evidence() {
    let p = packages();
    let r = commands::classify(&json!("vite build && tsc -b"), "app/subdir", &p);
    let bindings = r["node_bindings"].as_array().unwrap();
    assert_eq!(bindings.len(), 2);
    assert_eq!(bindings[0]["locked_bins"][0]["version"], "7.3.6");
    assert_eq!(bindings[0]["locked_bins"][0]["target"], "bin/vite.js");
    assert_eq!(bindings[0]["locked_bins"][0]["node_engine"], ">=20.19.0");
    assert_eq!(
        bindings[1]["locked_bins"][0]["integrity"],
        "sha512-fixture-ts"
    );
    assert!(
        commands::classify(&json!("wrangler dev"), "other", &p)["node_bindings"][0]["locked_bins"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        commands::classify(&json!("wrangler dev"), "other", &p)["classification"],
        "node-bound"
    );
}
#[test]
fn reviewed_native_syntax_is_a_declaration_never_physical_tool_credit() {
    let p = packages();
    for command in [
        "tools/bentoo-cli/target/release/bentoo build --all",
        "tools/bentoo-cli/target/release/bentoo dev --app slides --host 127.0.0.1 --port 5199",
        "tools/bentoo-cli/target/release/bentoo serve-dir --dir site --host 127.0.0.1 --port 5192",
    ] {
        let r = commands::classify(&json!(command), "", &p);
        assert_eq!(r["classification"], "declared-native");
        assert_eq!(r["execution_credit"], false);
    }
    for command in [
        "/outside/bentoo build --all",
        "bentoo dev --app slides --host 0.0.0.0 --port 5199",
        "bentoo dev --app unknown --host 127.0.0.1 --port 5199",
        "bentoo build --all --unknown",
    ] {
        assert_eq!(
            commands::classify(&json!(command), "", &p)["classification"],
            "unreviewed",
            "{command}"
        );
    }
}
fn collect(p: &Packages, f: impl FnOnce(&mut Collector<'_>)) -> Vec<Value> {
    let native = BTreeSet::from(["scripts/test-owned.ts".to_string()]);
    let mut c = Collector {
        entries: vec![],
        packages: p,
        native_sources: &native,
    };
    f(&mut c);
    c.entries
}
#[test]
fn container_headers_exec_arrays_and_absence_probes_are_independent() {
    let p = packages();
    let r = collect(&p, |out| {
        formats::docker(
            "deploy/Dockerfile",
            r#"FROM nginx:stable-alpine
RUN ! command -v node && ! command -v npm
CMD ["nginx","-p","/srv/bentoo/","-c","/etc/nginx/nginx.conf","-g","daemon off;"]
"#,
            out,
        )
        .unwrap()
    });
    assert_eq!(r.len(), 3);
    assert_eq!(r[0]["classification"], "declared-native");
    assert_eq!(r[1]["classification"], "unreviewed");
    assert_eq!(r[1]["denial_probe"], true);
    assert_eq!(r[2]["classification"], "declared-native");
    let r = collect(&p, |out| {
        formats::docker(
            "Dockerfile",
            "FROM node:24 AS build\nCMD [\"node\",\"serve.mjs\"]\n",
            out,
        )
        .unwrap()
    });
    assert!(r.iter().all(|e| e["classification"] == "node-bound"));
    let r = collect(&p, |out| {
        formats::procfile(
            "Procfile",
            "# node is a comment\nweb: node server.mjs\nunknown syntax\n",
            out,
        )
    });
    assert_eq!(r.len(), 2);
    assert_eq!(r[0]["classification"], "node-bound");
    assert_eq!(r[1]["classification"], "unreviewed");
}
#[test]
fn structured_service_and_launch_argv_are_not_shell_text() {
    let p = packages();
    let r = collect(&p, |out| {
        formats::launch(".claude/launch.json",&json!({"configurations":[
        {"runtimeExecutable":"npm","runtimeArgs":["run","dev"],"cwd":"app"},
        {"runtimeExecutable":"tools/bentoo-cli/target/release/bentoo","runtimeArgs":["dev","--app","slides","--host","127.0.0.1","--port","5199"]},
        {"runtimeExecutable":"python3","runtimeArgs":["-m","http.server"]},
        {"runtimeExecutable":"tools/bentoo-cli/target/release/bentoo","runtimeArgs":["serve-dir","--dir","site","--host","127.0.0.1","--port","5192"]},
        {"type":"pwa-node","program":"server.js"}
    ]}).to_string(),out).unwrap()
    });
    assert_eq!(
        r.iter()
            .map(|r| r["classification"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "node-bound",
            "declared-native",
            "unreviewed",
            "declared-native",
            "node-bound"
        ]
    );
    let r = collect(&p, |out| {
        formats::compose("compose.yml","services:\n  web:\n    image: node:24\n    command: [node, serve.mjs]\n  other:\n    image: ${UNOBSERVED_IMAGE}\n    entrypoint: [sh, -c, 'node nested.mjs']\n",out).unwrap()
    });
    assert_eq!(r[0]["classification"], "node-bound");
    assert_eq!(r[1]["classification"], "node-bound");
    assert_eq!(r[2]["classification"], "unreviewed");
    assert_eq!(r[3]["classification"], "unreviewed");
}
#[test]
fn actual_ast_imports_exclude_types_comments_strings_and_generic_browser_sources() {
    let p = packages();
    let r = collect(&p, |out| {
        formats::source(
            "scripts/test-owned.ts",
            "#!/usr/bin/env node\nimport fs from 'node:fs';",
            out,
        );
        formats::source(
            "home/web/offline.mjs",
            "import { createHash } from 'node:crypto';",
            out,
        );
        formats::source(
            "scripts/pure.ts",
            "// import fs from 'node:fs'\nconst a='node:fs';function f(node: string){return node}",
            out,
        );
        formats::source("scripts/types.ts", "import type { X } from 'node:fs';", out);
        formats::source(
            "scripts/named-types.ts",
            "import {type Foo} from 'node:fs'; export {type Bar} from 'node:path';",
            out,
        );
    });
    assert_eq!(r.len(), 2);
    assert_eq!(r[0]["role"], "legacy-oracle");
    assert_eq!(r[0]["native_equivalent_available"], true);
    assert_eq!(r[0]["active_workflow_requirement_inferred"], false);
    assert_eq!(r[1]["kind"], "node-tool-module");
    assert!(!source_launcher("dash/src/dialog.ts"));
    assert!(!source_launcher("server/directory/src/rosterlog.js"));
    assert!(source_launcher("convert/cli.mjs"));
    assert!(source_launcher("slides/vite.config.ts"));
    let empty = collect(&p, |out| {
        formats::source("scripts/empty-import.ts", "import {} from 'node:fs';", out);
        formats::source("scripts/empty-export.ts", "export {} from 'node:fs';", out);
    });
    assert_eq!(empty.len(), 2);
    assert!(empty.iter().all(|e| e["classification"] == "node-bound"));
}
#[test]
fn unknown_launch_environments_and_parse_failures_never_emit_private_values() {
    let p = packages();
    let r = collect(&p, |out| {
        formats::launch(".claude/launch.json",&json!({"configurations":[
            {"runtimeExecutable":"tools/bentoo-cli/target/release/bentoo","runtimeArgs":["build","--all"],"env":{"RUSTC_WRAPPER":"must-not-leak"}},
            {"type":"node","program":"server.mjs","env":{"TOKEN":"must-not-leak"}}
        ]}).to_string(),out).unwrap();
        formats::launch(
            ".vscode/launch.json",
            "{ env: { TOKEN: 'must-not-leak' }",
            out,
        )
        .unwrap();
        out.command(
            "Procfile",
            "line:1",
            "procfile-command",
            json!("TOKEN=must-not-leak node serve.mjs --token must-not-leak"),
            "",
        );
    });
    assert_eq!(r[0]["classification"], "unreviewed");
    assert_eq!(r[0]["unreviewed_launch_environment"], true);
    assert_eq!(r[1]["classification"], "node-bound");
    assert_eq!(r[2]["classification"], "unreviewed");
    assert!(!serde_json::to_string(&r).unwrap().contains("must-not-leak"));
}
#[test]
fn whole_inventory_preserves_package_hosting_empty_manifests_and_exclusion_counts() {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    for (path, source) in [
        (
            "app/package.json",
            r#"{"scripts":{"native":"bentoo build --all","dev":"vite"}}"#,
        ),
        ("server/package.json", r#"{"type":"module"}"#),
        (
            "node_modules/vendor/package.json",
            r#"{"scripts":{"bad":"node evil"}}"#,
        ),
        (
            "fixtures/package.json",
            r#"{"scripts":{"bad":"node evil"}}"#,
        ),
        (".cache/package.json", r#"{"scripts":{"bad":"node evil"}}"#),
        ("app/src/browser.ts", "import type { X } from 'node:fs';"),
        (
            "scripts/test-retained.ts",
            "#!/usr/bin/env node\nimport fs from 'node:fs';",
        ),
    ] {
        let target = stage.path.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, source).unwrap();
    }
    let r = inventory(&stage.path).unwrap();
    assert_eq!(r["counts"]["package_manifests"], 2);
    assert_eq!(r["counts"]["package_scripts"], 2);
    assert_eq!(r["counts"]["node_bound_entry_declarations"], 2);
    assert_eq!(r["counts"]["command_declarations"], 2);
    assert_eq!(r["counts"]["node_shebang_declarations"], 1);
    assert_eq!(r["counts"]["source_markers"], 1);
    assert_eq!(
        r["counts"]["source_markers_are_active_dependency_counts"],
        false
    );
    let native = r["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["location"] == "/scripts/native")
        .unwrap();
    assert_eq!(native["body_classification"], "declared-native");
    assert_eq!(native["classification"], "node-bound");
    assert_eq!(r["exclusions"]["observed"]["node_modules"], 1);
    assert_eq!(r["exclusions"]["observed"]["fixtures"], 1);
    assert_eq!(r["complete"], false);
    assert_eq!(r["transitive_runtime_proof"], false);
    assert_eq!(r["execution_credit"], false);
}

#[test]
fn reviewed_shell_sources_are_declarations_only_at_their_exact_pins() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let p = packages();
    let paths = formats::reviewed_shell_paths().collect::<Vec<_>>();
    assert_eq!(paths.len(), 11);
    for path in paths {
        let source = fs::read_to_string(root.join(path)).unwrap();
        assert!(
            formats::reviewed_shell_pin(path, &source).is_some(),
            "{path}: pin lookup failed"
        );
        let lf = source.replace("\r\n", "\n");
        for body in [source.clone(), lf.replace('\n', "\r\n")] {
            let rows = collect(&p, |out| formats::source(path, &body, out));
            assert_eq!(rows.len(), 1, "{path}");
            assert_eq!(rows[0]["classification"], "declared-native", "{path}");
            assert_eq!(rows[0]["execution_credit"], false, "{path}");
            assert!(rows[0]["reviewed_sha256"].as_str().is_some(), "{path}");
        }
        let changed = format!("{source}\n# unreviewed change\n");
        let rows = collect(&p, |out| formats::source(path, &changed, out));
        assert_eq!(rows[0]["classification"], "unreviewed", "{path}");
        assert!(rows[0].get("reviewed_sha256").is_none(), "{path}");
    }
}

#[test]
fn reviewed_static_dockerfile_denial_probe_is_a_declaration_not_execution_credit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let p = packages();
    let path = "deploy/static/Dockerfile";
    let source = fs::read_to_string(root.join(path)).unwrap();
    for body in [
        source.clone(),
        source.replace("\r\n", "\n").replace('\n', "\r\n"),
    ] {
        let rows = collect(&p, |out| formats::docker(path, &body, out).unwrap());
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1]["kind"], "docker-run");
        assert_eq!(rows[1]["denial_probe"], true);
        assert_eq!(rows[1]["classification"], "declared-native");
        assert_eq!(rows[1]["execution_credit"], false);
        assert!(rows[1]["reviewed_sha256"].as_str().is_some());
    }
    let changed = format!("{source}\n# unreviewed change\n");
    let rows = collect(&p, |out| formats::docker(path, &changed, out).unwrap());
    assert_eq!(rows[1]["classification"], "unreviewed");
    assert_eq!(rows[1]["denial_probe"], true);
    assert!(rows[1].get("reviewed_sha256").is_none());
}
