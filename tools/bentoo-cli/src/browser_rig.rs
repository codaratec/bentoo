// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! The reviewed browser channel. A rig admitted to the Playwright stand-in
//! runs unchanged in the sandbox worker; every browser call it makes arrives
//! here as one numbered request and is executed against a page this driver
//! owns.
//!
//! What the channel guarantees, and the controls in `tests.rs` prove:
//!
//! - **A closed list.** Only the method names in `dispatch` are executed;
//!   anything else is refused, recorded, and fails the rig.
//! - **No network.** The application pages live in a Chrome started behind a
//!   dead proxy, every request of theirs is held at the channel, and a
//!   request leaves the page only for the built shells and the pinned inputs
//!   of the rig, or for a `data:`/`about:`/`blob:` URL. A `continue` the rig
//!   asks for is honoured under the same rule.
//! - **Bounded.** Calls, bytes and time are budgeted; exceeding any of them
//!   fails the rig instead of hanging.
//! - **Audited.** Every call is counted by name, every navigation and refusal
//!   is kept, and the evidence travels with the rig's result.
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use crate::browser::{Browser, Page, Verdict};

#[path = "browser_rig/dispatch.rs"]
mod dispatch;
#[path = "browser_rig/events.rs"]
mod events;
#[path = "browser_rig/inpage.rs"]
mod inpage;
#[path = "browser_rig/input.rs"]
mod input;
#[path = "browser_rig/keys.rs"]
mod keys;
#[path = "browser_rig/locator.rs"]
mod locator;
#[cfg(test)]
#[path = "browser_rig/tests.rs"]
mod tests;

use inpage::Needs;

/// The worker side of the channel, appended to the trusted prelude.
const CHANNEL: &str = include_str!("script_tests/browser_channel.js");
/// The stand-in the rig imports through its Playwright seam.
const STAND_IN: &str = include_str!("script_tests/playwright_stand_in.js");
/// The environment key every browser rig already reads Playwright through.
const SEAM: &str = "PLAYWRIGHT_MODULE";

/// Budgets of one rig's channel traffic, enforced on the host page.
pub(crate) const MAX_CALLS: usize = 10_000;
pub(crate) const MAX_BYTES: usize = 16 * 1024 * 1024;
/// How often the driver looks at the worker and at the application pages.
const TICK: Duration = Duration::from_millis(3);
/// How long one quick look waits for Chrome's answer before the rig is
/// served in turn, and how soon the driver looks again just after it did
/// some work.
const QUICK_COMMAND: Duration = Duration::from_micros(1000);
const QUICK: Duration = Duration::from_micros(250);
/// Playwright polls a `waitForFunction` and an action on an animation frame.
pub(super) const FRAME: u64 = 16;

pub(super) fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

/// What the rig receives: a value, or the error object of a page exception,
/// a driver error or a timeout.
pub(super) type Call = Result<Value, Value>;

/// A built shell a navigation may reach, with the hash and size its evidence
/// reports. It is a build artifact, not a Git-visible input.
#[derive(Clone)]
pub(crate) struct Shell {
    pub path: PathBuf,
    pub sha256: String,
    pub bytes: u64,
}

pub(crate) fn shell(path: &Path) -> io::Result<Shell> {
    let canonical = path.canonicalize().map_err(|_| {
        invalid(format!(
            "built shell {} is missing; build it before this rig",
            path.display()
        ))
    })?;
    let bytes = std::fs::read(&canonical)?;
    Ok(Shell {
        sha256: format!("{:x}", Sha256::digest(&bytes)),
        bytes: bytes.len() as u64,
        path: canonical,
    })
}

/// One rig's reviewed browser session: where its pages live, what they may
/// read, and how long the whole rig may take.
pub(crate) struct Session<'a> {
    pub app_browser: &'a Browser,
    pub shells: Vec<Shell>,
    /// Canonical paths of the pinned inputs a page may read besides shells.
    pub files: Vec<PathBuf>,
    pub deadline: Duration,
}

/// The stand-in module as this rig's `PLAYWRIGHT_MODULE`, with its token.
/// The placeholder already sits inside a string literal, and the token is
/// checked to be 64 hex digits before any rig gets here.
pub(crate) fn stand_in(token: &str) -> String {
    STAND_IN.replace("__BENTOO_BROWSER_TOKEN__", token)
}

/// The worker-side channel bootstrap, for the trusted prelude.
pub(crate) fn channel() -> &'static str {
    CHANNEL
}

/// The environment the entry reads the stand-in through: one key, one module
/// URL the worker makes for itself and nothing outside it can name.
pub(crate) fn seam_environment(source: &str) -> String {
    format!(
        "{{\"{SEAM}\": (() => {{ const source = {}; return URL.createObjectURL(new Blob([source], {{type: 'text/javascript'}})) }})()}}",
        serde_json::to_string(source).map_err(invalid).unwrap_or_default()
    )
}

type Step<'a> = Box<dyn FnMut(&mut World<'a>) -> bool + 'a>;

/// What a page may read, as the page's own rule holds it: the rule runs
/// inside a command and cannot borrow the session.
struct Rule {
    shells: Vec<Shell>,
    files: Vec<PathBuf>,
}

pub(super) struct AppPage {
    id: u64,
    context: usize,
    page: Page,
    closed: bool,
    /// Newest first: the last route a rig registered answers first.
    routes: Vec<(Regex, u64)>,
    /// The matchers of those routes and of the context's, as they stand
    /// now: what a paused request of this page waits for the rig on. The
    /// page's own rule reads it from inside a command.
    claims: Arc<Mutex<Vec<Regex>>>,
    main_frame: String,
    stopped: bool,
    keys_down: Vec<String>,
    buttons: u8,
    /// The button of the last press not yet released: the one a move
    /// reports while it is down, as Playwright's moves do.
    pressed: Option<&'static str>,
    position: (f64, f64),
}

pub(super) struct AppContext {
    id: u64,
    closed: bool,
    init: Vec<String>,
    viewport: Option<(i64, i64)>,
    /// The language the context's pages report, as Playwright's default does.
    locale: String,
    /// Whether the context's pages take touch input.
    touch: bool,
    routes: Vec<(Regex, u64)>,
}

/// Every method the channel executes. The stand-in may send no other; a name
/// that is not here is refused before it reaches a page.
pub(super) const METHODS: &[&str] = &[
    "chromium.launch",
    "firefox.launch",
    "webkit.launch",
    "browser.newContext",
    "browser.close",
    "browser.version",
    "context.newPage",
    "context.addInitScript",
    "context.close",
    "context.route",
    "context.unroute",
    "context.setOffline",
    "context.grantPermissions",
    "context.clearCookies",
    "page.addInitScript",
    "page.close",
    "page.goto",
    "page.reload",
    "page.evaluate",
    "page.evalAll",
    "page.waitForFunction",
    "page.waitForTimeout",
    "page.waitForLoadState",
    "page.waitForURL",
    "page.waitForEvent",
    "page.url",
    "page.title",
    "page.content",
    "page.setContent",
    "page.setViewportSize",
    "page.addScriptTag",
    "page.addStyleTag",
    "page.emulateMedia",
    "page.bringToFront",
    "page.route",
    "page.unroute",
    "keyboard.press",
    "keyboard.type",
    "keyboard.insertText",
    "keyboard.down",
    "keyboard.up",
    "page.tap",
    "mouse.move",
    "mouse.click",
    "mouse.down",
    "mouse.up",
    "mouse.wheel",
    "route.continue",
    "route.abort",
    "route.fulfill",
    "dialog.accept",
    "dialog.dismiss",
    "websocket.open",
    "websocket.close",
    "websocket.send",
    "websocket.refuse",
    "locator.count",
    "locator.read",
    "locator.evaluate",
    "locator.waitFor",
    "locator.click",
    "locator.hover",
    "locator.fill",
    "locator.press",
    "locator.type",
    "locator.selectOption",
    "locator.setChecked",
    "locator.focus",
    "locator.dispatchEvent",
    "locator.scrollIntoViewIfNeeded",
];

pub(super) enum Measure {
    Strict(u64),
    Absent,
    Hidden,
    Disabled,
    Readonly,
    Covered,
    Ready {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
}

/// Everything one rig did through the channel, and everything it owns.
pub(crate) struct World<'a> {
    host: &'a mut Page,
    session: &'a Session<'a>,
    pages: Vec<AppPage>,
    contexts: Vec<AppContext>,
    pending: Vec<Option<Step<'a>>>,
    /// A held request: network id → the page it waits in and its URL.
    held: HashMap<String, (usize, String)>,
    /// Held requests whose page closed before the rig answered them.
    closed_held: std::collections::HashSet<String>,
    /// The requests the rig has heard of, by the id the network domain
    /// names them by. A request the channel reports first (held, or refused
    /// by its rule) is marked so the network domain's later word on the same
    /// one is not a second report.
    reported: std::collections::HashSet<String>,
    /// The events the pages reported, oldest first: `(sequence, event, page,
    /// item)`. A `waitForEvent` reads it from the sequence it began at.
    seen: Vec<(u64, String, Option<u64>, Value)>,
    sequence: u64,
    /// Whether this turn of the driver found anything to do.
    worked: bool,
    /// Whether the worker has reported, as the last look at the host found it.
    done: bool,
    /// The host expression that says the worker has reported.
    report: String,
    /// What the waiting action asked about last found wanting, for the call
    /// log of a wait that runs out of time.
    still: Option<String>,
    version: String,
    fatal: Option<io::Error>,
    calls: BTreeMap<String, usize>,
    launched: Vec<Value>,
    navigations: Vec<Value>,
    refused: Vec<String>,
    continued: usize,
    blocked: Vec<String>,
    /// When the rig's reviewed time is over; a command that waits on a page
    /// waits no longer.
    deadline: Instant,
}

pub(super) fn page_error(details: &Value) -> Value {
    let description = details["exception"]["description"]
        .as_str()
        .or_else(|| details["text"].as_str())
        .unwrap_or("evaluation failed");
    let name = details["exception"]["className"]
        .as_str()
        .unwrap_or("Error");
    let first = description.lines().next().unwrap_or(description);
    json!({
        "name": name,
        "message": first.strip_prefix(&format!("{name}: ")).unwrap_or(first),
        "stack": description,
    })
}

pub(super) fn driver_error(error: &io::Error) -> Value {
    json!({"name": "Error", "message": error.to_string()})
}

pub(super) fn strict_error(label: &str, count: u64) -> Value {
    json!({
        "name": "Error",
        "message": format!("strict mode violation: {label} resolved to {count} elements"),
    })
}

pub(super) fn timeout(params: &Value) -> u64 {
    params["timeout"].as_u64().unwrap_or(30_000)
}

pub(super) fn id_of(params: &Value, key: &str) -> io::Result<u64> {
    params[key]
        .as_u64()
        .ok_or_else(|| invalid(format!("browser channel: request without {key}")))
}

pub(super) fn text_of<'a>(params: &'a Value, key: &str) -> io::Result<&'a str> {
    params[key]
        .as_str()
        .ok_or_else(|| invalid(format!("browser channel: request without {key}")))
}

/// Compiles a matcher the stand-in writes. A JavaScript regular expression is
/// read after its escaped slashes, which Rust's syntax has no spelling for.
pub(super) fn compile(regex: &str, flags: &str) -> io::Result<Regex> {
    let mut source = String::new();
    let mut characters = regex.chars().peekable();
    while let Some(at) = characters.next() {
        if at == '\\' && characters.peek() == Some(&'/') {
            characters.next();
            source.push('/');
        } else {
            source.push(at);
        }
    }
    let prefix: String = ['i', 's', 'm', 'x']
        .into_iter()
        .filter(|flag| flags.contains(*flag))
        .collect();
    let pattern = if prefix.is_empty() {
        source
    } else {
        format!("(?{prefix}){source}")
    };
    Regex::new(&pattern)
        .map_err(|_| invalid("browser channel: a route matcher the driver cannot evaluate"))
}

/// The one thing a page may become: the rig's shells and inputs, or a URL
/// that reads nothing from a disk or a network.
pub(super) fn allowed(shells: &[Shell], files: &[PathBuf], url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    match parsed.scheme() {
        "data" | "about" | "blob" => true,
        "file" => parsed.to_file_path().is_ok_and(|path| {
            path.canonicalize().is_ok_and(|canonical| {
                shells.iter().any(|shell| shell.path == canonical) || files.contains(&canonical)
            })
        }),
        _ => false,
    }
}

/// Drives the rig's pages until the worker reports, and returns what it did.
pub(crate) fn serve<'a>(
    host: &'a mut Page,
    session: &'a Session<'a>,
    condition: &str,
) -> io::Result<World<'a>> {
    let mut world = World {
        host,
        session,
        pages: vec![],
        contexts: vec![],
        pending: vec![],
        held: HashMap::new(),
        closed_held: std::collections::HashSet::new(),
        reported: std::collections::HashSet::new(),
        seen: vec![],
        sequence: 0,
        worked: false,
        done: false,
        report: condition.to_string(),
        still: None,
        version: String::new(),
        fatal: None,
        calls: BTreeMap::new(),
        launched: vec![],
        navigations: vec![],
        refused: vec![],
        continued: 0,
        blocked: vec![],
        deadline: Instant::now() + session.deadline,
    };
    // A busy rig is served as fast as it asks, and for a moment after: the
    // call that follows a reply is usually a moment behind it. An idle rig is
    // left alone.
    let mut keen = 0u8;
    loop {
        world.turn()?;
        if world.done {
            return Ok(world);
        }
        if Instant::now() >= world.deadline {
            return Err(invalid(
                "browser rig exceeded its reviewed deadline without a report",
            ));
        }
        if world.worked {
            keen = 16;
        } else if keen > 0 {
            keen -= 1;
            thread::sleep(QUICK);
        } else {
            thread::sleep(TICK);
        }
    }
}

impl World<'_> {
    /// The evidence of one run: what was called, opened, refused and blocked,
    /// and the shells as they were built when the run opened them.
    pub(crate) fn evidence(&self) -> Value {
        let calls: usize = self.calls.values().sum();
        // What the pages' own rule let go or refused inside a command
        // counts with what the driver let go or refused between them.
        let mut continued = self.continued;
        let mut blocked = self.blocked.clone();
        for page in &self.pages {
            let (released, denied) = page.page.answered();
            continued += released as usize;
            for url in denied {
                if blocked.len() < 200 && !blocked.contains(url) {
                    blocked.push(url.clone());
                }
            }
        }
        let shells: Vec<Value> = self
            .session
            .shells
            .iter()
            .map(|shell| {
                json!({
                    "path": shell.path.to_string_lossy(),
                    "sha256": shell.sha256,
                    "bytes": shell.bytes,
                })
            })
            .collect();
        json!({
            "calls": calls,
            "byMethod": self.calls,
            "launched": self.launched,
            "shells": shells,
            "navigations": self.navigations,
            "refused": self.refused,
            "requestsContinued": continued,
            "requestsBlocked": blocked,
        })
    }

    /// The channel's own verdict on a run, beside the worker's.
    pub(crate) fn validate(evidence: &Value) -> io::Result<()> {
        let refused = evidence["refused"]
            .as_array()
            .ok_or_else(|| invalid("browser channel evidence is missing its refusals"))?;
        if let Some(first) = refused.first() {
            return Err(invalid(format!(
                "browser channel refused a call: {}",
                first.as_str().unwrap_or(&first.to_string())
            )));
        }
        if evidence["launched"]
            .as_array()
            .is_none_or(|launched| launched.is_empty())
        {
            return Err(invalid(
                "browser rig never launched a browser through the channel",
            ));
        }
        Ok(())
    }
}

impl<'a> World<'a> {
    /// One look at everything: what the rig asked for, what its waits have
    /// become, and what the pages said.
    fn turn(&mut self) -> io::Result<()> {
        self.worked = false;
        self.take_requests()?;
        self.step();
        self.pump();
        match self.fatal.take() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn take_requests(&mut self) -> io::Result<()> {
        // One look answers both questions: what the rig asked for since, and
        // whether the worker has reported.
        let taken = self.host.evaluate(&format!(
            "(() => {{ const batch = __rigBrowserRequests; const text = batch.length ? JSON.stringify(batch) : '[]'; batch.length = 0; return JSON.stringify([text, !!({})]) }})()",
            self.report
        ))?;
        let Some(taken) = taken.as_str() else {
            return Ok(());
        };
        let taken: Value = serde_json::from_str(taken).map_err(invalid)?;
        self.done = taken[1].as_bool().unwrap_or(false);
        let Some(batch) = taken[0].as_str() else {
            return Ok(());
        };
        let requests: Vec<Value> = serde_json::from_str(batch).map_err(invalid)?;
        self.worked |= !requests.is_empty();
        for request in requests {
            self.handle(request);
        }
        Ok(())
    }

    fn step(&mut self) {
        let mut finished = vec![];
        let mut pending = std::mem::take(&mut self.pending);
        for (at, step) in pending.iter_mut().enumerate() {
            if let Some(step) = step.as_mut() {
                if step(self) {
                    finished.push(at);
                }
            }
        }
        // A turn nested inside a step may have queued more waits.
        let nested = std::mem::take(&mut self.pending);
        self.pending = pending;
        self.pending.extend(nested);
        self.worked |= !finished.is_empty();
        for at in finished.into_iter().rev() {
            self.pending.swap_remove(at);
        }
    }

    pub(super) fn finish(&mut self, id: u64, result: Call) {
        let payload = match result {
            Ok(value) => {
                json!({"bentooBrowser": true, "kind": "reply", "id": id, "value": {"v": value}})
            }
            Err(error) => {
                json!({"bentooBrowser": true, "kind": "reply", "id": id, "error": error})
            }
        };
        self.send(payload);
    }

    pub(super) fn reject(&mut self, id: u64, message: impl std::fmt::Display) {
        self.finish(
            id,
            Err(json!({"name": "Error", "message": message.to_string()})),
        );
    }

    pub(super) fn decide(&self, url: &str) -> bool {
        allowed(&self.session.shells, &self.session.files, url)
    }

    pub(super) fn at(&self, id: u64) -> io::Result<usize> {
        self.pages
            .iter()
            .position(|page| page.id == id && !page.closed)
            .ok_or_else(|| invalid("Target page, context or browser has been closed"))
    }

    pub(super) fn context_at(&self, id: u64) -> io::Result<usize> {
        self.contexts
            .iter()
            .position(|context| context.id == id && !context.closed)
            .ok_or_else(|| invalid("Target page, context or browser has been closed"))
    }

    /// Runs a command on a page and, while Chrome takes to answer, keeps
    /// serving the rig. A page can be waiting on a request only one of the
    /// rig's routes answers, and that route cannot answer a driver that is
    /// blocked here. The wait ends at the rig's deadline, or at the timeout
    /// of the call that asked when that call has one.
    pub(super) fn command(&mut self, at: usize, method: &str, params: Value) -> io::Result<Value> {
        self.command_by(at, method, params, None)
    }

    pub(super) fn command_by(
        &mut self,
        at: usize,
        method: &str,
        params: Value,
        limit: Option<Instant>,
    ) -> io::Result<Value> {
        let id = self.pages[at].page.send(method, params)?;
        let until = limit.unwrap_or(self.deadline);
        // Chrome answers a quick command in a millisecond or two, and a rig
        // that makes a thousand calls must not pay a thousand sleeps: a
        // sleep is half a millisecond here at least. The first few
        // milliseconds are spent looking, the rig served between looks; a
        // command that takes longer is served at the calm pace, as a command
        // held by one of the rig's routes must be.
        let mut keen = 3u8;
        loop {
            if let Some(result) = self.pages[at].page.arrived(id)? {
                return result;
            }
            if Instant::now() >= until {
                return Err(self.pages[at].page.give_up(id));
            }
            if keen > 0 {
                keen -= 1;
                let soon = Instant::now() + QUICK_COMMAND;
                while Instant::now() < soon {
                    if let Some(result) = self.pages[at].page.arrived(id)? {
                        return result;
                    }
                    thread::yield_now();
                }
            }
            self.turn()?;
            if keen == 0 {
                thread::sleep(TICK);
            }
        }
    }

    /// A command whose reply nobody needs and that must not wait: a page
    /// holding its navigation open answers nothing. It does not serve the
    /// rig in turn either, or a page feeding requests would nest the driver
    /// inside itself.
    pub(super) fn fire(&mut self, at: usize, method: &str, params: Value) -> io::Result<()> {
        self.pages[at].page.post(method, params)
    }

    /// Rebuilds what a page's paused requests wait for the rig on.
    fn claim(&mut self, at: usize) {
        let context = self.pages[at].context;
        let regexes: Vec<Regex> = self.pages[at]
            .routes
            .iter()
            .chain(self.contexts[context].routes.iter())
            .map(|(regex, _)| regex.clone())
            .collect();
        *self.pages[at]
            .claims
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = regexes;
    }

    /// Evaluates a channel script, which returns a JSON string.
    pub(super) fn eval(&mut self, at: usize, expression: &str) -> Call {
        let result = self.command(
            at,
            "Runtime.evaluate",
            json!({"expression": expression, "returnByValue": true, "awaitPromise": true}),
        );
        match result {
            Err(error) => Err(driver_error(&error)),
            Ok(result) => {
                if let Some(details) = result.get("exceptionDetails") {
                    return Err(page_error(details));
                }
                let Some(text) = result["result"]["value"].as_str() else {
                    return Err(
                        json!({"name": "Error", "message": "browser channel: the page script returned no JSON"}),
                    );
                };
                match serde_json::from_str::<Value>(text) {
                    Ok(value) => Ok(value),
                    Err(error) => Err(
                        json!({"name": "Error", "message": format!("browser channel: the page script returned invalid JSON: {error}")}),
                    ),
                }
            }
        }
    }

    /// Evaluates a plain expression the driver wrote itself.
    pub(super) fn value_of(&mut self, at: usize, expression: &str) -> Call {
        let expression = format!(
            "(() => {{ const P = globalThis.__bentooPW; return P.json({expression}); }})()"
        );
        self.eval(at, &expression).map(|value| value["v"].clone())
    }

    /// Runs a call that waits: `check` answers when it has a result, or
    /// `None` to be asked again. A deadline of zero waits for the rig.
    pub(super) fn poll(
        &mut self,
        id: u64,
        label: &str,
        timeout: u64,
        interval: u64,
        mut check: impl FnMut(&mut World<'a>) -> Option<Call> + 'a,
    ) {
        let deadline = (timeout > 0).then(|| Instant::now() + Duration::from_millis(timeout));
        let mut next = Instant::now();
        let message = format!("{label}: Timeout {timeout}ms exceeded.");
        let waiting = format!("{message}\nCall log:\n  - waiting for {label}");
        let step: Step<'a> = Box::new(move |world: &mut World<'a>| {
            if Instant::now() < next {
                return false;
            }
            next = Instant::now() + Duration::from_millis(interval);
            if let Some(result) = check(world) {
                world.finish(id, result);
                return true;
            }
            if deadline.is_some_and(|at| Instant::now() >= at) {
                // It ends the way Playwright's own does, saying what it
                // waited for and what was still wanted.
                let mut log = waiting.clone();
                if let Some(still) = &world.still {
                    log.push_str("\n  - ");
                    log.push_str(still);
                }
                world.finish(id, Err(json!({"name": "TimeoutError", "message": log})));
                return true;
            }
            false
        });
        self.pending.push(Some(step));
    }

    pub(super) fn sleep(&mut self, id: u64, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms.min(3_600_000));
        self.poll(id, "page.waitForTimeout", 0, 1, move |_| {
            (Instant::now() >= until).then_some(Ok(Value::Null))
        });
    }

    /// Waits until the page's main frame reports the end of its navigation.
    pub(super) fn load(
        &mut self,
        id: u64,
        at: usize,
        label: &'static str,
        timeout: u64,
        reply: Value,
    ) {
        self.poll(id, label, timeout, FRAME, move |world| {
            world.pages[at].stopped.then(|| Ok(reply.clone()))
        });
    }

    /// Opens a page the channel owns, armed with the scripts and the request
    /// hold that keep it inside the channel.
    pub(super) fn open_page(&mut self, context_at: usize) -> io::Result<u64> {
        let mut page = self.session.app_browser.page()?;
        page.nonblocking()?;
        page.command("Page.enable", json!({}))?;
        page.command("Runtime.enable", json!({}))?;
        page.command("Network.enable", json!({}))?;
        page.keep_events(&[
            "Page.frameNavigated",
            "Page.frameStoppedLoading",
            "Page.navigatedWithinDocument",
            "Runtime.consoleAPICalled",
            "Network.responseReceived",
        ]);
        page.hold_requests();
        page.command(
            "Fetch.enable",
            json!({"patterns": [{"urlPattern": "*", "requestStage": "Request"}]}),
        )?;
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source": inpage::NAMESPACE}),
        )?;
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source": inpage::SOCKET}),
        )?;
        page.command("Runtime.addBinding", json!({"name": "__bentooWebSocket"}))?;
        // An init script reaches the documents a page opens later, not the
        // blank one it starts with; an evaluate before the first navigation,
        // and a `setContent`, need them in that document too.
        page.evaluate(inpage::NAMESPACE)?;
        page.evaluate(inpage::SOCKET)?;
        let version = page.command("Browser.getVersion", json!({}))?;
        let frame_tree = page.command("Page.getFrameTree", json!({}))?;
        let main_frame = frame_tree["frameTree"]["frame"]["id"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let viewport = self.contexts[context_at].viewport;
        if let Some((width, height)) = viewport {
            page.command(
                "Emulation.setDeviceMetricsOverride",
                json!({"width": width, "height": height, "deviceScaleFactor": 1, "mobile": false}),
            )?;
        }
        // Playwright's own page defaults: a page believes it is focused
        // whether or not its window is, and reports the context's language.
        page.command(
            "Emulation.setFocusEmulationEnabled",
            json!({"enabled": true}),
        )?;
        let locale = self.contexts[context_at].locale.clone();
        page.command("Emulation.setLocaleOverride", json!({"locale": locale}))?;
        // `navigator.language` is the first accepted language, not the
        // locale: the override moves `Intl`, the accepted languages are what
        // a page reads. The user agent is passed back unchanged.
        let agent = page.evaluate("navigator.userAgent")?;
        let agent = agent.as_str().unwrap_or("").to_string();
        let base = locale.split('-').next().unwrap_or("en").to_string();
        page.command(
            "Emulation.setUserAgentOverride",
            json!({"userAgent": agent, "acceptLanguage": format!("{locale},{base}")}),
        )?;
        if self.contexts[context_at].touch {
            page.command(
                "Emulation.setTouchEmulationEnabled",
                json!({"enabled": true, "maxTouchPoints": 1}),
            )?;
        }
        for source in self.contexts[context_at].init.clone() {
            page.command(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({"source": source}),
            )?;
        }
        let id = self.pages.len() as u64 + 1;
        self.version = version["product"].as_str().unwrap_or("").to_string();
        // A request Chrome pauses is ruled on where Chrome reports it, inside
        // the command that may be waiting on it: a route of the rig's holds
        // it for the rig, the URL rule lets it go or fails it.
        let rule = Rule {
            shells: self.session.shells.clone(),
            files: self.session.files.clone(),
        };
        let regexes: Vec<Regex> = self.contexts[context_at]
            .routes
            .iter()
            .map(|(regex, _)| regex.clone())
            .collect();
        let claims = Arc::new(Mutex::new(regexes));
        let shared = Arc::clone(&claims);
        page.route_with(move |url| {
            let held = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .iter()
                .any(|regex| regex.is_match(url));
            if held {
                Verdict::Hold
            } else if allowed(&rule.shells, &rule.files, url) {
                Verdict::Continue
            } else {
                Verdict::Fail
            }
        });
        self.pages.push(AppPage {
            id,
            context: context_at,
            page,
            claims,
            closed: false,
            routes: vec![],
            main_frame,
            stopped: false,
            keys_down: vec![],
            buttons: 0,
            pressed: None,
            position: (0.0, 0.0),
        });
        Ok(id)
    }

    pub(super) fn close_page(&mut self, at: usize) {
        if self.pages[at].closed {
            return;
        }
        let _ = self.pages[at].page.post("Page.close", json!({}));
        self.pages[at].closed = true;
        let closed = self
            .held
            .extract_if(|_, (page, _)| *page == at)
            .map(|(network, _)| network);
        self.closed_held.extend(closed);
    }
}
