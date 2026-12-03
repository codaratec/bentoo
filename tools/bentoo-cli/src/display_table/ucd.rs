// SPDX-License-Identifier: MIT
//! Complete General_Category partition from the fixed Unicode 17 release.
use super::*;
use std::io::Read;
pub const POINTS: usize = 0x110000;
pub const RAW_PIN: &str = "d62e5bab70ca74f099343f71224fa051cb1fdd61a1ab45c0488c44cfc0b6102e";
pub const PACKED_PIN: &str = "896390540210fc6b62edc15b9a21f9725daa8d2dfeaf756d68234e37f03e3ed4";
pub const CATEGORIES: [&str; 30] = [
    "Lu", "Ll", "Lt", "Lm", "Lo", "Mn", "Mc", "Me", "Nd", "Nl", "No", "Pc", "Pd", "Ps", "Pe", "Pi",
    "Pf", "Po", "Sm", "Sc", "Sk", "So", "Zs", "Zl", "Zp", "Cc", "Cf", "Cs", "Co", "Cn",
];
pub fn unpack(packed: &[u8]) -> io::Result<String> {
    if packed.len() != 58677 || hash(packed) != PACKED_PIN {
        return Err(invalid("pinned Unicode17 compressed database changed"));
    }
    let mut decoder = flate2::read::GzDecoder::new(packed);
    let mut raw = Vec::new();
    decoder
        .by_ref()
        .take(512 * 1024 + 1)
        .read_to_end(&mut raw)?;
    if raw.len() != 277514 || hash(&raw) != RAW_PIN {
        return Err(invalid(
            "pinned complete Unicode17 data changed or expanded beyond budget",
        ));
    }
    String::from_utf8(raw).map_err(invalid)
}
pub fn parse(raw: &str) -> io::Result<Vec<u8>> {
    if raw.len() > 512 * 1024 || !raw.starts_with("# DerivedGeneralCategory-17.0.0.txt\n") {
        return Err(invalid(
            "Unicode category database is not fixed version17.0.0",
        ));
    }
    let mut categories = vec![u8::MAX; POINTS];
    let mut counts = [0usize; 30];
    let mut records = 0;
    for line in raw.lines() {
        let content = line.split('#').next().unwrap().trim();
        if content.is_empty() {
            continue;
        }
        records += 1;
        if records > 6000 {
            return Err(invalid("Unicode category record budget"));
        }
        let (range, category) = content
            .split_once(';')
            .ok_or_else(|| invalid("malformed Unicode category record"))?;
        let category = category.trim();
        let index = CATEGORIES
            .iter()
            .position(|value| *value == category)
            .ok_or_else(|| invalid("unreviewed General_Category value"))?;
        let range = range.trim();
        let (first, last) = range.split_once("..").unwrap_or((range, range));
        let number = |value: &str| -> io::Result<u32> {
            if value.len() < 4
                || value.len() > 6
                || !value
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'A'..=b'F').contains(&c))
            {
                return Err(invalid("noncanonical Unicode code point"));
            }
            u32::from_str_radix(value, 16).map_err(invalid)
        };
        let (first, last) = (number(first)? as usize, number(last)? as usize);
        if first > last || last >= POINTS {
            return Err(invalid("Unicode category interval is out of range"));
        }
        for value in &mut categories[first..=last] {
            if *value != u8::MAX {
                return Err(invalid("Unicode category intervals overlap"));
            }
            *value = index as u8;
            counts[index] += 1;
        }
    }
    if counts.contains(&0) || categories.contains(&u8::MAX) {
        return Err(invalid(
            "Unicode category database must classify every code point exactly once",
        ));
    }
    Ok(categories)
}
pub fn ranges(categories: &[u8]) -> Vec<(u32, u32)> {
    assert_eq!(categories.len(), POINTS);
    let mut result = Vec::new();
    let mut start = None;
    for (point, category) in categories.iter().enumerate() {
        let hit = !(0xd800..=0xdfff).contains(&point)
            && (matches!(
                CATEGORIES[*category as usize],
                "Cc" | "Co" | "Cn" | "Zl" | "Zp"
            ) || (CATEGORIES[*category as usize] == "Cf" && !matches!(point, 0x200c | 0x200d))
                || matches!(point, 0x115f | 0x1160 | 0x3164 | 0xffa0));
        if hit && start.is_none() {
            start = Some(point as u32);
        }
        if !hit {
            if let Some(first) = start.take() {
                result.push((first, point as u32 - 1));
            }
        }
    }
    if let Some(first) = start {
        result.push((first, POINTS as u32 - 1));
    }
    result
}
pub fn fixture(fixture: &Value) -> io::Result<Vec<(u32, u32)>> {
    let display = &fixture["displayForbidden"];
    if display["unicode"] != "17.0" {
        return Err(invalid(
            "identity fixture display Unicode version must remain17.0",
        ));
    }
    let rows = display["ranges"]
        .as_array()
        .ok_or_else(|| invalid("identity fixture has no display ranges"))?;
    if rows.is_empty() || rows.len() > 10000 {
        return Err(invalid("identity fixture display range budget"));
    }
    let mut out = Vec::new();
    let mut previous = None;
    for row in rows {
        let row = row
            .as_array()
            .filter(|r| r.len() == 2)
            .ok_or_else(|| invalid("identity display interval must contain two code points"))?;
        let first = row[0]
            .as_u64()
            .filter(|n| *n < POINTS as u64)
            .ok_or_else(|| invalid("identity display lower bound invalid"))?
            as u32;
        let last = row[1]
            .as_u64()
            .filter(|n| *n < POINTS as u64)
            .ok_or_else(|| invalid("identity display upper bound invalid"))?
            as u32;
        if first > last
            || previous.is_some_and(|p: u32| first <= p + 1)
            || (first <= 0xdfff && last >= 0xd800)
        {
            return Err(invalid("identity display ranges must be sorted, disjoint, nonadjacent and exclude surrogates"));
        }
        out.push((first, last));
        previous = Some(last);
    }
    Ok(out)
}
