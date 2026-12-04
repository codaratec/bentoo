// SPDX-License-Identifier: MIT
use super::*;
use reqwest::{
    blocking,
    header::{HeaderValue, AUTHORIZATION, CACHE_CONTROL, CONTENT_TYPE},
    redirect,
};
use std::{io::Read, time::Duration};

pub(super) struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}
pub(super) struct Client {
    get: blocking::Client,
    put: blocking::Client,
    base: reqwest::Url,
    auth: HeaderValue,
}
fn client(base: &reqwest::Url, allowed_path: &'static str) -> io::Result<blocking::Client> {
    let origin = base.origin();
    blocking::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .redirect(redirect::Policy::custom(move |attempt| {
            let url = attempt.url();
            if attempt.previous().len() > 20 {
                attempt.error("guestbook redirect limit exceeded")
            } else if allowed_path == "/guestbook-admin/seed"
                && !matches!(attempt.status().as_u16(), 307 | 308)
            {
                attempt.error("seed redirect must preserve PUT method and body")
            } else if url.origin() != origin
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
                || url.path() != allowed_path
            {
                attempt.error("guestbook redirect outside the exact same-origin route refused")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|_| invalid("could not construct bounded guestbook HTTP client"))
}
fn read(response: blocking::Response, limit: usize, read_error: bool) -> io::Result<Reply> {
    let status = response.status().as_u16();
    if !(200..300).contains(&status) && !read_error {
        return Ok(Reply {
            status,
            body: vec![],
        });
    }
    let mut body = Vec::new();
    response
        .take((limit + 1) as u64)
        .read_to_end(&mut body)
        .map_err(|_| invalid("guestbook response body failed"))?;
    if body.len() > limit {
        return Err(invalid(
            "guestbook response exceeds the declared byte budget",
        ));
    }
    Ok(Reply { status, body })
}
impl Client {
    pub fn new(base: &reqwest::Url, auth: HeaderValue) -> io::Result<Self> {
        Ok(Self {
            get: client(base, "/guestbook.bento.html")?,
            put: client(base, "/guestbook-admin/seed")?,
            base: base.clone(),
            auth,
        })
    }
    pub fn get(&self) -> io::Result<Reply> {
        let url = self
            .base
            .join("guestbook.bento.html")
            .map_err(|_| invalid("invalid public guestbook route"))?;
        let response = self
            .get
            .get(url)
            .header(CACHE_CONTROL, "no-cache")
            .send()
            .map_err(|_| invalid("guestbook GET transport/redirect/timeout failed"))?;
        read(response, SHELL_LIMIT, false)
    }
    pub fn put(&self, body: String) -> io::Result<Reply> {
        if body.len() > SHELL_LIMIT {
            return Err(invalid("guestbook seed exceeds the declared byte budget"));
        }
        let url = self
            .base
            .join("guestbook-admin/seed")
            .map_err(|_| invalid("invalid guestbook seed route"))?;
        let response = self
            .put
            .put(url)
            .header(AUTHORIZATION, self.auth.clone())
            .header(CONTENT_TYPE, "text/html")
            .body(body)
            .send()
            .map_err(|_| invalid("guestbook PUT transport/redirect/timeout failed"))?;
        read(response, REPLY_LIMIT, true)
    }
}
