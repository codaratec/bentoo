// SPDX-License-Identifier: AGPL-3.0-only
// Original Number/time coercions: server/directory/lever.mjs; see its LICENSE.
use super::*;
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;
pub(super) fn safe(n: f64) -> bool {
    n.is_finite() && n.fract() == 0.0 && n.abs() <= 9_007_199_254_740_991.0
}
pub(super) fn display(n: f64) -> String {
    if n.is_nan() {
        "NaN".into()
    } else if n == f64::INFINITY {
        "Infinity".into()
    } else if n == f64::NEG_INFINITY {
        "-Infinity".into()
    } else if n == 0.0 {
        "0".into()
    } else {
        ryu_js::Buffer::new().format(n).into()
    }
}
// Same reviewed binary/octal/hex rounding algorithm as site_prepare::gates.
pub(super) fn number(source: &str) -> f64 {
    let value = source.trim_matches(crate::release_pins::js_space);
    if value.is_empty() {
        return 0.0;
    }
    if matches!(value, "Infinity" | "+Infinity") {
        return f64::INFINITY;
    }
    if value == "-Infinity" {
        return f64::NEG_INFINITY;
    }
    if let Some((digits, radix)) = [
        ("0x", 16),
        ("0X", 16),
        ("0o", 8),
        ("0O", 8),
        ("0b", 2),
        ("0B", 2),
    ]
    .into_iter()
    .find_map(|(p, r)| value.strip_prefix(p).map(|d| (d, r)))
    {
        if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
            return f64::NAN;
        }
        let width = match radix {
            2 => 1,
            8 => 3,
            _ => 4,
        };
        let (mut bits, mut top, mut guard, mut sticky) = (0usize, 0u64, false, false);
        for digit in digits.chars().map(|c| c.to_digit(radix).unwrap()) {
            for shift in (0..width).rev() {
                let one = digit & (1 << shift) != 0;
                if bits == 0 && !one {
                    continue;
                }
                bits += 1;
                if bits <= 53 {
                    top = (top << 1) | u64::from(one)
                } else if bits == 54 {
                    guard = one
                } else {
                    sticky |= one
                }
            }
        }
        if bits <= 53 {
            return top as f64;
        }
        if guard && (sticky || top & 1 != 0) {
            top += 1;
            if top == 1 << 53 {
                top >>= 1;
                bits += 1
            }
        }
        if bits > 1024 {
            return f64::INFINITY;
        }
        return f64::from_bits((((bits - 1 + 1023) as u64) << 52) | (top & ((1 << 52) - 1)));
    }
    static DECIMAL: OnceLock<Regex> = OnceLock::new();
    if !DECIMAL
        .get_or_init(|| {
            Regex::new(r"^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?$").unwrap()
        })
        .is_match(value)
    {
        return f64::NAN;
    }
    value.parse().unwrap_or(f64::NAN)
}
pub(super) fn string(value: &Value) -> io::Result<String> {
    Ok(match value {
        Value::Null => "null".into(),
        Value::Bool(v) => v.to_string(),
        Value::Number(v) => display(v.as_f64().unwrap()),
        Value::String(v) => v.clone(),
        Value::Object(v) => {
            if v.contains_key("toString") {
                return Err(invalid(
                    "directory JSON object cannot be converted to a primitive",
                ));
            }
            "[object Object]".into()
        }
        Value::Array(a) => a
            .iter()
            .map(|v| {
                if v.is_null() {
                    Ok(String::new())
                } else {
                    string(v)
                }
            })
            .collect::<io::Result<Vec<_>>>()?
            .join(","),
    })
}
pub(super) fn count(value: Option<&Value>) -> io::Result<f64> {
    let n = match value {
        None | Some(Value::Null) => 0.0,
        Some(Value::Bool(v)) => f64::from(u8::from(*v)),
        Some(Value::Number(v)) => v.as_f64().unwrap(),
        Some(Value::String(v)) => number(v),
        Some(v) => number(&string(v)?),
    };
    Ok(if n == 0.0 || n.is_nan() { 0.0 } else { n })
}
pub(super) fn time(raw: Option<&str>) -> Result<Option<f64>, String> {
    let Some(raw) = raw else { return Ok(None) };
    if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(Some(number(raw)));
    }
    // A deliberately finite Date.parse grammar. Never interpret local timezone,
    // English dates or malformed calendar dates as an admitted ISO timestamp.
    static ISO: OnceLock<Regex> = OnceLock::new();
    let re=ISO.get_or_init(||Regex::new(r"^([0-9]{4})-([0-9]{2})(?:-([0-9]{2}))?(?:T([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.([0-9]{1,9}))?)?(Z|[+-][0-9]{2}:?[0-9]{2}))?$").unwrap());
    let err = || {
        "time grammar not admitted: use epoch milliseconds or a valid ISO date/explicit UTC Z or numeric offset; local/non-ISO Date.parse variants are unsupported".to_string()
    };
    let c = re.captures(raw).ok_or_else(err)?;
    let n = |i| c.get(i).map_or(0, |v| v.as_str().parse::<i64>().unwrap());
    let (y, m, d) = (n(1), n(2), if c.get(3).is_some() { n(3) } else { 1 });
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let md = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => 0,
    };
    let (h, min, sec) = (n(4), n(5), n(6));
    let fraction = c.get(7).map_or("", |v| v.as_str());
    let ms = format!("{fraction:0<3}")[..3].parse::<i64>().unwrap();
    if d < 1
        || d > md
        || min > 59
        || sec > 59
        || h > 24
        || (h == 24 && (min != 0 || sec != 0 || ms != 0))
        || (c.get(4).is_some() && c.get(3).is_none())
    {
        return Err(err());
    }
    let offset = if let Some(zone) = c.get(8).map(|v| v.as_str()).filter(|v| *v != "Z") {
        let digits = zone[1..].replace(':', "");
        let hh = digits[..2].parse::<i64>().unwrap();
        let mm = digits[2..].parse::<i64>().unwrap();
        if hh > 23 || mm > 59 {
            return Err(err());
        }
        (hh * 60 + mm) * if zone.starts_with('-') { -1 } else { 1 }
    } else {
        0
    };
    let year = y - i64::from(m <= 2);
    let era = year.div_euclid(400);
    let yo = year - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    let days = era * 146097 + (yo * 365 + yo / 4 - yo / 100 + (153 * mp + 2) / 5 + d - 1) - 719468;
    Ok(Some(
        (days * 86_400_000 + h * 3_600_000 + min * 60_000 + sec * 1000 + ms - offset * 60_000)
            as f64,
    ))
}
