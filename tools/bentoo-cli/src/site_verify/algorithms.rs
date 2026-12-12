// SPDX-License-Identifier: MIT
use super::*;
use std::collections::{BTreeSet, HashSet};
pub const COMPARED: &[&str] = &[
    "content-type",
    "access-control-allow-origin",
    "access-control-allow-methods",
    "access-control-allow-headers",
    "access-control-expose-headers",
    "cache-control",
    "location",
    "content-disposition",
    "x-robots-tag",
    "strict-transport-security",
    "content-security-policy",
    "content-security-policy-report-only",
    "x-frame-options",
    "x-content-type-options",
    "referrer-policy",
    "permissions-policy",
    "cross-origin-opener-policy",
    "cross-origin-embedder-policy",
    "cross-origin-resource-policy",
];
const HOST_CONFIG: &[&str] = &[
    "_headers",
    "_redirects",
    "_routes.json",
    "wrangler.json",
    "wrangler.jsonc",
    "wrangler.toml",
    ".assetsignore",
];
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| {
        matches!(
            c,
            '\t' | '\n'
                | '\u{000b}'
                | '\u{000c}'
                | '\r'
                | ' '
                | '\u{00a0}'
                | '\u{1680}'
                | '\u{2000}'
                ..='\u{200a}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202f}'
                    | '\u{205f}'
                    | '\u{3000}'
                    | '\u{feff}'
        )
    })
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub path: String,
    pub file: Option<String>,
    pub kind: String,
}
pub fn url_plan(files: &[String]) -> Vec<Plan> {
    let served = files
        .iter()
        .filter(|f| !HOST_CONFIG.contains(&f.as_str()))
        .collect::<Vec<_>>();
    let mut out = served
        .iter()
        .map(|f| Plan {
            path: format!("/{f}"),
            file: Some((*f).clone()),
            kind: "file".into(),
        })
        .collect::<Vec<_>>();
    let mut dirs = HashSet::new();
    for f in &served {
        if f.as_str() == "index.html" {
            out.push(Plan {
                path: "/".into(),
                file: Some((*f).clone()),
                kind: "index".into(),
            })
        } else if let Some(dir) = f.strip_suffix("/index.html") {
            let d = format!("/{dir}");
            dirs.insert(d.clone());
            out.push(Plan {
                path: format!("{d}/"),
                file: Some((*f).clone()),
                kind: "index".into(),
            });
            out.push(Plan {
                path: d,
                file: None,
                kind: "dir-no-slash".into(),
            });
        }
        if f.ends_with(".html") && !f.ends_with("index.html") {
            out.push(Plan {
                path: format!("/{}", f.strip_suffix(".html").unwrap()),
                file: Some((*f).clone()),
                kind: "extensionless".into(),
            })
        }
    }
    let mut bare = BTreeSet::new();
    for f in &served {
        let parts = f.split('/').collect::<Vec<_>>();
        for i in 1..parts.len() {
            let d = format!("/{}", parts[..i].join("/"));
            if !dirs.contains(&d) {
                bare.insert(d);
            }
        }
    }
    let mut bare = bare.into_iter().collect::<Vec<_>>();
    utf16_sort(&mut bare);
    for d in bare {
        out.push(Plan {
            path: format!("{d}/"),
            file: None,
            kind: "dir-no-index".into(),
        })
    }
    for p in [
        "/__bento-verify-site-missing",
        "/__bento-verify-site-missing/deeper.json",
    ] {
        out.push(Plan {
            path: p.into(),
            file: None,
            kind: "missing".into(),
        })
    }
    out
}
fn norm_location(s: &str, origin: &str) -> String {
    let Ok(base) = reqwest::Url::parse(&format!("{origin}/")) else {
        return s.into();
    };
    let Ok(u) = base.join(s) else { return s.into() };
    if reqwest::Url::parse(origin).is_ok_and(|b| b.origin() == u.origin()) {
        format!(
            "{}{}",
            u.path(),
            u.query().map_or(String::new(), |q| format!("?{q}"))
        )
    } else {
        u.into()
    }
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comparison {
    pub fails: Vec<String>,
    pub expected: Vec<String>,
}
pub fn compare_responses(
    a: &Observed,
    b: &Observed,
    a_origin: &str,
    b_origin: &str,
    preview: bool,
) -> Comparison {
    let mut fails = vec![];
    let mut expected = vec![];
    if a.status != b.status {
        fails.push(format!("status {} → {}", a.status, b.status))
    }
    if a.status == 200 && b.status == 200 && a.sha != b.sha {
        fails.push(format!(
            "body sha256 {} → {}",
            a.sha.chars().take(12).collect::<String>(),
            b.sha.chars().take(12).collect::<String>()
        ))
    }
    for &h in COMPARED {
        let mut va = a.headers.get(h).cloned();
        let mut vb = b.headers.get(h).cloned();
        if h == "location" {
            va = va.map(|v| norm_location(&v, a_origin));
            vb = vb.map(|v| norm_location(&v, b_origin))
        }
        if va == vb {
            continue;
        }
        let line = format!(
            "{h}: {} → {}",
            va.as_deref().unwrap_or("(absent)"),
            vb.as_deref().unwrap_or("(absent)")
        );
        if preview
            && h == "cache-control"
            && ["HIT", "MISS", "EXPIRED", "REVALIDATED", "STALE", "UPDATING"].contains(
                &a.cf_cache
                    .as_deref()
                    .unwrap_or("null")
                    .to_uppercase()
                    .as_str(),
            )
        {
            expected.push(format!(
                "{line}  [zone browser-cache TTL; preview is outside the zone]"
            ))
        } else if preview
            && h == "x-robots-tag"
            && va.is_none()
            && vb
                .as_deref()
                .is_some_and(|s| s.to_ascii_lowercase().contains("noindex"))
        {
            expected.push(format!("{line}  [preview hostname]"))
        } else {
            fails.push(line)
        }
    }
    Comparison { fails, expected }
}
pub fn release_jwk(src: &str) -> io::Result<Value> {
    let re = regex::Regex::new(r"const PUBLIC_KEY_JWK = \{([^}]*)\}").unwrap();
    let block = re
        .captures(src)
        .ok_or_else(|| invalid("PUBLIC_KEY_JWK not found in kernel/src/update.ts"))?;
    let mut jwk = json!({});
    for k in ["kty", "crv", "x", "y"] {
        let r=regex::Regex::new(&format!(r"(?-u:\b){k}:[\t\n\x0b\x0c\r \u{{00a0}}\u{{1680}}\u{{2000}}-\u{{200a}}\u{{2028}}\u{{2029}}\u{{202f}}\u{{205f}}\u{{3000}}\u{{feff}}]*'([^']+)'")).map_err(invalid)?;
        if let Some(m) = r.captures(&block[1]) {
            jwk[k] = json!(&m[1]);
        }
    }
    if jwk["kty"] != "EC"
        || jwk["crv"] != "P-256"
        || jwk["x"].as_str().is_none_or(str::is_empty)
        || jwk["y"].as_str().is_none_or(str::is_empty)
    {
        return Err(invalid("PUBLIC_KEY_JWK did not parse"));
    }
    Ok(jwk)
}
