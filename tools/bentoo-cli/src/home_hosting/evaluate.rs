// SPDX-License-Identifier: MIT
use super::*;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub checked: usize,
    pub fails: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<String>>,
}
impl Row {
    pub(super) fn plain(
        id: &str,
        title: impl Into<String>,
        checked: usize,
        fails: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            checked,
            fails,
            notes: None,
        }
    }
}
#[derive(Clone, Debug)]
pub struct EvaluationOptions {
    pub live: bool,
    pub allow_unreachable: Vec<String>,
    pub hosts: BTreeMap<String, String>,
    pub void_path: Option<String>,
}
impl Default for EvaluationOptions {
    fn default() -> Self {
        Self {
            live: false,
            allow_unreachable: vec![],
            hosts: default_hosts(),
            void_path: Some(VOID_PATH.into()),
        }
    }
}
fn string<'a>(o: &'a Value, key: &str) -> &'a str {
    o[key].as_str().unwrap_or("")
}
fn header<'a>(o: &'a Value, key: &str) -> &'a str {
    o["headers"][key].as_str().unwrap_or("")
}
fn status(o: &Value) -> Option<f64> {
    o["status"].as_f64()
}
fn html(o: &Value) -> bool {
    let t = header(o, "content-type").to_ascii_lowercase();
    t.contains("text/html") || t.contains("application/xhtml")
}
fn json_type(o: &Value) -> bool {
    let t = header(o, "content-type").to_ascii_lowercase();
    regex::Regex::new(r"^application/([a-z0-9.+-]+\+)?json[\t\n\v\f\r \u{00a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]*(;|$)").unwrap().is_match(&t)
}
fn where_(o: &Value) -> String {
    format!(
        "{}{}",
        string(o, "url"),
        status(o).map_or_else(
            || if string(o, "error").is_empty() {
                String::new()
            } else {
                format!(" ({})", string(o, "error"))
            },
            |n| format!(" ({n})")
        )
    )
}
fn at(p: Option<String>, o: &Value) -> Option<String> {
    p.map(|p| format!("{p} on {}", where_(o)))
}
fn association(text: &str) -> bool {
    text.contains("\"webcredentials\"")
        || text.contains("get_login_creds")
        || text.match_indices("\"origins\"").any(|(n, _)| {
            text[n + 9..]
                .trim_start_matches(crate::release_pins::js_space)
                .starts_with(':')
        })
}
fn home_404(o: &Value) -> Option<String> {
    if status(o) != Some(404.0) {
        return Some(format!(
            "answers {} (the host must not fall back to index.html) on {}",
            status(o).unwrap(),
            where_(o)
        ));
    }
    let body = string(o, "body");
    let lower = body.to_ascii_lowercase();
    let why=if lower.contains("<script"){Some("the 404 page carries a <script>")}else if regex::Regex::new(r#"[\t\n\v\f\r \u{00a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}/"']on[a-z]+[\t\n\v\f\r \u{00a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]*="#).unwrap().is_match(&lower){Some("the 404 page carries an on* handler attribute")}else if lower.contains("shadowroot"){Some("the 404 page carries a declarative shadow root")}else{None};
    why.map(|p| format!("{p} on {}", where_(o)))
}
pub fn evaluate(obs: &[Value], options: &EvaluationOptions) -> io::Result<Vec<Row>> {
    if obs.len() > 256 {
        return Err(invalid("hosting observations exceed256"));
    }
    for o in obs {
        if !o.is_object() || !o["role"].is_string() {
            return Err(invalid("hosting observation must be a typed object"));
        }
        if let Some(headers) = o.get("headers") {
            if headers
                .as_object()
                .is_none_or(|h| h.values().any(|v| !v.is_string()))
            {
                return Err(invalid("hosting observation headers must be string data"));
            }
        }
        if o.get("body").is_some_and(|v| !v.is_string()) {
            return Err(invalid("hosting observation body must be a string"));
        }
        if string(o, "role") == "label"
            && o["resolved"]
                .as_array()
                .is_none_or(|v| v.iter().any(|v| !v.is_string()))
        {
            return Err(invalid("DNS observation resolved must be string addresses"));
        }
    }
    let void = options.void_path.as_deref().filter(|p| !p.is_empty());
    let definitions=[
        ("rp-no-webauthn","id.bento.page serves no /.well-known/webauthn".into(),vec![],false),
        ("signin-no-webauthn","the sign-in host serves no /.well-known/webauthn".into(),vec![],false),
        ("rp-html-csp",format!("every HTML response from id.bento.page has default-src 'none' (script only on the void page{})",void.map_or_else(||": none named".into(),|p|format!(" {p}"))),vec!["rp"],void.is_none()),
        ("rp-api-json","every API response from id.bento.page (/v1/, /.well-known/) is JSON".into(),vec!["rp"],false),
        ("rp-nosniff","every non-HTML response from id.bento.page is nosniff".into(),vec!["rp"],false),
        ("rp-permissions","every response from id.bento.page turns WebAuthn off (Permissions-Policy)".into(),vec!["rp"],false),
        ("no-framing","HTML from id.bento.page, the sign-in host and bento/home: frame-ancestors 'none' (and X-Frame-Options DENY on the first two)".into(),vec![],true),
        ("signin-no-coop","the sign-in host sends no COOP (or unsafe-none)".into(),vec!["signin"],false),
        ("home-coop","bento/home sends COOP at most same-origin-allow-popups".into(),vec!["home"],false),
        ("home-404","bento/home answers a path it does not serve with a script-free 404, never its library page".into(),vec!["home"],false),
        ("no-wildcard-under-rp",NO_WILDCARD.into(),vec![],false),
        ("apex-no-association","bento.page serves no passkey association".into(),vec![],false),
    ];
    let mut out = vec![];
    for (id, title, roles, vacuous) in definitions {
        let picked = obs
            .iter()
            .filter(|o| {
                let role = string(o, "role");
                let p = string(o, "path");
                let answered = status(o).is_some();
                match id {
                    "rp-no-webauthn" => role == "rp" && p == "/.well-known/webauthn",
                    "signin-no-webauthn" => role == "signin" && p == "/.well-known/webauthn",
                    "rp-html-csp" => role == "rp" && answered && (html(o) || void == Some(p)),
                    "rp-api-json" => {
                        role == "rp"
                            && answered
                            && (p.starts_with("/v1/") || p.starts_with("/.well-known/"))
                            && !matches!(status(o), Some(204.0 | 304.0))
                    }
                    "rp-nosniff" => {
                        role == "rp"
                            && answered
                            && !html(o)
                            && !matches!(status(o), Some(204.0 | 304.0))
                    }
                    "rp-permissions" => role == "rp" && answered,
                    "no-framing" => {
                        matches!(role, "rp" | "signin" | "home")
                            && answered
                            && html(o)
                            && !(role == "home" && p != "/")
                    }
                    "signin-no-coop" => role == "signin" && answered,
                    "home-coop" => role == "home" && answered,
                    "home-404" => role == "home" && answered && p != "/",
                    "no-wildcard-under-rp" => role == "label",
                    "apex-no-association" => role == "apex",
                    _ => false,
                }
            })
            .collect::<Vec<_>>();
        let mut fails = vec![];
        for o in &picked {
            let problem = match id {
                "rp-no-webauthn" | "signin-no-webauthn" => {
                    webauthn_file_served(status(o)).then(|| format!("served {}", where_(o)))
                }
                "rp-html-csp" => {
                    if void == Some(string(o, "path")) && !(status(o) == Some(200.0) && html(o)) {
                        Some(format!(
                            "the void page did not answer 200 HTML: {} {}",
                            where_(o),
                            if header(o, "content-type").is_empty() {
                                "no content-type"
                            } else {
                                header(o, "content-type")
                            }
                        ))
                    } else {
                        at(
                            rp_html_csp_problem(
                                Some(header(o, "content-security-policy")),
                                void == Some(string(o, "path")),
                            ),
                            o,
                        )
                    }
                }
                "rp-api-json" => (!json_type(o)).then(|| {
                    format!(
                        "content-type \"{}\" on {}",
                        header(o, "content-type"),
                        where_(o)
                    )
                }),
                "rp-nosniff" => (header(o, "x-content-type-options").to_lowercase() != "nosniff")
                    .then(|| format!("no nosniff on {}", where_(o))),
                "rp-permissions" => {
                    let value = header(o, "permissions-policy")
                        .chars()
                        .filter(|c| !crate::release_pins::js_space(*c))
                        .collect::<String>();
                    let off = |name: &str| value.split(',').any(|s| s == format!("{name}=()"));
                    (!(off("publickey-credentials-get") && off("publickey-credentials-create")))
                        .then(|| {
                            format!(
                                "Permissions-Policy \"{}\" on {}",
                                header(o, "permissions-policy"),
                                where_(o)
                            )
                        })
                }
                "no-framing" => at(
                    framing_problem(
                        Some(header(o, "content-security-policy")),
                        Some(header(o, "x-frame-options")),
                        string(o, "role") != "home",
                    ),
                    o,
                ),
                "signin-no-coop" => at(
                    coop_problem("signin", Some(header(o, "cross-origin-opener-policy")))?,
                    o,
                ),
                "home-coop" => at(
                    coop_problem("home", Some(header(o, "cross-origin-opener-policy")))?,
                    o,
                ),
                "home-404" => home_404(o),
                "no-wildcard-under-rp" => {
                    let addresses = o["resolved"].as_array().unwrap();
                    (!addresses.is_empty()).then(|| {
                        format!(
                            "{} resolves ({})",
                            string(o, "host"),
                            addresses
                                .iter()
                                .map(|a| a.as_str().unwrap())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    })
                }
                "apex-no-association" => {
                    if status(o).is_none() {
                        None
                    } else if status(o).is_some_and(|s| (300.0..400.0).contains(&s)) {
                        Some(format!(
                            "redirects ({}) on {}",
                            if header(o, "location").is_empty() {
                                "?"
                            } else {
                                header(o, "location")
                            },
                            where_(o)
                        ))
                    } else {
                        (status(o).is_some_and(|s| s < 300.0) && association(string(o, "body")))
                            .then(|| format!("association content on {}", where_(o)))
                    }
                }
                _ => None,
            };
            if let Some(p) = problem {
                fails.push(p);
            }
        }
        let mut notes = vec![];
        if picked.is_empty() && !vacuous {
            if options.live
                && !roles.is_empty()
                && roles
                    .iter()
                    .all(|r| options.allow_unreachable.iter().any(|v| v == r))
            {
                notes.push("nothing was checked: its host is allowed to be unreachable".into());
            } else {
                fails.push(
                    "nothing was checked (no probe matched): a pass here would be vacuous".into(),
                );
            }
        }
        out.push(Row {
            id: id.into(),
            title,
            checked: picked.len(),
            fails,
            notes: Some(notes),
        });
    }
    if options.live {
        let (mut fails, mut notes) = (vec![], vec![]);
        for role in ["rp", "signin", "home", "apex"] {
            if obs
                .iter()
                .any(|o| string(o, "role") == role && status(o).is_some())
            {
                continue;
            }
            let message = format!(
                "{} answered no probe",
                options.hosts.get(role).map_or("undefined", String::as_str)
            );
            if options.allow_unreachable.iter().any(|v| v == role) {
                notes.push(format!("{message} (allowed: rows for it are vacuous)"));
            } else {
                fails.push(message);
            }
        }
        out.push(Row {
            id: "reachable".into(),
            title: "every host answered".into(),
            checked: 4,
            fails,
            notes: Some(notes),
        });
    }
    Ok(out)
}
pub fn zone_rows(
    listings: &[(String, String)],
    live: bool,
    hosts: &BTreeMap<String, String>,
) -> io::Result<Vec<Row>> {
    let mut out = vec![];
    if live {
        out.push(Row::plain(
            "zone-listing",
            "the zone's records under id.bento.page were listed (--zone)",
            listings.len(),
            if listings.is_empty() {
                vec![format!("no --zone given. {ZONE_LISTING_STEP}")]
            } else {
                vec![]
            },
        ));
    }
    if listings.is_empty() {
        return Ok(out);
    }
    let (mut records, mut fails) = (vec![], vec![]);
    for (label, text) in listings {
        match parse_zone_listing(text) {
            Ok(r) => records.extend(r),
            Err(e) => fails.push(format!("{label}: {e}")),
        }
    }
    let rp = hosts.get("rp").ok_or_else(|| invalid("hosts has no rp"))?;
    let signin = hosts
        .get("signin")
        .ok_or_else(|| invalid("hosts has no signin"))?;
    let z = zone_problems(&records, rp, signin);
    fails.extend(z.fails);
    out.push(Row::plain(
        "zone-names",
        format!("the zone listing names nothing under {rp} but it and {signin}"),
        z.checked,
        fails,
    ));
    Ok(out)
}
pub(super) fn association_content(text: &str) -> bool {
    association(text)
}
