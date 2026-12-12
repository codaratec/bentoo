// SPDX-License-Identifier: MIT
use super::*;
use std::{
    io::Read,
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
    time::Duration,
};
#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}
impl Response {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}
pub trait Fetcher: Sync {
    fn get(&self, url: &str) -> io::Result<Response>;
    fn finish(&self) -> io::Result<()> {
        Ok(())
    }
}
pub struct HttpFetcher {
    client: reqwest::blocking::Client,
    requests: AtomicUsize,
    bytes: AtomicU64,
    fatal: Mutex<Option<String>>,
}
impl HttpFetcher {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            client: reqwest::blocking::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(30))
                .build()
                .map_err(invalid)?,
            requests: AtomicUsize::new(0),
            bytes: AtomicU64::new(0),
            fatal: Mutex::new(None),
        })
    }
    fn fail(&self, message: &str) -> io::Error {
        if let Ok(mut f) = self.fatal.lock() {
            f.get_or_insert(message.into());
        }
        invalid(message)
    }
}
impl Fetcher for HttpFetcher {
    fn get(&self, url: &str) -> io::Result<Response> {
        if self.requests.fetch_add(1, Ordering::Relaxed) >= 200000 {
            return Err(self.fail("site verifier exceeded its request budget"));
        }
        let u = reqwest::Url::parse(url).map_err(invalid)?;
        if !matches!(u.scheme(), "http" | "https")
            || !u.username().is_empty()
            || u.password().is_some()
        {
            return Err(invalid("fetch failed"));
        }
        let r = self
            .client
            .get(u)
            .header("origin", "null")
            .send()
            .map_err(|_e| {
                #[cfg(test)]
                eprintln!("HTTP request {url}: {_e:?}");
                invalid("fetch failed")
            })?;
        if r.content_length().is_some_and(|n| n > MAX_FILE) {
            return Err(self.fail("site verifier exceeded its response body budget"));
        }
        let status = r.status().as_u16();
        let mut headers = BTreeMap::new();
        for name in r.headers().keys() {
            let parts = r
                .headers()
                .get_all(name)
                .iter()
                .map(|v| {
                    let bytes = v.as_bytes();
                    bytes.iter().map(|b| char::from(*b)).collect::<String>()
                })
                .collect::<Vec<_>>();
            headers.insert(name.as_str().into(), parts.join(", "));
        }
        let mut body = vec![];
        r.take(MAX_FILE + 1).read_to_end(&mut body).map_err(|_e| {
            #[cfg(test)]
            eprintln!("HTTP body {url}: {_e:?}");
            invalid("fetch failed")
        })?;
        if body.len() as u64 > MAX_FILE {
            return Err(self.fail("site verifier exceeded its response body budget"));
        }
        let prior = self.bytes.fetch_add(body.len() as u64, Ordering::Relaxed);
        if prior.saturating_add(body.len() as u64) > 8 * 1024 * 1024 * 1024 {
            return Err(self.fail("site verifier exceeded its total response budget"));
        }
        Ok(Response {
            status,
            headers,
            body,
        })
    }
    fn finish(&self) -> io::Result<()> {
        match self.fatal.lock() {
            Ok(f) => match &*f {
                Some(message) => Err(invalid(message)),
                None => Ok(()),
            },
            Err(_) => Err(invalid("site verifier budget state unavailable")),
        }
    }
}
