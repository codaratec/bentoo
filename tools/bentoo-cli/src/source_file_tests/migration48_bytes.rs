// SPDX-License-Identifier: MIT
//! The reviewed byte-object capability's audit contract: intercepts its own
//! operations out of the audit stream, validates every one against the profile,
//! and projects the remaining read evidence onward.
use super::*;

pub(super) struct Contract {
    profile: String,
    pub(super) bootstrap: String,
}

impl Contract {
    pub(super) fn capture(rig: &Rig, key: &str) -> io::Result<Option<Self>> {
        if !registry::byte_object(rig) {
            return Ok(None);
        }
        if !token(key) {
            return Err(invalid("byte profile requires private audit key"));
        }
        let bootstrap = include_str!("migration48_bytes.js")
            .replace(
                "__AUDIT_KEY__",
                &serde_json::to_string(key).map_err(invalid)?,
            )
            .replace(
                "__PROFILE__",
                &serde_json::to_string(rig.name).map_err(invalid)?,
            )
            .replace("__LIMIT__", "1048576");
        Ok(Some(Self {
            profile: rig.name.to_string(),
            bootstrap,
        }))
    }
    pub(super) fn evidence(&self) -> Value {
        json!({"id":self.profile,"encodings":["hex","latin1","base64url"],"namespaces":["Buffer.from","Buffer.concat","createHash(sha256)"],"storage":"copied","max_input_bytes":1048576,"audit":"actual input hex and output independently checked by Rust; existing total audit transport limits also apply"})
    }
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let events = result["fileAudits"]
            .as_array()
            .ok_or_else(|| invalid("byte profile missing authenticated events"))?;
        let mut reads = Vec::new();
        let mut operations = 0usize;
        for (at, event) in events.iter().enumerate() {
            if event["kind"] != "source-file-audit" || event["seq"].as_u64() != Some(at as u64 + 1)
            {
                return Err(invalid("byte profile audit ordering/shape drift"));
            }
            let op = event["op"].as_str().unwrap_or("");
            if matches!(
                op,
                "byte-from"
                    | "byte-encoded"
                    | "byte-includes"
                    | "byte-equals"
                    | "byte-concat"
                    | "byte-alloc"
                    | "crypto-digest"
            ) {
                self.validate_operation(op, event, at)?;
                operations += 1;
            } else {
                let mut read = event.clone();
                read["seq"] = json!(reads.len() + 1);
                reads.push(read);
            }
        }
        if operations == 0 {
            return Err(invalid("byte profile did not actually operate on bytes"));
        }
        let mut projected = result.clone();
        projected["fileAudits"] = Value::Array(reads);
        Ok(projected)
    }
    fn validate_operation(&self, op: &str, event: &Value, at: usize) -> io::Result<()> {
        let object = event
            .as_object()
            .ok_or_else(|| invalid("byte operation event is not a record"))?;
        let fields: &[&str] = match op {
            "byte-from" => &["kind", "op", "path", "source", "bytes", "input", "seq"],
            "byte-encoded" => &["kind", "op", "path", "encoding", "bytes", "input", "seq"],
            "byte-includes" => &["kind", "op", "path", "bytes", "needle", "found", "seq"],
            "byte-equals" => &["kind", "op", "path", "bytes", "other", "result", "seq"],
            "byte-concat" => &["kind", "op", "path", "parts", "bytes", "output", "seq"],
            "byte-alloc" => &["kind", "op", "path", "bytes", "fill", "output", "seq"],
            "crypto-digest" => &[
                "kind",
                "op",
                "path",
                "bytes",
                "input_hex",
                "output_hex",
                "seq",
            ],
            _ => return Err(invalid("unreviewed byte operation")),
        };
        if object.len() != fields.len()
            || !object.keys().all(|key| fields.contains(&key.as_str()))
            || event["path"] != self.profile
            || event["seq"].as_u64() != Some(at as u64 + 1)
            || event.get("capability").is_some()
            || event["bytes"].as_u64().is_none_or(|n| n > 1048576)
        {
            return Err(invalid("unreviewed byte operation event/fields/profile"));
        }
        if op == "byte-from"
            && !matches!(
                event["source"].as_str(),
                Some("bytes" | "hex" | "utf8" | "latin1" | "base64url")
            )
        {
            return Err(invalid("unreviewed byte-from source"));
        }
        if op == "byte-encoded"
            && !matches!(
                event["encoding"].as_str(),
                Some("hex" | "latin1" | "base64url")
            )
        {
            return Err(invalid("unreviewed byte encoding"));
        }
        Ok(())
    }
}
fn token(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
