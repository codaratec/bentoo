// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use serde_json::json;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn stage() -> crate::deck_assets::Stage {
    crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap()
}
fn options(path: PathBuf, service: &str) -> Options {
    Options {
        root: root(),
        service: service.into(),
        state: path,
        host: "127.0.0.1".parse().unwrap(),
        port: 0,
        watch: true,
        no_download: true,
        prepare_only: true,
        duration_ms: None,
        vars: None,
        runtime_archive: None,
    }
}
fn parse(args: &[&str]) -> io::Result<Options> {
    Options::parse(
        &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        &root(),
    )
}

#[test]
fn worker_options_are_explicit_loopback_and_fail_closed() {
    let fixture = stage();
    let name = fixture.path.join("profile");
    let name = name.to_str().unwrap();
    let selected = parse(&["worker-dev", "--service", "sync", "--state", name]).unwrap();
    assert_eq!(selected.port, 8787);
    assert!(selected.watch && !selected.no_download && !selected.prepare_only);
    assert!(selected.runtime_archive.is_none());
    let archive = fixture.path.join("explicit-source.tgz");
    let archive = archive.to_str().unwrap();
    let offline = parse(&[
        "worker-dev",
        "--service",
        "sync",
        "--state",
        name,
        "--no-download",
        "--runtime-archive",
        archive,
    ])
    .unwrap();
    assert!(offline.no_download);
    assert_eq!(offline.runtime_archive, Some(PathBuf::from(archive)));
    assert!(parse(&[
        "worker-dev",
        "--service",
        "sync",
        "--state",
        name,
        "--runtime-archive"
    ])
    .is_err());
    assert!(parse(&[
        "worker-dev",
        "--service",
        "sync",
        "--state",
        name,
        "--runtime-archive",
        archive,
        "--runtime-archive",
        archive
    ])
    .is_err());
    assert_eq!(
        selected.host,
        "127.0.0.1".parse::<std::net::IpAddr>().unwrap()
    );
    let selected = parse(&[
        "worker-dev",
        "--service",
        "guestbook",
        "--state",
        name,
        "--host",
        "[::1]",
        "--port",
        "0",
        "--no-watch",
        "--no-download",
        "--prepare-only",
        "--duration-ms",
        "1",
    ])
    .unwrap();
    assert!(!selected.watch && selected.no_download && selected.prepare_only);
    assert_eq!(selected.port, 0);
    assert_eq!(selected.duration_ms, Some(1));
    for args in [
        vec!["worker-dev"],
        vec!["worker-dev", "--service", "other", "--state", name],
        vec![
            "worker-dev",
            "--service",
            "sync",
            "--state",
            name,
            "--host",
            "0.0.0.0",
        ],
        vec![
            "worker-dev",
            "--service",
            "sync",
            "--state",
            name,
            "--host",
            "localhost",
        ],
        vec![
            "worker-dev",
            "--service",
            "sync",
            "--state",
            name,
            "--port",
            "65536",
        ],
        vec![
            "worker-dev",
            "--service",
            "sync",
            "--state",
            name,
            "--duration-ms",
            "0",
        ],
        vec![
            "worker-dev",
            "--service",
            "sync",
            "--state",
            name,
            "--duration-ms",
            "86400001",
        ],
        vec![
            "worker-dev",
            "--service",
            "sync",
            "--state",
            name,
            "--no-watch",
            "--no-watch",
        ],
        vec![
            "worker-dev",
            "--service",
            "sync",
            "--state",
            name,
            "--unknown",
        ],
    ] {
        assert!(parse(&args).is_err());
    }
}
#[test]
fn worker_state_lease_and_private_namespace_persist_across_restart() {
    for service in ["sync", "guestbook", "directory"] {
        let fixture = stage();
        let options = options(fixture.path.join("profile"), service);
        let first = State::open(&options).unwrap();
        first.check().unwrap();
        assert_eq!(first.path(), options.state);
        assert_eq!(first.database_path(), options.state.join("db"));
        let namespace = first.namespace().to_owned();
        let variables = first.variables().clone();
        let owner = fs::read(first.path().join(OWNER)).unwrap();
        assert!(
            State::open(&options).is_err(),
            "another owner must not acquire the live state"
        );
        if service == "directory" {
            assert_eq!(variables["DEV"], "1");
            assert_eq!(variables["MAILER"], "log");
            for key in [
                "DIR_KEY_JWK",
                "CHALLENGE_KEY",
                "LOG_KEY_JWK",
                "VRF_KEY",
                "LEVER_PUBKEY",
            ] {
                assert!(!variables[key].is_empty());
            }
        }
        if service == "guestbook" {
            assert_eq!(
                URL_SAFE_NO_PAD
                    .decode(&variables["ADMIN_KEY"])
                    .unwrap()
                    .len(),
                32
            );
            assert!(variables["SHELL_URL"].starts_with("http://127.0.0.1:9/"));
            assert_eq!(variables["SYNC_HOST"], "ws://127.0.0.1:9");
        }
        drop(first);
        let restarted = State::open(&options).unwrap();
        assert_eq!(restarted.namespace(), namespace);
        assert!(
            restarted.variables() == &variables,
            "persistent private variables changed"
        );
        assert!(
            fs::read(restarted.path().join(OWNER)).unwrap() == owner,
            "ownership bytes changed on restart"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&options.state).unwrap().permissions().mode() & 0o777,
                0o700
            );
            assert_eq!(
                fs::metadata(options.state.join(VARS))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
    }
}
#[test]
fn worker_foreign_partial_wrong_service_and_hardlinks_are_never_adopted_or_deleted() {
    let fixture = stage();
    let foreign = fixture.path.join("foreign");
    fs::create_dir(&foreign).unwrap();
    fs::write(foreign.join("sentinel"), b"foreign data").unwrap();
    assert!(State::open(&options(foreign.clone(), "sync")).is_err());
    assert_eq!(fs::read(foreign.join("sentinel")).unwrap(), b"foreign data");
    assert_eq!(fs::read_dir(&foreign).unwrap().count(), 1);
    let empty = fixture.path.join("empty");
    fs::create_dir(&empty).unwrap();
    assert!(State::open(&options(empty.clone(), "sync")).is_err());
    assert_eq!(fs::read_dir(empty).unwrap().count(), 0);
    let selected = options(fixture.path.join("owned"), "sync");
    let state = State::open(&selected).unwrap();
    drop(state);
    assert!(State::open(&options(selected.state.clone(), "guestbook")).is_err());
    let alias = fixture.path.join("vars-alias");
    fs::hard_link(selected.state.join(VARS), &alias).unwrap();
    assert!(State::open(&selected).is_err());
    assert!(alias.exists() && selected.state.join(VARS).exists());
    fs::remove_file(&alias).unwrap();
    let missing = selected.state.join(OWNER);
    let saved = fs::read(&missing).unwrap();
    fs::remove_file(&missing).unwrap();
    assert!(State::open(&selected).is_err());
    assert!(!missing.exists());
    assert!(!saved.is_empty());
    assert!(State::open(&options(
        fixture.path.join("missing-parent/profile"),
        "sync"
    ))
    .is_err());
    assert!(!fixture.path.join("missing-parent").exists());
}
#[test]
fn worker_dynamic_storage_is_allowed_but_links_and_private_record_tampering_fail() {
    let fixture = stage();
    let selected = options(fixture.path.join("profile"), "sync");
    let state = State::open(&selected).unwrap();
    let generation = state.path().join("generations/1");
    fs::create_dir(&generation).unwrap();
    fs::write(generation.join("worker.mjs"), "export default {}").unwrap();
    fs::write(
        state.database_path().join("sqlite-data"),
        b"owned native runtime state",
    )
    .unwrap();
    state.check().unwrap();
    drop(state);
    let reopened = State::open(&selected).unwrap();
    reopened.check().unwrap();
    drop(reopened);
    let alias = selected.state.join("db/aliased.sqlite");
    fs::hard_link(selected.state.join("db/sqlite-data"), &alias).unwrap();
    assert!(State::open(&selected).is_err());
    fs::remove_file(alias).unwrap();
    fs::write(selected.state.join(VARS), b"{\"ADDED\":\"changed\"}").unwrap();
    assert!(State::open(&selected).is_err());
    assert!(selected.state.join(VARS).exists());
}
#[test]
fn worker_live_state_rejects_same_bytes_in_a_replaced_private_file() {
    let fixture = stage();
    let selected = options(fixture.path.join("profile"), "sync");
    let state = State::open(&selected).unwrap();
    let path = state.path().join(VARS);
    let bytes = fs::read(&path).unwrap();
    let retained = fixture.path.join("retained-original-vars.json");
    fs::rename(&path, &retained).unwrap();
    write_private(&path, &bytes).unwrap();
    assert!(state.check().is_err());
    assert!(fs::read(&retained).unwrap() == bytes);
    assert!(fs::read(&path).unwrap() == bytes);
}
#[test]
fn worker_explicit_variables_are_bounded_local_and_frozen_without_external_discovery() {
    let fixture = stage();
    let input = fixture.path.join("explicit.json");
    fs::write(&input,br#"{"SHELL_URL":"http://127.0.0.1:8765/shell.html","SYNC_HOST":"ws://[::1]:8766","EXPLICIT_TEST":"yes"}"#).unwrap();
    let mut selected = options(fixture.path.join("profile"), "guestbook");
    selected.vars = Some(input.clone());
    let state = State::open(&selected).unwrap();
    assert_eq!(state.variables()["EXPLICIT_TEST"], "yes");
    let variables = state.variables().clone();
    drop(state);
    let mut persisted = options(selected.state.clone(), "guestbook");
    let state = State::open(&persisted).unwrap();
    assert!(state.variables() == &variables);
    drop(state);
    fs::write(&input, b"{\"EXPLICIT_TEST\":\"changed\"}").unwrap();
    persisted.vars = Some(input);
    assert!(State::open(&persisted).is_err());
    for value in [
        json!({"SHELL_URL":"https://bento.page/real"}),
        json!({"SYNC_HOST":"wss://sync.bento.page"}),
        json!({"BAD":1}),
        json!({"lowercase":"refused"}),
        json!({"HTTP":"http://user:pass@127.0.0.1:9"}),
    ] {
        assert!(parse_variables(&serde_json::to_vec(&value).unwrap()).is_err());
    }
    let input = fixture.path.join("admin-override.json");
    fs::write(&input, br#"{"ADMIN_KEY":"must-not-adopt-existing-key"}"#).unwrap();
    let mut denied = options(fixture.path.join("denied"), "guestbook");
    denied.vars = Some(input.clone());
    assert!(State::open(&denied).is_err());
    assert!(input.exists());
    assert!(!denied.state.join(OWNER).exists());
    assert!(State::open(&denied).is_err());
}
#[test]
fn worker_config_preserves_all_three_reviewed_wrangler_runtime_contracts() {
    for service in ["directory", "sync", "guestbook"] {
        config::verify(&root(), service).unwrap();
        let vars = config::default_vars(service).unwrap();
        let value = config::render(&root(), service, &vars, "worker.mjs").unwrap();
        assert_eq!(value["name"], format!("bentoo-dev-{service}"));
        assert_eq!(value["main"], "worker.mjs");
        assert_eq!(value["no_bundle"], true);
        assert!(value.get("routes").is_none() && value.get("workers_dev").is_none());
        match service {
            "directory" => {
                assert_eq!(value["compatibility_date"], "2026-07-01");
                assert_eq!(
                    value["durable_objects"]["bindings"],
                    json!([{"name":"LEDGER","class_name":"Ledger"},{"name":"ROSTER","class_name":"Roster"},{"name":"OBINDEX","class_name":"ObIndex"},{"name":"ROSTER_LOG","class_name":"RosterLog"}])
                );
                assert_eq!(
                    value["migrations"],
                    json!([{"tag":"v1","new_sqlite_classes":["Ledger"]},{"tag":"v2","new_sqlite_classes":["Roster"]},{"tag":"v3","new_sqlite_classes":["ObIndex"]},{"tag":"v4","new_sqlite_classes":["RosterLog"]}])
                );
            }
            "sync" => {
                assert_eq!(
                    value["durable_objects"]["bindings"],
                    json!([{"name":"ROOM","class_name":"Room"}])
                );
                assert_eq!(
                    value["migrations"],
                    json!([{"tag":"v1","new_sqlite_classes":["Room"]}])
                );
                assert_eq!(
                    value["r2_buckets"],
                    json!([{"binding":"BLOBS","bucket_name":"bento-blobs"}])
                );
            }
            _ => {
                assert_eq!(value["compatibility_date"], "2026-06-01");
                assert_eq!(
                    value["kv_namespaces"],
                    json!([{"binding":"STORE","id":config::LOCAL_KV_ID}])
                );
                assert_eq!(value["triggers"], json!({"crons":["*/30 * * * *"]}));
                assert_eq!(value["vars"]["ROLL_HOURS"], "0.5");
            }
        }
        for main in ["../escape.mjs", "/absolute", "a\\b", ""] {
            assert!(config::render(&root(), service, &vars, main).is_err());
        }
    }
    let fixture = stage();
    let relative = "server/sync-worker/wrangler.toml";
    let file = fixture.path.join(relative);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let mut bytes = fs::read(root().join(relative)).unwrap();
    bytes.extend_from_slice(b"\n# unreviewed drift\n");
    fs::write(&file, bytes).unwrap();
    assert!(config::verify(&fixture.path, "sync").is_err());
}
