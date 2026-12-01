// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn cli_starts_native_server_on_an_automatic_loopback_port() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut running = Running(
        Command::new(env!("CARGO_BIN_EXE_bentoo"))
            .args(["serve", "--port", "0", "--root"])
            .arg(root)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    let stdout = running.0.stdout.take().unwrap();
    let (send, receive) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if send.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    let ready = receive
        .recv_timeout(Duration::from_secs(10))
        .expect("native CLI must report its bound address");
    let address = ready
        .strip_prefix("bentoo suite local preview: http://")
        .unwrap()
        .trim_end_matches('/');
    assert!(address.starts_with("127.0.0.1:"));
    let mut client = TcpStream::connect(address).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    client
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let mut response = String::new();
    client.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(response.contains("<html lang=\"en\">"));
    assert!(response.contains("src=\"/preview.mjs\""));
    drop(running);
    reader.join().unwrap();
}

#[test]
fn cli_rejects_invalid_ports_hosts_and_commands_before_listening() {
    for args in [
        vec!["serve", "--port", "80"],
        vec!["serve", "--port", "65536"],
        vec!["serve", "--port", "NaN"],
        vec!["serve", "--host", "0.0.0.0"],
        vec!["serve", "--root"],
        vec!["unknown"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_bentoo"))
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8(output.stderr)
            .unwrap()
            .starts_with("bentoo: "));
    }
    let output = Command::new(env!("CARGO_BIN_EXE_bentoo"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout)
        .unwrap()
        .contains("bentoo serve"));
}
