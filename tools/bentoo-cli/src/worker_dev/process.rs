// SPDX-License-Identifier: MIT
//! One verified native workerd child in the existing owned OS process tree.
use super::*;
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
};
const LOG_LIMIT: usize = 8 << 20;
#[derive(Default)]
struct Capture {
    bytes: Vec<u8>,
    overflow: bool,
    failed: bool,
}
fn capture(
    mut stream: impl Read + Send + 'static,
) -> (Arc<Mutex<Capture>>, thread::JoinHandle<()>) {
    let output = Arc::new(Mutex::new(Capture::default()));
    let shared = Arc::clone(&output);
    let handle = thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    let Ok(mut target) = shared.lock() else { break };
                    let room = LOG_LIMIT.saturating_sub(target.bytes.len());
                    target.bytes.extend_from_slice(&buffer[..n.min(room)]);
                    target.overflow |= n > room;
                }
                Err(_) => {
                    if let Ok(mut target) = shared.lock() {
                        target.failed = true
                    }
                    break;
                }
            }
        }
    });
    (output, handle)
}
pub(super) struct Worker {
    child: Child,
    group: crate::check_runner::OwnedProcessGroup,
    stdout: Arc<Mutex<Capture>>,
    stderr: Arc<Mutex<Capture>>,
    readers: Vec<thread::JoinHandle<()>>,
    stopped: bool,
    log: PathBuf,
}
impl Worker {
    pub fn start(
        tool: &crate::worker_tools::VerifiedTool,
        config: &Path,
        address: std::net::SocketAddr,
        log: &Path,
    ) -> io::Result<Self> {
        tool.verify()?;
        let mut command = Command::new(&tool.executable);
        command
            .arg("serve")
            .arg("--experimental")
            // KJ's Win32 parser rejects Rust's verbatim prefix. The parent
            // already checked this exact direct object; change only spelling.
            .arg(crate::build_receipt::native_path(config))
            .arg("-s")
            .arg(format!("http={address}"))
            .current_dir(
                config
                    .parent()
                    .ok_or_else(|| invalid("Worker configuration parent missing"))?,
            )
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // No cloud credentials, cluster settings, SDK bootstrap hooks or Node
        // options cross this boundary. PATH keeps the caller's native denial
        // fixture visible during verification; no bundled subprocess is needed.
        for key in [
            "SYSTEMROOT",
            "WINDIR",
            "TEMP",
            "TMP",
            "PATH",
            "LANG",
            "LC_ALL",
            "BENTOO_NODE_DENY_LOG",
        ] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000 | 0x0000_0004);
        }
        let mut child = command.spawn()?;
        let group = match crate::check_runner::OwnedProcessGroup::new(&child) {
            Ok(group) => group,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        let (stdout, out_handle) = capture(
            child
                .stdout
                .take()
                .ok_or_else(|| invalid("Worker stdout missing"))?,
        );
        let (stderr, err_handle) = capture(
            child
                .stderr
                .take()
                .ok_or_else(|| invalid("Worker stderr missing"))?,
        );
        let mut worker = Self {
            child,
            group,
            stdout,
            stderr,
            readers: vec![out_handle, err_handle],
            stopped: false,
            log: log.to_path_buf(),
        };
        if let Err(error) = tool.verify() {
            let _ = worker.stop();
            return Err(error);
        }
        Ok(worker)
    }
    pub fn alive(&mut self) -> io::Result<bool> {
        for item in [&self.stdout, &self.stderr] {
            let target = item
                .lock()
                .map_err(|_| invalid("Worker log capture lock failed"))?;
            if target.overflow || target.failed {
                return Err(invalid(
                    "Worker native log capture exceeded its bound or failed",
                ));
            }
        }
        Ok(self.child.try_wait()?.is_none())
    }
    pub fn private_log(&self) -> &Path {
        &self.log
    }
    pub fn stop(&mut self) -> io::Result<()> {
        if self.stopped {
            return Ok(());
        }
        self.stopped = true;
        let stop = self.group.stop(&mut self.child);
        let wait = self.child.wait();
        for reader in self.readers.drain(..) {
            let _ = reader.join();
        }
        let mut logs = Vec::new();
        for (name, item) in [
            (b"stdout\n".as_slice(), &self.stdout),
            (b"\nstderr\n".as_slice(), &self.stderr),
        ] {
            logs.extend_from_slice(name);
            let capture = item
                .lock()
                .map_err(|_| invalid("Worker log capture lock failed"))?;
            logs.extend_from_slice(&capture.bytes);
        }
        // Runtime messages can include intentional local developer mail.
        // Retain them in the protected state instead of echoing secret data.
        fs::write(&self.log, logs)?;
        stop?;
        wait?;
        Ok(())
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
