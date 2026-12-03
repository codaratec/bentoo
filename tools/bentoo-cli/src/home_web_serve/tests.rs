// SPDX-License-Identifier: MIT
use super::*;
use crate::frontend;
use std::{
    fs,
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    thread,
    time::Instant,
};
#[path = "tests/browser.rs"]
mod browser;
#[path = "tests/oracle.rs"]
mod oracle;

fn root() -> PathBuf {
    crate::default_root().unwrap()
}
fn fixture() -> frontend::Stage {
    let s = frontend::Stage::new().unwrap();
    fs::create_dir(s.path.join("library")).unwrap();
    fs::create_dir(s.path.join("frame")).unwrap();
    fs::write(
        s.path.join("library/index.html"),
        "<!doctype html><p>library one</p>",
    )
    .unwrap();
    fs::write(
        s.path.join("library/404.html"),
        "<!doctype html><p>missing only</p>",
    )
    .unwrap();
    fs::write(s.path.join("library/_headers"),"# local fixture\n/*\n  X-Test: first\n/index.html\n  X-Test: second\n/asked\n  X-Asked: asked-only\n/404.html\n  X-Wrong: fallback-only\n").unwrap();
    fs::write(
        s.path.join("frame/frame.html"),
        "<!doctype html><p>frame</p>",
    )
    .unwrap();
    fs::write(
        s.path.join("frame/_headers"),
        "/frame.html\n  Content-Security-Policy: default-src 'none'\n",
    )
    .unwrap();
    s
}
#[derive(Debug, Clone)]
struct Reply {
    status: u16,
    headers: Headers,
    body: Vec<u8>,
}
fn raw(origin: &str, request: &str) -> Reply {
    let u = reqwest::Url::parse(origin).unwrap();
    let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, u.port().unwrap())).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(request.as_bytes()).unwrap();
    let mut bytes = vec![];
    s.read_to_end(&mut bytes).unwrap();
    let end = bytes.windows(4).position(|v| v == b"\r\n\r\n").unwrap();
    let text = bytes[..end]
        .iter()
        .map(|b| char::from(*b))
        .collect::<String>();
    let mut lines = text.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers = lines
        .map(|l| {
            let (k, v) = l.split_once(':').unwrap();
            (k.to_lowercase(), v.trim().into())
        })
        .collect();
    Reply {
        status,
        headers,
        body: bytes[end + 4..].to_vec(),
    }
}
fn ask(origin: &str, method: &str, path: &str) -> Reply {
    raw(
        origin,
        &format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\n\r\n",
            origin.strip_prefix("http://").unwrap()
        ),
    )
}

#[test]
fn cloudflare_rules_keep_file_order_case_and_javascript_whitespace() {
    let text="  Orphan: ignored\n# comment\n/*\n  X-Test: a\n\u{feff}X-Other: b\n/index.html\n  x-TEST: c\n  X-Test: d\n  invalid no colon\n";
    let r = parse_headers(text).unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!(
        headers_for(&r, "/index.html"),
        Headers::from([
            ("x-test".into(), "a, c, d".into()),
            ("x-other".into(), "b".into())
        ])
    );
    assert_eq!(headers_for(&r, "/other")["x-test"], "a");
    let crlf = parse_headers("/*\r\n  X-Test: nonempty\r\n  X-Empty: \r\n").unwrap();
    assert_eq!(crlf[0].headers, vec![("X-Empty".into(), String::new())]);
    for name in ["__proto__", "Constructor", "CONSTRUCTOR"] {
        assert!(parse_headers(&format!("/*\n  {name}: x\n")).is_err());
    }
    assert_eq!(
        parse_headers("\u{85}/not-js-whitespace\n  X: y\n").unwrap()[0].pattern,
        "\u{85}/not-js-whitespace"
    );
}
#[test]
fn absent_deployment_is_read_only_then_hot_deploys_and_refuses_replaced_site_links() {
    let stage = frontend::Stage::new().unwrap();
    let dist = stage.path.join("unbuilt");
    let dangling = stage.path.join("dangling-deploy");
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(stage.path.join("never-created"), &dangling).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(stage.path.join("never-created"), &dangling).unwrap();
    assert!(start(&root(), &Options::new(dangling)).is_err());
    let mut s = start(&root(), &Options::new(&dist)).unwrap();
    assert!(!dist.exists());
    assert_eq!(ask(&s.library, "GET", "/").status, 404);
    assert_eq!(ask(&s.frame, "GET", "/frame.html").status, 404);
    assert!(!dist.exists());
    fs::create_dir_all(dist.join("library")).unwrap();
    fs::create_dir(dist.join("frame")).unwrap();
    fs::write(dist.join("library/index.html"), "arrived library").unwrap();
    fs::write(dist.join("frame/frame.html"), "arrived frame").unwrap();
    fs::write(
        dist.join("frame/_headers"),
        "/frame.html\n  X-Deploy: arrived\n",
    )
    .unwrap();
    assert_eq!(ask(&s.library, "GET", "/").body, b"arrived library");
    let frame = ask(&s.frame, "GET", "/frame.html");
    assert_eq!(frame.body, b"arrived frame");
    assert_eq!(frame.headers["x-deploy"], "arrived");
    fs::remove_dir_all(dist.join("frame")).unwrap();
    let outside = stage.path.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("frame.html"), "never expose this").unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(&outside, dist.join("frame")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, dist.join("frame")).unwrap();
    assert_eq!(ask(&s.frame, "GET", "/frame.html").status, 500);
    #[cfg(windows)]
    {
        fs::remove_dir(dist.join("frame")).unwrap();
        junction(&dist.join("frame"), &outside);
        assert_eq!(ask(&s.frame, "GET", "/frame.html").status, 500);
        fs::remove_dir(dist.join("frame")).unwrap();
    }
    assert_eq!(
        fs::read_to_string(outside.join("frame.html")).unwrap(),
        "never expose this"
    );
    s.stop().unwrap();
}

#[cfg(windows)]
fn junction(link: &Path, target: &Path) {
    use std::{
        ffi::c_void,
        os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    };
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn DeviceIoControl(
            handle: *mut c_void,
            code: u32,
            input: *const c_void,
            input_len: u32,
            output: *mut c_void,
            output_len: u32,
            returned: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
    }
    fs::create_dir(link).unwrap();
    let target = target.canonicalize().unwrap();
    let text = target.to_string_lossy();
    let plain = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let substitute = format!(r"\??\{plain}").encode_utf16().collect::<Vec<_>>();
    let print = std::ffi::OsStr::new(plain)
        .encode_wide()
        .collect::<Vec<_>>();
    let mut data = Vec::new();
    data.extend_from_slice(&0xa0000003u32.to_le_bytes());
    data.extend_from_slice(&((8 + (substitute.len() + print.len() + 2) * 2) as u16).to_le_bytes());
    data.extend_from_slice(&0u16.to_le_bytes());
    for value in [
        0,
        (substitute.len() * 2) as u16,
        ((substitute.len() + 1) * 2) as u16,
        (print.len() * 2) as u16,
    ] {
        data.extend_from_slice(&value.to_le_bytes());
    }
    for value in substitute.into_iter().chain([0]).chain(print).chain([0]) {
        data.extend_from_slice(&value.to_le_bytes());
    }
    let handle = fs::OpenOptions::new()
        .write(true)
        .custom_flags(0x02000000 | 0x00200000)
        .open(link)
        .unwrap();
    let mut returned = 0;
    // SAFETY: live private directory handle and bounded mount-point reparse
    // buffer with the documented relative offsets and UTF-16 terminators.
    let ok = unsafe {
        DeviceIoControl(
            handle.as_raw_handle(),
            0x900a4,
            data.as_ptr().cast(),
            data.len() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    assert_ne!(ok, 0, "{}", io::Error::last_os_error());
}

#[test]
#[cfg(windows)]
fn verbatim_raw_separators_do_not_hide_junctions_or_relative_components() {
    let stage = frontend::Stage::new().unwrap();
    let canonical = stage.path.canonicalize().unwrap();
    fs::create_dir_all(canonical.join("real").join("child")).unwrap();
    fs::create_dir_all(canonical.join("outside").join("anchor")).unwrap();
    junction(
        &canonical.join("link"),
        &canonical.join("outside").join("anchor"),
    );
    // Construct from the raw string. Path::join/push on a verbatim prefix may
    // normalize the very evidence this negative control must keep visible.
    let raw = |tail: &str| PathBuf::from(format!("{}\\{tail}", canonical.display()));
    files::deployment(&raw("real/child")).unwrap();
    for tail in [
        "link/../real",
        "link/./",
        "real/../real/child",
        "real/./child",
    ] {
        let path = raw(tail);
        assert!(
            files::deployment(&path).is_err(),
            "hidden verbatim component accepted: {}",
            path.display()
        );
        assert!(
            files::root(&path).is_err(),
            "canonicalization erased a hidden component"
        );
    }
    assert!(start(&root(), &Options::new(raw("link/../real"))).is_err());
    fs::remove_dir(canonical.join("link")).unwrap();
}

#[test]
fn verified_build_input_reader_keeps_bytes_and_distinguishes_missing_directory_limit_and_reparse() {
    let stage = frontend::Stage::new().unwrap();
    let canonical = stage.path.canonicalize().unwrap();
    let body = [0xef, 0xbb, 0xbf, 0, 0xff, 0x80];
    let file = canonical.join("input.bin");
    fs::write(&file, body).unwrap();
    assert_eq!(
        read_verified_file(&file, body.len() as u64).unwrap(),
        Some(body.to_vec())
    );
    assert!(read_verified_file(&file, body.len() as u64 - 1).is_err());
    let empty = canonical.join("empty.bin");
    fs::write(&empty, []).unwrap();
    assert_eq!(read_verified_file(&empty, 0).unwrap(), Some(vec![]));
    let missing = canonical.join("missing.bin");
    assert_eq!(read_verified_file(&missing, 16).unwrap(), None);
    assert!(!missing.exists());
    assert_eq!(
        read_verified_file(&canonical.join("absent-dir").join("missing.bin"), 16).unwrap(),
        None
    );
    assert!(!canonical.join("absent-dir").exists());
    assert!(read_verified_file(&canonical, 16).is_err());
    assert!(read_verified_file(Path::new("input.bin"), 16).is_err());
    let linked = canonical.join("linked.bin");
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(&file, &linked).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&file, &linked).unwrap();
    assert!(read_verified_file(&linked, 16).is_err());
    let dangling = canonical.join("dangling.bin");
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(&missing, &dangling).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&missing, &dangling).unwrap();
    assert!(
        read_verified_file(&dangling, 16).is_err(),
        "dangling links must not be treated as absent inputs"
    );
    #[cfg(windows)]
    {
        let direct = canonical.join("direct");
        fs::create_dir(&direct).unwrap();
        fs::write(direct.join("input.bin"), body).unwrap();
        let reparse = canonical.join("junction");
        junction(&reparse, &direct);
        assert!(read_verified_file(&reparse.join("input.bin"), 16).is_err());
        let raw = PathBuf::from(format!("{}\\junction/../input.bin", canonical.display()));
        assert!(read_verified_file(&raw, 16).is_err());
        fs::remove_dir(reparse).unwrap();
    }
    assert_eq!(fs::read(&file).unwrap(), body);
}
#[test]
fn actual_tcp_hot_files_headers_404_head_methods_and_generic_frame_paths() {
    let f = fixture();
    let mut s = start(&root(), &Options::new(&f.path)).unwrap();
    let p = ask(&s.library, "GET", "/");
    assert_eq!(p.status, 200);
    assert!(p.body.ends_with(b"library one</p>"));
    assert_eq!(p.headers["x-test"], "first");
    fs::write(f.path.join("library/latin.html"), "Latin-1").unwrap();
    fs::write(f.path.join("library/_headers"),"/*\n  X-Test: first\n/index.html\n  X-Test: second\n/asked\n  X-Asked: asked-only\n/404.html\n  X-Wrong: fallback-only\n/latin.html\n  X-Label: résumé\n").unwrap();
    assert_eq!(
        ask(&s.library, "GET", "/latin.html").headers["x-label"],
        "résumé"
    );
    assert_eq!(
        ask(&s.library, "GET", "/index.html?cache=1").headers["x-test"],
        "first, second"
    );
    let missing = ask(&s.library, "GET", "/asked");
    assert_eq!(missing.status, 404);
    assert_eq!(missing.headers["x-asked"], "asked-only");
    assert!(!missing.headers.contains_key("x-wrong"));
    assert!(missing.body.ends_with(b"missing only</p>"));
    let head = ask(&s.library, "HEAD", "/asked");
    assert!(head.body.is_empty());
    assert_eq!(
        head.headers["content-length"],
        missing.body.len().to_string()
    );
    assert_eq!(ask(&s.library, "POST", "/").status, 405);
    assert_eq!(ask(&s.frame, "OPTIONS", "/frame.html").status, 405);
    assert_eq!(ask(&s.frame, "GET", "/").status, 404);
    assert!(ask(&s.frame, "GET", "/missing").body.is_empty());
    fs::write(f.path.join("frame/probe.html"), b"adversarial new page").unwrap();
    assert_eq!(
        ask(&s.frame, "GET", "/probe.html").body,
        b"adversarial new page"
    );
    for (name, mime) in [
        ("a.json", "application/json"),
        ("a.js", "text/javascript"),
        ("a.webmanifest", "application/manifest+json"),
        ("a.png", "image/png"),
        ("a.dat", "application/octet-stream"),
        (".json", "application/octet-stream"),
    ] {
        fs::write(f.path.join("library").join(name), [0, 1, 255]).unwrap();
        let p = ask(&s.library, "GET", &format!("/{name}"));
        assert_eq!(p.body, [0, 1, 255]);
        assert_eq!(p.headers["content-type"], mime);
    }
    fs::remove_dir_all(f.path.join("library")).unwrap();
    fs::create_dir(f.path.join("library")).unwrap();
    fs::write(f.path.join("library/index.html"), "deployed two").unwrap();
    fs::write(f.path.join("library/_headers"), "/\n  X-Test: deployed\n").unwrap();
    let next = ask(&s.library, "GET", "/");
    assert_eq!(next.body, b"deployed two");
    assert_eq!(next.headers["x-test"], "deployed");
    let obs = s.observations().unwrap();
    assert!(obs
        .iter()
        .any(|r| r.site == Site::Frame && r.target == "/probe.html"));
    assert!(obs.iter().any(|r| r.method == "POST"));
    assert_eq!(s.take_observations().unwrap().len(), obs.len());
    assert!(s.observations().unwrap().is_empty());
    s.stop().unwrap();
}
#[test]
fn release_map_directory_all_methods_request_plans_and_exact_bytes() {
    let f = fixture();
    let r = frontend::Stage::new().unwrap();
    fs::create_dir(r.path.join("slides")).unwrap();
    fs::write(r.path.join("slides/history.json"), [0, 255, 1]).unwrap();
    fs::write(r.path.join("ignored-root.txt"), b"not an app").unwrap();
    let mut opts = Options::new(&f.path);
    opts.releases = Some(r.path.clone());
    let seen = Arc::new(Mutex::new(vec![]));
    let observed = seen.clone();
    opts.on_request = Some(Arc::new(move |r| observed.lock().unwrap().push(r.clone())));
    let mut s = start(&root(), &opts).unwrap();
    let p = ask(&s.release, "GET", "/releases/slides/history.json?fresh=1");
    assert_eq!(p.status, 200);
    assert_eq!(p.body, [0, 255, 1]);
    assert_eq!(p.headers["content-type"], "application/json");
    assert_eq!(p.headers["access-control-allow-origin"], "*");
    assert_eq!(p.headers["cache-control"], "no-store");
    fs::write(r.path.join("slides/history.json"), "not reloaded").unwrap();
    assert_eq!(
        ask(&s.release, "GET", "/releases/slides/history.json").body,
        [0, 255, 1]
    );
    s.files
        .set("/releases/slides/history.json", b"changed".to_vec())
        .unwrap();
    assert_eq!(
        ask(&s.release, "HEAD", "/releases/slides/history.json").headers["content-length"],
        "7"
    );
    assert!(ask(&s.release, "HEAD", "/releases/slides/history.json")
        .body
        .is_empty());
    for method in ["POST", "PUT", "DELETE", "PATCH", "TRACE", "PROPFIND"] {
        assert_eq!(
            ask(&s.release, method, "/releases/slides/history.json").body,
            b"changed"
        );
    }
    let option = ask(&s.release, "OPTIONS", "/releases/missing.json");
    assert_eq!(option.status, 204);
    assert!(option.body.is_empty());
    assert_eq!(option.headers["access-control-allow-origin"], "*");
    let planned = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let called = planned.clone();
    s.files
        .set_handler(
            "/releases/options",
            Arc::new(move |_| {
                called.fetch_add(1, Ordering::AcqRel);
                Ok(ResponsePlan::delayed(
                    b"not sent".to_vec(),
                    Duration::from_millis(30),
                ))
            }),
        )
        .unwrap();
    let before = Instant::now();
    assert_eq!(ask(&s.release, "OPTIONS", "/releases/options").status, 204);
    assert!(before.elapsed() >= Duration::from_millis(25));
    assert_eq!(planned.load(Ordering::Acquire), 1);
    s.files
        .set_handler(
            "/releases/request.json",
            Arc::new(|r| {
                Ok(ResponsePlan::bytes(format!(
                    "{} {} {}",
                    r.method,
                    r.target,
                    r.headers.get("x-probe").map_or("", String::as_str)
                )))
            }),
        )
        .unwrap();
    let p=raw(&s.release,&format!("POST /releases/request.json?q=1 HTTP/1.1\r\nHost: {}\r\nX-Probe: yes\r\nContent-Length: 4\r\n\r\ndata",s.release.strip_prefix("http://").unwrap()));
    assert_eq!(p.body, b"POST /releases/request.json?q=1 yes");
    s.files.remove("/releases/slides/history.json").unwrap();
    assert_eq!(
        ask(&s.release, "GET", "/releases/slides/history.json").status,
        404
    );
    assert_eq!(s.observations().unwrap().len(), seen.lock().unwrap().len());
    for path in [
        "/outside",
        "/releases/../secret",
        "/releases/a//b",
        "/releases/a%2fb",
    ] {
        assert!(s.files.set(path, vec![]).is_err());
    }
    assert!(s
        .files
        .set_slow("/releases/long", vec![], Duration::from_secs(61))
        .is_err());
    s.stop().unwrap();
}
#[test]
fn slow_gate_cancellation_teardown_and_failed_partial_start_release_every_port() {
    let f = fixture();
    let mut s = start(&root(), &Options::new(&f.path)).unwrap();
    let gate = Gate::new();
    s.files
        .set_plan(
            "/releases/gate",
            ResponsePlan {
                gate: Some(gate.clone()),
                ..ResponsePlan::bytes(b"gated".to_vec())
            },
        )
        .unwrap();
    let o = s.release.clone();
    let response = thread::spawn(move || ask(&o, "GET", "/releases/gate"));
    let start = Instant::now();
    while s.observations().unwrap().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(5));
    }
    gate.release();
    assert_eq!(response.join().unwrap().body, b"gated");
    s.files
        .set_slow("/releases/slow", b"later".to_vec(), Duration::from_secs(60))
        .unwrap();
    let p = reqwest::Url::parse(&s.release).unwrap().port().unwrap();
    let mut socket = TcpStream::connect((Ipv4Addr::LOCALHOST, p)).unwrap();
    socket
        .write_all(format!("GET /releases/slow HTTP/1.1\r\nHost: 127.0.0.1:{p}\r\n\r\n").as_bytes())
        .unwrap();
    let start = Instant::now();
    while s.observations().unwrap().len() < 2 {
        assert!(start.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(5));
    }
    let ports =
        [&s.library, &s.frame, &s.release].map(|o| reqwest::Url::parse(o).unwrap().port().unwrap());
    let start = Instant::now();
    s.stop().unwrap();
    assert!(start.elapsed() < Duration::from_secs(2));
    for port in ports {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
        drop(listener);
    }
    let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut opts = Options::new(&f.path);
    opts.ports = Ports {
        library: ports[0],
        frame: occupied.local_addr().unwrap().port(),
        release: 0,
    };
    assert!(start_with_map(&root(), &opts, ReleaseMap::new()).is_err());
    let _reused = TcpListener::bind((Ipv4Addr::LOCALHOST, ports[0])).unwrap();
}
#[test]
fn malformed_http_wrong_hosts_private_paths_links_and_unsafe_headers_fail_closed() {
    let f = fixture();
    let mut s = start(&root(), &Options::new(&f.path)).unwrap();
    assert_eq!(
        raw(&s.library, "GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n").status,
        421
    );
    let host = s.library.strip_prefix("http://").unwrap();
    for line in [
        "BOGUS / HTTP/1.1",
        "GET http://evil.example/ HTTP/1.1",
        "GET / HTTP/3.0",
    ] {
        assert_eq!(
            raw(&s.library, &format!("{line}\r\nHost: {host}\r\n\r\n")).status,
            400
        );
    }
    for path in ["/_headers", "/%5c..%5csecret", "/a..b", "/no-such-file"] {
        assert_ne!(ask(&s.library, "GET", path).status, 200);
    }
    fs::write(f.path.join("outside.html"), "secret").unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(
        f.path.join("outside.html"),
        f.path.join("library/link.html"),
    )
    .unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        f.path.join("outside.html"),
        f.path.join("library/link.html"),
    )
    .unwrap();
    let p = ask(&s.library, "GET", "/link.html");
    assert_eq!(p.status, 500);
    assert!(!p.body.windows(6).any(|w| w == b"secret"));
    fs::write(
        f.path.join("library/_headers"),
        "/\n  Content-Length: 999\n",
    )
    .unwrap();
    assert_eq!(ask(&s.library, "GET", "/").status, 500);
    for invalid in ["snowman ☃", "control \u{7f}", "break\rInjected: x"] {
        assert!(headers::validate(&Headers::from([("x-test".into(), invalid.into())])).is_err());
    }
    fs::write(f.path.join("library/_headers"), "/\n  X-Test: snowman ☃\n").unwrap();
    assert_eq!(ask(&s.library, "GET", "/").status, 500);
    s.stop().unwrap();
}
#[test]
fn full_source_pin_and_strict_cli_do_not_start_or_read_implicit_release_directories() {
    verify_source(&root()).unwrap();
    let f = fixture();
    fs::create_dir_all(f.path.join("home/web")).unwrap();
    fs::write(f.path.join(SOURCE), "changed").unwrap();
    assert!(verify_source(&f.path).is_err());
    let opts = cli_options(
        &["home-web-serve".into(), "--library".into(), "0".into()],
        &root(),
    )
    .unwrap()
    .1;
    assert_eq!(opts.ports.library, 0);
    assert!(opts.releases.is_none());
    for args in [
        vec!["--bind", "0.0.0.0"],
        vec!["--library", "-1"],
        vec!["--frame", "65536"],
        vec!["--dist"],
        vec!["--library", "0", "--library", "1"],
        vec!["--unknown", "x"],
    ] {
        let mut a = vec!["home-web-serve".into()];
        a.extend(args.iter().map(|s| s.to_string()));
        assert!(cli_options(&a, &root()).is_err());
    }
    assert!(free_ports(0).is_err());
    let ports = free_ports(3).unwrap();
    assert_eq!(
        ports
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
}
