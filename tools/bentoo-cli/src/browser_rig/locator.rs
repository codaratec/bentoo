// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! What an action on an element does: it waits, as Playwright does, for the
//! element to be what the action needs, then sends its input.
use serde_json::{json, Value};
use std::io;

use super::{
    driver_error, id_of, inpage, invalid, keys, strict_error, text_of, timeout, Measure, Needs,
    World, FRAME,
};

/// What each action requires of its element before it may act.
const NOTHING: Needs = Needs {
    enabled: false,
    editable: false,
    hit: false,
};
const VISIBLE_ENABLED: Needs = Needs {
    enabled: true,
    editable: false,
    hit: false,
};
const EDITABLE: Needs = Needs {
    enabled: true,
    editable: true,
    hit: false,
};
const TARGET: Needs = Needs {
    enabled: true,
    editable: false,
    hit: true,
};

fn measure(
    world: &mut World<'_>,
    at: usize,
    program: &Value,
    index: Option<i64>,
    needs: Needs,
    force: bool,
    position: Option<(f64, f64)>,
) -> Result<Measure, Value> {
    world.measure(at, program, index, needs, force, position)
}

impl<'a> World<'a> {
    pub(super) fn locator(&mut self, id: u64, method: &str, params: &Value) -> io::Result<()> {
        let at = self.at(id_of(params, "page")?)?;
        let program = params["program"].clone();
        let index = params["index"].as_i64();
        let label = params["label"].as_str().unwrap_or("locator").to_string();
        let deadline = timeout(params);
        match method {
            "locator.count" => self.read_now(id, at, &program, index, "count"),
            "locator.read" => {
                let read = text_of(params, "read")?.to_string();
                let name = params["name"].as_str().map(str::to_string);
                match read.as_str() {
                    "textContent" | "innerText" | "getAttribute" | "inputValue" | "boundingBox" => {
                        self.read_when_attached(id, at, program, index, label, deadline, read, name)
                    }
                    other => self.read_now(id, at, &program, index, other),
                }
            }
            "locator.evaluate" => {
                let expression = inpage::call_on_locator(
                    &program,
                    index,
                    &label,
                    params["all"].as_bool().unwrap_or(false),
                    text_of(params, "source")?,
                    super::dispatch::argument(params),
                );
                let result = self.eval(at, &expression).map(|value| value["v"].clone());
                self.finish(id, result);
                Ok(())
            }
            "locator.waitFor" => {
                let state = params["state"].as_str().unwrap_or("visible").to_string();
                self.wait_state(id, at, program, index, label, deadline, state);
                Ok(())
            }
            "locator.click" | "locator.hover" => self.point(
                id,
                at,
                program,
                index,
                label,
                deadline,
                params,
                method == "locator.hover",
            ),
            "locator.fill" => {
                let value = params["value"].as_str().unwrap_or("").to_string();
                self.fill(id, at, program, index, label, deadline, value)
            }
            "locator.press" => {
                let spec = text_of(params, "key")?;
                let delay = params["delay"].as_u64().unwrap_or(0);
                self.press(
                    id,
                    at,
                    program,
                    index,
                    label,
                    deadline,
                    spec.to_string(),
                    delay,
                )
            }
            "locator.type" => {
                let text = text_of(params, "text")?.to_string();
                let delay = params["delay"].as_u64().unwrap_or(0);
                self.type_into(id, at, program, index, label, deadline, text, delay)
            }
            "locator.selectOption" => {
                let values = params["values"].clone();
                self.prepare_when_attached(
                    id,
                    at,
                    program,
                    index,
                    label,
                    deadline,
                    "selectOption",
                    json!({"values": values}),
                )
            }
            "locator.setChecked" => {
                let checked = params["checked"].as_bool().unwrap_or(false);
                self.set_checked(id, at, program, index, label, deadline, checked);
                Ok(())
            }
            "locator.focus" => self.prepare_when_attached(
                id,
                at,
                program,
                index,
                label,
                deadline,
                "focus",
                Value::Null,
            ),
            "locator.dispatchEvent" => {
                let kind = params["type"].clone();
                self.prepare_when_attached(
                    id,
                    at,
                    program,
                    index,
                    label,
                    deadline,
                    "dispatchEvent",
                    json!({"type": kind}),
                )
            }
            "locator.scrollIntoViewIfNeeded" => self.prepare_when_attached(
                id,
                at,
                program,
                index,
                label,
                deadline,
                "scrollIntoViewIfNeeded",
                Value::Null,
            ),
            other => {
                self.refused.push(other.to_string());
                Err(invalid(format!(
                    "bentoo Playwright stand-in does not support {other}"
                )))
            }
        }
    }

    fn read_now(
        &mut self,
        id: u64,
        at: usize,
        program: &Value,
        index: Option<i64>,
        read: &str,
    ) -> io::Result<()> {
        let result = self
            .eval(at, &inpage::read(program, index, read))
            .map(|value| value["v"].clone());
        self.finish(id, result);
        Ok(())
    }

    /// A strict getter: it waits for the element, then reads it.
    #[allow(clippy::too_many_arguments)]
    fn read_when_attached(
        &mut self,
        id: u64,
        at: usize,
        program: Value,
        index: Option<i64>,
        label: String,
        deadline: u64,
        read: String,
        name: Option<String>,
    ) -> io::Result<()> {
        let text = label.clone();
        self.poll(id, &label, deadline, FRAME, move |world| {
            match world.eval(
                at,
                &inpage::waiting_read(&program, index, &text, &read, name.as_deref()),
            ) {
                Err(error) => Some(Err(error)),
                Ok(value) if value["v"].get("__bentooAbsent").is_some() => None,
                Ok(value) => Some(Ok(value["v"].clone())),
            }
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn wait_state(
        &mut self,
        id: u64,
        at: usize,
        program: Value,
        index: Option<i64>,
        label: String,
        deadline: u64,
        state: String,
    ) {
        let name = label.clone();
        self.poll(id, &label, deadline, FRAME, move |world| {
            match measure(world, at, &program, index, NOTHING, true, None) {
                Err(error) => Some(Err(error)),
                Ok(Measure::Strict(count)) => Some(Err(strict_error(&name, count))),
                Ok(seen) => {
                    let reached = match state.as_str() {
                        "attached" => !matches!(seen, Measure::Absent),
                        "visible" => matches!(seen, Measure::Ready { .. }),
                        "hidden" => matches!(seen, Measure::Absent | Measure::Hidden),
                        "detached" => matches!(seen, Measure::Absent),
                        _ => false,
                    };
                    reached.then(|| Ok(Value::Null))
                }
            }
        });
    }

    /// A click or a hover. Playwright waits for the element to be visible,
    /// enabled, still and under the pointer, moves the pointer there, then
    /// looks again before it presses; so does this. The look after the move
    /// is made at once — only being still costs a wait — and at the element
    /// the move was made to: the hover may have changed it so that its
    /// selector no longer finds it.
    #[allow(clippy::too_many_arguments)]
    fn point(
        &mut self,
        id: u64,
        at: usize,
        program: Value,
        index: Option<i64>,
        label: String,
        deadline: u64,
        params: &Value,
        hover: bool,
    ) -> io::Result<()> {
        let force = params["force"].as_bool().unwrap_or(false);
        let position = params["position"]
            .as_object()
            .and_then(|point| Some((point["x"].as_f64()?, point["y"].as_f64()?)));
        let button = params["button"].as_str().unwrap_or("left").to_string();
        let count = params["clickCount"].as_u64().unwrap_or(1);
        let delay = params["delay"].as_u64().unwrap_or(0);
        let modifiers: Vec<String> = params["modifiers"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let mut phase = 0u8;
        let mut last: Option<(f64, f64, f64, f64)> = None;
        let mut held: Vec<String> = vec![];
        let name = label.clone();
        self.poll(id, &label, deadline, FRAME, move |world| loop {
            match phase {
                0 => match measure(world, at, &program, index, TARGET, force, position) {
                    Err(error) => return Some(Err(error)),
                    Ok(Measure::Strict(count)) => return Some(Err(strict_error(&name, count))),
                    Ok(Measure::Ready {
                        x,
                        y,
                        width,
                        height,
                    }) => {
                        // Still: the same box as the frame before.
                        let same = last == Some((x, y, width, height));
                        last = Some((x, y, width, height));
                        if !same {
                            world.still = Some("element is not stable".to_string());
                            return None;
                        }
                        let moved = (|| {
                            for modifier in &modifiers {
                                if world.hold(at, modifier)? {
                                    held.push(modifier.clone());
                                }
                            }
                            world.mouse(at, "mouseMoved", x, y, "none", world.buttons(at), 0)
                        })();
                        match moved {
                            Err(error) => {
                                world.release_all(at, &held);
                                return Some(Err(driver_error(&error)));
                            }
                            Ok(()) => phase = 1,
                        }
                    }
                    Ok(_) => return None,
                },
                1 => {
                    if hover {
                        world.release_all(at, &held);
                        return Some(Ok(Value::Null));
                    }
                    let (x, y, width, height) = last?;
                    match world.measure_pinned(at, TARGET, force, (x, y), (width, height)) {
                        Err(error) => {
                            world.release_all(at, &held);
                            return Some(Err(error));
                        }
                        Ok(Measure::Ready { x, y, .. }) => {
                            let clicked = world.click(at, x, y, &button, count, delay);
                            world.release_all(at, &held);
                            return Some(
                                clicked
                                    .map(|_| Value::Null)
                                    .map_err(|error| driver_error(&error)),
                            );
                        }
                        // Taken away or covered since the pointer arrived:
                        // the attempt is over, and the next frame starts
                        // another, by the selector, the pointer staying put.
                        Ok(_) => {
                            phase = 0;
                            last = None;
                            return None;
                        }
                    }
                }
                _ => return None,
            }
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn fill(
        &mut self,
        id: u64,
        at: usize,
        program: Value,
        index: Option<i64>,
        label: String,
        deadline: u64,
        value: String,
    ) -> io::Result<()> {
        let delete = keys::parse("Delete").ok_or_else(|| invalid("unsupported key Delete"))?;
        let name = label.clone();
        self.poll(id, &label, deadline, FRAME, move |world| {
            match measure(world, at, &program, index, EDITABLE, true, None) {
                Err(error) => Some(Err(error)),
                Ok(Measure::Strict(count)) => Some(Err(strict_error(&name, count))),
                Ok(Measure::Ready { .. }) => {
                    let done = world
                        .eval(
                            at,
                            &inpage::prepare(&program, index, &name, "fill", &json!(value)),
                        )
                        .and_then(|set| {
                            // A slider, a colour or a date was set in the page.
                            if set["v"].as_bool() == Some(true) {
                                return Ok(Value::Null);
                            }
                            if value.is_empty() {
                                world
                                    .tap(at, &delete)
                                    .map(|_| Value::Null)
                                    .map_err(|error| driver_error(&error))
                            } else {
                                world
                                    .command(at, "Input.insertText", json!({"text": value}))
                                    .map(|_| Value::Null)
                                    .map_err(|error| driver_error(&error))
                            }
                        });
                    Some(done)
                }
                Ok(_) => None,
            }
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn press(
        &mut self,
        id: u64,
        at: usize,
        program: Value,
        index: Option<i64>,
        label: String,
        deadline: u64,
        spec: String,
        delay: u64,
    ) -> io::Result<()> {
        let name = label.clone();
        self.poll(id, &label, deadline, FRAME, move |world| {
            match measure(world, at, &program, index, VISIBLE_ENABLED, true, None) {
                Err(error) => Some(Err(error)),
                Ok(Measure::Strict(count)) => Some(Err(strict_error(&name, count))),
                Ok(Measure::Ready { .. }) => {
                    let done = world
                        .eval(
                            at,
                            &inpage::prepare(&program, index, &name, "focus", &Value::Null),
                        )
                        .and_then(|_| {
                            world
                                .shortcut(at, &spec, delay)
                                .map_err(|error| driver_error(&error))
                                .map(|_| Value::Null)
                        });
                    Some(done)
                }
                Ok(_) => None,
            }
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn type_into(
        &mut self,
        id: u64,
        at: usize,
        program: Value,
        index: Option<i64>,
        label: String,
        deadline: u64,
        text: String,
        delay: u64,
    ) -> io::Result<()> {
        let name = label.clone();
        self.poll(id, &label, deadline, FRAME, move |world| {
            match measure(world, at, &program, index, EDITABLE, true, None) {
                Err(error) => Some(Err(error)),
                Ok(Measure::Strict(count)) => Some(Err(strict_error(&name, count))),
                Ok(Measure::Ready { .. }) => {
                    let done = world
                        .eval(
                            at,
                            &inpage::prepare(&program, index, &name, "focus", &Value::Null),
                        )
                        .and_then(|_| {
                            world
                                .type_text(at, &text, delay)
                                .map(|_| Value::Null)
                                .map_err(|error| driver_error(&error))
                        });
                    Some(done)
                }
                Ok(_) => None,
            }
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn set_checked(
        &mut self,
        id: u64,
        at: usize,
        program: Value,
        index: Option<i64>,
        label: String,
        deadline: u64,
        checked: bool,
    ) {
        let name = label.clone();
        self.poll(id, &label, deadline, FRAME, move |world| {
            match measure(world, at, &program, index, TARGET, false, None) {
                Err(error) => Some(Err(error)),
                Ok(Measure::Strict(count)) => Some(Err(strict_error(&name, count))),
                Ok(Measure::Ready { x, y, .. }) => {
                    let done = match world.eval(
                        at,
                        &inpage::prepare(&program, index, &name, "checked", &Value::Null),
                    ) {
                        Err(error) => Err(error),
                        Ok(value) if value["v"].as_bool().unwrap_or(false) == checked => {
                            Ok(Value::Null)
                        }
                        Ok(_) => world
                            .click(at, x, y, "left", 1, 0)
                            .map(|_| Value::Null)
                            .map_err(|error| driver_error(&error)),
                    };
                    Some(done)
                }
                Ok(_) => None,
            }
        });
    }

    /// An action that only needs the element attached: it prepares the element
    /// in the page and reads what the preparation returns.
    #[allow(clippy::too_many_arguments)]
    fn prepare_when_attached(
        &mut self,
        id: u64,
        at: usize,
        program: Value,
        index: Option<i64>,
        label: String,
        deadline: u64,
        action: &'static str,
        extra: Value,
    ) -> io::Result<()> {
        let name = label.clone();
        self.poll(id, &label, deadline, FRAME, move |world| {
            match measure(world, at, &program, index, NOTHING, true, None) {
                Err(error) => Some(Err(error)),
                Ok(Measure::Strict(count)) => Some(Err(strict_error(&name, count))),
                Ok(Measure::Absent) => None,
                Ok(_) => Some(
                    world
                        .eval(at, &inpage::prepare(&program, index, &name, action, &extra))
                        .map(|value| value["v"].clone()),
                ),
            }
        });
        Ok(())
    }
}
