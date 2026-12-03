// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Original ZIP fields and order; the explicitly pinned Rust compressor is
//! deterministic but makes no cross-encoder bit-parity claim about Node zlib.
use super::invalid;
use flate2::{write::DeflateEncoder, Compression};
use std::io::{self, Write};
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 != 0 { 0xedb88320 } else { 0 }
        }
    }
    !crc
}
pub fn deflate(bytes: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = DeflateEncoder::new(Vec::new(), Compression::best());
    out.write_all(bytes)?;
    out.finish()
}
fn u16le(out: &mut Vec<u8>, n: u16) {
    out.extend_from_slice(&n.to_le_bytes())
}
fn u32le(out: &mut Vec<u8>, n: u32) {
    out.extend_from_slice(&n.to_le_bytes())
}
pub fn zip(files: &[(&str, &[u8])]) -> io::Result<Vec<u8>> {
    let count = u16::try_from(files.len()).map_err(invalid)?;
    let mut locals = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let body = deflate(data)?;
        let name = name.as_bytes();
        let name_len = u16::try_from(name.len()).map_err(invalid)?;
        let raw_len = u32::try_from(data.len()).map_err(invalid)?;
        let compressed = u32::try_from(body.len()).map_err(invalid)?;
        let offset = u32::try_from(locals.len()).map_err(invalid)?;
        let crc = crc32(data);
        u32le(&mut central, 0x02014b50);
        for n in [20, 20, 0, 8, 0, 0x2821] {
            u16le(&mut central, n)
        }
        for n in [crc, compressed, raw_len] {
            u32le(&mut central, n)
        }
        for n in [name_len, 0, 0, 0, 0] {
            u16le(&mut central, n)
        }
        u32le(&mut central, 0);
        u32le(&mut central, offset);
        central.extend_from_slice(name);
        u32le(&mut locals, 0x04034b50);
        for n in [20, 0, 8, 0, 0x2821] {
            u16le(&mut locals, n)
        }
        for n in [crc, compressed, raw_len] {
            u32le(&mut locals, n)
        }
        u16le(&mut locals, name_len);
        u16le(&mut locals, 0);
        locals.extend_from_slice(name);
        locals.extend(body);
    }
    let central_offset = u32::try_from(locals.len()).map_err(invalid)?;
    let central_len = u32::try_from(central.len()).map_err(invalid)?;
    locals.extend(central);
    u32le(&mut locals, 0x06054b50);
    u16le(&mut locals, 0);
    u16le(&mut locals, 0);
    u16le(&mut locals, count);
    u16le(&mut locals, count);
    u32le(&mut locals, central_len);
    u32le(&mut locals, central_offset);
    u16le(&mut locals, 0);
    Ok(locals)
}
