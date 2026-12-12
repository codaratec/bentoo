// SPDX-License-Identifier: AGPL-3.0-only
// Finite contracts from the original server wrangler.toml files; local only.
use serde_json::{json, Value};
use std::{collections::BTreeMap, io, path::Path};
pub const LOCAL_KV_ID: &str = "00000000000000000000000000000019";
pub fn source(service: &str) -> io::Result<(&'static str, &'static str)> {
    Ok(match service {
        "directory" => (
            "server/directory/wrangler.toml",
            "a006761f140478810ef29aeb738ff65a0a6a1cfa16c62eb70cb51101225a2051",
        ),
        "sync" => (
            "server/sync-worker/wrangler.toml",
            "6164ed096124b5cff68b55a6b221860c71b5d05626d727bd9c01962fd93871bc",
        ),
        "guestbook" => (
            "server/guestbook-daemon/wrangler.toml",
            "146b93aee11748d0a7468600e3d6338fea61ec5186bae3e5ca3e33e5523ea0a0",
        ),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unknown local Worker service",
            ))
        }
    })
}
pub fn verify(root: &Path, service: &str) -> io::Result<()> {
    let (relative, pin) = source(service)?;
    let mut snapshot = crate::home_signing::InputSnapshot::new();
    let text = snapshot
        .text(&root.join(relative), 128 * 1024)?
        .replace("\r\n", "\n");
    if text.contains('\r') || crate::build_receipt::hash(text.as_bytes()) != pin {
        return Err(io::Error::other(
            "reviewed original Worker wrangler contract changed",
        ));
    }
    snapshot.verify()
}
pub fn default_vars(service: &str) -> io::Result<BTreeMap<String, String>> {
    source(service)?;
    let values: &[(&str, &str)] = match service {
        "directory" => &[
            ("SES_REGION", ""),
            ("MAIL_FROM", ""),
            ("SES_CONFIGURATION_SET", ""),
            ("SES_EVENTS_TOPIC_ARN", ""),
            ("DIR_KID", "dir-1"),
            ("DIR_PUBKEYS", "[]"),
            ("MAILER", "ses"),
            ("INCIDENTS", "[]"),
            ("LEVER_PUBKEY", ""),
            ("LOG_ORIGIN", "id.bento.page/roster-log/v1"),
            ("LOG_KEY_NAME", "id.bento.page/roster-log/v1"),
            ("MIN_COUNTERSIGN_AT", ""),
            ("LOG_WITNESSES", "[]"),
        ],
        "guestbook" => &[
            (
                "SHELL_URL",
                "http://127.0.0.1:9/unconfigured-shell.bento.html",
            ),
            ("ORIGIN_FALLBACK", "http://127.0.0.1:9"),
            ("SYNC_HOST", "ws://127.0.0.1:9"),
            ("ROLL_HOURS", "0.5"),
        ],
        _ => &[],
    };
    Ok(values
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect())
}
/// Only local runtime fields are emitted. Production routes/workers_dev and
/// Cloudflare resource IDs never cause deployment or a production connection.
pub fn render(
    root: &Path,
    service: &str,
    variables: &BTreeMap<String, String>,
    main_relative: &str,
) -> io::Result<Value> {
    verify(root, service)?;
    if main_relative.is_empty()
        || main_relative.starts_with('/')
        || main_relative.contains(['\\', ':', '\0'])
        || main_relative
            .split('/')
            .any(|p| matches!(p, "" | "." | ".."))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Worker main must be a direct relative generation path",
        ));
    }
    let date = if service == "guestbook" {
        "2026-06-01"
    } else {
        "2026-07-01"
    };
    let mut result = json!({"name":format!("bentoo-dev-{service}"),"main":main_relative,"no_bundle":true,"compatibility_date":date,"vars":variables});
    match service {
        "directory" => {
            result["durable_objects"] = json!({"bindings":[{"name":"LEDGER","class_name":"Ledger"},{"name":"ROSTER","class_name":"Roster"},{"name":"OBINDEX","class_name":"ObIndex"},{"name":"ROSTER_LOG","class_name":"RosterLog"}]});
            result["migrations"] = json!([{"tag":"v1","new_sqlite_classes":["Ledger"]},{"tag":"v2","new_sqlite_classes":["Roster"]},{"tag":"v3","new_sqlite_classes":["ObIndex"]},{"tag":"v4","new_sqlite_classes":["RosterLog"]}]);
        }
        "sync" => {
            result["durable_objects"] = json!({"bindings":[{"name":"ROOM","class_name":"Room"}]});
            result["migrations"] = json!([{"tag":"v1","new_sqlite_classes":["Room"]}]);
            result["r2_buckets"] = json!([{"binding":"BLOBS","bucket_name":"bento-blobs"}]);
        }
        "guestbook" => {
            result["kv_namespaces"] = json!([{"binding":"STORE","id":LOCAL_KV_ID}]);
            result["triggers"] = json!({"crons":["*/30 * * * *"]});
        }
        _ => unreachable!(),
    }
    Ok(result)
}
