// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! The closed list: every method the channel executes, and nothing else. A
//! name that is not here is refused, recorded as a refusal, and fails the
//! rig. What an action on an element does is in `locator`; what the pages
//! report is in `events`.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    io,
    time::{Duration, Instant},
};

use super::{
    compile, id_of, inpage, invalid, keys, text_of, timeout, AppContext, World, FRAME, METHODS,
};

/// The argument a rig passed its page function, when it passed one.
pub(super) fn argument(params: &Value) -> Option<&Value> {
    (params["hasArg"] == true).then(|| &params["arg"])
}

/// The statuses Chrome accepts for a route the rig aborts, by the code
/// Playwright spells them.
fn reason(code: &str) -> &'static str {
    match code {
        "aborted" => "Aborted",
        "timedout" => "TimedOut",
        "accessdenied" => "AccessDenied",
        "connectionaborted" => "ConnectionAborted",
        "connectionclosed" => "ConnectionClosed",
        "connectionreset" => "ConnectionReset",
        "connectionrefused" => "ConnectionRefused",
        "namenotresolved" => "NameNotResolved",
        "internetdisconnected" => "InternetDisconnected",
        "addressunreachable" => "AddressUnreachable",
        "blockedbyclient" => "BlockedByClient",
        _ => "Failed",
    }
}

/// A permission as Chrome names it, by the name Playwright spells it.
fn permission(name: &str) -> String {
    match name {
        "clipboard-read" => "clipboardReadWrite",
        "clipboard-write" => "clipboardSanitizedWrite",
        "camera" => "videoCapture",
        "microphone" => "audioCapture",
        "background-sync" => "backgroundSync",
        "persistent-storage" => "durableStorage",
        other => other,
    }
    .to_string()
}

fn button_bit(button: &str) -> u8 {
    match button {
        "right" => 2,
        "middle" => 4,
        _ => 1,
    }
}

impl<'a> World<'a> {
    pub(super) fn handle(&mut self, request: Value) {
        let (Some(id), Some(method)) = (request["id"].as_u64(), request["method"].as_str()) else {
            return;
        };
        let params = request["params"].clone();
        *self.calls.entry(method.to_string()).or_default() += 1;
        if let Err(error) = self.dispatch(id, method, &params) {
            self.reject(id, error);
        }
    }

    fn dispatch(&mut self, id: u64, method: &str, params: &Value) -> io::Result<()> {
        // The closed list: a name it does not have never reaches a page.
        if !METHODS.contains(&method) {
            self.refused.push(method.to_string());
            return Err(invalid(format!(
                "bentoo Playwright stand-in does not support {method}"
            )));
        }
        match method {
            "chromium.launch" => {
                self.launched.push(params["options"].clone());
                self.finish(id, Ok(json!({"browser": 0})));
                Ok(())
            }
            "firefox.launch" | "webkit.launch" => {
                Err(invalid("the browser channel drives Chrome only"))
            }
            "browser.newContext" => {
                let next = self.contexts.len() as u64 + 1;
                let viewport = params["viewport"]
                    .as_object()
                    .and_then(|size| Some((size["width"].as_i64()?, size["height"].as_i64()?)));
                self.contexts.push(AppContext {
                    id: next,
                    closed: false,
                    init: vec![],
                    touch: params["hasTouch"] == true,
                    viewport,
                    locale: params["locale"].as_str().unwrap_or("en-US").to_string(),
                    routes: vec![],
                });
                self.finish(id, Ok(json!({"context": next})));
                Ok(())
            }
            "browser.close" => {
                for at in 0..self.pages.len() {
                    self.close_page(at);
                }
                for context in &mut self.contexts {
                    context.closed = true;
                }
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "browser.version" => {
                let version = self.version.clone();
                self.finish(id, Ok(json!(version)));
                Ok(())
            }
            "context.newPage" => {
                let context = self.context_at(id_of(params, "context")?)?;
                let page = self.open_page(context)?;
                self.finish(id, Ok(json!({"page": page})));
                Ok(())
            }
            "context.addInitScript" => {
                let context = self.context_at(id_of(params, "context")?)?;
                let source = text_of(params, "source")?.to_string();
                self.contexts[context].init.push(source.clone());
                let open = self.pages_of(context);
                for at in open {
                    self.command(
                        at,
                        "Page.addScriptToEvaluateOnNewDocument",
                        json!({"source": source}),
                    )?;
                }
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "context.close" => {
                let context = self.context_at(id_of(params, "context")?)?;
                for at in self.pages_of(context) {
                    self.close_page(at);
                }
                self.contexts[context].closed = true;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "context.route" | "page.route" => {
                let regex = compile(
                    text_of(params, "regex")?,
                    params["flags"].as_str().unwrap_or(""),
                )?;
                let route = id_of(params, "route")?;
                if method == "page.route" {
                    let at = self.at(id_of(params, "page")?)?;
                    self.pages[at].routes.insert(0, (regex, route));
                    self.claim(at);
                } else {
                    let context = self.context_at(id_of(params, "context")?)?;
                    self.contexts[context].routes.insert(0, (regex, route));
                    for at in self.pages_of(context) {
                        self.claim(at);
                    }
                }
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "context.unroute" | "page.unroute" => {
                let route = id_of(params, "route")?;
                if method == "page.unroute" {
                    let at = self.at(id_of(params, "page")?)?;
                    self.pages[at].routes.retain(|(_, known)| *known != route);
                    self.claim(at);
                } else {
                    let context = self.context_at(id_of(params, "context")?)?;
                    self.contexts[context]
                        .routes
                        .retain(|(_, known)| *known != route);
                    for at in self.pages_of(context) {
                        self.claim(at);
                    }
                }
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "context.setOffline" => {
                let context = self.context_at(id_of(params, "context")?)?;
                let offline = params["offline"].as_bool().unwrap_or(false);
                for at in self.pages_of(context) {
                    self.command(
                        at,
                        "Network.emulateNetworkConditions",
                        json!({"offline": offline, "latency": 0, "downloadThroughput": -1, "uploadThroughput": -1}),
                    )?;
                }
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "context.grantPermissions" => {
                let permissions: Vec<String> = params["permissions"]
                    .as_array()
                    .map(|list| {
                        list.iter()
                            .filter_map(Value::as_str)
                            .map(permission)
                            .collect()
                    })
                    .unwrap_or_default();
                self.command(
                    self.first_open_page()?,
                    "Browser.grantPermissions",
                    json!({"permissions": permissions}),
                )?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "context.clearCookies" => {
                self.command(
                    self.first_open_page()?,
                    "Network.clearBrowserCookies",
                    json!({}),
                )?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "page.addInitScript" => {
                let at = self.at(id_of(params, "page")?)?;
                let source = text_of(params, "source")?;
                self.command(
                    at,
                    "Page.addScriptToEvaluateOnNewDocument",
                    json!({"source": source}),
                )?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "page.close" => {
                let at = self.at(id_of(params, "page")?)?;
                self.close_page(at);
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "page.goto" => self.goto(id, params, false),
            "page.reload" => self.goto(id, params, true),
            "page.evaluate" => {
                let at = self.at(id_of(params, "page")?)?;
                let expression =
                    inpage::call_function(text_of(params, "source")?, argument(params));
                let result = self.eval(at, &expression).map(|value| value["v"].clone());
                self.finish(id, result);
                Ok(())
            }
            "page.evalAll" => {
                let at = self.at(id_of(params, "page")?)?;
                let expression = inpage::call_on_elements(
                    &params["program"],
                    params["all"].as_bool().unwrap_or(false),
                    text_of(params, "source")?,
                    argument(params),
                );
                let result = self.eval(at, &expression).map(|value| value["v"].clone());
                self.finish(id, result);
                Ok(())
            }
            "page.waitForFunction" => {
                let at = self.at(id_of(params, "page")?)?;
                let interval = params["interval"].as_u64().unwrap_or(FRAME).max(1);
                let expression = inpage::predicate(text_of(params, "source")?, argument(params));
                self.poll(
                    id,
                    "page.waitForFunction",
                    timeout(params),
                    interval,
                    move |world| match world.eval(at, &expression) {
                        Err(error) => Some(Err(error)),
                        Ok(value) if value.get("error").is_some() => Some(Err(json!({
                            "name": "Error", "message": value["error"],
                        }))),
                        Ok(value) if value["v"]["truthy"] == true => {
                            Some(Ok(value["v"]["value"].clone()))
                        }
                        Ok(_) => None,
                    },
                );
                Ok(())
            }
            "page.waitForTimeout" => {
                self.at(id_of(params, "page")?)?;
                self.sleep(id, params["ms"].as_u64().unwrap_or(0));
                Ok(())
            }
            "page.waitForLoadState" => {
                let at = self.at(id_of(params, "page")?)?;
                let state = params["state"].as_str().unwrap_or("load");
                if state == "commit" {
                    self.finish(id, Ok(Value::Null));
                    return Ok(());
                }
                let expression = if state == "domcontentloaded" {
                    "document.readyState !== 'loading'"
                } else {
                    "document.readyState === 'complete'"
                };
                self.poll(
                    id,
                    "page.waitForLoadState",
                    timeout(params),
                    FRAME,
                    move |world| match world.value_of(at, expression) {
                        Err(error) => Some(Err(error)),
                        Ok(value) => (value == true).then(|| Ok(Value::Null)),
                    },
                );
                Ok(())
            }
            "page.waitForURL" => {
                let at = self.at(id_of(params, "page")?)?;
                let regex = compile(
                    text_of(params, "regex")?,
                    params["flags"].as_str().unwrap_or(""),
                )?;
                self.poll(
                    id,
                    "page.waitForURL",
                    timeout(params),
                    FRAME,
                    move |world| match world.value_of(at, "location.href") {
                        Err(error) => Some(Err(error)),
                        Ok(Value::String(url)) if regex.is_match(&url) => Some(Ok(Value::Null)),
                        Ok(_) => None,
                    },
                );
                Ok(())
            }
            "page.waitForEvent" => {
                let page = id_of(params, "page")?;
                self.at(page)?;
                let event = text_of(params, "event")?.to_string();
                let after = self.sequence;
                self.poll(id, "page.waitForEvent", timeout(params), 4, move |world| {
                    world
                        .seen
                        .iter()
                        .find(|(sequence, watched, owner, _)| {
                            *sequence > after && *watched == event && *owner == Some(page)
                        })
                        .map(|(_, _, _, item)| Ok(item.clone()))
                });
                Ok(())
            }
            "page.url" | "page.title" | "page.content" => {
                let at = self.at(id_of(params, "page")?)?;
                let expression = match method {
                    "page.url" => "location.href",
                    "page.title" => "document.title",
                    _ => "document.documentElement.outerHTML",
                };
                let result = self.value_of(at, expression);
                self.finish(id, result);
                Ok(())
            }
            "page.setContent" => {
                let at = self.at(id_of(params, "page")?)?;
                let frame = self.pages[at].main_frame.clone();
                let html = text_of(params, "html")?;
                self.command(
                    at,
                    "Page.setDocumentContent",
                    json!({"frameId": frame, "html": html}),
                )?;
                self.poll(
                    id,
                    "page.setContent",
                    timeout(params),
                    FRAME,
                    move |world| match world.value_of(at, "document.readyState === 'complete'") {
                        Err(error) => Some(Err(error)),
                        Ok(value) => (value == true).then(|| Ok(Value::Null)),
                    },
                );
                Ok(())
            }
            "page.setViewportSize" => {
                let at = self.at(id_of(params, "page")?)?;
                let (width, height) = (params["width"].as_i64(), params["height"].as_i64());
                (width.is_some() && height.is_some())
                    .then_some(())
                    .ok_or_else(|| invalid("page.setViewportSize without a width and height"))?;
                self.command(
                    at,
                    "Emulation.setDeviceMetricsOverride",
                    json!({"width": width, "height": height, "deviceScaleFactor": 1, "mobile": false}),
                )?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "page.addScriptTag" | "page.addStyleTag" => {
                let at = self.at(id_of(params, "page")?)?;
                let tag = if method == "page.addScriptTag" {
                    "script"
                } else {
                    "style"
                };
                let expression = format!(
                    "(() => {{ const P = globalThis.__bentooPW; const element = document.createElement({tag}); element.textContent = {}; document.head.appendChild(element); return P.json(undefined); }})()",
                    json!(text_of(params, "content")?),
                    tag = json!(tag),
                );
                let result = self.eval(at, &expression).map(|value| value["v"].clone());
                self.finish(id, result);
                Ok(())
            }
            "page.emulateMedia" => {
                let at = self.at(id_of(params, "page")?)?;
                let mut features = vec![];
                for (feature, option) in [
                    ("prefers-color-scheme", "colorScheme"),
                    ("prefers-reduced-motion", "reducedMotion"),
                ] {
                    if let Some(value) = params[option].as_str() {
                        features.push(json!({"name": feature, "value": value}));
                    }
                }
                let media = params["media"].as_str().unwrap_or("");
                self.command(
                    at,
                    "Emulation.setEmulatedMedia",
                    json!({"media": media, "features": features}),
                )?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "page.bringToFront" => {
                let at = self.at(id_of(params, "page")?)?;
                self.command(at, "Page.bringToFront", json!({}))?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "keyboard.press" => {
                let at = self.at(id_of(params, "page")?)?;
                let spec = text_of(params, "key")?;
                let delay = params["delay"].as_u64().unwrap_or(0);
                self.shortcut(at, spec, delay)?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "keyboard.type" => {
                let at = self.at(id_of(params, "page")?)?;
                let text = text_of(params, "text")?.to_string();
                let delay = params["delay"].as_u64().unwrap_or(0);
                self.type_text(at, &text, delay)?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "keyboard.insertText" => {
                let at = self.at(id_of(params, "page")?)?;
                let text = text_of(params, "text")?.to_string();
                self.command(at, "Input.insertText", json!({"text": text}))?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "keyboard.down" | "keyboard.up" => {
                let at = self.at(id_of(params, "page")?)?;
                let name = text_of(params, "key")?;
                let key =
                    keys::parse(name).ok_or_else(|| invalid(format!("unsupported key {name}")))?;
                if keys::held(name).is_some() {
                    if method == "keyboard.down" {
                        self.hold(at, name)?;
                    } else {
                        self.release(at, name)?;
                    }
                } else if method == "keyboard.down" {
                    self.key_down(at, &key)?;
                } else {
                    self.key_up(at, &key)?;
                }
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "mouse.move" => {
                let at = self.at(id_of(params, "page")?)?;
                let (x, y) = self.coordinates(params)?;
                let steps = params["steps"].as_u64().unwrap_or(1).max(1);
                let (from_x, from_y) = self.position(at);
                let buttons = self.buttons(at);
                let pressed = self.pressed(at);
                for step in 1..=steps {
                    let part = step as f64 / steps as f64;
                    self.mouse(
                        at,
                        "mouseMoved",
                        from_x + (x - from_x) * part,
                        from_y + (y - from_y) * part,
                        pressed,
                        buttons,
                        0,
                    )?;
                }
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "mouse.click" => {
                let at = self.at(id_of(params, "page")?)?;
                let (x, y) = self.coordinates(params)?;
                let button = params["button"].as_str().unwrap_or("left");
                let count = params["clickCount"].as_u64().unwrap_or(1);
                let delay = params["delay"].as_u64().unwrap_or(0);
                self.mouse(at, "mouseMoved", x, y, "none", self.buttons(at), 0)?;
                self.click(at, x, y, button, count, delay)?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "mouse.down" | "mouse.up" => {
                let at = self.at(id_of(params, "page")?)?;
                let button = match params["button"].as_str().unwrap_or("left") {
                    "right" => "right",
                    "middle" => "middle",
                    _ => "left",
                };
                let bit = button_bit(button);
                let (x, y) = self.position(at);
                let buttons = if method == "mouse.down" {
                    self.pages[at].pressed = Some(button);
                    self.buttons(at) | bit
                } else {
                    if self.pages[at].pressed == Some(button) {
                        self.pages[at].pressed = None;
                    }
                    self.buttons(at) & !bit
                };
                self.set_buttons(at, buttons);
                let kind = if method == "mouse.down" {
                    "mousePressed"
                } else {
                    "mouseReleased"
                };
                let count = params["clickCount"].as_u64().unwrap_or(1);
                self.mouse(at, kind, x, y, button, buttons, count)?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "page.tap" => {
                let at = self.at(id_of(params, "page")?)?;
                let (x, y) = self.coordinates(params)?;
                let modifiers = self.modifiers(at);
                self.command(
                    at,
                    "Input.dispatchTouchEvent",
                    json!({"type": "touchStart", "modifiers": modifiers,
                        "touchPoints": [{"x": x, "y": y, "radiusX": 1, "radiusY": 1, "force": 1, "id": 1}]}),
                )?;
                self.command(
                    at,
                    "Input.dispatchTouchEvent",
                    json!({"type": "touchEnd", "modifiers": modifiers, "touchPoints": []}),
                )?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "mouse.wheel" => {
                let at = self.at(id_of(params, "page")?)?;
                let (x, y) = self.position(at);
                self.command(
                    at,
                    "Input.dispatchMouseEvent",
                    json!({"type": "mouseWheel", "x": x, "y": y, "deltaX": params["deltaX"].as_f64().unwrap_or(0.0), "deltaY": params["deltaY"].as_f64().unwrap_or(0.0), "pointerType": "mouse"}),
                )?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "route.continue" => {
                let network = text_of(params, "route")?.to_string();
                let Ok((at, url)) = self.held_request(&network) else {
                    self.finish(id, Ok(Value::Null));
                    return Ok(());
                };
                self.held.remove(&network);
                if self.decide(&url) {
                    self.continued += 1;
                    let mut command = json!({"requestId": network});
                    if let Some(headers) = params["headers"].as_object() {
                        command["headers"] = Value::Array(
                            headers
                                .iter()
                                .map(|(name, value)| json!({"name": name, "value": value}))
                                .collect(),
                        );
                    }
                    if let Some(method) = params["method"].as_str() {
                        command["method"] = json!(method);
                    }
                    self.fire(at, "Fetch.continueRequest", command)?;
                } else {
                    self.block(at, &network, &url);
                }
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "route.abort" => {
                let network = text_of(params, "route")?.to_string();
                let Ok((at, _)) = self.held_request(&network) else {
                    self.finish(id, Ok(Value::Null));
                    return Ok(());
                };
                self.held.remove(&network);
                self.fire(
                    at,
                    "Fetch.failRequest",
                    json!({"requestId": network, "errorReason": reason(params["errorCode"].as_str().unwrap_or("failed"))}),
                )?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "route.fulfill" => {
                let network = text_of(params, "route")?.to_string();
                let Ok((at, _)) = self.held_request(&network) else {
                    self.finish(id, Ok(Value::Null));
                    return Ok(());
                };
                self.held.remove(&network);
                let status = params["status"].as_u64().unwrap_or(200);
                let body = &params["body"];
                let octets = body["base64"].is_string();
                let mut bytes: Vec<u8> = if body["text"].is_string() {
                    body["text"].as_str().unwrap_or("").as_bytes().to_vec()
                } else if octets {
                    STANDARD
                        .decode(body["base64"].as_str().unwrap_or(""))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let mut headers: Vec<Value> = params["headers"]
                    .as_object()
                    .map(|headers| {
                        headers.iter().map(|(name, value)| json!({
                            "name": name.to_ascii_lowercase(),
                            "value": value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string()),
                        })).collect()
                    })
                    .unwrap_or_default();
                let kind = params["contentType"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        if octets {
                            "application/octet-stream"
                        } else {
                            "text/plain;charset=utf-8"
                        }
                        .to_string()
                    });
                if !headers
                    .iter()
                    .any(|header| header["name"] == "content-type")
                {
                    headers.push(json!({"name": "content-type", "value": kind}));
                }
                // These statuses carry no body, and the length must be the one sent.
                if matches!(status, 204 | 205 | 304) {
                    bytes.clear();
                }
                headers.retain(|header| header["name"] != "content-length");
                headers.push(json!({"name": "content-length", "value": bytes.len().to_string()}));
                self.command(
                    at,
                    "Fetch.fulfillRequest",
                    json!({"requestId": network, "responseCode": status, "responseHeaders": headers, "body": STANDARD.encode(&bytes)}),
                )?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "dialog.accept" | "dialog.dismiss" => {
                let at = self.at(id_of(params, "page")?)?;
                let mut command = json!({"accept": method == "dialog.accept"});
                if let Some(text) = params["promptText"].as_str() {
                    command["promptText"] = json!(text);
                }
                self.command(at, "Page.handleJavaScriptDialog", command)?;
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            "websocket.open" | "websocket.close" | "websocket.send" | "websocket.refuse" => {
                let at = self.at(id_of(params, "page")?)?;
                let command = method.trim_start_matches("websocket.");
                let value = match command {
                    "close" => params["code"].as_u64().unwrap_or(1000).to_string(),
                    "send" => json!(text_of(params, "data")?).to_string(),
                    _ => "null".to_string(),
                };
                let expression = format!(
                    "window.__bentooSocketCommand({}, {command}, {value})",
                    params["socket"],
                    command = json!(command),
                );
                // The page's answer is a flag: whether the socket still exists.
                let answered = self.value_of(at, &expression).map_err(|error| {
                    invalid(format!(
                        "browser channel: a socket command was not answered: {error}"
                    ))
                })?;
                if answered != true {
                    return Err(invalid(
                        "browser channel: a socket command named a socket the page no longer has",
                    ));
                }
                self.finish(id, Ok(Value::Null));
                Ok(())
            }
            other if other.starts_with("locator.") => self.locator(id, other, params),
            other => {
                self.refused.push(other.to_string());
                Err(invalid(format!(
                    "bentoo Playwright stand-in does not support {other}"
                )))
            }
        }
    }

    fn coordinates(&self, params: &Value) -> io::Result<(f64, f64)> {
        let point = (params["x"].as_f64(), params["y"].as_f64());
        match point {
            (Some(x), Some(y)) => Ok((x, y)),
            _ => Err(invalid("browser channel: a pointer event without a point")),
        }
    }

    fn pages_of(&self, context: usize) -> Vec<usize> {
        (0..self.pages.len())
            .filter(|at| !self.pages[*at].closed && self.pages[*at].context == context)
            .collect()
    }

    fn first_open_page(&self) -> io::Result<usize> {
        (0..self.pages.len())
            .find(|at| !self.pages[*at].closed)
            .ok_or_else(|| invalid("Target page, context or browser has been closed"))
    }

    /// The page a held request waits in, with its URL. A handling of a
    /// request whose page closed in the meantime completes without effect:
    /// the close already answered it the only way a close can.
    fn held_request(&mut self, network: &str) -> io::Result<(usize, String)> {
        if let Some(known) = self.held.get(network).cloned() {
            return Ok(known);
        }
        if self.closed_held.remove(network) {
            return Err(invalid("__bentooClosed"));
        }
        Err(invalid("Route is already handled!"))
    }

    /// Whether one of the routes the rig registered claims this URL.
    fn routed(&self, at: usize, url: &str) -> bool {
        let context = self.pages[at].context;
        self.pages[at]
            .routes
            .iter()
            .chain(self.contexts[context].routes.iter())
            .any(|(regex, _)| regex.is_match(url))
    }

    /// `goto` and `reload`: the one place a page becomes something else. An
    /// `http(s)` URL may be opened only when one of the rig's own routes
    /// claims it: the request then waits for that route and never leaves.
    fn goto(&mut self, id: u64, params: &Value, reload: bool) -> io::Result<()> {
        let page = id_of(params, "page")?;
        let at = self.at(page)?;
        let url = params["url"].as_str().unwrap_or("").to_string();
        if !reload && !self.decide(&url) && !self.routed(at, &url) {
            self.refused.push(format!("page.goto({url})"));
            return Err(invalid(format!(
                "net::ERR_ACCESS_DENIED: the browser channel does not open {url}"
            )));
        }
        self.navigations
            .push(json!({"page": page, "url": url, "reload": reload}));
        // What the page said before it became something else is read first:
        // a load event of the old document must not end the wait for the new.
        self.pump();
        self.pages[at].stopped = false;
        // A navigation waits on its own document, which one of the rig's
        // routes may be holding: the driver serves that route meanwhile, and
        // the call's own timeout is the only bound on the wait.
        let milliseconds = timeout(params);
        let limit =
            (milliseconds > 0).then(|| Instant::now() + Duration::from_millis(milliseconds));
        let result = if reload {
            self.command_by(at, "Page.reload", json!({}), limit)
        } else {
            self.command_by(at, "Page.navigate", json!({"url": url}), limit)
        };
        let mut failed: Option<io::Error> = None;
        match result {
            Ok(value) => {
                if let Some(text) = value["errorText"].as_str() {
                    failed = Some(invalid(format!("{text} at {url}")));
                }
            }
            Err(error) => failed = Some(error),
        }
        if let Some(error) = failed {
            let label = if reload { "page.reload" } else { "page.goto" };
            if limit.is_some_and(|at| Instant::now() >= at) {
                self.finish(
                    id,
                    Err(json!({
                        "name": "TimeoutError",
                        "message": format!("{label}: Timeout {milliseconds}ms exceeded."),
                    })),
                );
                return Ok(());
            }
            return Err(error);
        }
        let empty =
            url.starts_with("about:") || url.starts_with("data:") || url.starts_with("blob:");
        let response = if empty || reload {
            Value::Null
        } else {
            json!({"status": 200, "url": url, "headers": {}, "request": {"url": url, "method": "GET", "headers": {}}})
        };
        if params["waitUntil"].as_str() == Some("commit") {
            self.finish(id, Ok(response));
            return Ok(());
        }
        self.load(
            id,
            at,
            if reload { "page.reload" } else { "page.goto" },
            timeout(params),
            response,
        );
        Ok(())
    }
}
