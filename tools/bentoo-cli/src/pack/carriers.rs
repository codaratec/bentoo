// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Read the permanent carriers; bounds precede allocation and decompression.
use super::{decode86, error, MAX_HTML, MAX_PAYLOAD};
use base64::{
    engine::{
        general_purpose::{GeneralPurpose, GeneralPurposeConfig},
        DecodePaddingMode,
    },
    Engine,
};
use std::io::{self, Cursor, Write};
pub(super) const TYPES: [&str; 3] = ["bento/deflate-b64", "bento/deflate-b86", "bento/lzma-b91"];
pub(super) fn unpack(kind: &str, text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.len() > MAX_HTML {
        return Err(error("carrier exceeds inspection budget"));
    }
    let bytes = match kind {
        "bento/deflate-b86" => decode86(text)?,
        "bento/deflate-b64" => GeneralPurpose::new(
            &base64::alphabet::STANDARD,
            GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
        )
        .decode(
            text.bytes()
                .filter(|b| !b.is_ascii_whitespace())
                .collect::<Vec<_>>(),
        )
        .map_err(|e| format!("invalid base64 carrier: {e}"))?,
        "bento/lzma-b91" => decode91(text)?,
        _ => return Err(error("unknown permanent carrier")),
    };
    let value = if kind == "bento/lzma-b91" {
        unlzma(&bytes)?
    } else {
        miniz_oxide::inflate::decompress_to_vec_with_limit(&bytes, MAX_PAYLOAD)
            .map_err(|e| format!("runtime does not inflate: {e:?}"))?
    };
    String::from_utf8(value).map_err(|_| error("runtime is not UTF-8"))
}
fn decode91(text: &str) -> Result<Vec<u8>, String> {
    let alphabet = (b'!'..=b'~')
        .filter(|b| !b"<>{".contains(b))
        .collect::<Vec<_>>();
    let mut values = [u16::MAX; 128];
    for (i, b) in alphabet.iter().enumerate() {
        values[*b as usize] = i as u16
    }
    let mut out = Vec::with_capacity((text.len() / 2 * 13 + text.len() % 2 * 6) / 8);
    let mut acc = 0u32;
    let mut bits = 0;
    let get = |b: u8| -> Result<u32, String> {
        values
            .get(b as usize)
            .copied()
            .filter(|v| *v != u16::MAX)
            .map(u32::from)
            .ok_or_else(|| error("invalid base91 character"))
    };
    for pair in text.as_bytes().chunks(2) {
        let (value, count) = if pair.len() == 2 {
            (get(pair[0])? * 91 + get(pair[1])?, 13)
        } else {
            (get(pair[0])?, 6)
        };
        acc = acc.wrapping_shl(count) | value;
        bits += count;
        while bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8)
        }
    }
    Ok(out)
}
struct Bounded {
    bytes: Vec<u8>,
    limit: usize,
}
impl Write for Bounded {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.limit.saturating_sub(self.bytes.len()) {
            return Err(io::Error::other("LZMA output exceeds declared size"));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn unlzma(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() < 9 {
        return Err(error("truncated LZMA carrier"));
    }
    let size = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    if size > MAX_PAYLOAD {
        return Err(error("LZMA declared output exceeds inspection budget"));
    }
    // The frozen raw stream has lc=3/lp=0/pb=0 and no stored dictionary size.
    // Any valid backwards distance is within the output already written, so
    // the bounded output length is also a sufficient dictionary window.
    let mut alone = Vec::with_capacity(bytes.len() + 9);
    alone.push(3);
    alone.extend_from_slice(&(size.max(4096) as u32).to_le_bytes());
    alone.extend_from_slice(&(size as u64).to_le_bytes());
    alone.extend_from_slice(&bytes[4..]);
    let options = lzma_rs::decompress::Options {
        memlimit: Some(MAX_PAYLOAD + 4096),
        ..Default::default()
    };
    let mut out = Bounded {
        bytes: Vec::new(),
        limit: size,
    };
    lzma_rs::lzma_decompress_with_options(&mut Cursor::new(alone), &mut out, &options)
        .map_err(|e| format!("LZMA carrier does not decode: {e}"))?;
    if out.bytes.len() != size {
        return Err(error("LZMA output length mismatch"));
    }
    Ok(out.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::STANDARD;
    fn encode91(bytes: &[u8]) -> String {
        let a = (b'!'..=b'~')
            .filter(|b| !b"<>{".contains(b))
            .collect::<Vec<_>>();
        let mut out = String::new();
        let (mut acc, mut bits) = (0u32, 0);
        for b in bytes {
            acc = acc * 256 + u32::from(*b);
            bits += 8;
            while bits >= 13 {
                bits -= 13;
                let v = acc >> bits;
                acc -= v << bits;
                out.push(a[(v / 91) as usize] as char);
                out.push(a[(v % 91) as usize] as char)
            }
        }
        if bits > 6 {
            let v = acc << (13 - bits);
            out.push(a[(v / 91) as usize] as char);
            out.push(a[(v % 91) as usize] as char)
        } else if bits > 0 {
            out.push(a[(acc << (6 - bits)) as usize] as char)
        }
        out
    }
    // Independent, literal-only range encoder for lc=3/lp=0/pb=0 test vectors.
    // Production emits deflate only; no release compressor is introduced.
    fn raw_lzma(text: &[u8]) -> Vec<u8> {
        struct Encoder {
            low: u64,
            range: u32,
            cache: u8,
            pending: usize,
            out: Vec<u8>,
            p: Vec<u32>,
        }
        impl Encoder {
            fn shift(&mut self) {
                if (self.low as u32) < 0xff000000 || self.low >> 32 != 0 {
                    let mut t = self.cache;
                    loop {
                        self.out.push(t.wrapping_add((self.low >> 32) as u8));
                        t = 255;
                        self.pending -= 1;
                        if self.pending == 0 {
                            break;
                        }
                    }
                    self.cache = ((self.low as u32) >> 24) as u8
                }
                self.pending += 1;
                self.low = ((self.low as u32) << 8) as u64
            }
            fn bit(&mut self, i: usize, b: u32) {
                let bound = (self.range >> 11) * self.p[i];
                if b == 0 {
                    self.range = bound;
                    self.p[i] += (2048 - self.p[i]) >> 5
                } else {
                    self.low += u64::from(bound);
                    self.range -= bound;
                    self.p[i] -= self.p[i] >> 5
                }
                if self.range < 0x1000000 {
                    self.range <<= 8;
                    self.shift()
                }
            }
        }
        let mut e = Encoder {
            low: 0,
            range: u32::MAX,
            cache: 0,
            pending: 1,
            out: vec![],
            p: vec![1024; 8004],
        };
        let mut prev = 0;
        for b in text {
            e.bit(0, 0);
            let base = 1860 + 768 * (prev >> 5) as usize;
            let mut m = 1;
            for shift in (0..8).rev() {
                let bit = u32::from((b >> shift) & 1);
                e.bit(base + m, bit);
                m = m * 2 + bit as usize
            }
            prev = *b
        }
        for _ in 0..5 {
            e.shift()
        }
        let mut out = (text.len() as u32).to_le_bytes().to_vec();
        out.extend(e.out);
        out
    }
    #[test]
    fn every_permanent_carrier_and_every_base91_tail_is_lossless() {
        for n in 1..80 {
            let data = (0..n).map(|i| (i * 37 % 256) as u8).collect::<Vec<_>>();
            assert_eq!(decode91(&encode91(&data)).unwrap(), data)
        }
        let text = "frozen LC3 LP0 PB0 — مرحبا 日本語 🎌 [data-bento-transient]";
        assert_eq!(
            unpack("bento/lzma-b91", &encode91(&raw_lzma(text.as_bytes()))).unwrap(),
            text
        );
        let mut compressed = vec![];
        {
            let mut writer =
                flate2::write::DeflateEncoder::new(&mut compressed, flate2::Compression::default());
            writer.write_all(text.as_bytes()).unwrap();
            writer.finish().unwrap();
        }
        assert_eq!(
            unpack(
                "bento/deflate-b64",
                &format!("\n{}\n", STANDARD.encode(&compressed))
            )
            .unwrap(),
            text
        );
        assert_eq!(
            unpack(
                "bento/deflate-b64",
                STANDARD.encode(&compressed).trim_end_matches('=')
            )
            .unwrap(),
            text
        );
        assert_eq!(
            unpack("bento/deflate-b86", &super::super::encode86(&compressed)).unwrap(),
            text
        );
    }
    #[test]
    fn malformed_streams_and_declared_expansion_refuse_then_valid_decode_survives() {
        let good = raw_lzma(b"a test fixture");
        for n in 0..good.len() - 2 {
            assert!(unlzma(&good[..n]).is_err(), "truncation {n}")
        }
        let mut giant = good.clone();
        giant[..4].copy_from_slice(&((MAX_PAYLOAD + 1) as u32).to_le_bytes());
        assert!(unlzma(&giant).is_err());
        assert!(decode91("<").is_err());
        assert!(unpack("bento/deflate-b64", "not a valid stream").is_err());
        assert!(unpack("bento/future", "data").is_err());
        assert_eq!(unlzma(&good).unwrap(), b"a test fixture");
        for i in 0..128 {
            let mut damaged = good.clone();
            let at = 4 + i % (good.len() - 4);
            damaged[at] ^= (i as u8).wrapping_mul(19).wrapping_add(1);
            assert!(std::panic::catch_unwind(|| unlzma(&damaged)).is_ok());
        }
    }
    #[test]
    fn full_shell_each_permanent_carrier_retains_every_frozen_gate_check() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let frontend = r#"<!doctype html><html><head><meta name="generator" content="bento-type"><script type="application/bento+json" id="bento-doc">{"docId":"constant"}</script><style rel="stylesheet">body{color:red}</style></head><body><div id="app"></div><script type="module">window.bento={strip:'[data-bento-transient]'};</script></body></html>"#;
        let shell = super::super::pack_html(&root, "type", frontend).unwrap();
        for kind in TYPES {
            let parsed = super::super::scan(&shell).unwrap();
            let mut candidate = shell.clone();
            for script in parsed
                .elements
                .iter()
                .rev()
                .filter(|s| s.name == "script" && TYPES.contains(&s.attr("type")))
            {
                let value = unpack(script.attr("type"), script.body(&shell)).unwrap();
                let encoded = if kind == "bento/lzma-b91" {
                    encode91(&raw_lzma(value.as_bytes()))
                } else {
                    let mut writer =
                        flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
                    writer.write_all(value.as_bytes()).unwrap();
                    let bytes = writer.finish().unwrap();
                    if kind == "bento/deflate-b64" {
                        STANDARD.encode(bytes)
                    } else {
                        super::super::encode86(&bytes)
                    }
                };
                candidate.replace_range(
                    script.span(),
                    &format!(
                        "<script id=\"{}\" type=\"{kind}\" data-len=\"{}\">{encoded}</script>",
                        script.attr("id"),
                        encoded.len()
                    ),
                );
            }
            super::super::gate_html(&candidate).unwrap();
            assert!(super::super::runtime_javascript(&candidate)
                .unwrap()
                .contains("[data-bento-transient]"));
            assert_eq!(
                super::super::runtime_stylesheet(&candidate).unwrap(),
                "body{color:red}"
            );
            let css = super::super::runtime_stylesheet(&candidate).unwrap();
            assert!(super::super::gate_html(
                &candidate.replace("</head>", &format!("<style>{css}</style></head>"))
            )
            .is_err());
            assert!(super::super::gate_html(
                &candidate.replace("</head>", "<!-- __bentoTestSeal --></head>")
            )
            .is_err());
            super::super::gate_html(&candidate).unwrap();
        }
    }
    #[test]
    fn historical_real_artifact_is_checked_when_explicitly_supplied() {
        if let Some(path) = std::env::var_os("BENTOO_NATIVE_GATE_ARTIFACT") {
            let html = std::fs::read_to_string(path).unwrap();
            assert!(html.contains("type=\"bento/lzma-b91\""));
            super::super::gate_html(&html).unwrap();
            let js = super::super::runtime_javascript(&html).unwrap();
            assert!(js.contains("[data-bento-transient]"));
            assert!(js.len() > 100000);
            let css = super::super::runtime_stylesheet(&html).unwrap();
            assert!(css.contains('{'));
            assert!(css.len() > 10000);
        }
    }
}
