// SPDX-License-Identifier: MIT
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
pub fn validate_key(jwk: &Value) -> io::Result<VerifyingKey> {
    if jwk["kty"] != "EC" || jwk["crv"] != "P-256" {
        return Err(invalid("verification key must be EC P-256"));
    }
    let mut b = vec![4];
    for k in ["x", "y"] {
        let s = jwk[k]
            .as_str()
            .ok_or_else(|| invalid("public coordinate missing"))?;
        let v = URL_SAFE_NO_PAD.decode(s).map_err(invalid)?;
        if v.len() != 32 {
            return Err(invalid("public coordinate size invalid"));
        }
        b.extend(v);
    }
    VerifyingKey::from_sec1_bytes(&b).map_err(invalid)
}
// Node's Buffer base64 path admits ASCII whitespace/junk, URL alphabet and spare bits.
fn decode_sig(s: &str) -> io::Result<Vec<u8>> {
    if !s.is_ascii() {
        return Err(invalid("signature INVALID"));
    }
    let mut out = vec![];
    let mut bits = 0u32;
    let mut count = 0;
    for b in s.bytes() {
        if b == b'=' {
            break;
        }
        let n = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        bits = (bits << 6) | u32::from(n);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Ok(out)
}
pub fn verify_envelope(raw: &[u8], key: &VerifyingKey) -> io::Result<Value> {
    let e: Value =
        serde_json::from_str(&text(raw)).map_err(|_| invalid("invalid signed envelope JSON"))?;
    let payload = e["payload"]
        .as_str()
        .ok_or_else(|| invalid("not a signed envelope"))?;
    let sig = e["sig"]
        .as_str()
        .ok_or_else(|| invalid("not a signed envelope"))?;
    let sig = Signature::from_slice(&decode_sig(sig)?).map_err(|_| invalid("signature INVALID"))?;
    key.verify(payload.as_bytes(), &sig)
        .map_err(|_| invalid("signature INVALID"))?;
    serde_json::from_str(payload).map_err(|_| invalid("invalid signed payload JSON"))
}
pub struct Cors {
    pub response: Option<Response>,
    pub error: Option<String>,
    pub hops: Vec<String>,
    pub final_url: String,
}
pub fn cors_fetch(url: &str, fetcher: &impl Fetcher) -> io::Result<Cors> {
    let mut url = url.to_string();
    let mut hops = vec![];
    for _ in 0..=5 {
        let r = fetcher.get(&url)?;
        let acao = r.headers.get("access-control-allow-origin");
        hops.push(format!("{} {url}", r.status));
        if !acao.is_some_and(|h| h == "*" || h == "null") {
            return Ok(Cors{response:None,error:Some(format!("no CORS grant for a file:// page (access-control-allow-origin: {}) at {} {url}",acao.map_or("absent",String::as_str),r.status)),hops,final_url:url});
        }
        if (300..400).contains(&r.status) {
            if let Some(location) = r.headers.get("location").filter(|v| !v.is_empty()) {
                url = reqwest::Url::parse(&url)
                    .map_err(invalid)?
                    .join(location)
                    .map_err(invalid)?
                    .into();
                continue;
            }
        }
        return Ok(Cors {
            response: Some(r),
            error: None,
            hops,
            final_url: url,
        });
    }
    Ok(Cors {
        response: None,
        error: Some("too many redirects".into()),
        hops,
        final_url: url,
    })
}
pub struct UpdateReport {
    pub fails: Vec<String>,
    pub notes: Vec<String>,
}
pub fn check(
    origin: &str,
    files: &[String],
    local: &BTreeMap<String, Value>,
    jwk: &Value,
    fetcher: &impl Fetcher,
) -> io::Result<UpdateReport> {
    let key = validate_key(jwk)?;
    let mut fails = vec![];
    let mut notes = vec![];
    for f in files
        .iter()
        .filter(|f| f.starts_with("releases/") && f.ends_with(".json") && !f.contains("/packs/"))
    {
        let Some(raw) = local.get(f) else { continue };
        if !raw["payload"].is_string() {
            notes.push(format!(
                "{f}: not a signed envelope — served bytes checked only"
            ));
            continue;
        }
        let url = format!("{origin}/{f}");
        let r = cors_fetch(&url, fetcher)?;
        if let Some(e) = r.error {
            fails.push(format!("{f}: {e}"));
            continue;
        }
        let response = r.response.unwrap();
        if !response.ok() {
            fails.push(format!("{f}: {}", response.status));
            continue;
        }
        let payload = match verify_envelope(&response.body, &key) {
            Ok(p) => p,
            Err(e) => {
                fails.push(format!("{f}: {e}"));
                continue;
            }
        };
        if payload.is_null() {
            return Err(invalid("signed payload cannot be null"));
        }
        if f.ends_with("/manifest.json") {
            let pin = payload["sha256"].as_str().unwrap_or("");
            if pin.len() != 64
                || !pin.bytes().all(|b| b.is_ascii_hexdigit())
                || !payload["url"].is_string()
            {
                fails.push(format!("{f}: payload is not a release"));
                continue;
            }
            let target = reqwest::Url::parse(payload["url"].as_str().unwrap()).map_err(invalid)?;
            let shell_url = format!(
                "{origin}{}{}",
                target.path(),
                target.query().map_or(String::new(), |q| format!("?{q}"))
            );
            let s = cors_fetch(&shell_url, fetcher)?;
            if let Some(e) = s.error {
                fails.push(format!("{f} → shell: {e}"));
                continue;
            }
            let body = s.response.unwrap();
            if !body.ok() {
                fails.push(format!("{f} → shell: {} {}", body.status, s.final_url));
                continue;
            }
            if sha(&body.body) != pin.to_ascii_lowercase() {
                fails.push(format!("{f} → shell: sha256 does not match the signed pin"));
                continue;
            }
            if s.hops.len() > 1 {
                notes.push(format!(
                    "{f} → shell reached through a redirect: {}",
                    s.hops.join(" ⇒ ")
                ))
            }
            notes.push(format!(
                "{f}: {} {} verifies; shell matches its pin",
                js_text(payload.get("app")),
                js_text(payload.get("version"))
            ));
        } else if f.ends_with("/packs.json") {
            let empty = vec![];
            let packs = match payload.get("packs") {
                None | Some(Value::Null) => &empty,
                Some(Value::Array(a)) => a,
                _ => return Err(invalid("signed packs field is not iterable")),
            };
            if packs.len() > 100000 {
                return Err(invalid("signed pack index exceeds verification budget"));
            }
            let mut bad = 0;
            for p in packs {
                if p.is_null() {
                    return Err(invalid("signed pack entry cannot be null"));
                }
                let purl = js_text(p.get("url"));
                let dest = reqwest::Url::parse(&url)
                    .map_err(invalid)?
                    .join(&purl)
                    .map_err(invalid)?;
                let pr = cors_fetch(dest.as_str(), fetcher)?;
                if let Some(e) = pr.error {
                    fails.push(format!("{f} → {purl}: {e}"));
                    bad += 1;
                    continue;
                }
                let body = pr.response.unwrap();
                if !body.ok() || sha(&body.body) != js_text(p.get("sha256")).to_lowercase() {
                    fails.push(format!(
                        "{f} → {purl}: {}, sha256 {}",
                        body.status,
                        if body.ok() {
                            "does not match the signed pin"
                        } else {
                            "n/a"
                        }
                    ));
                    bad += 1
                }
            }
            if bad == 0 {
                notes.push(format!(
                    "{f}: index verifies; {} pack(s) match their pins",
                    packs.len()
                ))
            }
        } else {
            notes.push(format!("{f}: signature verifies"))
        }
    }
    Ok(UpdateReport { fails, notes })
}
