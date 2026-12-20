// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! The keys the browser channel can send, spelled as Playwright's US layout
//! spells them. A key the table does not know is refused, never guessed.

pub(super) const ALT: u8 = 1;
pub(super) const CONTROL: u8 = 2;
pub(super) const META: u8 = 4;
pub(super) const SHIFT: u8 = 8;

#[derive(Clone)]
pub(super) struct Key {
    pub key: String,
    pub code: String,
    pub code_number: u32,
    pub text: Option<String>,
    pub modifiers: u8,
}

const MODIFIERS: &[(&str, u8, &str, &str, u32)] = &[
    ("Shift", SHIFT, "Shift", "ShiftLeft", 16),
    ("Control", CONTROL, "Control", "ControlLeft", 17),
    ("Alt", ALT, "Alt", "AltLeft", 18),
    ("Meta", META, "Meta", "MetaLeft", 91),
];

fn platform_modifier() -> &'static str {
    if cfg!(target_os = "macos") {
        "Meta"
    } else {
        "Control"
    }
}

/// `(bit, key, code, virtual key)` of a modifier named as Playwright names it.
fn modifier(name: &str) -> Option<(u8, &'static str, &'static str, u32)> {
    let name = if name == "ControlOrMeta" {
        platform_modifier()
    } else {
        name
    };
    MODIFIERS
        .iter()
        .find(|(known, ..)| *known == name)
        .map(|(_, bit, key, code, vk)| (*bit, *key, *code, *vk))
}

fn character(character: char) -> Option<Key> {
    let key = character.to_string();
    let made = |code: String, code_number: u32, modifiers: u8| Key {
        text: Some(key.clone()),
        key: key.clone(),
        code,
        code_number,
        modifiers,
    };
    if !character.is_ascii() {
        return Some(made(String::new(), 0, 0));
    }
    if character.is_ascii_alphabetic() {
        return Some(made(
            format!("Key{}", character.to_ascii_uppercase()),
            character.to_ascii_uppercase() as u32,
            0,
        ));
    }
    if character.is_ascii_digit() {
        return Some(made(format!("Digit{character}"), character as u32, 0));
    }
    let (code_number, code) = match character {
        '!' => (49, "Digit1"),
        '@' => (50, "Digit2"),
        '#' => (51, "Digit3"),
        '$' => (52, "Digit4"),
        '%' => (53, "Digit5"),
        '^' => (54, "Digit6"),
        '&' => (55, "Digit7"),
        '*' => (56, "Digit8"),
        '(' => (57, "Digit9"),
        ')' => (48, "Digit0"),
        '`' | '~' => (192, "Backquote"),
        '-' | '_' => (189, "Minus"),
        '=' | '+' => (187, "Equal"),
        '[' | '{' => (219, "BracketLeft"),
        ']' | '}' => (221, "BracketRight"),
        '\\' | '|' => (220, "Backslash"),
        ';' | ':' => (186, "Semicolon"),
        '\'' | '"' => (222, "Quote"),
        ',' | '<' => (188, "Comma"),
        '.' | '>' => (190, "Period"),
        '/' | '?' => (191, "Slash"),
        ' ' => (32, "Space"),
        _ => return None,
    };
    Some(made(code.to_string(), code_number, 0))
}

type NamedKey = (
    &'static [&'static str],
    &'static str,
    &'static str,
    u32,
    Option<&'static str>,
);
const NAMED: &[NamedKey] = &[
    (&["Enter"], "Enter", "Enter", 13, Some("\r")),
    (&["NumpadEnter"], "Enter", "NumpadEnter", 13, Some("\r")),
    (&["Tab"], "Tab", "Tab", 9, None),
    (&["Spacebar"], " ", "Space", 32, Some(" ")),
    (&["Escape", "Esc"], "Escape", "Escape", 27, None),
    (&["Backspace"], "Backspace", "Backspace", 8, None),
    (&["Delete", "Del"], "Delete", "Delete", 46, None),
    (&["Insert"], "Insert", "Insert", 45, None),
    (&["Home"], "Home", "Home", 36, None),
    (&["End"], "End", "End", 35, None),
    (&["PageUp"], "PageUp", "PageUp", 33, None),
    (&["PageDown"], "PageDown", "PageDown", 34, None),
    (&["ArrowUp", "Up"], "ArrowUp", "ArrowUp", 38, None),
    (&["ArrowDown", "Down"], "ArrowDown", "ArrowDown", 40, None),
    (&["ArrowLeft", "Left"], "ArrowLeft", "ArrowLeft", 37, None),
    (
        &["ArrowRight", "Right"],
        "ArrowRight",
        "ArrowRight",
        39,
        None,
    ),
    (&["CapsLock"], "CapsLock", "CapsLock", 20, None),
    (&["NumLock"], "NumLock", "NumLock", 144, None),
    (&["ScrollLock"], "ScrollLock", "ScrollLock", 145, None),
    (&["PrintScreen"], "PrintScreen", "PrintScreen", 44, None),
    (&["Pause"], "Pause", "Pause", 19, None),
    (&["F1"], "F1", "F1", 112, None),
    (&["F2"], "F2", "F2", 113, None),
    (&["F3"], "F3", "F3", 114, None),
    (&["F4"], "F4", "F4", 115, None),
    (&["F5"], "F5", "F5", 116, None),
    (&["F6"], "F6", "F6", 117, None),
    (&["F7"], "F7", "F7", 118, None),
    (&["F8"], "F8", "F8", 119, None),
    (&["F9"], "F9", "F9", 120, None),
    (&["F10"], "F10", "F10", 121, None),
    (&["F11"], "F11", "F11", 122, None),
    (&["F12"], "F12", "F12", 123, None),
    (&["Add"], "+", "NumpadAdd", 107, Some("+")),
    (&["Subtract"], "-", "NumpadSubtract", 109, Some("-")),
    (&["Decimal"], ".", "NumpadDecimal", 110, Some(".")),
    (&["Multiply"], "*", "NumpadMultiply", 106, Some("*")),
    (&["Divide"], "/", "NumpadDivide", 111, Some("/")),
    // The character keys by the name Playwright gives their code, as a
    // shortcut spells them: `ControlOrMeta+Minus`, `Digit0`.
    (&["Minus"], "-", "Minus", 189, Some("-")),
    (&["Equal"], "=", "Equal", 187, Some("=")),
    (&["Space"], " ", "Space", 32, Some(" ")),
    (&["Backquote"], "`", "Backquote", 192, Some("`")),
    (&["BracketLeft"], "[", "BracketLeft", 219, Some("[")),
    (&["BracketRight"], "]", "BracketRight", 221, Some("]")),
    (&["Backslash"], "\\", "Backslash", 220, Some("\\")),
    (&["Semicolon"], ";", "Semicolon", 186, Some(";")),
    (&["Quote"], "'", "Quote", 222, Some("'")),
    (&["Comma"], ",", "Comma", 188, Some(",")),
    (&["Period"], ".", "Period", 190, Some(".")),
    (&["Slash"], "/", "Slash", 191, Some("/")),
    (&["MetaLeft"], "Meta", "MetaLeft", 91, None),
    (&["MetaRight"], "Meta", "MetaRight", 92, None),
    (&["ControlLeft"], "Control", "ControlLeft", 17, None),
    (&["ControlRight"], "Control", "ControlRight", 163, None),
    (&["AltLeft"], "Alt", "AltLeft", 18, None),
    (&["AltRight"], "Alt", "AltRight", 165, None),
    (&["ShiftLeft"], "Shift", "ShiftLeft", 16, None),
    (&["ShiftRight"], "Shift", "ShiftRight", 161, None),
];

/// `KeyA` to `KeyZ` and `Digit0` to `Digit9`: the letter or the digit on
/// the key that code names.
fn code_named(name: &str) -> Option<Key> {
    if let Some(tail) = name.strip_prefix("Key") {
        if tail.len() == 1 && tail.as_bytes()[0].is_ascii_uppercase() {
            return character(tail.to_ascii_lowercase().chars().next()?);
        }
    }
    let tail = name.strip_prefix("Digit")?;
    if tail.len() == 1 && tail.as_bytes()[0].is_ascii_digit() {
        return character(tail.chars().next()?);
    }
    None
}

fn named(name: &str) -> Option<Key> {
    let (names, key, code, code_number, text) =
        NAMED.iter().find(|(names, ..)| names.contains(&name))?;
    let _ = names;
    Some(Key {
        key: (*key).to_string(),
        code: (*code).to_string(),
        code_number: *code_number,
        text: text.map(str::to_string),
        modifiers: 0,
    })
}

/// A shortcut's two halves, as Playwright separates them: the modifiers it
/// names, in the order written, and the key they modify — bare, because what
/// a key reports is what is down when it is sent.
pub(super) fn split(spec: &str) -> Option<(Vec<&'static str>, Key)> {
    let mut names = vec![];
    let mut rest = spec;
    loop {
        let named = ["ControlOrMeta", "Shift", "Control", "Alt", "Meta"]
            .iter()
            .find_map(|name| {
                rest.strip_prefix(&format!("{name}+"))
                    .map(|tail| (*name, tail))
            });
        match named {
            Some((name, tail)) => {
                names.push(name);
                rest = tail;
            }
            None => break,
        }
    }
    if let Some((bit, key, code, code_number)) = modifier(rest) {
        return Some((
            names,
            Key {
                key: key.to_string(),
                code: code.to_string(),
                code_number,
                text: None,
                modifiers: bit,
            },
        ));
    }
    let key = if rest.chars().count() == 1 {
        character(rest.chars().next()?)?
    } else {
        code_named(rest).or_else(|| named(rest))?
    };
    Some((names, key))
}

/// One key of a shortcut written as one: `"Shift+Tab"`, `"a"`, `"Enter"`,
/// `"ControlOrMeta+a"`, `"+"`. Its modifiers are folded into the key, for a
/// caller that sends it alone.
pub(super) fn parse(spec: &str) -> Option<Key> {
    let (names, mut key) = split(spec)?;
    for name in names {
        key.modifiers |= modifier(name)?.0;
    }
    if key.modifiers & (CONTROL | ALT | META) != 0 {
        key.text = None;
    }
    Some(key)
}

/// The key a held modifier sends, for `keyboard.down("Shift")`.
pub(super) fn held(name: &str) -> Option<(u8, Key)> {
    let (bit, key, code, code_number) = modifier(name)?;
    Some((
        bit,
        Key {
            key: key.to_string(),
            code: code.to_string(),
            code_number,
            text: None,
            modifiers: bit,
        },
    ))
}
