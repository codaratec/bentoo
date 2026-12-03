// SPDX-License-Identifier: MIT
//! The original local dry-run gates. Release/signature identities stay frozen.
use super::*;
use regex::Regex;
pub const MARKER: &str = ".bento-release.json";
pub const APPS: [(&str, &str, &str); 3] = [
    ("slides", "bento-slides", "Bento_Slides.bento.html"),
    ("spaces", "bento-spaces", "Bento_Spaces.bento.html"),
    ("dash", "bento-dash", "Bento_Dash.bento.html"),
];
pub const AUTHORITIES: [(&str, &str); 9] = [
    (
        "scripts/publish-site.mjs",
        "3810ee572370d6ca3b9b68b92db3c46b3cb125230fcbd83c4526605d51917cd0",
    ),
    (
        "scripts/apps.mjs",
        "9b9463db5460482f2a8b3458b4694d3d1ab0c1d36846f037b6587e7d551bce52",
    ),
    (
        "scripts/lib/apphash.mjs",
        "fb856dfb2b996a409b0ab87ca70f09dd753162b37f93754dddf65afd80b41e4e",
    ),
    (
        "scripts/lib/payload.mjs",
        "7976763ffbcee58272d1711d65b062dabbe8d6f1e85abbf1e59b6c972c1cb897",
    ),
    (
        "scripts/sign-packs.mjs",
        "72ea2c461c809f64d19a94a994ad81170a4a3614b0b9d6b6c7d3f39e38e0134f",
    ),
    (
        "scripts/sign-payload.mjs",
        "6f2c66d694ed87cd5a4864a5acbb0746db31803bc46784b21976d63d01166104",
    ),
    (
        "scripts/site-routing.mjs",
        "e52446448c3436cc71c04e5c1809f8685d4f6512d47d9009e46982265f96c3ad",
    ),
    (
        "scripts/site-inventory.mjs",
        "f2ae928ca238503c017ed84727203f2df80d1276ecb0e1ff9cb5f795e2bb801c",
    ),
    (
        "scripts/gh-account.mjs",
        "f9b45a624b65974b73259c683d6782de0c1fc944712bd5f5695b37a528c92256",
    ),
];
pub fn authorities(root: &Path) -> io::Result<crate::home_signing::InputSnapshot> {
    let mut inputs = crate::home_signing::InputSnapshot::new();
    for (name, want) in AUTHORITIES {
        let source = inputs.text(&tree::path(root, name)?, 2 << 20)?;
        if hash(source.replace("\r\n", "\n")) != want {
            return Err(invalid(format!(
                "complete original site-preparation authority changed: {name}"
            )));
        }
    }
    for file in ["_headers", "wrangler.toml", ".assetsignore"] {
        inputs.read(
            &tree::path(root, &format!("site-src/host/{file}"))?,
            128 << 10,
        )?;
    }
    Ok(inputs)
}
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(v) => *v,
        Value::Number(v) => v.as_f64().is_some_and(|v| v != 0.0),
        Value::String(v) => !v.is_empty(),
        _ => true,
    }
}
pub fn js_string(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(v) => v.to_string(),
        Value::String(v) => v.clone(),
        Value::Number(n) => {
            let f = n.as_f64().unwrap_or(f64::NAN);
            if f == 0.0 {
                "0".into()
            } else {
                ryu_js::Buffer::new().format(f).to_string()
            }
        }
        Value::Object(_) => "[object Object]".into(),
        Value::Array(a) => a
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
    }
}
fn number(source: &str) -> f64 {
    let value = source.trim_matches(crate::release_pins::js_space);
    if value.is_empty() {
        return 0.0;
    }
    if matches!(value, "Infinity" | "+Infinity") {
        return f64::INFINITY;
    }
    if value == "-Infinity" {
        return f64::NEG_INFINITY;
    }
    if let Some((digits, radix)) = [
        ("0x", 16),
        ("0X", 16),
        ("0o", 8),
        ("0O", 8),
        ("0b", 2),
        ("0B", 2),
    ]
    .into_iter()
    .find_map(|(p, r)| value.strip_prefix(p).map(|d| (d, r)))
    {
        if digits.is_empty() || !digits.chars().all(|c| c.to_digit(radix).is_some()) {
            return f64::NAN;
        }
        let width = match radix {
            2 => 1,
            8 => 3,
            _ => 4,
        };
        let (mut bits, mut top, mut guard, mut sticky) = (0usize, 0u64, false, false);
        for digit in digits.chars().map(|c| c.to_digit(radix).unwrap()) {
            for shift in (0..width).rev() {
                let one = digit & (1 << shift) != 0;
                if bits == 0 && !one {
                    continue;
                }
                bits += 1;
                if bits <= 53 {
                    top = (top << 1) | u64::from(one)
                } else if bits == 54 {
                    guard = one
                } else {
                    sticky |= one
                }
            }
        }
        if bits <= 53 {
            return top as f64;
        }
        if guard && (sticky || top & 1 != 0) {
            top += 1;
            if top == 1 << 53 {
                top >>= 1;
                bits += 1
            }
        }
        if bits > 1024 {
            return f64::INFINITY;
        }
        return f64::from_bits((((bits - 1 + 1023) as u64) << 52) | (top & ((1 << 52) - 1)));
    }
    let decimal =
        Regex::new(r"^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?$").unwrap();
    if !decimal.is_match(value) {
        return f64::NAN;
    }
    value.parse().unwrap_or(f64::NAN)
}
pub fn compare_versions(a: &Value, b: &Value) -> i8 {
    let a = js_string(a);
    let b = js_string(b);
    let a = a.split('.').map(number).collect::<Vec<_>>();
    let b = b.split('.').map(number).collect::<Vec<_>>();
    for i in 0..a.len().max(b.len()) {
        let d = a.get(i).copied().unwrap_or(0.0) - b.get(i).copied().unwrap_or(0.0);
        if !d.is_nan() && d != 0.0 {
            return if d < 0.0 { -1 } else { 1 };
        }
    }
    0
}
fn coerces(value: &Value) -> bool {
    match value {
        Value::Object(v) => !v.contains_key("toString"),
        Value::Array(a) => a.iter().all(coerces),
        _ => true,
    }
}
pub fn app_hash(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let blocks = Regex::new(r#"type="bento/(?:deflate-b(?:64|86)|lzma-b91)"[^>]*>([^<]+)<"#)
        .unwrap()
        .captures_iter(&text)
        .map(|m| m[1].to_string())
        .collect::<Vec<_>>();
    (!blocks.is_empty()).then(|| hash(blocks.join("")))
}
fn parsed(source: &str) -> Result<Option<Value>, Error> {
    match serde_json::from_str(source){Ok(value)=>Ok(Some(value)),Err(e)if e.to_string().contains("recursion limit exceeded")||e.to_string().contains("number out of range")=>Err(refusal("manifest JSON exceeds native structure/numeric admission; it is not treated as an absent version")),Err(_)=>Ok(None)}
}
fn version(tree: &tree::Tree, key: &str) -> Result<Option<Value>, Error> {
    if !tree.files.contains_key(key) {
        return Ok(None);
    }
    let raw = tree.text(key)?;
    let Some(envelope) = parsed(&raw)? else {
        return Ok(None);
    };
    let Some(payload) = envelope.get("payload") else {
        return Ok(None);
    };
    let Some(payload) = parsed(&js_string(payload))? else {
        return Ok(None);
    };
    Ok(payload.get("version").filter(|v| !v.is_null()).cloned())
}
#[derive(Clone, Debug, Serialize)]
pub struct Channel {
    pub app: String,
    pub staged: Option<Value>,
    pub published: Option<Value>,
    pub comparison: Option<i8>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Gates {
    pub app: String,
    pub app_id: String,
    pub marker: Option<Value>,
    pub marker_override: bool,
    pub shell_fingerprint: Option<String>,
    pub compared_decks: Vec<String>,
    pub pack_index: Option<Value>,
    pub channels: Vec<Channel>,
}
pub fn select_app(prepared: &tree::Tree, options: &Options) -> Result<String, Error> {
    let marker = if prepared.files.contains_key(MARKER) {
        parsed(&prepared.text(MARKER)?)?
    } else {
        None
    };
    let app = options.app.clone().unwrap_or_else(|| {
        marker
            .as_ref()
            .and_then(|m| m.get("app"))
            .filter(|v| !v.is_null())
            .map(js_string)
            .unwrap_or_else(|| "slides".into())
    });
    if !APPS.iter().any(|(key, _, _)| *key == app) {
        return Err(refusal(format!(
            "unknown app {app:?}; original publication registry contains slides, spaces, dash"
        )));
    }
    Ok(app)
}
pub fn validate(
    prepared: &tree::Tree,
    published: &tree::Tree,
    options: &Options,
    anchor: &Value,
) -> Result<Gates, Error> {
    if !prepared.has("index.html") {
        return Err(refusal(
            "no assembled site index.html; run the release assembler first",
        ));
    }
    let marker = if prepared.files.contains_key(MARKER) {
        parsed(&prepared.text(MARKER)?)?
    } else {
        None
    };
    let app = options.app.clone().unwrap_or_else(|| {
        marker
            .as_ref()
            .and_then(|m| m.get("app"))
            .filter(|v| !v.is_null())
            .map(js_string)
            .unwrap_or_else(|| "slides".into())
    });
    let (_, app_id, _) = APPS.iter().find(|(key, _, _)| *key == app).ok_or_else(|| {
        refusal(format!(
            "unknown app {app:?}; original publication registry contains slides, spaces, dash"
        ))
    })?;
    let marker_override = options.app.is_some()
        && marker
            .as_ref()
            .and_then(|m| m.get("app"))
            .is_some_and(|v| truthy(v) && js_string(v) != app);
    let mut shell_fingerprint = None;
    let mut compared_decks = vec![];
    let shell = "releases/slides/Bento_Slides.bento.html";
    if prepared.has(shell) {
        if prepared.has("gallery") && !prepared.directories.contains_key("gallery") {
            return Err(refusal("gallery path is not a directory"));
        }
        let fingerprint = app_hash(&prepared.read(shell)?)
            .ok_or_else(|| refusal("release shell carries no runtime payload blocks"))?;
        for key in prepared
            .files
            .keys()
            .filter(|p| {
                p.strip_prefix("gallery/")
                    .is_some_and(|n| !n.contains('/') && n.ends_with(".bento.html"))
            })
            .cloned()
            .chain(["404.bento.html".into(), "guestbook.bento.html".into()])
        {
            if !prepared.has(&key) {
                continue;
            }
            if app_hash(&prepared.read(&key)?) != Some(fingerprint.clone()) {
                return Err(refusal(format!(
                    "example deck embeds a different or absent runtime: {key}"
                )));
            }
            compared_decks.push(key);
        }
        shell_fingerprint = Some(fingerprint);
    }
    let index = "releases/slides/packs.json";
    let packs = "releases/slides/packs";
    if prepared.has(packs) && !prepared.directories.contains_key(packs) {
        return Err(refusal("pack path is not a directory"));
    }
    let pack_index = if prepared.has(index) {
        if !prepared.directories.contains_key(packs) {
            return Err(refusal("pack index exists without its pack directory"));
        }
        Some(
            crate::release_artifacts::gate_pack_index(
                &tree::path(&prepared.snapshot.root, index)?,
                &tree::path(&prepared.snapshot.root, packs)?,
                anchor,
            )
            .map_err(|e| refusal(format!("pack index: {e}")))?,
        )
    } else {
        if prepared.files.keys().any(|p| {
            p.strip_prefix("releases/slides/packs/")
                .is_some_and(|p| !p.contains('/') && p.ends_with(".pack.json"))
        }) {
            return Err(refusal("published pack files have no signed pack index"));
        }
        None
    };
    let mut channels = vec![];
    for (key, _, _) in APPS {
        let file = format!("releases/{key}/manifest.json");
        let staged = version(prepared, &file)?;
        let published = version(published, &file)?;
        let pair = staged
            .as_ref()
            .zip(published.as_ref())
            .filter(|(a, b)| truthy(a) && truthy(b));
        if pair.is_some_and(|(a, b)| !coerces(a) || !coerces(b)) {
            return Err(refusal(
                "release version throws during original JavaScript string coercion",
            ));
        }
        let comparison = pair.map(|(a, b)| compare_versions(a, b));
        if comparison == Some(-1) && !options.allow_release_downgrade {
            return Err(refusal(format!(
                "staged {key} release is older than its published channel"
            )));
        }
        channels.push(Channel {
            app: key.into(),
            staged,
            published,
            comparison,
        });
    }
    if marker.as_ref().is_some_and(truthy)
        && !prepared.has(&format!("releases/{app}/manifest.json"))
    {
        return Err(refusal(format!(
            "release marker names {app} but its staged manifest is absent"
        )));
    }
    Ok(Gates {
        app,
        app_id: (*app_id).into(),
        marker,
        marker_override,
        shell_fingerprint,
        compared_decks,
        pack_index,
        channels,
    })
}
