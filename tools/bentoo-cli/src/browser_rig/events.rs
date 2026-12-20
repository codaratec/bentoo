// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! What the application pages say, and what becomes of it: the requests they
//! wait on, the dialogs they open, the errors they throw, the sockets they
//! try to open.
use serde_json::{json, Value};

use super::{page_error, World};

impl<'a> World<'a> {
    /// Sends one message to the rig's worker through the host page.
    pub(super) fn send(&mut self, payload: Value) {
        if let Err(error) = self
            .host
            .evaluate(&format!("__rigWorker.postMessage({payload});true"))
        {
            if self.fatal.is_none() {
                self.fatal = Some(error);
            }
        }
    }

    /// Reads every application page and acts on what Chrome queued there.
    pub(super) fn pump(&mut self) {
        let mut items: Vec<Value> = vec![];
        let mut held: Vec<(usize, Value)> = vec![];
        let mut dialogs: Vec<(usize, Value)> = vec![];
        for at in 0..self.pages.len() {
            if self.pages[at].closed {
                continue;
            }
            // Read, never asked: a page waiting on its own document answers
            // no probe until one of the rig's routes lets that document go.
            let _ = self.pages[at].page.drain();
            let page = self.pages[at].id;
            let main = self.pages[at].main_frame.clone();
            for event in self.pages[at].page.take_events() {
                let params = &event["params"];
                match event["method"].as_str().unwrap_or("") {
                    "Page.frameNavigated" if params["frame"]["id"] == main.as_str() => {
                        self.pages[at].stopped = false;
                    }
                    "Page.frameStoppedLoading" | "Page.navigatedWithinDocument"
                        if params["frameId"] == main.as_str() =>
                    {
                        self.pages[at].stopped = true;
                    }
                    "Runtime.exceptionThrown" => {
                        let details = &params["exceptionDetails"];
                        let description = details["exception"]["description"]
                            .as_str()
                            .or_else(|| details["text"].as_str())
                            .unwrap_or("")
                            .to_string();
                        // The message as Playwright reports it: the class
                        // name is the error's name, not part of its message.
                        let error = page_error(details);
                        items.push(json!({
                            "kind": "event", "event": "pageerror", "page": page,
                            "message": error["message"], "stack": description, "name": error["name"],
                        }));
                    }
                    "Runtime.consoleAPICalled" => {
                        let text = params["args"]
                            .as_array()
                            .map(|args| {
                                args.iter()
                                    .map(|arg| {
                                        arg["value"]
                                            .as_str()
                                            .map(str::to_string)
                                            .or_else(|| {
                                                arg["description"].as_str().map(str::to_string)
                                            })
                                            .unwrap_or_default()
                                    })
                                    .collect::<Vec<_>>()
                                    .join(" ")
                            })
                            .unwrap_or_default();
                        let frame = &params["stackTrace"]["callFrames"][0];
                        items.push(json!({
                            "kind": "event", "event": "console", "page": page,
                            "messageType": params["type"], "text": text,
                            "location": {
                                "url": frame["url"], "lineNumber": frame["lineNumber"],
                                "columnNumber": frame["columnNumber"],
                            },
                        }));
                    }
                    "Network.requestWillBeSent" => {
                        // One the channel already reported, held or refused,
                        // is not reported twice.
                        if self.report(params["requestId"].as_str().unwrap_or("")) {
                            items.push(json!({
                                "kind": "event", "event": "request", "page": page,
                                "request": {
                                    "url": params["request"]["url"], "method": params["request"]["method"],
                                    "headers": params["request"]["headers"],
                                    "postData": params["request"]["postData"], "resourceType": params["type"],
                                },
                            }));
                        }
                    }
                    "Network.responseReceived" => items.push(json!({
                        "kind": "event", "event": "response", "page": page,
                        "response": {
                            "url": params["response"]["url"], "status": params["response"]["status"],
                            "headers": params["response"]["headers"],
                        },
                    })),
                    "Page.javascriptDialogOpening" => dialogs.push((at, params.clone())),
                    "Runtime.bindingCalled" if params["name"] == "__bentooWebSocket" => {
                        if let Ok(payload) =
                            serde_json::from_str::<Value>(params["payload"].as_str().unwrap_or(""))
                        {
                            items.push(json!({
                                "kind": "websocket", "page": page,
                                "socket": payload["socket"], "url": payload["url"], "data": payload["data"],
                                "type": if payload["kind"] == "new" { "new" } else { "message" },
                            }));
                        }
                    }
                    _ => {}
                }
            }
            for event in self.pages[at].page.take_held_requests() {
                held.push((at, event));
            }
            // A request the rule refused may never reach the network domain;
            // the rig hears of it here, once, as it does under Playwright.
            for request in self.pages[at].page.take_refused_requests() {
                if self.report(request["networkId"].as_str().unwrap_or("")) {
                    items.push(json!({
                        "kind": "event", "event": "request", "page": page,
                        "request": request,
                    }));
                }
            }
        }
        for (seen, (at, params)) in dialogs.into_iter().enumerate() {
            items.push(json!({
                "kind": "event", "event": "dialog", "page": self.pages[at].id,
                "dialog": seen as u64 + 1, "type": params["type"],
                "message": params["message"], "defaultValue": params["defaultPrompt"],
            }));
        }
        for (at, event) in held {
            self.hold_request(at, &event, &mut items);
        }
        self.deliver(items);
    }

    /// Reports a request once: false when the rig has heard of it already.
    fn report(&mut self, network: &str) -> bool {
        if network.is_empty() {
            return true;
        }
        self.reported.insert(network.to_string())
    }

    /// Keeps what the pages reported, so a `waitForEvent` that began earlier
    /// still finds it, and hands every event to the rig's listeners.
    fn deliver(&mut self, items: Vec<Value>) {
        if items.is_empty() {
            return;
        }
        self.worked = true;
        for item in &items {
            if item["kind"] == "event" {
                self.sequence += 1;
                self.seen.push((
                    self.sequence,
                    item["event"].as_str().unwrap_or("").to_string(),
                    item["page"].as_u64(),
                    item.clone(),
                ));
            }
        }
        let excess = self.seen.len().saturating_sub(1000);
        self.seen.drain(..excess);
        self.send(json!({"bentooBrowser": true, "kind": "events", "events": items}));
    }

    /// A request the page is waiting on: the rig's route answers it, or the
    /// channel's rule lets it go or fails it.
    fn hold_request(&mut self, at: usize, event: &Value, items: &mut Vec<Value>) {
        let request = &event["params"]["request"];
        let url = request["url"].as_str().unwrap_or("").to_string();
        // The id `Fetch` answers by is `requestId`; `networkId` is another
        // domain's name for the same request.
        let network = event["params"]["requestId"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let context = self.pages[at].context;
        let route = self.pages[at]
            .routes
            .iter()
            .chain(self.contexts[context].routes.iter())
            .find(|(regex, _)| regex.is_match(&url))
            .map(|(_, route)| *route);
        let Some(route) = route else {
            self.let_go(at, &network, &url);
            return;
        };
        self.held.insert(network.clone(), (at, url.clone()));
        let report = json!({
            "url": url, "method": request["method"], "headers": request["headers"],
            "resourceType": event["params"]["resourceType"], "postData": request["postData"],
        });
        // The rig hears of the request before it is asked to answer it,
        // unless the network domain has reported it already: a navigation
        // does, a request intercepted in the page does only once let go.
        if self.report(event["params"]["networkId"].as_str().unwrap_or("")) {
            items.push(json!({
                "kind": "event", "event": "request", "page": self.pages[at].id,
                "request": report,
            }));
        }
        items.push(json!({
            "kind": "route", "page": self.pages[at].id, "route": route, "network": network,
            "request": report,
        }));
    }

    /// Lets a held request go on, or fails it under the channel's rule.
    pub(super) fn let_go(&mut self, at: usize, network: &str, url: &str) {
        if self.decide(url) {
            self.continued += 1;
            let _ = self.fire(at, "Fetch.continueRequest", json!({"requestId": network}));
        } else {
            self.block(at, network, url);
        }
    }

    pub(super) fn block(&mut self, at: usize, network: &str, url: &str) {
        if self.blocked.len() < 200 {
            self.blocked.push(url.to_string());
        }
        let _ = self.fire(
            at,
            "Fetch.failRequest",
            json!({"requestId": network, "errorReason": "BlockedByClient"}),
        );
    }
}
