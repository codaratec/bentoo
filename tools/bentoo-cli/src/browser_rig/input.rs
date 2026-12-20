// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Input the channel sends: keys by name, a pointer at a point, and the one
//! measurement every waiting action is written against.
use serde_json::{json, Value};
use std::{io, thread, time::Duration};

use super::{inpage, invalid, keys, Measure, Needs, World};

impl<'a> World<'a> {
    /// Measures an element for an action. `None` index is a strict locator.
    pub(super) fn measure(
        &mut self,
        at: usize,
        program: &Value,
        index: Option<i64>,
        needs: Needs,
        force: bool,
        position: Option<(f64, f64)>,
    ) -> Result<Measure, Value> {
        let value = self.eval(at, &inpage::status(program, index, needs, force, position))?;
        Ok(self.seen(&value))
    }

    /// Measures again the element the last measurement found, by identity and
    /// at the point it measured: the look a click takes once the pointer is
    /// on it, where the hover may have changed the element so that its
    /// selector no longer finds it.
    pub(super) fn measure_pinned(
        &mut self,
        at: usize,
        needs: Needs,
        force: bool,
        point: (f64, f64),
        size: (f64, f64),
    ) -> Result<Measure, Value> {
        let value = self.eval(at, &inpage::pinned(needs, force, point, size))?;
        Ok(self.seen(&value))
    }

    /// What one measurement reported.
    fn seen(&mut self, value: &Value) -> Measure {
        let state = value["state"].as_str().unwrap_or("");
        // What the wait still wants is kept for the call log of a wait that
        // runs out of time; an element that is ready clears it.
        self.still = match state {
            "absent" => Some("element(s) not found".to_string()),
            "hidden" => Some("element is not visible".to_string()),
            "disabled" => Some("element is not enabled".to_string()),
            "readonly" => Some("element is not editable".to_string()),
            "covered" => Some(format!(
                "{} intercepts pointer events",
                value["by"].as_str().unwrap_or("another element")
            )),
            _ => None,
        };
        match state {
            "strict" => Measure::Strict(value["count"].as_u64().unwrap_or(0)),
            "absent" => Measure::Absent,
            "hidden" => Measure::Hidden,
            "disabled" => Measure::Disabled,
            "readonly" => Measure::Readonly,
            "covered" => Measure::Covered,
            "ready" => Measure::Ready {
                x: value["x"].as_f64().unwrap_or(0.0),
                y: value["y"].as_f64().unwrap_or(0.0),
                width: value["width"].as_f64().unwrap_or(0.0),
                height: value["height"].as_f64().unwrap_or(0.0),
            },
            _ => Measure::Absent,
        }
    }

    /// The modifier bits of the keys the rig holds down on this page.
    pub(super) fn modifiers(&self, at: usize) -> u8 {
        self.pages[at]
            .keys_down
            .iter()
            .filter_map(|name| keys::held(name).map(|(bit, _)| bit))
            .fold(0, |all, bit| all | bit)
    }

    /// Holds a modifier, if it is not held already; says whether it did.
    pub(super) fn hold(&mut self, at: usize, name: &str) -> io::Result<bool> {
        let Some((_, key)) = keys::held(name) else {
            return Err(invalid(format!("unsupported key {name}")));
        };
        if self.pages[at].keys_down.iter().any(|held| held == name) {
            return Ok(false);
        }
        self.key_down(at, &key)?;
        self.pages[at].keys_down.push(name.to_string());
        Ok(true)
    }

    pub(super) fn release(&mut self, at: usize, name: &str) -> io::Result<()> {
        let Some((bit, mut key)) = keys::held(name) else {
            return Err(invalid(format!("unsupported key {name}")));
        };
        let held = &mut self.pages[at].keys_down;
        if let Some(position) = held.iter().position(|held| held == name) {
            held.remove(position);
            // A modifier's own keyup reports it gone, as a keyboard's does.
            key.modifiers &= !bit;
            self.key_up(at, &key)?;
        }
        Ok(())
    }

    /// A key reports the modifiers that are down — and only those: a capital
    /// typed with `type` is its own key, no Shift reported. A key under
    /// Control, Alt or Meta brings no text, as it types none.
    pub(super) fn key_down(&mut self, at: usize, key: &keys::Key) -> io::Result<()> {
        let mut key = key.clone();
        key.modifiers |= self.modifiers(at);
        if key.modifiers & (keys::CONTROL | keys::ALT | keys::META) != 0 {
            key.text = None;
        }
        let key = &key;
        let mut params = json!({
            "type": if key.text.is_some() { "keyDown" } else { "rawKeyDown" },
            "modifiers": key.modifiers,
            "key": key.key,
            "windowsVirtualKeyCode": key.code_number,
            "nativeVirtualKeyCode": key.code_number,
        });
        if !key.code.is_empty() {
            params["code"] = json!(key.code);
        }
        if let Some(text) = &key.text {
            params["text"] = json!(text);
            params["unmodifiedText"] = json!(text);
        }
        self.command(at, "Input.dispatchKeyEvent", params)?;
        Ok(())
    }

    pub(super) fn key_up(&mut self, at: usize, key: &keys::Key) -> io::Result<()> {
        let mut key = key.clone();
        key.modifiers |= self.modifiers(at);
        let key = &key;
        let mut params = json!({
            "type": "keyUp",
            "modifiers": key.modifiers,
            "key": key.key,
            "windowsVirtualKeyCode": key.code_number,
            "nativeVirtualKeyCode": key.code_number,
        });
        if !key.code.is_empty() {
            params["code"] = json!(key.code);
        }
        self.command(at, "Input.dispatchKeyEvent", params)?;
        Ok(())
    }

    pub(super) fn tap(&mut self, at: usize, key: &keys::Key) -> io::Result<()> {
        self.key_down(at, key)?;
        self.key_up(at, key)
    }

    /// A shortcut, pressed as Playwright presses it: every modifier it names
    /// goes down before the key and comes up after it, so the page sees the
    /// modifier's own key events and never a key that reports a modifier
    /// nothing released.
    pub(super) fn shortcut(&mut self, at: usize, spec: &str, delay: u64) -> io::Result<()> {
        let (names, key) =
            keys::split(spec).ok_or_else(|| invalid(format!("unsupported key {spec}")))?;
        let mut held: Vec<String> = vec![];
        for name in names {
            if self.hold(at, name)? {
                held.push(name.to_string());
            }
        }
        let pressed = self.key_down(at, &key).and_then(|_| {
            if delay > 0 {
                thread::sleep(Duration::from_millis(delay.min(60_000)));
            }
            self.key_up(at, &key)
        });
        self.release_all(at, &held);
        pressed
    }

    /// Types text as a keyboard would: a key per ASCII character, inserted
    /// text for the rest.
    pub(super) fn type_text(&mut self, at: usize, text: &str, delay: u64) -> io::Result<()> {
        for character in text.chars() {
            if character.is_ascii() {
                let key = keys::parse(&character.to_string())
                    .ok_or_else(|| invalid(format!("unsupported character {character}")))?;
                self.tap(at, &key)?;
            } else {
                self.command(
                    at,
                    "Input.insertText",
                    json!({"text": character.to_string()}),
                )?;
            }
            if delay > 0 {
                thread::sleep(Duration::from_millis(delay.min(60_000)));
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn mouse(
        &mut self,
        at: usize,
        kind: &str,
        x: f64,
        y: f64,
        button: &str,
        buttons: u8,
        click_count: u64,
    ) -> io::Result<()> {
        self.pages[at].position = (x, y);
        let modifiers = self.modifiers(at);
        self.command(
            at,
            "Input.dispatchMouseEvent",
            json!({
                "type": kind,
                "x": x,
                "y": y,
                "button": button,
                "buttons": buttons,
                "clickCount": click_count,
                "modifiers": modifiers,
                "pointerType": "mouse",
            }),
        )?;
        Ok(())
    }

    /// Presses and releases at a point; a double click is two rounds, counted.
    pub(super) fn click(
        &mut self,
        at: usize,
        x: f64,
        y: f64,
        button: &str,
        count: u64,
        delay: u64,
    ) -> io::Result<()> {
        let pressed = match button {
            "right" => 2,
            "middle" => 4,
            _ => 1,
        };
        for round in 1..=count.max(1) {
            self.mouse(at, "mousePressed", x, y, button, pressed, round)?;
            if delay > 0 {
                thread::sleep(Duration::from_millis(delay.min(60_000)));
            }
            self.mouse(at, "mouseReleased", x, y, button, 0, round)?;
        }
        Ok(())
    }

    /// Lets every modifier this action held go, whatever else happened.
    pub(super) fn release_all(&mut self, at: usize, held: &[String]) {
        for name in held {
            let _ = self.release(at, name);
        }
    }
}

impl World<'_> {
    /// The point the pointer was last moved to on a page.
    pub(super) fn position(&self, at: usize) -> (f64, f64) {
        self.pages[at].position
    }

    pub(super) fn buttons(&self, at: usize) -> u8 {
        self.pages[at].buttons
    }

    /// The button a move reports: the one held down, or none.
    pub(super) fn pressed(&self, at: usize) -> &'static str {
        self.pages[at].pressed.unwrap_or("none")
    }

    pub(super) fn set_buttons(&mut self, at: usize, buttons: u8) {
        self.pages[at].buttons = buttons;
    }
}
