// SPDX-License-Identifier: MIT
use super::*;
use std::{
    io::{Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{atomic::AtomicBool, Arc, Mutex},
    thread::JoinHandle,
};
pub(crate) struct Server {
    pub addr: SocketAddr,
    pub origin: String,
    pub url: String,
    stop: Arc<AtomicBool>,
    denied: Arc<Mutex<Vec<String>>>,
    overflow: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}
impl Server {
    pub fn new(html: String, policy: String) -> io::Result<Self> {
        if policy.contains(['\r', '\n']) {
            return Err(invalid("CSP header contains a line break"));
        }
        Self::start(Some((html, policy)))
    }
    pub fn deny() -> io::Result<Self> {
        Self::start(None)
    }
    pub fn denied(&self) -> io::Result<Vec<String>> {
        if self.overflow.load(Ordering::Acquire) {
            return Err(invalid("proof proxy request-log budget exceeded"));
        }
        Ok(self
            .denied
            .lock()
            .map_err(|_| invalid("proof proxy log is unavailable"))?
            .clone())
    }
    fn start(content: Option<(String, String)>) -> io::Result<Self> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let denied = Arc::new(Mutex::new(vec![]));
        let blocked = denied.clone();
        let overflow = Arc::new(AtomicBool::new(false));
        let overflowed = overflow.clone();
        let url = format!("http://{addr}/doc.bento.html");
        let route = url.clone();
        let worker = thread::spawn(move || {
            while !stopping.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ =
                            respond(&mut stream, content.as_ref(), &route, &blocked, &overflowed);
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => pause(10),
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            addr,
            origin: format!("http://{addr}/"),
            url,
            stop,
            denied,
            overflow,
            thread: Some(worker),
        })
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}
fn respond(
    stream: &mut TcpStream,
    content: Option<&(String, String)>,
    url: &str,
    denied: &Mutex<Vec<String>>,
    overflow: &AtomicBool,
) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut request = vec![];
    let mut buffer = [0; 1024];
    let deadline = Instant::now() + Duration::from_secs(2);
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        if Instant::now() >= deadline {
            return Err(invalid("proof request header timed out"));
        }
        let n = match stream.read(&mut buffer) {
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                continue
            }
            Err(e) => return Err(e),
        };
        if n == 0 {
            return Ok(());
        }
        request.extend_from_slice(&buffer[..n]);
        if request.len() > 16_384 {
            return Ok(());
        }
    }
    let request = std::str::from_utf8(&request).map_err(|_| invalid("non-UTF8 proof request"))?;
    let mut line = request
        .lines()
        .next()
        .unwrap_or("")
        .split_ascii_whitespace();
    let method = line.next().unwrap_or("");
    let path = line.next().unwrap_or("");
    let head = method == "HEAD";
    let allowed = content.is_some()
        && matches!(method, "GET" | "HEAD")
        && (path == "/doc.bento.html" || path == url);
    let (status, body, policy) = if allowed {
        let (html, policy) = content.unwrap();
        ("200 OK", html.as_bytes(), policy.as_str())
    } else {
        let mut log = denied
            .lock()
            .map_err(|_| invalid("proof proxy log failed"))?;
        if log.len() >= 4096
            || log
                .iter()
                .map(String::len)
                .sum::<usize>()
                .saturating_add(path.len())
                > 1_000_000
        {
            overflow.store(true, Ordering::Release);
        } else {
            log.push(path.to_string());
        }
        (
            "404 Not Found",
            b"Not found".as_slice(),
            "script-src 'none'",
        )
    };
    write!(stream,"HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Security-Policy: {policy}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",body.len())?;
    if !head {
        stream.write_all(body)?;
    }
    stream.flush()?;
    stream.shutdown(Shutdown::Write)?;
    Ok(())
}
