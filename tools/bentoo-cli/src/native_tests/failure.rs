// SPDX-License-Identifier: MIT
//! Failed-child diagnostics from already captured bytes, with no further IO.
use crate::check_runner::NativeChild;
use std::{io, path::Path};

const TAIL_BYTES: usize = 8 * 1024;

fn tail(bytes: &[u8]) -> String {
    let raw = &bytes[bytes.len().saturating_sub(TAIL_BYTES)..];
    let decoded = String::from_utf8_lossy(raw);
    // Invalid input may expand to three UTF-8 bytes per replacement character.
    // Bound the rendered excerpt too, without splitting a Unicode character.
    let mut start = decoded.len().saturating_sub(TAIL_BYTES);
    while !decoded.is_char_boundary(start) {
        start += 1;
    }
    decoded[start..].to_string()
}

pub(super) fn child_error(out: &NativeChild, log: &Path) -> io::Error {
    super::invalid(format!(
        "native test child did not pass ({:?}, {:?}); source log {}\n\
         [stdout tail: {} captured bytes; at most {TAIL_BYTES} UTF-8 bytes shown]\n{}\n\
         [stderr tail: {} captured bytes; at most {TAIL_BYTES} UTF-8 bytes shown]\n{}",
        out.status,
        out.code,
        log.display(),
        out.stdout.len(),
        tail(&out.stdout),
        out.stderr.len(),
        tail(&out.stderr),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check_runner::Status;

    #[test]
    fn failed_libtest_assertion_survives_without_reopening_a_temporary_log() {
        let out = NativeChild {
            status: Status::Failed,
            code: Some(101),
            ms: 20,
            stdout: b"running 1 test\ntest home_web_build::tests::deployment_control ... FAILED\n\nfailures:\n\n---- home_web_build::tests::deployment_control stdout ----\nthread 'home_web_build::tests::deployment_control' panicked at src/home_web_build.rs:17:9:\nassertion `left == right` failed: deployment identity changed\n  left: 1\n right: 2\n\ntest result: FAILED. 0 passed; 1 failed\n".to_vec(),
            stderr: b"error: test failed, to rerun pass --bin bentoo\n".to_vec(),
        };
        // The formatter must need only NativeChild; this deliberately has no
        // fixture file to read, and the caller's stage can already be gone.
        let log = Path::new("absent-test-stage/0-run.log");
        let error = child_error(&out, log);
        assert_eq!(error.kind(), io::ErrorKind::Other);
        let message = error.to_string();
        for expected in [
            "Failed, Some(101)",
            "absent-test-stage/0-run.log",
            "home_web_build::tests::deployment_control ... FAILED",
            "panicked at src/home_web_build.rs:17:9",
            "assertion `left == right` failed: deployment identity changed",
            "error: test failed, to rerun pass --bin bentoo",
            "[stdout tail:",
            "[stderr tail:",
        ] {
            assert!(message.contains(expected), "missing {expected}: {message}");
        }
        assert!(message.contains(&format!("{} captured bytes", out.stdout.len())));
        assert!(message.contains(&format!("{} captured bytes", out.stderr.len())));
    }

    #[test]
    fn failed_child_unicode_and_invalid_utf8_tails_are_bounded_and_keep_the_end() {
        let mut stdout = b"discarded stdout prefix\n".to_vec();
        stdout.extend(std::iter::repeat_n(0xff, TAIL_BYTES * 3));
        stdout.extend_from_slice("\nlast assertion: 数据 😀 failed\n".as_bytes());
        let mut stderr = b"discarded stderr prefix\n".to_vec();
        stderr.extend_from_slice("診断😀".repeat(TAIL_BYTES).as_bytes());
        // A truncated UTF-8 sequence remains visible through lossy decoding.
        stderr.extend_from_slice(&[0xf0, 0x9f]);
        stderr.extend_from_slice(b"\nlast panic from child\n");
        let rendered_stdout = tail(&stdout);
        let rendered_stderr = tail(&stderr);
        for rendered in [&rendered_stdout, &rendered_stderr] {
            assert!(rendered.len() <= TAIL_BYTES);
            assert!(rendered.chars().count() <= TAIL_BYTES);
            assert!(std::str::from_utf8(rendered.as_bytes()).is_ok());
            assert!(rendered.contains('\u{fffd}'));
            assert!(!rendered.contains("discarded"));
        }
        assert!(rendered_stdout.ends_with("last assertion: 数据 😀 failed\n"));
        assert!(rendered_stderr.ends_with("last panic from child\n"));
        let out = NativeChild {
            status: Status::Cancelled,
            code: None,
            ms: 30,
            stdout,
            stderr,
        };
        let message = child_error(&out, Path::new("removed-stage/run.log")).to_string();
        assert!(message.contains("Cancelled, None"));
        assert!(message.contains("last assertion: 数据 😀 failed"));
        assert!(message.contains("last panic from child"));
        assert!(message.len() <= 2 * TAIL_BYTES + 1024);
    }
}
