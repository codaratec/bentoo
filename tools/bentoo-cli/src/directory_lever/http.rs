// SPDX-License-Identifier: AGPL-3.0-only
// Signed operator transport; original route: server/directory/src/lever.js.
use super::*;
use p256::ecdsa::SigningKey;
use reqwest::{blocking::Client, redirect};
use serde_json::{json, Value};
use std::{
    io::Read,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
pub(super) struct Channel {
    client: Client,
    url: reqwest::Url,
    key: SigningKey,
    inputs: InputSnapshot,
}
pub(super) fn decode_json(body: &[u8]) -> io::Result<Value> {
    let decoded = String::from_utf8_lossy(body);
    let decoded = decoded.strip_prefix('\u{feff}').unwrap_or(&decoded);
    match serde_json::from_str(decoded) {
        Ok(value) => Ok(value),
        Err(error) => {
            // ErrorCode is private in the exact locked serde_json 1.0.154.
            // Its stable formatter names this structural bound. Refuse before
            // any fallback; a depth-exhausted prefix receives no syntax credit.
            if error.to_string().starts_with("recursion limit exceeded") {
                return Err(invalid("directory JSON depth is outside the admitted Rust response representation; no legacy JSON-syntax equivalence; request may already have acted"));
            }
            // Use serde's existing syntax-only visitor, not a second JSON
            // parser. It skips number/string materialization, admitting valid
            // JSON numbers outside f64 and lone UTF-16 surrogate escapes.
            // Only genuine syntax errors earn the original r.json() => {}.
            if serde_json::from_str::<serde::de::IgnoredAny>(decoded).is_ok() {
                Err(invalid("valid directory JSON is outside the admitted Rust response representation (non-finite number, lone UTF-16 surrogate or depth); no legacy response equivalence; request may already have acted"))
            } else {
                Ok(json!({}))
            }
        }
    }
}
impl Channel {
    pub fn new(directory: &str, key: SigningKey, inputs: InputSnapshot) -> io::Result<Self> {
        let base = reqwest::Url::parse(directory)
            .map_err(|_| invalid("directory must be an explicit HTTP(S) URL"))?;
        if !matches!(base.scheme(), "http" | "https")
            || !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
        {
            return Err(invalid(
                "directory needs an HTTP(S) URL without credentials/query/fragment",
            ));
        }
        let url = reqwest::Url::parse(&format!("{}/v1/lever", directory.trim_end_matches('/')))
            .map_err(|_| invalid("invalid explicit lever route"))?;
        let client = Client::builder()
            .no_proxy()
            .redirect(redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| invalid("cannot create bounded lever HTTP client"))?;
        Ok(Self {
            client,
            url,
            key,
            inputs,
        })
    }
}
impl engine::Channel for Channel {
    fn now(&mut self) -> io::Result<f64> {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| invalid("system clock precedes epoch"))?
            .as_millis();
        let value = ms as f64;
        if !values::safe(value) {
            return Err(invalid("system clock outside safe integer range"));
        }
        Ok(value)
    }
    fn send(&mut self, command: engine::Command) -> io::Result<engine::Reply> {
        self.inputs.verify()?;
        let now = engine::Channel::now(self)?;
        let nonce = crypto::nonce()?;
        let cmd = command.text(now, &nonce);
        let sig = crypto::sign(&self.key, &cmd);
        let response=self.client.post(self.url.clone()).header("content-type","application/json").body(serde_json::to_vec(&json!({"cmd":cmd,"sig":sig})).map_err(invalid)?).send().map_err(|_|invalid("lever HTTP transport failed; no automatic retry; inspect directory state before applying again"))?;
        let status = response.status().as_u16();
        let mut body = vec![];
        response
            .take(1024 * 1024 + 1)
            .read_to_end(&mut body)
            .map_err(|_| invalid("lever response body failed; request may already have acted"))?;
        if body.len() > 1024 * 1024 {
            return Err(invalid(
                "lever response exceeds1MiB; request may already have acted",
            ));
        }
        let body = decode_json(&body)?;
        self.inputs.verify().map_err(|_| {
            invalid("lever source/key changed after request; request may already have acted")
        })?;
        Ok(engine::Reply { status, body })
    }
}
