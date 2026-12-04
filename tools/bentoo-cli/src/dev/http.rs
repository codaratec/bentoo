// SPDX-License-Identifier: MIT
use super::*;
use crate::home_web_serve::{read_local_request, respond_local, Headers};
use std::{
    collections::BTreeMap,
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const CLIENT_PATH: &str = "/__bentoo_dev/client.js";
pub(super) fn decorate(html: &str, generation: u64) -> io::Result<String> {
    if html.contains(CLIENT_PATH) || html.contains("id=\"__bentoo_dev_status\"") {
        return Err(invalid(
            "application HTML already contains native development metadata",
        ));
    }
    let head = html
        .to_ascii_lowercase()
        .find("</head>")
        .ok_or_else(|| invalid("development HTML has no head close"))?;
    let mut result = html.to_owned();
    result.insert_str(head, &format!(concat!("<script src=\"/__bentoo_dev/client.js\" data-bento-transient=\"native-dev\" data-bentoo-dev-generation=\"{}\">", "</scr", "ipt>\n"), generation));
    Ok(result)
}
fn placeholder() -> String {
    "<!doctype html><html><head><meta charset=utf-8><title>bentoo native development</title></head><body><p>Waiting for the first successful native build.</p></body></html>".into()
}
pub(super) struct Server {
    pub address: SocketAddr,
    cancel: Arc<AtomicBool>,
    active: Arc<Mutex<BTreeMap<u64, TcpStream>>>,
    failure: Arc<Mutex<Option<String>>>,
    accept: Option<JoinHandle<()>>,
    workers: Vec<JoinHandle<()>>,
}
impl Server {
    pub fn start(
        options: &options::Options,
        state: Shared,
        cancel: Arc<AtomicBool>,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind(SocketAddr::new(options.host, options.port))?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let active = Arc::new(Mutex::new(BTreeMap::new()));
        let failure = Arc::new(Mutex::new(None));
        let ids = Arc::new(AtomicU64::new(1));
        let (sender, receiver) = mpsc::sync_channel::<TcpStream>(16);
        let receiver = Arc::new(Mutex::new(receiver));
        let mut workers = Vec::new();
        for _ in 0..4 {
            let receiver = Arc::clone(&receiver);
            let state = Arc::clone(&state);
            let cancel = Arc::clone(&cancel);
            let active = Arc::clone(&active);
            let ids = Arc::clone(&ids);
            workers.push(thread::spawn(move || {
                while !cancel.load(Ordering::Acquire) {
                    let stream = match receiver
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_millis(100))
                    {
                        Ok(stream) => stream,
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    };
                    let mut stream = stream;
                    let id = ids.fetch_add(1, Ordering::Relaxed);
                    if let Ok(copy) = stream.try_clone() {
                        active.lock().unwrap().insert(id, copy);
                    }
                    if cancel.load(Ordering::Acquire) {
                        let _ = stream.shutdown(Shutdown::Both);
                    } else {
                        let _ = connection(&mut stream, address, &state);
                    }
                    active.lock().unwrap().remove(&id);
                }
            }));
        }
        let accept_cancel = Arc::clone(&cancel);
        let accept_failure = Arc::clone(&failure);
        let accept = thread::spawn(move || {
            while !accept_cancel.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => match sender.try_send(stream) {
                        Ok(()) => {}
                        Err(mpsc::TrySendError::Full(returned)) => {
                            stream = returned;
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                            let _ = respond_local(
                                &mut stream,
                                503,
                                &Headers::new(),
                                b"Development server is busy.",
                                false,
                            );
                        }
                        Err(mpsc::TrySendError::Disconnected(_)) => break,
                    },
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10))
                    }
                    Err(error) => {
                        *accept_failure.lock().unwrap() = Some(error.to_string());
                        accept_cancel.store(true, Ordering::Release);
                        break;
                    }
                }
            }
        });
        Ok(Self {
            address,
            cancel,
            active,
            failure,
            accept: Some(accept),
            workers,
        })
    }
    pub fn stop(mut self) -> io::Result<()> {
        self.shutdown()
    }
    fn shutdown(&mut self) -> io::Result<()> {
        self.cancel.store(true, Ordering::Release);
        for stream in self.active.lock().map_err(invalid)?.values() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        if let Some(accept) = self.accept.take() {
            accept
                .join()
                .map_err(|_| invalid("development accept thread panicked"))?;
        }
        for worker in self.workers.drain(..) {
            worker
                .join()
                .map_err(|_| invalid("development HTTP worker panicked"))?;
        }
        if let Some(error) = self.failure.lock().map_err(invalid)?.take() {
            return Err(invalid(format!(
                "native development listener failed: {error}"
            )));
        }
        Ok(())
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

fn connection(stream: &mut TcpStream, address: SocketAddr, shared: &Shared) -> io::Result<()> {
    let request = match read_local_request(stream) {
        Ok(request) => request,
        Err(_) => return respond_local(stream, 400, &Headers::new(), b"Invalid request.", false),
    };
    let mut headers = Headers::from([
        ("cache-control".into(), "no-store".into()),
        ("x-content-type-options".into(), "nosniff".into()),
        ("content-type".into(), "text/plain; charset=utf-8".into()),
    ]);
    let head = request.method == "HEAD";
    let hosts = request
        .raw_headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("host"))
        .collect::<Vec<_>>();
    if hosts.len() != 1
        || ![address.to_string(), format!("localhost:{}", address.port())]
            .iter()
            .any(|expected| hosts[0].1.eq_ignore_ascii_case(expected))
    {
        return respond_local(stream, 400, &headers, b"Unapproved development Host.", head);
    }
    if !matches!(request.method.as_str(), "GET" | "HEAD") {
        return respond_local(stream, 405, &headers, b"Use GET or HEAD.", head);
    }
    let path = request.target.split('?').next().unwrap_or("");
    match path {
        CLIENT_PATH => {
            headers.insert(
                "content-type".into(),
                "text/javascript; charset=utf-8".into(),
            );
            respond_local(stream, 200, &headers, include_bytes!("client.js"), head)
        }
        "/__bentoo_dev/status" => {
            headers.insert(
                "content-type".into(),
                "application/json; charset=utf-8".into(),
            );
            let status = shared.lock().map_err(invalid)?.status.clone();
            respond_local(stream, 200, &headers, &serde_json::to_vec(&status)?, head)
        }
        _ => {
            let state = shared.lock().map_err(invalid)?;
            let app = &state.status.app;
            if ![
                "/".to_string(),
                format!("/{app}/"),
                format!("/{app}/bentoo_{app}.bento.html"),
            ]
            .contains(&path.to_string())
            {
                return respond_local(stream, 404, &headers, b"Unknown development route.", head);
            }
            let generation = state.status.generation;
            let html = state.html.clone();
            drop(state);
            let status = if html.is_some() { 200 } else { 503 };
            let body = decorate(
                html.as_deref()
                    .map_or_else(placeholder, |text| text.to_string())
                    .as_str(),
                generation,
            )?;
            headers.insert("content-type".into(), "text/html; charset=utf-8".into());
            respond_local(stream, status, &headers, body.as_bytes(), head)
        }
    }
}
