// SPDX-License-Identifier: MIT
use super::*;
use std::{
    io::Read,
    net::ToSocketAddrs,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};
// A deadline abandons the receiver, not the OS resolver. The owned resolver
// thread therefore holds a process-wide lease until the actual call returns.
// Reusable library callers cannot accumulate an unbounded set of timed-out
// threads. This is a resource bound, not a claim of resolver cancellation.
static DNS_IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
const DNS_CAPACITY: usize = 3;
struct DnsLease;
impl DnsLease {
    // The `compare_exchange` loop is std's own `fetch_update` body, spelled
    // out: the crate still builds on its declared rust-version, where the
    // renamed `try_update` does not exist yet.
    fn acquire() -> io::Result<Self> {
        let mut current = DNS_IN_FLIGHT.load(Ordering::Acquire);
        loop {
            match (current < DNS_CAPACITY).then_some(current + 1) {
                Some(next) => {
                    match DNS_IN_FLIGHT.compare_exchange(current, next, Ordering::AcqRel, Ordering::Acquire) {
                        Ok(_) => return Ok(Self),
                        Err(observed) => current = observed,
                    }
                }
                None => {
                    return Err(invalid("DNS resolver capacity exhausted by calls still running; no new OS query was started"))
                }
            }
        }
    }
}
impl Drop for DnsLease {
    fn drop(&mut self) {
        DNS_IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    }
}
fn resolve_bounded<T: Send + 'static>(
    deadline: Duration,
    resolve: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
    let lease = DnsLease::acquire()?;
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("bentoo-hosting-dns".into())
        .spawn(move || {
            let _lease = lease;
            let _ = tx.send(resolve());
        })?;
    rx.recv_timeout(deadline).map_err(|_| {
        invalid("DNS deadline exceeded; no wildcard pass is reported (OS query may finish later)")
    })
}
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
        let result = resolve_bounded(Duration::from_secs(15), move || {
            (host.as_str(), 0)
                .to_socket_addrs()
                .map(|a| a.map(|a| a.ip().to_string()).collect::<Vec<_>>())
        })?;
        match result {
            Ok(addresses) => Ok((addresses, None)),
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(11001 | 11004)) => {
                Ok((vec![], Some("ENOTFOUND".into())))
            }
            Err(e) => Err(invalid(format!(
                "DNS did not establish a negative answer: {e}"
            ))),
        }
    }
}
// Rust1.95 Windows cvt_gai preserves Winsock raw error codes:
// https://github.com/rust-lang/rust/blob/1.95.0/library/std/src/sys/pal/windows/winsock.rs
// Unix std discards EAI codes, so it must not turn a localized message into a
// claimed NXDOMAIN. Deadline threads are capped process-wide, even after the
// caller has abandoned a timed-out result.
pub fn gather(hosts: &BTreeMap<String, String>, options: &GatherOptions) -> io::Result<Vec<Value>> {
    let mut transport = NativeTransport::new()?;
    gather_with(hosts, options, &mut transport)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timed_out_os_resolvers_keep_capacity_until_owned_threads_finish() {
        let (done_tx, done_rx) = mpsc::channel();
        let mut releases = vec![];
        for _ in 0..DNS_CAPACITY {
            let (tx, rx) = mpsc::channel();
            releases.push(tx);
            let done = done_tx.clone();
            assert!(resolve_bounded(Duration::from_millis(5), move || {
                rx.recv().unwrap();
                done.send(()).unwrap();
            })
            .is_err());
        }
        assert_eq!(DNS_IN_FLIGHT.load(Ordering::Acquire), DNS_CAPACITY);
        let ran = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = ran.clone();
        assert!(resolve_bounded(Duration::from_secs(1), move || flag
            .store(true, Ordering::Release))
        .unwrap_err()
        .to_string()
        .contains("capacity exhausted"));
        assert!(!ran.load(Ordering::Acquire));
        for release in releases {
            release.send(()).unwrap();
        }
        for _ in 0..DNS_CAPACITY {
            done_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        }
        for _ in 0..100 {
            if DNS_IN_FLIGHT.load(Ordering::Acquire) == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(resolve_bounded(Duration::from_secs(1), || 7).unwrap(), 7);
    }
    #[test]
    fn real_loopback_http_keeps_redirect_headers_and_refuses_credentials_and_large_bodies() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for body in [b"redirect".to_vec(), vec![b'x'; 1024 * 1024 + 1]] {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut request = [0; 8192];
                let size = stream.read(&mut request).unwrap();
                assert!(!String::from_utf8_lossy(&request[..size])
                    .to_ascii_lowercase()
                    .contains("authorization:"));
                let header=format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/must-not-follow\r\nX-Test: a\r\nX-Test: b\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len());
                stream.write_all(header.as_bytes()).unwrap();
                let _ = stream.write_all(&body);
            }
        });
        let transport = NativeTransport {
            client: reqwest::blocking::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .timeout(Duration::from_secs(2))
                .build()
                .unwrap(),
        };
        assert!(transport
            .http(&format!("http://user:secret@{address}/"))
            .is_err());
        match transport.http(&format!("http://{address}/")).unwrap() {
            FetchOutcome::Answered {
                status,
                headers,
                body,
            } => {
                assert_eq!(status, 302);
                assert_eq!(headers["x-test"], "a, b");
                assert_eq!(body, "redirect");
            }
            _ => panic!("fixture did not answer"),
        }
        assert!(transport
            .http(&format!("http://{address}/large"))
            .unwrap_err()
            .to_string()
            .contains("exceeds1MiB"));
        server.join().unwrap();
    }
}
