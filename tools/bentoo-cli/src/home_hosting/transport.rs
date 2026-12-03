// SPDX-License-Identifier: MIT
use super::*;
use std::{io::Read, net::ToSocketAddrs, sync::mpsc, time::Duration};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FetchProbe {
    pub role: String,
    pub path: String,
    pub url: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DnsProbe {
    pub role: String,
    pub host: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct ProbeSet {
    pub fetches: Vec<FetchProbe>,
    pub names: Vec<DnsProbe>,
}
#[derive(Clone, Debug)]
pub struct GatherOptions {
    pub extra_paths: Vec<(String, String)>,
    pub void_path: Option<String>,
    pub label: Option<String>,
}
impl Default for GatherOptions {
    fn default() -> Self {
        Self {
            extra_paths: vec![],
            void_path: Some(VOID_PATH.into()),
            label: None,
        }
    }
}
#[derive(Clone, Debug)]
pub enum FetchOutcome {
    Answered {
        status: u16,
        headers: BTreeMap<String, String>,
        body: String,
    },
    Unreachable(String),
}
pub trait Transport {
    fn fetch(&mut self, probe: &FetchProbe) -> io::Result<FetchOutcome>;
    fn resolve(&mut self, probe: &DnsProbe) -> io::Result<(Vec<String>, Option<String>)>;
}
pub fn probes(hosts: &BTreeMap<String, String>, options: &GatherOptions) -> io::Result<ProbeSet> {
    use p256::elliptic_curve::rand_core::{OsRng, RngCore};
    let label = match &options.label {
        Some(s) => s.clone(),
        None => {
            let mut b = [0u8; 6];
            OsRng.try_fill_bytes(&mut b).map_err(invalid)?;
            b.iter().map(|b| format!("{b:02x}")).collect()
        }
    };
    if label.is_empty()
        || label.len() > 64
        || !label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(invalid("hosting probe label is not a bounded DNS label"));
    }
    let miss = format!("/bento-probe-{label}");
    let mut paths = vec![];
    for p in [
        "/",
        "/.well-known/webauthn",
        "/.well-known/apple-app-site-association",
        "/.well-known/assetlinks.json",
        "/v1/keys",
        &format!("/v1/bento-probe-{label}"),
        &miss,
    ] {
        paths.push(("rp".to_string(), p.to_string()));
    }
    if let Some(p) = options.void_path.as_ref().filter(|s| !s.is_empty()) {
        paths.push(("rp".into(), p.clone()));
    }
    for p in ["/", "/.well-known/webauthn", &miss] {
        paths.push(("signin".into(), p.into()));
    }
    paths.extend([("home".into(), "/".into()), ("home".into(), miss)]);
    for p in [
        "/.well-known/apple-app-site-association",
        "/.well-known/assetlinks.json",
        "/.well-known/webauthn",
    ] {
        paths.push(("apex".into(), p.into()));
    }
    paths.extend(options.extra_paths.clone());
    if paths.len() > 128 {
        return Err(invalid("hosting HTTP probes exceed128"));
    }
    let mut fetches = vec![];
    for (role, path) in paths {
        let host = hosts
            .get(&role)
            .ok_or_else(|| invalid("hosting probe has unknown role"))?;
        validate_host(host)?;
        if !path.starts_with('/') || path.len() > 8192 || path.contains(['\r', '\n', '\0']) {
            return Err(invalid(
                "hosting probe path is not bounded absolute URL path",
            ));
        }
        fetches.push(FetchProbe {
            url: format!("https://{host}{path}"),
            role,
            path,
        });
    }
    let rp = hosts.get("rp").ok_or_else(|| invalid("hosts has no rp"))?;
    let signin = hosts
        .get("signin")
        .ok_or_else(|| invalid("hosts has no signin"))?;
    let names = [
        format!("x{label}.{rp}"),
        format!("www.{rp}"),
        format!("x{label}.{signin}"),
    ]
    .into_iter()
    .map(|host| DnsProbe {
        role: "label".into(),
        host,
    })
    .collect();
    Ok(ProbeSet { fetches, names })
}
fn validate_host(host: &str) -> io::Result<()> {
    if host.is_empty()
        || host.len() > 253
        || host.contains(['@', '/', ':', '\\', '?', '#', '\0'])
        || host.split('.').any(|s| {
            s.is_empty()
                || s.len() > 63
                || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(invalid(
            "hosting host must be a DNS name without credentials, scheme, port or path",
        ));
    }
    Ok(())
}
pub fn gather_with(
    hosts: &BTreeMap<String, String>,
    options: &GatherOptions,
    transport: &mut impl Transport,
) -> io::Result<Vec<Value>> {
    let plan = probes(hosts, options)?;
    let mut observations = vec![];
    for p in plan.fetches {
        let mut o = json!(p);
        match transport.fetch(&serde_json::from_value(o.clone()).map_err(invalid)?)? {
            FetchOutcome::Answered {
                status,
                headers,
                body,
            } => {
                o["status"] = json!(status);
                o["headers"] = json!(headers);
                o["body"] = json!(body);
            }
            FetchOutcome::Unreachable(error) => o["error"] = json!(error),
        }
        observations.push(o);
    }
    for p in plan.names {
        let (addresses, error) = transport.resolve(&p)?;
        let mut o = json!(p);
        o["resolved"] = json!(addresses);
        if let Some(error) = error {
            o["error"] = json!(error);
        }
        observations.push(o);
    }
    Ok(observations)
}
pub(super) struct NativeTransport {
    client: reqwest::blocking::Client,
}
impl NativeTransport {
    fn new() -> io::Result<Self> {
        if !cfg!(windows) {
            return Err(io::Error::new(io::ErrorKind::Unsupported,"native live DNS negative-answer classification is reviewed only on Windows; use explicit observations mode on this platform"));
        }
        Ok(Self {
            client: reqwest::blocking::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .timeout(Duration::from_secs(15))
                .build()
                .map_err(invalid)?,
        })
    }
    pub(super) fn http(&self, url: &str) -> io::Result<FetchOutcome> {
        let url = reqwest::Url::parse(url).map_err(invalid)?;
        if !url.username().is_empty()
            || url.password().is_some()
            || !matches!(url.scheme(), "https" | "http")
        {
            return Err(invalid(
                "hosting transport refuses URL credentials and unsupported schemes",
            ));
        }
        let mut response = match self.client.get(url).send() {
            Ok(r) => r,
            Err(e) => {
                return Ok(FetchOutcome::Unreachable(if e.is_timeout() {
                    "TimeoutError".into()
                } else if e.is_connect() {
                    "CONNECT_ERROR".into()
                } else {
                    e.to_string()
                }))
            }
        };
        let status = response.status().as_u16();
        let mut headers = BTreeMap::new();
        for key in response.headers().keys() {
            headers.insert(
                key.as_str().to_lowercase(),
                response
                    .headers()
                    .get_all(key)
                    .iter()
                    .map(|v| {
                        v.as_bytes()
                            .iter()
                            .map(|b| char::from(*b))
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
        let mut body = vec![];
        response
            .by_ref()
            .take(1024 * 1024 + 1)
            .read_to_end(&mut body)
            .map_err(|e| invalid(format!("hosting body read incomplete: {e}")))?;
        if body.len() > 1024 * 1024 {
            return Err(invalid(
                "hosting body exceeds1MiB; no policy pass is reported",
            ));
        }
        let body = String::from_utf8_lossy(&body);
        let body = body.strip_prefix('\u{feff}').unwrap_or(&body);
        let units = body.encode_utf16().take(65536).collect::<Vec<_>>();
        let body = String::from_utf16(&units).map_err(|_| {
            invalid(
                "hosting body truncation splits UTF16 surrogate; cannot record exact observation",
            )
        })?;
        Ok(FetchOutcome::Answered {
            status,
            headers,
            body,
        })
    }
}
impl Transport for NativeTransport {
    fn fetch(&mut self, p: &FetchProbe) -> io::Result<FetchOutcome> {
        self.http(&p.url)
    }
    fn resolve(&mut self, p: &DnsProbe) -> io::Result<(Vec<String>, Option<String>)> {
        let host = p.host.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let result = (host.as_str(), 0)
                .to_socket_addrs()
                .map(|a| a.map(|a| a.ip().to_string()).collect::<Vec<_>>());
            let _ = tx.send(result);
        });
        match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Ok(addresses)) => Ok((addresses, None)),
            Ok(Err(e)) if cfg!(windows) && matches!(e.raw_os_error(), Some(11001 | 11004)) => {
                Ok((vec![], Some("ENOTFOUND".into())))
            }
            Ok(Err(e)) => Err(invalid(format!(
                "DNS did not establish a negative answer: {e}"
            ))),
            Err(_) => Err(invalid(
                "DNS deadline exceeded; no wildcard pass is reported (OS query may finish later)",
            )),
        }
    }
}
// Rust1.95 Windows cvt_gai preserves Winsock raw error codes:
// https://github.com/rust-lang/rust/blob/1.95.0/library/std/src/sys/pal/windows/winsock.rs
// Unix std discards EAI codes, so it must not turn a localized message into a
// claimed NXDOMAIN. Deadline threads are capped at the three planned names.
pub fn gather(hosts: &BTreeMap<String, String>, options: &GatherOptions) -> io::Result<Vec<Value>> {
    let mut transport = NativeTransport::new()?;
    gather_with(hosts, options, &mut transport)
}
