// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! The reviewed esbuild 0.28.1 native Go service protocol. Requests use stdin,
//! so a real signed history never hits Windows' 32 KiB command-line limit.
//! No JavaScript host, plugins, callbacks, watch or serve commands are admitted.
use super::inputs::invalid;
use serde_json::{json, Map, Value};
use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
const LIMIT: usize = 128 * 1024 * 1024;
struct ServiceChild(Child);
impl Drop for ServiceChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn put32(out: &mut Vec<u8>, n: usize) -> io::Result<()> {
    out.extend_from_slice(&u32::try_from(n).map_err(invalid)?.to_le_bytes());
    Ok(())
}
fn string(out: &mut Vec<u8>, s: &str) -> io::Result<()> {
    put32(out, s.len())?;
    out.extend_from_slice(s.as_bytes());
    Ok(())
}
fn encode(value: &Value, out: &mut Vec<u8>, depth: usize) -> io::Result<()> {
    if depth > 32 || out.len() > LIMIT {
        return Err(invalid("native compiler request budget exceeded"));
    }
    match value {
        Value::Null => out.push(0),
        Value::Bool(b) => {
            out.push(1);
            out.push(u8::from(*b))
        }
        Value::Number(n) => {
            out.push(2);
            let n = n
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .ok_or_else(|| invalid("compiler protocol number is not int32"))?;
            out.extend_from_slice(&n.to_le_bytes())
        }
        Value::String(s) => {
            out.push(3);
            string(out, s)?
        }
        Value::Array(a) => {
            out.push(5);
            put32(out, a.len())?;
            for v in a {
                encode(v, out, depth + 1)?
            }
        }
        Value::Object(o) => {
            out.push(6);
            put32(out, o.len())?;
            for (k, v) in o {
                string(out, k)?;
                encode(v, out, depth + 1)?
            }
        }
    }
    Ok(())
}
fn take<'a>(bytes: &'a [u8], offset: &mut usize, len: usize) -> io::Result<&'a [u8]> {
    let end = offset
        .checked_add(len)
        .filter(|&e| e <= bytes.len())
        .ok_or_else(|| invalid("truncated compiler protocol frame"))?;
    let s = &bytes[*offset..end];
    *offset = end;
    Ok(s)
}
fn number(bytes: &[u8], offset: &mut usize) -> io::Result<usize> {
    Ok(u32::from_le_bytes(take(bytes, offset, 4)?.try_into().unwrap()) as usize)
}
fn get_string(bytes: &[u8], offset: &mut usize) -> io::Result<String> {
    let len = number(bytes, offset)?;
    String::from_utf8(take(bytes, offset, len)?.to_vec()).map_err(invalid)
}
fn decode(bytes: &[u8], offset: &mut usize, depth: usize) -> io::Result<Value> {
    if depth > 32 {
        return Err(invalid("compiler response nesting budget exceeded"));
    }
    Ok(match take(bytes, offset, 1)?[0] {
        0 => Value::Null,
        1 => {
            let b = take(bytes, offset, 1)?[0];
            if b > 1 {
                return Err(invalid("invalid compiler boolean"));
            }
            json!(b == 1)
        }
        2 => json!(i32::from_le_bytes(
            take(bytes, offset, 4)?.try_into().unwrap()
        )),
        3 => json!(get_string(bytes, offset)?),
        4 => {
            let n = number(bytes, offset)?;
            json!(take(bytes, offset, n)?)
        }
        5 => {
            let n = number(bytes, offset)?;
            if n > 100000 {
                return Err(invalid("compiler response array budget exceeded"));
            }
            let mut a = vec![];
            for _ in 0..n {
                a.push(decode(bytes, offset, depth + 1)?)
            }
            Value::Array(a)
        }
        6 => {
            let n = number(bytes, offset)?;
            if n > 100000 {
                return Err(invalid("compiler response object budget exceeded"));
            }
            let mut o = Map::new();
            for _ in 0..n {
                let key = get_string(bytes, offset)?;
                if o.contains_key(&key) {
                    return Err(invalid("duplicate compiler protocol property"));
                }
                o.insert(key, decode(bytes, offset, depth + 1)?);
            }
            Value::Object(o)
        }
        _ => return Err(invalid("unknown compiler protocol tag")),
    })
}
pub fn build(
    executable: &Path,
    repo: &Path,
    entry: &Path,
    flags: Vec<String>,
) -> io::Result<Value> {
    let request = json!({"command":"build","key":0,"entries":[["",entry.to_string_lossy()]],"flags":flags,"write":true,"stdinContents":null,"stdinResolveDir":null,"absWorkingDir":repo.to_string_lossy(),"nodePaths":[],"context":false});
    let mut payload = vec![0, 0, 0, 0];
    encode(&request, &mut payload, 0)?;
    if payload.len() > LIMIT {
        return Err(invalid("compiler request exceeds its byte budget"));
    }
    let mut packet = vec![];
    put32(&mut packet, payload.len())?;
    packet.extend(payload);
    let mut child = ServiceChild(
        Command::new(executable)
            .arg("--service=0.28.1")
            .current_dir(repo)
            .env_remove("NODE_OPTIONS")
            .env_remove("NODE_PATH")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?,
    );
    let mut input = child
        .0
        .stdin
        .take()
        .ok_or_else(|| invalid("compiler has no stdin"))?;
    let output = child
        .0
        .stdout
        .take()
        .ok_or_else(|| invalid("compiler has no stdout"))?;
    let error = child
        .0
        .stderr
        .take()
        .ok_or_else(|| invalid("compiler has no stderr"))?;
    let reader = thread::spawn(move || {
        let mut b = vec![];
        output.take(LIMIT as u64 + 1).read_to_end(&mut b).map(|_| b)
    });
    let errors = thread::spawn(move || {
        let mut b = vec![];
        error.take(65537).read_to_end(&mut b).map(|_| b)
    });
    // Input writing is inside the same deadline as the child, not a blocking
    // write before the timer. Killing a timed-out child closes all three pipes.
    let writer = thread::spawn(move || input.write_all(&packet));
    let until = Instant::now() + Duration::from_secs(120);
    let status = loop {
        if let Some(status) = child.0.try_wait()? {
            break status;
        }
        if Instant::now() >= until {
            let _ = child.0.kill();
            let _ = child.0.wait();
            let _ = writer.join();
            let _ = reader.join();
            let _ = errors.join();
            return Err(invalid("native compiler service timed out"));
        }
        thread::sleep(Duration::from_millis(10));
    };
    writer
        .join()
        .map_err(|_| invalid("compiler input writer panicked"))??;
    let output = reader
        .join()
        .map_err(|_| invalid("compiler output reader panicked"))??;
    let errors = errors
        .join()
        .map_err(|_| invalid("compiler error reader panicked"))??;
    if !status.success() || !errors.is_empty() || output.len() > LIMIT {
        return Err(invalid(format!(
            "native compiler service refused: {}",
            String::from_utf8_lossy(&errors)
                .chars()
                .take(4096)
                .collect::<String>()
        )));
    }
    response(&output)
}
fn response(output: &[u8]) -> io::Result<Value> {
    let mut offset = 0;
    let version_len = number(output, &mut offset)?;
    if take(output, &mut offset, version_len)? != b"0.28.1" {
        return Err(invalid("native compiler service handshake version changed"));
    }
    let n = number(output, &mut offset)?;
    let frame = take(output, &mut offset, n)?;
    if offset != output.len() {
        return Err(invalid("unexpected additional compiler service frame"));
    }
    let mut p = 0;
    if number(frame, &mut p)? != 1 {
        return Err(invalid("compiler service response id/type changed"));
    }
    let result = decode(frame, &mut p, 0)?;
    if p != frame.len() || !result.is_object() {
        return Err(invalid("compiler service response shape changed"));
    }
    for kind in ["errors", "warnings"] {
        if result[kind].as_array().is_none_or(|v| !v.is_empty()) {
            return Err(invalid(format!(
                "native compiler {kind}: {}",
                result[kind]
                    .to_string()
                    .chars()
                    .take(4096)
                    .collect::<String>()
            )));
        }
    }
    if result.get("error").is_some() {
        return Err(invalid("native compiler returned a protocol error"));
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn home_service_binary_frames_are_exact_and_bounded() {
        let value = json!({"errors":[],"warnings":[],"metafile":"中文"});
        let mut frame = vec![1, 0, 0, 0];
        encode(&value, &mut frame, 0).unwrap();
        let mut bytes = vec![];
        put32(&mut bytes, 6).unwrap();
        bytes.extend(b"0.28.1");
        put32(&mut bytes, frame.len()).unwrap();
        bytes.extend(frame);
        assert_eq!(response(&bytes).unwrap(), value);
        for end in 0..bytes.len() {
            assert!(response(&bytes[..end]).is_err())
        }
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(response(&extra).is_err());
    }
}
