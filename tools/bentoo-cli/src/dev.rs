// SPDX-License-Identifier: MIT
//! Native application development: verified builds, bounded watching and explicit refresh.
mod build;
mod http;
mod options;
#[cfg(test)]
mod tests;
mod watch;

use serde::Serialize;
use std::{
    io::{self, Write},
    path::Path,
    sync::{atomic::AtomicBool, Arc, Mutex},
};

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    crate::build_receipt::hash(bytes.as_ref())
}
fn bounded(text: &str) -> String {
    let mut end = text.len().min(16 * 1024);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut result = text[..end].to_owned();
    if end < text.len() {
        result.push_str("\n[diagnostic truncated]");
    }
    result
}

#[derive(Clone, Serialize)]
struct Status {
    app: String,
    generation: u64,
    attempt: u64,
    building: bool,
    ready: bool,
    html_sha256: Option<String>,
    error: Option<String>,
    refresh: &'static str,
}
struct State {
    status: Status,
    html: Option<Arc<String>>,
}
type Shared = Arc<Mutex<State>>;
impl State {
    fn new(app: &str) -> Self {
        Self {
            status: Status {
                app: app.into(),
                generation: 0,
                attempt: 0,
                building: false,
                ready: false,
                html_sha256: None,
                error: None,
                refresh: "explicit-full-page-refresh",
            },
            html: None,
        }
    }
    fn begin(&mut self) {
        self.status.attempt = self.status.attempt.saturating_add(1);
        self.status.building = true;
        self.status.error = None;
    }
    fn failed(&mut self, message: &str) {
        self.status.building = false;
        self.status.error = Some(bounded(message));
    }
    fn publish(&mut self, html: String) -> io::Result<()> {
        let digest = hash(&html);
        if self.status.html_sha256.as_ref() != Some(&digest) {
            self.status.generation = self
                .status
                .generation
                .checked_add(1)
                .ok_or_else(|| invalid("development generation overflow"))?;
        }
        self.html = Some(Arc::new(html));
        self.status.html_sha256 = Some(digest);
        self.status.ready = true;
        self.status.building = false;
        self.status.error = None;
        Ok(())
    }
}

/// Run only the fixed native selected-app build. No shell, Node fallback or
/// application source/configuration evaluator is introduced here.
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    let options = options::Options::parse(args, default_root)?;
    let builder = build::Builder::new(&options.root)?;
    let state = Arc::new(Mutex::new(State::new(&options.app)));
    let cancellation = Arc::new(AtomicBool::new(false));
    let _guard = crate::cancel::install(Arc::clone(&cancellation))?;
    let server = http::Server::start(&options, Arc::clone(&state), Arc::clone(&cancellation))?;
    println!(
        "bentoo/{} native development: http://{}/",
        options.app, server.address
    );
    println!("Watching source content. New builds require an explicit full-page refresh; the loaded document is preserved. No Vite CSS HMR.");
    io::stdout().flush()?;
    let result = watch::run(&options, &builder, &state, &cancellation);
    let stopped = server.stop();
    result.and(stopped)
}
