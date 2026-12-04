// SPDX-License-Identifier: MIT
//! Black-box native development over an owned source copy. No binary override,
//! Node runner, production key, or edit to the actual checkout is used.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Read},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn unique(prefix: &str) -> PathBuf {
    std::env::temp_dir().canonicalize().unwrap().join(format!(
        "{prefix}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}
fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_type().is_symlink() || metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}
struct Fixture {
    path: PathBuf,
    original: BTreeMap<PathBuf, String>,
    bytes: u64,
    dependencies: bool,
}
impl Fixture {
    fn new() -> Self {
        let path = unique("bentoo-native-dev-fixture");
        fs::create_dir(&path).unwrap();
        let mut fixture = Self {
            path,
            original: BTreeMap::new(),
            bytes: 0,
            dependencies: false,
        };
        let source = root();
        for directory in [
            "slides",
            "spaces",
            "dash",
            "type",
            "draw",
            "form",
            "mail",
            "talk",
            "kernel",
            "convert",
            "runtime",
            "tools/bentoo-cli/src",
            "home/local-preview",
        ] {
            fixture.copy(&source.join(directory), &fixture.path.join(directory));
        }
        fixture.dependencies = true;
        fixture.copy(
            &source.join("tools/bentoo-cli/.cache/node_modules"),
            &fixture.path.join("tools/bentoo-cli/.cache/node_modules"),
        );
        fixture.dependencies = false;
        for name in [
            "Cargo.toml",
            "Cargo.lock",
            "build.rs",
            "recipe_hash.rs",
            "native-tools.lock.json",
            "worker-tools.lock.json",
            "browser-assets.d.ts",
        ] {
            let relative = format!("tools/bentoo-cli/{name}");
            fixture.copy(&source.join(&relative), &fixture.path.join(&relative));
        }
        for name in ["package.json", "tsconfig.json", ".npmrc"] {
            if source.join(name).exists() {
                fixture.copy(&source.join(name), &fixture.path.join(name));
            }
        }
        fs::create_dir(fixture.path.join("scripts")).unwrap();
        for entry in fs::read_dir(source.join("scripts")).unwrap() {
            let entry = entry.unwrap();
            let metadata = fs::symlink_metadata(entry.path()).unwrap();
            if metadata.is_file() || entry.file_name() == "lib" {
                fixture.copy(
                    &entry.path(),
                    &fixture.path.join("scripts").join(entry.file_name()),
                );
            }
        }
        fixture
    }
    fn copy(&mut self, source: &Path, target: &Path) {
        let metadata = fs::symlink_metadata(source).unwrap();
        assert!(
            !linked(&metadata),
            "fixture source must not redirect: {}",
            source.display()
        );
        if metadata.is_dir() {
            fs::create_dir_all(target).unwrap();
            let mut entries = fs::read_dir(source)
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            entries.sort_by_key(|entry| entry.file_name());
            for entry in entries {
                let name = entry.file_name();
                let text = name.to_str().expect("UTF8 fixture source name");
                if !self.dependencies
                    && (matches!(
                        text,
                        ".git" | ".cache" | "target" | "node_modules" | "probe"
                    ) || text.starts_with("dist"))
                {
                    continue;
                }
                self.copy(&entry.path(), &target.join(name));
            }
        } else {
            assert!(metadata.is_file(), "fixture source must be regular");
            self.bytes += metadata.len();
            assert!(
                self.bytes <= 512 << 20 && self.original.len() < 50_000,
                "fixture source budget exceeded"
            );
            let before = fs::read(source).unwrap();
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::copy(source, target).unwrap();
            assert_eq!(hash(&fs::read(target).unwrap()), hash(&before));
            assert_eq!(fs::read(source).unwrap(), before);
            self.original.insert(source.to_owned(), hash(&before));
        }
    }
    fn verify_original(&self) {
        for (path, expected) in &self.original {
            assert_eq!(
                &hash(&fs::read(path).unwrap()),
                expected,
                "actual checkout changed at {}",
                path.display()
            );
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.path.parent() == Some(std::env::temp_dir().canonicalize().unwrap().as_path())
            && self
                .path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("bentoo-native-dev-fixture-")
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

struct Running {
    child: Child,
    base: String,
    logs: Arc<Mutex<Vec<String>>>,
    readers: Vec<thread::JoinHandle<()>>,
}
impl Running {
    fn start(fixture: &Fixture) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bentoo"));
        command
            .args(["dev", "--app", "form", "--port", "0", "--root"])
            .arg(&fixture.path)
            .env("CARGO_TARGET_DIR", fixture.path.join("runtime/target"))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn().unwrap();
        let logs = Arc::new(Mutex::new(Vec::new()));
        let (sender, receiver) = mpsc::channel();
        let mut readers = Vec::new();
        for pipe in [
            Box::new(child.stdout.take().unwrap()) as Box<dyn Read + Send>,
            Box::new(child.stderr.take().unwrap()),
        ] {
            let logs = Arc::clone(&logs);
            let sender = sender.clone();
            readers.push(thread::spawn(move || {
                for line in BufReader::new(pipe).lines() {
                    let line = line.unwrap();
                    let _ = sender.send(line.clone());
                    let mut log = logs.lock().unwrap();
                    if log.len() == 2000 {
                        log.remove(0);
                    }
                    log.push(line);
                }
            }));
        }
        drop(sender);
        let deadline = Instant::now() + Duration::from_secs(30);
        let base = loop {
            let line = receiver
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("native dev must report its loopback address");
            if let Some(address) = line.strip_prefix("bentoo/form native development: ") {
                break address.trim_end_matches('/').to_owned();
            }
        };
        assert!(base.starts_with("http://127.0.0.1:"));
        Self {
            child,
            base,
            logs,
            readers,
        }
    }
    fn status(&self) -> Value {
        let response = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap()
            .get(format!("{}/__bentoo_dev/status", self.base))
            .send()
            .unwrap();
        assert!(response.status().is_success());
        serde_json::from_str(&response.text().unwrap()).unwrap()
    }
    fn wait(&mut self, condition: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(20 * 60);
        loop {
            assert!(
                self.child.try_wait().unwrap().is_none(),
                "native dev exited: {:?}",
                self.logs.lock().unwrap()
            );
            let value = self.status();
            if condition(&value) {
                return value;
            }
            assert!(
                Instant::now() < deadline,
                "native development did not settle: {value}; {:?}",
                self.logs.lock().unwrap()
            );
            thread::sleep(Duration::from_millis(100));
        }
    }
    fn stop(&mut self) {
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn kill(pid: i32, signal: i32) -> i32;
            }
            assert_eq!(unsafe { kill(self.child.id() as i32, 2) }, 0);
        }
        #[cfg(windows)]
        {
            self.child.kill().unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                #[cfg(unix)]
                assert!(
                    status.success(),
                    "graceful Unix development cancellation failed: {status}"
                );
                #[cfg(windows)]
                let _ = status;
                break;
            }
            assert!(Instant::now() < deadline, "native development did not stop");
            thread::sleep(Duration::from_millis(25));
        }
        for reader in self.readers.drain(..) {
            reader.join().unwrap();
        }
        let address = self.base.strip_prefix("http://").unwrap();
        assert!(
            TcpStream::connect(address).is_err(),
            "stopped development listener remained open"
        );
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        for reader in self.readers.drain(..) {
            let _ = reader.join();
        }
    }
}

#[cfg(windows)]
mod process_observation {
    use super::*;
    use std::ffi::c_void;
    type Handle = *mut c_void;
    #[repr(C)]
    struct Entry {
        size: u32,
        usage: u32,
        pid: u32,
        heap: usize,
        module: u32,
        threads: u32,
        parent: u32,
        priority: i32,
        flags: u32,
        name: [u16; 260],
    }
    #[link(name = "Kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
        fn Process32FirstW(snapshot: Handle, entry: *mut Entry) -> i32;
        fn Process32NextW(snapshot: Handle, entry: *mut Entry) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
        fn CloseHandle(handle: Handle) -> i32;
    }
    pub(super) struct Observed(Handle);
    impl Observed {
        pub(super) fn require_stopped(&self) {
            assert_eq!(
                unsafe { WaitForSingleObject(self.0, 30_000) },
                0,
                "an actual observed native-build process survived its development owner"
            );
        }
    }
    impl Drop for Observed {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    // Same documented read-only Toolhelp/process-object primitives used by the
    // production supervisor. These handles observe exits; they never kill or
    // infer ownership of unrelated processes from an executable name.
    pub(super) fn children(parent: u32) -> Vec<Observed> {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let snapshot = unsafe { CreateToolhelp32Snapshot(2, 0) };
            assert_ne!(snapshot as isize, -1);
            let mut entries = Vec::new();
            let mut entry: Entry = unsafe { std::mem::zeroed() };
            entry.size = std::mem::size_of::<Entry>() as u32;
            let mut present = unsafe { Process32FirstW(snapshot, &mut entry) };
            while present != 0 {
                entries.push((entry.pid, entry.parent));
                assert!(entries.len() < 100_000);
                present = unsafe { Process32NextW(snapshot, &mut entry) };
            }
            unsafe {
                CloseHandle(snapshot);
            }
            let mut selected = std::collections::BTreeSet::from([parent]);
            loop {
                let before = selected.len();
                for (pid, owner) in &entries {
                    if selected.contains(owner) {
                        selected.insert(*pid);
                    }
                }
                if selected.len() == before {
                    break;
                }
                assert!(selected.len() < 256);
            }
            let mut processes = Vec::new();
            for pid in selected {
                if pid != parent {
                    let handle = unsafe { OpenProcess(0x0010_0000, 0, pid) };
                    if !handle.is_null() {
                        processes.push(Observed(handle));
                    }
                }
            }
            if !processes.is_empty() {
                return processes;
            }
            assert!(
                Instant::now() < deadline,
                "did not observe the actual native-build child before cancellation"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}
#[cfg(windows)]
fn observed_build_children(parent: u32) -> Vec<process_observation::Observed> {
    process_observation::children(parent)
}

struct Chrome {
    process: Child,
    profile: PathBuf,
    port: u16,
}
impl Chrome {
    fn start() -> Self {
        let executable = std::env::var_os("CHROME_PATH")
            .or_else(|| std::env::var_os("BENTO_CHROME"))
            .map(PathBuf::from)
            .or_else(|| {
                [
                    "C:/Program Files/Google/Chrome/Application/chrome.exe",
                    "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
                    "/usr/bin/google-chrome",
                    "/usr/bin/chromium",
                    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
                ]
                .iter()
                .map(PathBuf::from)
                .find(|path| path.is_file())
            })
            .expect("native Chrome required");
        let profile = unique("bentoo-native-dev-chrome");
        fs::create_dir(&profile).unwrap();
        let process = Command::new(executable)
            .args([
                "--headless=new",
                "--disable-gpu",
                "--no-first-run",
                "--no-default-browser-check",
                "--remote-debugging-port=0",
                "--allow-file-access-from-files",
                "--proxy-server=http://127.0.0.1:9",
                "--proxy-bypass-list=<-loopback>",
                "--disable-background-networking",
                "--disable-component-update",
                "--disable-quic",
            ])
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut chrome = Self {
            process,
            profile,
            port: 0,
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Ok(text) = fs::read_to_string(chrome.profile.join("DevToolsActivePort")) {
                if let Some(port) = text.lines().next().and_then(|line| line.parse().ok()) {
                    chrome.port = port;
                    return chrome;
                }
            }
            assert!(
                chrome.process.try_wait().unwrap().is_none(),
                "Chrome exited during startup"
            );
            assert!(Instant::now() < deadline, "Chrome startup timed out");
            thread::sleep(Duration::from_millis(50));
        }
    }
    fn page(&self, allowance: Option<String>) -> Page {
        let text = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap()
            .put(format!(
                "http://127.0.0.1:{}/json/new?about:blank",
                self.port
            ))
            .send()
            .unwrap()
            .text()
            .unwrap();
        let target: Value = serde_json::from_str(&text).unwrap();
        let (socket, _) =
            tungstenite::connect(target["webSocketDebuggerUrl"].as_str().unwrap()).unwrap();
        if let MaybeTlsStream::Plain(stream) = socket.get_ref() {
            stream
                .set_read_timeout(Some(Duration::from_secs(30)))
                .unwrap();
        }
        let mut page = Page {
            socket,
            next: 0,
            allowance,
            requests: Vec::new(),
            exceptions: Vec::new(),
        };
        for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
            page.command(method, json!({}));
        }
        page.command(
            "Fetch.enable",
            json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
        );
        page.command("Page.addScriptToEvaluateOnNewDocument", json!({"source":"window.__devWasmHashes=[];WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(t,a){const b=new Uint8Array(a[0]);void crypto.subtle.digest('SHA-256',b).then(h=>__devWasmHashes.push(Array.from(new Uint8Array(h),x=>x.toString(16).padStart(2,'0')).join('')));return Reflect.construct(t,a)}})"}));
        page
    }
}
impl Drop for Chrome {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        if self.profile.parent() == Some(std::env::temp_dir().canonicalize().unwrap().as_path())
            && self
                .profile
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("bentoo-native-dev-chrome-")
        {
            for _ in 0..20 {
                if fs::remove_dir_all(&self.profile).is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}
struct Page {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    next: u64,
    allowance: Option<String>,
    requests: Vec<String>,
    exceptions: Vec<Value>,
}
impl Page {
    fn send(&mut self, method: &str, params: Value) -> u64 {
        self.next += 1;
        let id = self.next;
        self.socket
            .send(Message::Text(
                json!({"id":id,"method":method,"params":params})
                    .to_string()
                    .into(),
            ))
            .unwrap();
        id
    }
    fn command(&mut self, method: &str, params: Value) -> Value {
        let id = self.send(method, params);
        loop {
            let message = self.socket.read().unwrap();
            let Message::Text(text) = message else {
                continue;
            };
            let value: Value = serde_json::from_str(&text).unwrap();
            if value["method"] == "Fetch.requestPaused" {
                let url = value["params"]["request"]["url"].as_str().unwrap();
                self.requests.push(url.into());
                assert!(self.requests.len() <= 10_000);
                let request = value["params"]["requestId"].clone();
                if self
                    .allowance
                    .as_ref()
                    .is_some_and(|prefix| url.starts_with(prefix))
                {
                    assert_eq!(value["params"]["request"]["method"], "GET");
                    let response = reqwest::blocking::Client::builder()
                        .no_proxy()
                        .timeout(Duration::from_secs(10))
                        .build()
                        .unwrap()
                        .get(url)
                        .send()
                        .unwrap();
                    let status = response.status().as_u16();
                    let mime = response
                        .headers()
                        .get("content-type")
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .to_owned();
                    let bytes = response.bytes().unwrap();
                    assert!(bytes.len() <= 64 << 20);
                    use base64::{engine::general_purpose::STANDARD, Engine};
                    self.send("Fetch.fulfillRequest", json!({"requestId":request,"responseCode":status,"responseHeaders":[{"name":"Content-Type","value":mime},{"name":"Cache-Control","value":"no-store"}],"body":STANDARD.encode(bytes)}));
                } else {
                    self.send(
                        "Fetch.failRequest",
                        json!({"requestId":request,"errorReason":"BlockedByClient"}),
                    );
                }
            }
            if value["method"] == "Runtime.exceptionThrown" {
                assert!(self.exceptions.len() < 1000);
                self.exceptions.push(value["params"].clone());
            }
            if value["method"] == "Page.javascriptDialogOpening" {
                self.send("Page.handleJavaScriptDialog", json!({"accept":true}));
            }
            if value["id"] == id {
                assert!(value.get("error").is_none(), "CDP {method}: {value}");
                return value["result"].clone();
            }
        }
    }
    fn eval(&mut self, expression: &str) -> Value {
        let value = self.command(
            "Runtime.evaluate",
            json!({"expression":expression,"awaitPromise":true,"returnByValue":true}),
        );
        assert!(
            value.get("exceptionDetails").is_none(),
            "browser expression failed: {value}"
        );
        value["result"]["value"].clone()
    }
    fn wait(&mut self, expression: &str) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.eval(expression) != true {
            assert!(
                Instant::now() < deadline,
                "browser condition did not settle: {expression}; exceptions {:?}",
                self.exceptions
            );
            thread::sleep(Duration::from_millis(50));
        }
    }
}

#[test]
fn actual_dev_cli_rejects_unsupported_arguments_without_starting_a_build() {
    for args in [
        vec!["dev"],
        vec!["dev", "--app", "form", "--host", "0.0.0.0"],
        vec!["dev", "--app", "form", "--port", "80"],
        vec!["dev", "--app", "form", "--app", "type"],
        vec!["dev", "--all"],
        vec!["dev", "--app", "form", "--vite"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_bentoo"))
            .args(&args)
            .output()
            .unwrap();
        assert!(!output.status.success(), "accepted {args:?}");
        assert!(String::from_utf8_lossy(&output.stderr).starts_with("bentoo: "));
        assert!(!String::from_utf8_lossy(&output.stdout).contains("building native generation"));
    }
    for name in [
        "BENTO_TEST_SEAL",
        "ESBUILD_BINARY_PATH",
        "NODE_OPTIONS",
        "NODE_PATH",
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_bentoo"))
            .args(["dev", "--app", "form", "--root"])
            .arg(root())
            .env(name, "1")
            .output()
            .unwrap();
        assert!(!output.status.success(), "ignored ambient {name}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(&format!("refuses ambient {name}"))
        );
        assert!(!String::from_utf8_lossy(&output.stdout).contains("building native generation"));
    }
}

#[test]
#[ignore = "requires native Rust/WASM tools, verified dependencies and Chrome; complete actual CLI rebuild/error/recover/save over an owned source copy"]
fn native_dev_build_error_recover_preserves_open_doc_and_offline_save() {
    let fixture = Fixture::new();
    let mut dev = Running::start(&fixture);
    let first = dev.wait(|s| s["ready"] == true && s["building"] == false && s["error"].is_null());
    assert_eq!(first["generation"], 1);
    let chrome = Chrome::start();
    let mut page = chrome.page(Some(format!("{}/", dev.base)));
    page.command("Page.navigate", json!({"url":format!("{}/", dev.base)}));
    page.wait("!!window.bento?.doc?.collect?.priv && !!document.getElementById('__bentoo_dev_status') && __devWasmHashes.length>0");
    assert_eq!(page.eval("document.documentElement.lang"), "en");
    // The renamed facade installs the runtime getter on the legacy published
    // object lazily. Reading bento.runtime before that alias is not its API.
    assert_eq!(page.eval("window.bentoo === window.bento"), true);
    assert_eq!(page.eval("window.bentoo.runtime.app"), "form");
    assert_eq!(page.eval("window.bentoo.runtime.backend"), "rust-wasm");
    let identity = page.eval("bento.doc.docId");
    assert!(identity.as_str().is_some_and(|id| !id.is_empty()));
    assert_eq!(page.eval("(()=>{window.__devOriginalPage='retained';const d=JSON.parse(JSON.stringify(bento.doc));d.title='unsaved native development fixture';return bento.loadDoc(d)})()"), true);
    let styles = fixture.path.join("form/src/main.ts");
    let original = fs::read(&styles).unwrap();
    let marker = fixture.path.join("form/src/native-dev-fixture.css");
    fs::write(&marker, ":root{--native-dev-fixture:1}").unwrap();
    let mut changed = original.clone();
    changed.extend_from_slice(b"\nimport './native-dev-fixture.css';\n");
    let edit = Instant::now();
    fs::write(&styles, &changed).unwrap();
    let begun = dev.wait(|s| s["attempt"].as_u64().unwrap() > first["attempt"].as_u64().unwrap());
    println!(
        "native dev detected source edit within {}ms (includes full content scan)",
        edit.elapsed().as_millis()
    );
    let newer = dev.wait(|s| {
        s["generation"].as_u64().unwrap() > first["generation"].as_u64().unwrap()
            && s["building"] == false
            && s["error"].is_null()
    });
    assert!(begun["attempt"].as_u64().unwrap() <= newer["attempt"].as_u64().unwrap());
    page.wait("document.querySelector('#__bentoo_dev_status button')?.hidden===false");
    assert_eq!(page.eval("__devOriginalPage"), "retained");
    assert_eq!(
        page.eval("bento.doc.title"),
        "unsaved native development fixture"
    );
    assert_eq!(page.eval("bento.doc.docId"), identity);
    let mut bad = changed.clone();
    bad.extend_from_slice(b"\nconst __nativeDevWrong: number = 'semantic-type-error';\n");
    fs::write(&styles, &bad).unwrap();
    let failed = dev.wait(|s| {
        s["error"].as_str().is_some_and(|e| e.contains("failed")) && s["building"] == false
    });
    assert_eq!(failed["generation"], newer["generation"]);
    assert_eq!(failed["html_sha256"], newer["html_sha256"]);
    page.wait(
        "document.getElementById('__bentoo_dev_status')?.textContent.includes('failed')===true",
    );
    assert_eq!(page.eval("__devOriginalPage"), "retained");
    assert_eq!(
        page.eval("bento.doc.title"),
        "unsaved native development fixture"
    );
    fs::write(&styles, &changed).unwrap();
    let recovered = dev.wait(|s| {
        s["error"].is_null()
            && s["building"] == false
            && s["attempt"].as_u64().unwrap() > failed["attempt"].as_u64().unwrap()
    });
    assert_eq!(recovered["generation"], newer["generation"]);
    assert_eq!(page.eval("__devOriginalPage"), "retained");
    assert_eq!(page.eval("bento.doc.docId"), identity);
    let saved = page.eval("bento.serializeAuto()");
    let saved = saved.as_str().unwrap();
    for forbidden in [
        "/__bentoo_dev/",
        "__bentoo_dev_status",
        "data-bentoo-dev-generation",
    ] {
        assert!(
            !saved.contains(forbidden),
            "save retained development metadata: {forbidden}"
        );
    }
    let offline = fixture.path.join("saved-development-form.bento.html");
    fs::write(&offline, saved).unwrap();
    assert_eq!(
        page.eval("Array.from(new Set(__devWasmHashes))"),
        json!([page.eval("window.bentoo.runtime.wasmSha256")])
    );
    page.eval("document.querySelector('#__bentoo_dev_status button').click();true");
    page.wait(&format!("document.querySelector('script[data-bentoo-dev-generation]')?.getAttribute('data-bentoo-dev-generation')==={}", json!(newer["generation"].as_u64().unwrap().to_string())));
    assert!(page.eval("typeof __devOriginalPage==='undefined'") == true);
    // Cancel during a real Rust rebuild, not merely after an idle listener.
    // Windows kills the dev owner: its existing non-inheritable kill-on-close
    // JobObject must terminate the observed native-build child objects. Unix
    // uses its actual SIGINT handler and managed build process group instead.
    let rust_source = fixture.path.join("runtime/core/src/lib.rs");
    let mut rust_edit = fs::read(&rust_source).unwrap();
    rust_edit.extend_from_slice(b"\n// native dev owned cancellation control\n");
    fs::write(&rust_source, rust_edit).unwrap();
    dev.wait(|s| s["building"] == true);
    #[cfg(windows)]
    let observed = observed_build_children(dev.child.id());
    dev.stop();
    #[cfg(windows)]
    for process in observed {
        process.require_stopped();
    }
    let mut reopened = chrome.page(None);
    reopened.command(
        "Page.navigate",
        json!({"url":reqwest::Url::from_file_path(&offline).unwrap().as_str()}),
    );
    reopened.wait("!!window.bento?.doc && __devWasmHashes.length>0");
    assert_eq!(reopened.eval("bento.doc.docId"), identity);
    assert_eq!(
        reopened.eval("bento.doc.title"),
        "unsaved native development fixture"
    );
    assert_eq!(reopened.eval("document.documentElement.lang"), "en");
    assert_eq!(reopened.eval("window.bentoo === window.bento"), true);
    assert_eq!(reopened.eval("window.bentoo.runtime.backend"), "rust-wasm");
    assert_eq!(reopened.eval("window.bentoo.runtime.app"), "form");
    assert_eq!(
        reopened.eval(
            "document.querySelectorAll('[data-bentoo-dev-generation],#__bentoo_dev_status').length"
        ),
        0
    );
    assert!(reopened
        .requests
        .iter()
        .all(|url| !url.contains("__bentoo_dev")));
    assert!(
        reopened.exceptions.is_empty(),
        "offline errors: {:?}",
        reopened.exceptions
    );
    fixture.verify_original();
}
