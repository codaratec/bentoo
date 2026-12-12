// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Wall-clock Gregorian arithmetic. Persisted dates remain readable ISO text.
use super::types::*;
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct Temporal {
    pub kind: String,
    pub days: f64,
}
#[derive(Clone, Debug)]
pub struct Parts {
    pub y: f64,
    pub mo: f64,
    pub d: f64,
    pub wd: f64,
    pub h: f64,
    pub mi: f64,
    pub s: f64,
}
pub fn js_round(x: f64) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    let f = x.floor();
    let r = if x - f < 0.5 { f } else { f + 1.0 };
    if r == 0.0 && x < 0.0 {
        -0.0
    } else {
        r
    }
}
pub fn round_days(d: f64) -> f64 {
    js_round(d * 86400.0) / 86400.0
}
pub fn js_space(c: char) -> bool {
    matches!(c,'\u{0009}'..='\u{000d}'|'\u{0020}'|'\u{00a0}'|'\u{1680}'|'\u{2000}'..='\u{200a}'|'\u{2028}'|'\u{2029}'|'\u{202f}'|'\u{205f}'|'\u{3000}'|'\u{feff}')
}
pub fn trim(s: &str) -> &str {
    s.trim_matches(js_space)
}
fn leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}
fn month_days(y: i64, m: i64) -> i64 {
    if m == 2 && leap(y) {
        29
    } else {
        [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][(m - 1) as usize]
    }
}
fn civil_days(y: i64, m: i64, d: i64) -> i64 {
    let yy = y - if m <= 2 { 1 } else { 0 };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
fn civil(day: i64) -> (i64, i64, i64) {
    let z = day + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    y += if m <= 2 { 1 } else { 0 };
    (y, m, d)
}
fn digits(b: &[u8]) -> Option<i64> {
    if b.is_empty() || !b.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(b.iter().fold(0, |a, c| a * 10 + (c - b'0') as i64))
}
fn clock(s: &str, two_hours: bool) -> Option<f64> {
    let b = s.as_bytes();
    let at = b.iter().position(|c| *c == b':')?;
    if (two_hours && at != 2) || !(1..=2).contains(&at) {
        return None;
    }
    let h = digits(&b[..at])?;
    let mi = digits(b.get(at + 1..at + 3)?)?;
    let mut sec = 0;
    let n = at + 3;
    if b.len() > n {
        if b[n] != b':' {
            return None;
        }
        sec = digits(b.get(n + 1..n + 3)?)?;
        if b.len() > n + 3 {
            if b[n + 3] != b'.' || !(1..=9).contains(&(b.len() - n - 4)) {
                return None;
            }
            digits(&b[n + 4..])?;
        }
    }
    if h > 23 || mi > 59 || sec > 59 {
        None
    } else {
        Some((h * 3600 + mi * 60 + sec) as f64 / 86400.0)
    }
}
pub fn read_temporal(value: &Cell) -> Option<Temporal> {
    let text = match value {
        Cell::Text(s) => s.clone(),
        Cell::Utf16(u) => String::from_utf16(u).ok()?,
        _ => return None,
    };
    let c = *text.as_bytes().first()?;
    if !c.is_ascii_digit() && c != b' ' {
        return None;
    }
    if text.encode_utf16().count() > 40 {
        return None;
    }
    let s = if c == b' ' { trim(&text) } else { &text };
    let b = s.as_bytes();
    if b.get(4) == Some(&b'-') {
        if b.get(7) != Some(&b'-') {
            return None;
        }
        let y = digits(b.get(..4)?)?;
        let m = digits(b.get(5..7)?)?;
        let d = digits(b.get(8..10)?)?;
        if !(1..=12).contains(&m) || d < 1 || d > month_days(y, m) {
            return None;
        }
        let days = civil_days(y, m, d) as f64;
        if b.len() == 10 {
            return Some(Temporal {
                kind: "date".into(),
                days,
            });
        }
        if !matches!(b.get(10), Some(b'T' | b' ')) {
            return None;
        }
        let part = s.get(11..)?;
        let part = part.strip_suffix('Z').unwrap_or(part);
        return Some(Temporal {
            kind: "datetime".into(),
            days: days + clock(part, true)?,
        });
    }
    Some(Temporal {
        kind: "time".into(),
        days: clock(s, false)?,
    })
}
pub fn as_date(v: &Cell) -> Option<Temporal> {
    read_temporal(v).filter(|t| t.kind != "time")
}
pub fn not_date(v: &Cell) -> Cell {
    if v.is_error() {
        v.clone()
    } else {
        value_error(format!(
            "\"{}\" is not a date dash can read. It reads 2026-03-04; DATE(y, m, d) makes one",
            str(v)
        ))
    }
}
pub fn date_from_parts(y: f64, m: f64, d: f64) -> Option<f64> {
    make_day(y.trunc(), m.trunc() - 1.0, d)
}
fn make_day(y: f64, month0: f64, d: f64) -> Option<f64> {
    if !y.is_finite()
        || !month0.is_finite()
        || !d.is_finite()
        || y.abs() > 1_000_000.0
        || month0.abs() > 10_000_000.0
    {
        return None;
    }
    let mm = month0.trunc() as i64;
    let year = y.trunc() as i64 + mm.div_euclid(12);
    let month = mm.rem_euclid(12) as usize;
    // Match the original V8 Date primitive even for remote BCE years whose
    // offset becomes negative: its integer divisions truncate toward zero.
    // https://github.com/v8/v8/blob/main/src/date/date.cc (MakeDay)
    let shifted = year + 399999;
    let origin = 1970 + 399999;
    let count = |v: i64| 365 * v + v / 4 - v / 100 + v / 400;
    let before = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][month];
    let day = (count(shifted) - count(origin)
        + before
        + if month >= 2 && leap(year) { 1 } else { 0 }) as f64
        - 1.0
        + d.trunc();
    if day.abs() <= 100_000_000.0 {
        Some(day)
    } else {
        None
    }
}
pub fn days_in_month(y: f64, m: f64) -> f64 {
    make_day(y, m, 0.0)
        .map(|day| civil(day as i64).2 as f64)
        .unwrap_or(f64::NAN)
}
pub fn iso_day(day: f64) -> String {
    if !day.is_finite() || (day * 86400000.0).abs() > 8.64e15 {
        return "0NaN-NaN-NaN".into();
    }
    // Date clips milliseconds toward zero before extracting the UTC day.
    let day = ((day * 86400000.0).trunc() / 86400000.0).floor();
    let (y, m, d) = civil(day as i64);
    let ys = if y < 0 {
        format!("-{:06}", -y)
    } else if y > 9999 {
        format!("+{y:06}")
    } else {
        format!("{y:04}")
    };
    format!("{ys}-{m:02}-{d:02}")
}
fn split_day(days: f64) -> (f64, f64) {
    let mut day = days.floor();
    let mut secs = js_round((days - day) * 86400.0);
    if secs >= 86400.0 {
        day += 1.0;
        secs -= 86400.0;
    }
    (day, secs)
}
fn time_secs(days: f64) -> f64 {
    ((js_round(days * 86400.0) % 86400.0) + 86400.0) % 86400.0
}
fn two(n: f64) -> String {
    let s = js_number(n);
    if s.len() < 2 {
        format!("0{s}")
    } else {
        s
    }
}
fn clock_of(secs: f64) -> String {
    let h = (secs / 3600.0).floor();
    let m = ((secs % 3600.0) / 60.0).floor();
    let s = secs % 60.0;
    format!(
        "{}:{}{}",
        two(h),
        two(m),
        if s != 0.0 && !s.is_nan() {
            format!(":{}", two(s))
        } else {
            String::new()
        }
    )
}
pub fn write_temporal(t: Temporal) -> Cell {
    if t.kind == "time" {
        return Cell::Text(clock_of(time_secs(t.days)));
    }
    let (day, secs) = split_day(t.days);
    Cell::Text(if t.kind == "date" {
        iso_day(day)
    } else {
        format!("{} {}", iso_day(day), clock_of(secs))
    })
}
pub fn parts_of(t: Temporal) -> Parts {
    let (day, secs) = if t.kind == "time" {
        (0.0, time_secs(t.days))
    } else {
        split_day(t.days)
    };
    let (y, mo, d) = if day.is_finite() && day.abs() <= 100_000_000.0 {
        let (y, m, d) = civil(day as i64);
        (y as f64, m as f64, d as f64)
    } else {
        (f64::NAN, f64::NAN, f64::NAN)
    };
    Parts {
        y: if t.kind == "time" { 1899.0 } else { y },
        mo: if t.kind == "time" { 12.0 } else { mo },
        d: if t.kind == "time" { 31.0 } else { d },
        wd: if y.is_nan() {
            f64::NAN
        } else {
            (day + 4.0).rem_euclid(7.0)
        },
        h: (secs / 3600.0).floor(),
        mi: ((secs % 3600.0) / 60.0).floor(),
        s: secs % 60.0,
    }
}
pub fn compare_temporal(x: &Cell, y: &Cell) -> Option<f64> {
    let a = utf16(x);
    let b = utf16(y);
    let quick = |v: &[u16]| v.len() == 10 && v[4] == 45 && v[7] == 45 && (48..=57).contains(&v[0]);
    if matches!(x, Cell::Text(_) | Cell::Utf16(_))
        && matches!(y, Cell::Text(_) | Cell::Utf16(_))
        && quick(&a)
        && quick(&b)
    {
        return Some(match a.cmp(&b) {
            std::cmp::Ordering::Less => -1.0,
            std::cmp::Ordering::Equal => 0.0,
            _ => 1.0,
        });
    }
    let a = read_temporal(x)?;
    let b = read_temporal(y)?;
    if (a.kind == "time") != (b.kind == "time") {
        return None;
    }
    let d = round_days(a.days - b.days);
    Some(if d < 0.0 {
        -1.0
    } else if d > 0.0 {
        1.0
    } else {
        0.0
    })
}
pub fn temporal_arith(
    op: &str,
    x: &Cell,
    y: &Cell,
    xn: Option<f64>,
    yn: Option<f64>,
) -> Option<Cell> {
    let a = read_temporal(x);
    let b = read_temporal(y);
    if a.is_none() && b.is_none() {
        return None;
    }
    if let (Some(a), Some(b)) = (&a, &b) {
        let ad = a.kind != "time";
        let bd = b.kind != "time";
        return Some(if op == "-" {
            if ad && bd || !ad && !bd {
                Cell::Number(round_days(a.days - b.days))
            } else if ad {
                write_temporal(Temporal {
                    kind: "datetime".into(),
                    days: a.days - b.days,
                })
            } else {
                value_error(format!(
                    "{} − {}: a time minus a date is not a moment",
                    str(x),
                    str(y)
                ))
            }
        } else if ad && bd {
            value_error(format!(
                "{} + {}: two dates do not add up to a date",
                str(x),
                str(y)
            ))
        } else {
            write_temporal(Temporal {
                kind: if !ad && !bd { "time" } else { "datetime" }.into(),
                days: a.days + b.days,
            })
        });
    }
    let t = a.as_ref().or(b.as_ref()).unwrap();
    let n = if a.is_some() { yn } else { xn };
    let Some(n) = n else {
        return Some(value_error(format!(
            "{} is not a number of days",
            str(if a.is_some() { y } else { x })
        )));
    };
    if op == "-" && a.is_none() {
        return Some(value_error(format!(
            "{} − {}: a number minus a date is not a date",
            str(x),
            str(y)
        )));
    }
    let days = if op == "+" { t.days + n } else { t.days - n };
    Some(write_temporal(Temporal {
        kind: if t.kind == "time" {
            "time"
        } else if t.kind == "datetime"
            || !round_days(days).is_finite()
            || round_days(days).fract() != 0.0
        {
            "datetime"
        } else {
            "date"
        }
        .into(),
        days,
    }))
}
pub fn holiday_set(v: Option<&EvalValue>) -> BTreeSet<i64> {
    v.map(as_vec)
        .unwrap_or_default()
        .values
        .iter()
        .filter_map(as_date)
        .map(|t| t.days.floor() as i64)
        .collect()
}
fn weekend(day: f64) -> bool {
    let wd = parts_of(Temporal {
        kind: "date".into(),
        days: day,
    })
    .wd;
    wd == 0.0 || wd == 6.0
}
pub fn network_days(s: &Cell, e: &Cell, hol: &BTreeSet<i64>) -> Cell {
    let Some(a) = as_date(s) else {
        return not_date(s);
    };
    let Some(b) = as_date(e) else {
        return not_date(e);
    };
    let (mut lo, mut hi) = (a.days.floor(), b.days.floor());
    let sign = if lo <= hi { 1.0 } else { -1.0 };
    if sign < 0.0 {
        std::mem::swap(&mut lo, &mut hi);
    }
    if hi - lo > 100000.0 {
        return error("#NUM!", "NETWORKDAYS counts at most 100,000 days");
    }
    let mut n = 0.0;
    let mut d = lo;
    while d <= hi {
        if !weekend(d) && !hol.contains(&(d as i64)) {
            n += 1.0;
        }
        d += 1.0;
    }
    Cell::Number(sign * n)
}
pub fn work_day(s: &Cell, k: &Cell, hol: &BTreeSet<i64>, host: &mut Host) -> Cell {
    let Some(a) = as_date(s) else {
        return not_date(s);
    };
    let n = match num(k, host) {
        Ok(n) => n,
        Err(e) => return e,
    };
    let mut left = n.abs().trunc();
    if left > 100000.0 {
        return error("#NUM!", "WORKDAY moves at most 100,000 days");
    }
    let step = if n < 0.0 { -1.0 } else { 1.0 };
    let mut d = a.days.floor();
    while left > 0.0 {
        d += step;
        if !weekend(d) && !hol.contains(&(d as i64)) {
            left -= 1.0;
        }
    }
    Cell::Text(iso_day(d))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_rollover_and_centuries() {
        for (y, m, d, want) in [
            (2026.0, 13.0, 1.0, "2027-01-01"),
            (0.0, 2.0, 29.0, "0000-02-29"),
            (1900.0, 2.0, 29.0, "1900-03-01"),
            (2000.0, 2.0, 29.0, "2000-02-29"),
            (2026.0, 1.0, 0.0, "2025-12-31"),
        ] {
            assert_eq!(iso_day(date_from_parts(y, m, d).unwrap()), want);
        }
    }
    #[test]
    fn canonical_dates_and_time() {
        for s in [
            "2026-03-04",
            "0000-02-29",
            "2026-03-04T14:30:15.123Z",
            " 2026-03-04 ",
            "2:30",
        ] {
            let t = read_temporal(&Cell::Text(s.into())).unwrap();
            assert!(matches!(write_temporal(t), Cell::Text(_)));
        }
        for s in [
            "2026-02-29",
            "2026-03-04Z",
            "24:30",
            "2:3",
            "\t2026-03-04",
            "2026-03-04 ",
        ] {
            assert!(read_temporal(&Cell::Text(s.into())).is_none(), "{s}");
        }
    }
    #[test]
    fn rounding_matches_ecmascript_boundary() {
        assert_eq!(js_round(0.49999999999999994), 0.0);
        assert!(js_round(-0.5).is_sign_negative());
        assert_eq!(js_round(-1.5), -1.0);
    }
    #[test]
    fn make_day_retains_remote_year_guards_and_truncation() {
        assert_eq!(date_from_parts(1_000_000.0, -12_000_000.0, 1.0), None);
        assert_eq!(date_from_parts(100_000_000.0, -1_200_000_000.0, 1.0), None);
        assert_eq!(date_from_parts(-1_000_000.0, 1.0, 365_962_029.0), Some(1.0));
        assert_eq!(date_from_parts(-400_000.0, 1.0, 146_816_529.0), Some(1.0));
        assert_eq!(date_from_parts(-399_999.0, 1.0, 146_816_163.0), Some(0.0));
    }
}
