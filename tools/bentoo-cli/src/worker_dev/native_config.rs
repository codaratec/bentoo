// SPDX-License-Identifier: AGPL-3.0-only
//! Closed local service contracts, using the real SDK's bundled KV/R2/cron
//! workers. Configuration interfaces follow Cloudflare's Apache-2.0 sources:
//! https://github.com/cloudflare/workerd/blob/2358d16361402f5f378d05940fdda4a46e5e8df7/src/workerd/server/cli/wrangler.rs
//! and src/workerd/server/workerd.capnp at that same pinned revision.
//! This renderer performs no writes, launches, network requests or key discovery.
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
};

const SDK_VERSION: &str = "1.20261202.1";
const SDK_COMMIT: &str = "2358d16361402f5f378d05940fdda4a46e5e8df7";
const LOCAL_KV_ID: &str = "00000000000000000000000000000019";
type Classes = &'static [(&'static str, &'static str)];
struct Layout {
    name: &'static str,
    date: &'static str,
    classes: Classes,
    variables: BTreeMap<String, String>,
    kv: bool,
    r2: bool,
    cron: bool,
}
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
fn quote(text: &str) -> io::Result<String> {
    if text.len() > 128 * 1024 {
        return Err(invalid(
            "native Worker configuration literal exceeds its byte limit",
        ));
    }
    // The native schema lexer consumes C literals, not JSON: KJ's
    // parse::escapeSequence accepts exactly TWO hex digits after \x and has
    // no \u escape. Keep Unicode as its original UTF-8 and encode C0/DEL
    // with \xNN, including NUL, without swallowing a following hex digit.
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\0'..='\u{1f}' | '\u{7f}' => quoted.push_str(&format!("\\x{:02x}", c as u8)),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    Ok(quoted)
}
fn fields(value: &Value, expected: &[&str]) -> bool {
    value.as_object().is_some_and(|object| {
        object.len() == expected.len() && expected.iter().all(|name| object.contains_key(*name))
    })
}
fn layout(contract: &Value) -> io::Result<Layout> {
    if crate::worker_tools::VERSION != SDK_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "native Worker configuration requires its reviewed SDK version",
        ));
    }
    let (name, date, classes, kv, r2, cron): (_, _, Classes, _, _, _) =
        match contract["name"].as_str() {
            Some("bentoo-dev-directory") => (
                "bentoo-dev-directory",
                "2026-07-01",
                &[
                    ("LEDGER", "Ledger"),
                    ("ROSTER", "Roster"),
                    ("OBINDEX", "ObIndex"),
                    ("ROSTER_LOG", "RosterLog"),
                ],
                false,
                false,
                false,
            ),
            Some("bentoo-dev-sync") => (
                "bentoo-dev-sync",
                "2026-07-01",
                &[("ROOM", "Room")],
                false,
                true,
                false,
            ),
            Some("bentoo-dev-guestbook") => {
                ("bentoo-dev-guestbook", "2026-06-01", &[], true, false, true)
            }
            _ => return Err(invalid("unreviewed native Worker service contract")),
        };
    let mut expected = vec!["name", "main", "no_bundle", "compatibility_date", "vars"];
    if !classes.is_empty() {
        expected.extend(["durable_objects", "migrations"]);
    }
    if kv {
        expected.push("kv_namespaces");
    }
    if r2 {
        expected.push("r2_buckets");
    }
    if cron {
        expected.push("triggers");
    }
    if !fields(contract, &expected)
        || contract["main"] != "worker.js"
        || contract["no_bundle"] != true
        || contract["compatibility_date"] != date
    {
        return Err(invalid(
            "native Worker contract fields, entry or compatibility changed",
        ));
    }
    if !classes.is_empty() {
        let bindings = classes
            .iter()
            .map(|(binding, class)| json!({"name":binding,"class_name":class}))
            .collect::<Vec<_>>();
        let migrations = classes
            .iter()
            .enumerate()
            .map(|(i, (_, class))| json!({"tag":format!("v{}",i+1),"new_sqlite_classes":[class]}))
            .collect::<Vec<_>>();
        if contract["durable_objects"] != json!({"bindings":bindings})
            || contract["migrations"] != json!(migrations)
        {
            return Err(invalid(
                "native Worker SQLite namespace/binding/migration contract changed",
            ));
        }
    }
    if kv && contract["kv_namespaces"] != json!([{"binding":"STORE","id":LOCAL_KV_ID}]) {
        return Err(invalid("native Worker local KV namespace contract changed"));
    }
    if r2 && contract["r2_buckets"] != json!([{"binding":"BLOBS","bucket_name":"bento-blobs"}]) {
        return Err(invalid("native Worker local R2 bucket contract changed"));
    }
    if cron && contract["triggers"] != json!({"crons":["*/30 * * * *"]}) {
        return Err(invalid("native Worker cron contract changed"));
    }
    let variables = contract["vars"]
        .as_object()
        .filter(|v| v.len() <= 128)
        .ok_or_else(|| invalid("native Worker variables must be a bounded string object"))?;
    let mut reserved = classes
        .iter()
        .map(|(name, _)| *name)
        .collect::<BTreeSet<_>>();
    if kv {
        reserved.insert("STORE");
    }
    if r2 {
        reserved.insert("BLOBS");
    }
    let mut byte_count = 0usize;
    let mut vars = BTreeMap::new();
    for (name, value) in variables {
        let mut chars = name.bytes();
        let identifier = chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == b'_');
        let value = value
            .as_str()
            .ok_or_else(|| invalid("native Worker variable values must be strings"))?;
        byte_count = byte_count
            .saturating_add(name.len())
            .saturating_add(value.len());
        if !identifier
            || name.len() > 128
            || reserved.contains(name.as_str())
            || byte_count > 64 * 1024
        {
            return Err(invalid("native Worker variable names, binding collisions or bytes exceed the local contract"));
        }
        vars.insert(name.clone(), value.to_owned());
    }
    Ok(Layout {
        name,
        date,
        classes,
        variables: vars,
        kv,
        r2,
        cron,
    })
}
fn database_path(database: &Path) -> io::Result<PathBuf> {
    if !database.is_absolute() {
        return Err(invalid(
            "native Worker database must be an absolute owned directory",
        ));
    }
    let path = crate::deck_assets::checked_direct_path(database)?;
    if !path.is_dir()
        || path
            .to_str()
            .is_none_or(|s| s.len() > 16 * 1024 || s.contains('\0'))
    {
        return Err(invalid(
            "native Worker database is not a bounded direct Unicode directory",
        ));
    }
    // Preserve the checked path's object; only remove Windows verbatim spelling
    // for the SDK/SQLite host APIs, without resolving an unverified alias.
    Ok(crate::build_receipt::native_path(&path))
}
fn path_literal(path: &Path) -> io::Result<String> {
    quote(
        path.to_str()
            .ok_or_else(|| invalid("native Worker database path is not Unicode"))?,
    )
}
/// Directories the JSON SDK loader creates, in the same state layout. The
/// caller creates/protects them under its held DB; this function never writes.
pub(super) fn required_directories(contract: &Value, database: &Path) -> io::Result<Vec<PathBuf>> {
    let layout = layout(contract)?;
    let database = database_path(database)?;
    let mut result = Vec::new();
    if layout.kv {
        result.push(database.join("kv"));
        result.push(database.join("kv/blobs"));
    }
    if layout.cron {
        result.push(database.join("cron"));
    }
    result.push(database.join("cache"));
    Ok(result)
}
fn disk(name: &str, path: &Path) -> io::Result<String> {
    Ok(format!(
        "(name={},disk=(path={},writable=true))",
        quote(name)?,
        path_literal(path)?
    ))
}
fn bundled(
    name: &str,
    module: &str,
    class: Option<(&str, &str)>,
    bindings: &[String],
    flags: &[&str],
) -> io::Result<String> {
    let namespaces = match class {
        Some((_, class)) => format!(
            ",durableObjectNamespaces=[(className={},uniqueKey={},enableSql=true)]",
            quote(class)?,
            quote(class)?
        ),
        None => String::new(),
    };
    let flags = flags
        .iter()
        .map(|flag| quote(flag))
        .collect::<io::Result<Vec<_>>>()?
        .join(",");
    Ok(format!("(name={},worker=(modules=[(name={},bundled={})],compatibilityDate=\"2026-01-01\",compatibilityFlags=[{}]{} ,durableObjectStorage=(localDisk={}),bindings=[{}]))",
        quote(name)?,quote(module)?,quote(&format!("/workerd/{module}"))?,flags,namespaces,quote(&format!("{name}-storage"))?,bindings.join(",")))
}
pub(super) fn render(contract: &Value, database: &Path) -> io::Result<String> {
    let layout = layout(contract)?;
    let database = database_path(database)?;
    let name = layout.name;
    let cache = format!("{name}-cache");
    let mut bindings = layout
        .variables
        .iter()
        .map(|(name, value)| Ok(format!("(name={},text={})", quote(name)?, quote(value)?)))
        .collect::<io::Result<Vec<_>>>()?;
    for (binding, class) in layout.classes {
        bindings.push(format!(
            "(name={},durableObjectNamespace={})",
            quote(binding)?,
            quote(class)?
        ));
    }
    if layout.kv {
        bindings.push(format!(
            "(name=\"STORE\",kvNamespace=(name={},props=(json={})))",
            quote(&format!("{name}-kv"))?,
            quote(&json!({"namespace":LOCAL_KV_ID}).to_string())?
        ));
    }
    if layout.r2 {
        bindings.push(format!(
            "(name=\"BLOBS\",r2Bucket=(name={},props=(json={})))",
            quote(&format!("{name}-r2"))?,
            quote(&json!({"bucket":"bento-blobs"}).to_string())?
        ));
    }
    let mut namespaces = String::new();
    if !layout.classes.is_empty() {
        let list = layout
            .classes
            .iter()
            .map(|(_, class)| {
                Ok(format!(
                    "(className={},uniqueKey={},enableSql=true)",
                    quote(class)?,
                    quote(&format!("{name}-{class}"))?
                ))
            })
            .collect::<io::Result<Vec<_>>>()?;
        namespaces = format!(
            ",durableObjectNamespaces=[{}],durableObjectStorage=(localDisk={})",
            list.join(","),
            quote(&format!("{name}-do-storage"))?
        );
    }
    let mut services = vec![format!("(name={},worker=(modules=[(name=\"worker.js\",esModule=embed \"worker.js\")],compatibilityDate={},bindings=[{}],globalOutbound=\"internet\",cacheApiOutbound={}{}))",quote(name)?,quote(layout.date)?,bindings.join(","),quote(&cache)?,namespaces),
        "(name=\"internet\",network=(allow=[\"127.0.0.0/8\",\"::1/128\"],tlsOptions=(trustBrowserCas=true)))".into()];
    if !layout.classes.is_empty() {
        services.push(disk(&format!("{name}-do-storage"), &database)?);
    }
    if layout.kv {
        let kv = format!("{name}-kv");
        let bindings = vec![
            "(name=\"SHARD\",durableObjectNamespace=\"KVNamespace\")".into(),
            format!(
                "(name=\"BLOBS\",service={})",
                quote(&format!("{kv}-blobs"))?
            ),
        ];
        services.push(bundled(
            &kv,
            "kv.js",
            Some(("SHARD", "KVNamespace")),
            &bindings,
            &[],
        )?);
        services.push(disk(&format!("{kv}-storage"), &database.join("kv"))?);
        services.push(disk(&format!("{kv}-blobs"), &database.join("kv/blobs"))?);
    }
    if layout.r2 {
        let r2 = format!("{name}-r2");
        let bindings = vec![format!(
            "(name=\"BLOBS\",service={})",
            quote(&format!("{r2}-blobs"))?
        )];
        services.push(bundled(&r2, "r2.js", None, &bindings, &[])?);
        services.push(disk(&format!("{r2}-storage"), &database)?);
        services.push(format!(
            "(name={},bucket=(path=\"r2\",localDisk={}))",
            quote(&format!("{r2}-blobs"))?,
            quote(&format!("{r2}-storage"))?
        ));
    }
    if layout.cron {
        let cron = format!("{name}-cron");
        let bindings = vec![
            "(name=\"SCHEDULE\",durableObjectNamespace=\"Schedule\")".into(),
            format!(
                "(name=\"CRONS\",json={})",
                quote(&json!({name:["*/30 * * * *"]}).to_string())?
            ),
            format!("(name={},service={})", quote(name)?, quote(name)?),
        ];
        services.push(bundled(
            &cron,
            "cron.js",
            Some(("SCHEDULE", "Schedule")),
            &bindings,
            &["service_binding_extra_handlers"],
        )?);
        services.push(disk(&format!("{cron}-storage"), &database.join("cron"))?);
    }
    services.push(format!(
        "(name={},cache=(path={}))",
        quote(&cache)?,
        path_literal(&database.join("cache"))?
    ));
    Ok(format!("# workerd {SDK_VERSION} @ {SDK_COMMIT}: real native bundled services\nusing W = import \"/workerd/workerd.capnp\";\nconst config :W.Config = (\n services=[\n  {}\n ],\n sockets=[(name=\"http\",address=\"127.0.0.1:0\",http=(),service={})]\n);\n",services.join(",\n  "),quote(name)?))
}

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    use super::*;
    fn contract(service: &str) -> Value {
        let mut result = json!({"name":format!("bentoo-dev-{service}"),"main":"worker.js","no_bundle":true,"compatibility_date":if service=="guestbook"{"2026-06-01"}else{"2026-07-01"},"vars":{}});
        match service {
            "directory" => {
                result["durable_objects"] = json!({"bindings":[{"name":"LEDGER","class_name":"Ledger"},{"name":"ROSTER","class_name":"Roster"},{"name":"OBINDEX","class_name":"ObIndex"},{"name":"ROSTER_LOG","class_name":"RosterLog"}]});
                result["migrations"] = json!([{"tag":"v1","new_sqlite_classes":["Ledger"]},{"tag":"v2","new_sqlite_classes":["Roster"]},{"tag":"v3","new_sqlite_classes":["ObIndex"]},{"tag":"v4","new_sqlite_classes":["RosterLog"]}]);
            }
            "sync" => {
                result["durable_objects"] =
                    json!({"bindings":[{"name":"ROOM","class_name":"Room"}]});
                result["migrations"] = json!([{"tag":"v1","new_sqlite_classes":["Room"]}]);
                result["r2_buckets"] = json!([{"binding":"BLOBS","bucket_name":"bento-blobs"}]);
            }
            "guestbook" => {
                result["kv_namespaces"] = json!([{"binding":"STORE","id":LOCAL_KV_ID}]);
                result["triggers"] = json!({"crons":["*/30 * * * *"]});
            }
            _ => unreachable!(),
        }
        result
    }
    fn fixture() -> crate::deck_assets::Stage {
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap()
    }
    #[test]
    fn native_worker_config_preserves_all_three_service_bindings_and_disk_layouts() {
        let stage = fixture();
        for service in ["directory", "sync", "guestbook"] {
            let contract = contract(service);
            let text = render(&contract, &stage.path).unwrap();
            assert!(text.contains("const config :W.Config"));
            assert!(text.contains("esModule=embed \"worker.js\""));
            assert!(text.contains("network=(allow=[\"127.0.0.0/8\",\"::1/128\"]"));
            assert!(!text.contains("\"public\"") && !text.contains("\"private\""));
            assert!(text.contains(&format!("cacheApiOutbound=\"bentoo-dev-{service}-cache\"")));
            assert!(text.contains(
                &path_literal(&database_path(&stage.path).unwrap().join("cache")).unwrap()
            ));
            if service == "guestbook" {
                assert!(text.contains("bundled=\"/workerd/kv.js\""));
                assert!(text.contains("bundled=\"/workerd/cron.js\""));
                assert!(text.contains(
                    "className=\"KVNamespace\",uniqueKey=\"KVNamespace\",enableSql=true"
                ));
                assert!(
                    text.contains("className=\"Schedule\",uniqueKey=\"Schedule\",enableSql=true")
                );
                let dirs = required_directories(&contract, &stage.path).unwrap();
                let base = database_path(&stage.path).unwrap();
                assert_eq!(
                    dirs,
                    vec![
                        base.join("kv"),
                        base.join("kv/blobs"),
                        base.join("cron"),
                        base.join("cache")
                    ]
                );
            } else {
                for (_, class) in layout(&contract).unwrap().classes {
                    assert!(text.contains(&format!("uniqueKey=\"bentoo-dev-{service}-{class}\"")));
                }
                assert!(text.contains(&format!(
                    "disk=(path={},writable=true)",
                    path_literal(&database_path(&stage.path).unwrap()).unwrap()
                )));
            }
            assert_eq!(
                text.contains("bundled=\"/workerd/r2.js\""),
                service == "sync"
            );
        }
    }
    #[test]
    fn native_worker_config_refuses_unreviewed_entries_bindings_and_resources() {
        let stage = fixture();
        for (service, pointer, value) in [
            ("directory", "/main", json!("../unreviewed.js")),
            ("directory", "/no_bundle", json!(false)),
            ("directory", "/compatibility_date", json!("2026-12-02")),
            (
                "directory",
                "/durable_objects/bindings/0/class_name",
                json!("Other"),
            ),
            ("directory", "/migrations/0/new_sqlite_classes", json!([])),
            ("sync", "/r2_buckets/0/bucket_name", json!("production")),
            ("guestbook", "/kv_namespaces/0/id", json!("production")),
            ("guestbook", "/triggers/crons/0", json!("* * * * *")),
            ("guestbook", "/vars", json!({"STORE":"duplicate binding"})),
            ("sync", "/vars", json!({"BLOBS":"duplicate binding"})),
            ("directory", "/vars", json!({"BAD-NAME":"value"})),
            ("directory", "/vars", json!({"VALUE":123})),
        ] {
            let mut contract = contract(service);
            *contract.pointer_mut(pointer).unwrap() = value;
            assert!(
                render(&contract, &stage.path).is_err(),
                "{service} {pointer}"
            );
            assert!(required_directories(&contract, &stage.path).is_err());
        }
        let mut contract = contract("directory");
        contract["services"] = json!([]);
        assert!(render(&contract, &stage.path).is_err());
    }
    #[test]
    fn native_worker_config_quotes_private_text_and_never_creates_database_children() {
        let stage = fixture();
        let mut contract = contract("guestbook");
        let text = "\"), (name=\"escape\\path\n\t\u{0}é😀";
        contract["vars"] = json!({"FIXTURE":text});
        let before = std::fs::read_dir(&stage.path).unwrap().count();
        let rendered = render(&contract, &stage.path).unwrap();
        assert!(rendered.contains(&format!("(name=\"FIXTURE\",text={})", quote(text).unwrap())));
        assert_eq!(
            quote("\"\\\n\t\0é😀").unwrap(),
            "\"\\\"\\\\\\x0a\\x09\\x00é😀\""
        );
        assert_eq!(quote("\0f").unwrap(), "\"\\x00f\"");
        assert!(quote(&"x".repeat(128 * 1024 + 1)).is_err());
        let _ = required_directories(&contract, &stage.path).unwrap();
        assert_eq!(std::fs::read_dir(&stage.path).unwrap().count(), before);
        assert!(!stage.path.join("kv").exists() && !stage.path.join("cache").exists());
        assert!(render(&contract, Path::new("relative-db")).is_err());
        let file = stage.path.join("regular-file");
        std::fs::write(&file, b"sentinel").unwrap();
        assert!(render(&contract, &file).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"sentinel");
    }
}
