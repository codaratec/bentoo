// SPDX-License-Identifier: MIT
use super::*;
use serde_json::json;

struct Trap {
    port: u16,
    seen: Arc<std::sync::atomic::AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Trap {
    fn new() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = seen.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let worker = thread::spawn(move || {
            while !done.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        s.set_read_timeout(Some(Duration::from_millis(200)))
                            .unwrap();
                        let mut request = [0; 4096];
                        let _ = s.read(&mut request);
                        count.fetch_add(1, Ordering::AcqRel);
                        let _=s.write_all(b"HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5))
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            port,
            seen,
            stop,
            thread: Some(worker),
        }
    }
    fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}
impl Drop for Trap {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
    }
}

#[test]
#[ignore = "requires native Chrome; actual cross-site frame-ancestors, CORS/CSRF headers, dual CSP enforcement and hot deployment"]
fn chrome_enforces_real_three_sites_and_both_appended_csp_policies() {
    let f = fixture();
    let trap = Trap::new();
    let mut s = start(&root(), &Options::new(&f.path)).unwrap();
    let library_html = format!(
        r#"<!doctype html><title>library</title><script>window.frameMessages=[];addEventListener('message',e=>frameMessages.push({{origin:e.origin,data:e.data}}))</script><iframe src='{}/frame.html'></iframe>"#,
        s.frame
    );
    let frame_html="<!doctype html><title>frame</title><script>parent.postMessage({kind:'real-frame',site:location.hostname},'*')</script>";
    fs::write(f.path.join("library/index.html"), library_html).unwrap();
    fs::write(f.path.join("frame/frame.html"), frame_html).unwrap();
    let frame_policy=format!("/frame.html\n  Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; frame-ancestors {}\n",s.library);
    fs::write(f.path.join("frame/_headers"), &frame_policy).unwrap();
    fs::write(f.path.join("library/_headers"),format!("/\n  Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; frame-src {}; connect-src {}\n",s.frame,s.release)).unwrap();
    s.files
        .set("/releases/probe.json", b"{\"readOnly\":true}".to_vec())
        .unwrap();
    let browser = crate::browser::Browser::launch().unwrap();
    let mut page = browser.page().unwrap();
    page.command("Runtime.enable", json!({})).unwrap();
    page.command("Network.enable", json!({})).unwrap();
    page.command("Page.navigate", json!({"url":format!("{}/",s.library)}))
        .unwrap();
    page.wait("window.frameMessages?.some(m=>m.data.kind==='real-frame')")
        .unwrap();
    let site=page.evaluate("({host:location.hostname,child:frameMessages[0].data.site,origin:frameMessages[0].origin})").unwrap();
    assert_eq!(site["host"], "127.0.0.1");
    assert_eq!(site["child"], "localhost");
    assert_eq!(site["origin"], s.frame);
    let response=page.evaluate(&format!("(async()=>{{const r=await fetch({:?},{{method:'POST',body:'probe'}});return {{status:r.status,body:await r.json()}}}})()",format!("{}/releases/probe.json",s.release))).unwrap();
    assert_eq!(response["status"], 200);
    assert_eq!(response["body"]["readOnly"], true);
    let observations = s.observations().unwrap();
    let cross_frame = observations
        .iter()
        .find(|o| o.site == Site::Frame && o.target == "/frame.html")
        .unwrap();
    assert_eq!(cross_frame.headers["sec-fetch-site"], "cross-site");
    let release_request = observations
        .iter()
        .find(|o| o.site == Site::Release && o.method == "POST")
        .unwrap();
    assert_eq!(release_request.headers["origin"], s.library);
    assert_eq!(release_request.headers["sec-fetch-site"], "same-site");
    // The release origin has a different port; the frame has a different SITE.
    // A hostile release page cannot frame the protected localhost page.
    let evil = format!(
        r#"<!doctype html><title>evil</title><script>window.childMessages=[];addEventListener('message',e=>childMessages.push(e.data))</script><iframe src='{}/frame.html'></iframe>"#,
        s.frame
    );
    s.files
        .set("/releases/evil.html", evil.into_bytes())
        .unwrap();
    page.command(
        "Page.navigate",
        json!({"url":format!("{}/releases/evil.html",s.release)}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'&&Array.isArray(window.childMessages)")
        .unwrap();
    assert_eq!(
        page.evaluate("new Promise(r=>setTimeout(()=>r(childMessages.length),250))")
            .unwrap(),
        0
    );
    // Real negative control: weakening only the header makes the same page run.
    fs::write(
        f.path.join("frame/_headers"),
        "/frame.html\n  Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'\n",
    )
    .unwrap();
    page.command(
        "Page.navigate",
        json!({"url":format!("{}/releases/evil.html?mutant=1",s.release)}),
    )
    .unwrap();
    page.wait("window.childMessages?.some(m=>m.kind==='real-frame')")
        .unwrap();
    fs::write(f.path.join("frame/_headers"), frame_policy).unwrap();
    let probe = format!(
        r#"<!doctype html><title>csp</title><script>window.probe='pending';fetch('{}/trap').then(r=>r.text()).then(()=>probe='allowed',()=>probe='blocked')</script>"#,
        trap.origin()
    );
    fs::write(f.path.join("library/probe.html"), probe).unwrap();
    let permissive=format!("/probe.html\n  Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; connect-src {}\n",trap.origin());
    fs::write(
        f.path.join("library/_headers"),
        format!("/*\n  Content-Security-Policy: connect-src 'none'\n{permissive}"),
    )
    .unwrap();
    let response = ask(&s.library, "GET", "/probe.html");
    assert!(response.headers["content-security-policy"].contains(", default-src"));
    page.command(
        "Page.navigate",
        json!({"url":format!("{}/probe.html",s.library)}),
    )
    .unwrap();
    page.wait("window.probe==='blocked'").unwrap();
    assert_eq!(trap.seen.load(Ordering::Acquire), 0);
    // Second real negative control: drop one appended policy, actual trap sees it.
    fs::write(f.path.join("library/_headers"), permissive).unwrap();
    page.command(
        "Page.navigate",
        json!({"url":format!("{}/probe.html?mutant=1",s.library)}),
    )
    .unwrap();
    page.wait("window.probe==='allowed'").unwrap();
    assert_eq!(trap.seen.load(Ordering::Acquire), 1);
    // Match the original async slow-status seam's actual three-second latency.
    s.files
        .set_slow(
            "/releases/slow.json",
            b"{\"slow\":true}".to_vec(),
            Duration::from_secs(3),
        )
        .unwrap();
    fs::write(f.path.join("library/_headers"),format!("/probe.html\n  Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; connect-src {}\n",s.release)).unwrap();
    fs::write(
        f.path.join("library/probe.html"),
        "<!doctype html><title>slow</title>",
    )
    .unwrap();
    page.command(
        "Page.navigate",
        json!({"url":format!("{}/probe.html?hot=2",s.library)}),
    )
    .unwrap();
    page.wait("document.title==='slow'").unwrap();
    let before = Instant::now();
    assert_eq!(
        page.evaluate(&format!(
            "fetch({:?}).then(r=>r.json()).then(x=>x.slow)",
            format!("{}/releases/slow.json", s.release)
        ))
        .unwrap(),
        true
    );
    assert!(before.elapsed() >= Duration::from_millis(2900));
    let ports =
        [&s.library, &s.frame, &s.release].map(|o| reqwest::Url::parse(o).unwrap().port().unwrap());
    s.stop().unwrap();
    for port in ports {
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
    }
}
