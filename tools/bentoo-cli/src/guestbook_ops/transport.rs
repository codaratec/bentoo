// SPDX-License-Identifier: MIT
use super::*;
use reqwest::{
    blocking,
    header::{HeaderValue, AUTHORIZATION},
    redirect,
};
use std::{io::Read, time::Duration};
pub(super) struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}
pub(super) struct Client {
    client: blocking::Client,
    base: reqwest::Url,
    auth: HeaderValue,
}
impl Client {
    pub fn new(base: &reqwest::Url, auth: HeaderValue) -> io::Result<Self> {
        let origin = base.origin();
        let client = blocking::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .redirect(redirect::Policy::custom(move |attempt| {
                let path = attempt.url().path();
                let archive_route = path
                    .strip_prefix("/guestbook-admin/")
                    .is_some_and(|action| super::store::local_name(action).is_ok());
                if attempt.previous().len() > 20 {
                    attempt.error("guestbook redirect limit exceeded")
                } else if attempt.url().origin() != origin {
                    attempt.error("cross-origin guestbook redirect refused")
                } else if attempt.url().query().is_some()
                    || !(path == "/guestbook-admin/status" || archive_route)
                {
                    attempt.error(
                        "redirect outside the reviewed guestbook status/archive routes refused",
                    )
                } else {
                    attempt.follow()
                }
            }))
            .build()
            .map_err(|_| invalid("could not construct bounded guestbook HTTP client"))?;
        Ok(Self {
            client,
            base: base.clone(),
            auth,
        })
    }
    pub fn get(&self, action: &str, limit: usize, read_errors: bool) -> io::Result<Reply> {
        let url = self
            .base
            .join(&format!("guestbook-admin/{action}"))
            .map_err(|_| invalid("invalid guestbook admin route"))?;
        let response = self
            .client
            .get(url)
            .header(AUTHORIZATION, self.auth.clone())
            .send()
            .map_err(|e| {
                invalid(if e.is_timeout() {
                    "guestbook HTTP request timed out"
                } else {
                    "guestbook HTTP transport/redirect failed"
                })
            })?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) && !read_errors {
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
                "guestbook response body exceeds the declared byte limit",
            ));
        }
        Ok(Reply { status, body })
    }
}
