// SPDX-License-Identifier: MIT
use super::*;
pub fn coop_problem(role: &str, header: Option<&str>) -> io::Result<Option<String>> {
    let raw = header.unwrap_or("");
    let value = trim(raw.split(';').next().unwrap()).to_lowercase();
    let allowed = match role {
        "signin" => matches!(value.as_str(), "" | "unsafe-none"),
        "home" => matches!(
            value.as_str(),
            "" | "unsafe-none" | "same-origin-allow-popups"
        ),
        _ => return Err(invalid(format!("no COOP rule for {role}"))),
    };
    Ok((!allowed).then(||if role=="signin"{format!("sends Cross-Origin-Opener-Policy \"{raw}\"; the sign-in host may send none, or unsafe-none")}else{format!("sends Cross-Origin-Opener-Policy \"{raw}\"; bento/home may send at most same-origin-allow-popups")}))
}
fn parse_csp(value: &str) -> Vec<BTreeMap<String, Vec<String>>> {
    value
        .split(',')
        .filter_map(|p| {
            let mut out = BTreeMap::new();
            for part in p.split(';') {
                let mut tokens = words(trim(part));
                if let Some(name) = tokens.next() {
                    out.entry(name.to_lowercase())
                        .or_insert_with(|| tokens.map(str::to_lowercase).collect());
                }
            }
            (!out.is_empty()).then_some(out)
        })
        .collect()
}
fn script_held(d: &BTreeMap<String, Vec<String>>, allowed: &[&str]) -> bool {
    [
        &["script-src-elem", "script-src", "default-src"][..],
        &["script-src-attr", "script-src", "default-src"][..],
    ]
    .iter()
    .all(|chain| {
        chain
            .iter()
            .find_map(|key| d.get(*key))
            .is_some_and(|tokens| {
                !tokens.is_empty() && tokens.iter().all(|v| allowed.contains(&v.as_str()))
            })
    })
}
pub fn rp_html_csp_problem(value: Option<&str>, is_void: bool) -> Option<String> {
    let raw = value.unwrap_or("");
    let policies = parse_csp(raw);
    if policies.is_empty() {
        return Some("no Content-Security-Policy header".into());
    }
    let allowed = if is_void {
        &["'self'", "'none'"][..]
    } else {
        &["'none'"][..]
    };
    if policies
        .iter()
        .any(|d| d.get("default-src").is_some_and(|v| v == &["'none'"]) && script_held(d, allowed))
    {
        return None;
    }
    Some(if is_void {
        format!(
            "CSP \"{raw}\" is not the void page's: default-src 'none' and script from 'self' only"
        )
    } else {
        format!("CSP \"{raw}\" lets script run (only the void page may, and it is not this page): default-src 'none' and no script-src")
    })
}
pub fn framing_problem(
    value: Option<&str>,
    xfo: Option<&str>,
    require_xfo: bool,
) -> Option<String> {
    let policies = parse_csp(value.unwrap_or(""));
    if !policies
        .iter()
        .any(|d| d.get("frame-ancestors").is_some_and(|v| v == &["'none'"]))
    {
        let any = policies.iter().find_map(|d| d.get("frame-ancestors"));
        return Some(format!(
            "frame-ancestors is {}, not 'none'",
            any.map_or_else(|| "absent".into(), |v| format!("\"{}\"", v.join(" ")))
        ));
    }
    if require_xfo && trim(xfo.unwrap_or("")).to_uppercase() != "DENY" {
        return Some(format!(
            "X-Frame-Options is {}, not DENY",
            xfo.filter(|v| !v.is_empty())
                .map_or_else(|| "absent".into(), |v| format!("\"{v}\""))
        ));
    }
    None
}
pub fn webauthn_file_served(status: Option<f64>) -> bool {
    status.is_some_and(|s| (200.0..400.0).contains(&s))
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Record {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
}
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ZoneResult {
    pub checked: usize,
    pub fails: Vec<String>,
}
fn normalize(s: &str) -> String {
    let mut value = trim(s).to_lowercase();
    if value.ends_with('.') {
        value.pop();
    }
    value
}
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Object(_) => "[object Object]".into(),
        Value::Array(v) => v
            .iter()
            .map(|v| {
                if v.is_null() {
                    String::new()
                } else {
                    js_string(v)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        _ => v.to_string(),
    }
}
pub fn parse_zone_listing(text: &str) -> io::Result<Vec<Record>> {
    let first = trim(text);
    if first.starts_with(['{', '[']) {
        let value: Value = serde_json::from_str(first).map_err(invalid)?;
        let records = if value.is_array() {
            value.as_array()
        } else {
            value["result"].as_array()
        }
        .ok_or_else(|| {
            invalid("a JSON zone listing is an array of records, or {result: [records]}")
        })?;
        return records
            .iter()
            .map(|r| {
                let obj = r
                    .as_object()
                    .ok_or_else(|| invalid("zone JSON record is not an object"))?;
                let name = obj
                    .get("name")
                    .map_or_else(|| "undefined".into(), js_string);
                let kind = obj
                    .get("type")
                    .filter(|v| !v.is_null() && **v != false && **v != 0 && **v != "")
                    .map_or_else(String::new, js_string);
                Ok(Record {
                    name: normalize(&name),
                    kind: kind.to_uppercase(),
                })
            })
            .collect();
    }
    let mut out = vec![];
    let (mut origin, mut last) = (None, None);
    let mut pending = String::new();
    for raw in text.split('\n').map(|s| s.strip_suffix('\r').unwrap_or(s)) {
        let (mut line, mut quoted) = (String::new(), false);
        for c in raw.chars() {
            if c == '"' {
                quoted = !quoted;
            }
            if c == ';' && !quoted {
                break;
            }
            line.push(c);
        }
        if !pending.is_empty() {
            pending.push(' ');
            pending.push_str(&line);
            if !line.contains(')') {
                continue;
            }
            line = std::mem::take(&mut pending);
        } else if line.contains('(') && !line.contains(')') {
            pending = line;
            continue;
        }
        if trim(&line).is_empty() {
            continue;
        }
        let tokens = words(trim(&line)).collect::<Vec<_>>();
        if tokens[0].eq_ignore_ascii_case("$ORIGIN") {
            origin = Some(
                tokens
                    .get(1)
                    .map_or_else(|| "undefined".into(), |s| normalize(s)),
            );
            continue;
        }
        if tokens[0].starts_with('$') {
            continue;
        }
        let (name, rest) = if line
            .chars()
            .next()
            .is_some_and(crate::release_pins::js_space)
        {
            (last.clone(), &tokens[..])
        } else {
            let t = tokens[0];
            let name = if t == "@" {
                origin.clone()
            } else if t.ends_with('.') || origin.as_deref().is_none_or(str::is_empty) {
                Some(normalize(t))
            } else {
                Some(format!("{}.{}", normalize(t), origin.as_ref().unwrap()))
            };
            (name, &tokens[1..])
        };
        let kind = rest.iter().map(|s| s.to_uppercase()).find(|s| {
            !matches!(s.as_str(), "IN" | "CH" | "HS" | "CS")
                && s.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
                && s.bytes()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        });
        let (Some(name), Some(kind)) = (name.filter(|s| !s.is_empty()), kind) else {
            return Err(invalid(format!(
                "zone listing line not understood: {}",
                trim(raw)
            )));
        };
        last = Some(name.clone());
        out.push(Record { name, kind });
    }
    Ok(out)
}
pub fn zone_problems(records: &[Record], rp: &str, signin: &str) -> ZoneResult {
    let rel = records
        .iter()
        .filter(|r| r.name == rp || r.name.ends_with(&format!(".{rp}")))
        .collect::<Vec<_>>();
    let mut fails = vec![];
    if !rel.iter().any(|r| r.name == rp) {
        fails.push(format!("the listing holds no record for {rp}: it is not that zone's listing, or it is cut short"));
    }
    let mut delegated = Vec::new();
    for r in &rel {
        if r.kind == "DNAME" {
            fails.push(format!("{} DNAME: it rewrites every name below it", r.name));
            continue;
        }
        if r.name == rp || r.name == signin {
            if r.kind == "NS" {
                if !delegated.contains(&r.name.as_str()) {
                    delegated.push(r.name.as_str());
                }
            }
            continue;
        }
        if matches!(
            r.kind.as_str(),
            "TXT"
                | "CAA"
                | "MX"
                | "SRV"
                | "TLSA"
                | "SSHFP"
                | "SOA"
                | "PTR"
                | "RRSIG"
                | "NSEC"
                | "NSEC3"
                | "DNSKEY"
                | "DS"
                | "CERT"
                | "SMIMEA"
                | "URI"
                | "LOC"
                | "HINFO"
                | "NAPTR"
        ) {
            continue;
        }
        fails.push(format!(
            "{} {}: only {rp} and {signin} may exist under {rp}",
            r.name, r.kind
        ));
    }
    for zone in delegated {
        if !rel.iter().any(|r| r.name == zone && r.kind == "SOA") {
            fails.push(format!("{zone} is delegated (NS): pass that zone's own listing too, or names inside it go unseen"));
        }
    }
    ZoneResult {
        checked: rel.len(),
        fails,
    }
}
