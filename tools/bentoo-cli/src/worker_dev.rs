// SPDX-License-Identifier: MIT
//! Native local development for the three reviewed Worker services.
mod build;
mod config;
mod graph;
mod native_config;
mod options;
mod process;
#[cfg(all(test, any(windows, target_os = "linux")))]
mod service_tests;
mod state;
#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests;
#[cfg(all(test, any(windows, target_os = "linux")))]
mod watch_tests;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}

struct Generation {
    directory: PathBuf,
    config: PathBuf,
    config_sha256: String,
    bundle: build::Bundle,
}
fn generation(
    options: &options::Options,
    state: &state::State,
    builder: &build::Builder,
    cancel: &AtomicBool,
) -> io::Result<Generation> {
    state.check()?;
    let bundle = builder.build(&options.service, cancel)?;
    let directory = state
        .path()
        .join("generations")
        .join(format!("g-{}", bundle.ready_nonce));
    let held = state::private_directory(&directory)?;
    fs::write(directory.join("worker.js"), bundle.javascript.as_bytes())?;
    let configuration = config::render(
        &options.root,
        &options.service,
        state.variables(),
        "worker.js",
    )?;
    let mut storage_directories = Vec::new();
    for path in native_config::required_directories(&configuration, state.database_path())? {
        storage_directories.push(if path.try_exists()? {
            crate::native_file_ops::hold_directory(&path)?
        } else {
            state::private_directory(&path)?
        });
    }
    let contract_path = directory.join("wrangler.json");
    let mut contract_file = crate::private_file::NewPrivateFile::create(&contract_path)?;
    contract_file.write_all(&serde_json::to_vec_pretty(&configuration).map_err(invalid)?)?;
    contract_file.finish()?;
    drop(contract_file);
    let native_configuration = native_config::render(&configuration, state.database_path())?;
    if native_configuration.len() > 64 << 10 {
        return Err(invalid(
            "escaped native Worker configuration exceeds its 64 KiB private-file limit",
        ));
    }
    let path = directory.join("worker.capnp");
    let mut private = crate::private_file::NewPrivateFile::create(&path)?;
    private.write_all(native_configuration.as_bytes())?;
    private.finish()?;
    drop(private);
    fs::write(
        directory.join("inputs.json"),
        serde_json::to_vec_pretty(&json!({
            "service":options.service,"sourceSha256":bundle.fingerprint,"inputs":bundle.receipts,
            "compilerSha256":bundle.compiler_sha256,"javascriptSha256":hash(&bundle.javascript),
            "configurationContainsPrivateLocalVariables":true,"productionDeployment":false
        }))
        .map_err(invalid)?,
    )?;
    held.check()?;
    for held in storage_directories {
        held.check()?;
    }
    state.check()?;
    Ok(Generation {
        directory,
        config: path,
        config_sha256: hash(native_configuration),
        bundle,
    })
}
fn address(options: &options::Options) -> io::Result<SocketAddr> {
    if options.port != 0 {
        return Ok(SocketAddr::new(options.host, options.port));
    }
    // Readiness authenticates a fresh generation nonce and checks the live
    // owned child; a failed bind cannot mistake another local service as ours.
    TcpListener::bind(SocketAddr::new(options.host, 0))?.local_addr()
}
fn start(
    options: &options::Options,
    state: &state::State,
    tool: &crate::worker_tools::VerifiedTool,
    generation: &Generation,
    address: SocketAddr,
    cancel: &AtomicBool,
) -> io::Result<process::Worker> {
    state.check()?;
    let worker_bytes = crate::home_web_serve::read_verified_file(
        &generation.directory.join("worker.js"),
        16 << 20,
    )?
    .ok_or_else(|| invalid("prepared Worker source missing"))?;
    if hash(worker_bytes) != hash(&generation.bundle.javascript) {
        return Err(invalid("prepared Worker source changed before launch"));
    }
    let actual_config = crate::home_web_serve::read_verified_file(&generation.config, 64 << 10)?
        .ok_or_else(|| invalid("prepared Worker configuration missing"))?;
    if hash(actual_config) != generation.config_sha256 {
        return Err(invalid(
            "prepared Worker configuration changed before launch",
        ));
    }
    crate::private_file::verify_private_path(&generation.config)?;
    let mut worker = process::Worker::start(
        tool,
        &generation.config,
        address,
        &generation.directory.join("runtime.log"),
    )?;
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_millis(300))
        .timeout(Duration::from_millis(500))
        .build()
        .map_err(invalid)?;
    let url = format!("http://{address}{}", generation.bundle.ready_path);
    let began = Instant::now();
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "local Worker startup cancelled",
            ));
        }
        if !worker.alive()? {
            return Err(invalid(format!(
                "native Worker exited before readiness; inspect private log {}",
                worker.private_log().display()
            )));
        }
        if let Ok(response) = client.get(&url).send() {
            if response.status().as_u16() == 200 {
                let mut body = Vec::new();
                if response.take(4097).read_to_end(&mut body).is_ok() && body.len() <= 4096 {
                    let parsed = serde_json::from_slice::<Value>(&body);
                    if parsed.as_ref().is_ok_and(|value|value==&json!({"nonce":generation.bundle.ready_nonce,"service":options.service})){
                        state.check()?;
                        tool.verify()?;
                        if worker.alive()?{return Ok(worker)}
                    }
                }
            }
        }
        if began.elapsed() > Duration::from_secs(30) {
            return Err(invalid(format!(
                "native Worker readiness timed out; inspect private log {}",
                worker.private_log().display()
            )));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
pub fn handles(command: &str) -> bool {
    command == "worker-dev"
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    let options = options::Options::parse(args, default_root)?;
    crate::guestbook::check_recipe(&options.root)?;
    config::verify(&options.root, &options.service)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let _handler = crate::cancel::install(Arc::clone(&cancel))?;
    let tool = match &options.runtime_archive {
        Some(archive) => crate::worker_tools::prepare_from_archive(&options.root, archive)?,
        None => crate::worker_tools::prepare(&options.root, !options.no_download)?,
    };
    let builder = build::Builder::new(&options.root, options.no_download)?;
    let state = state::State::open(&options)?;
    drive(&options, &state, &builder, &tool, &cancel)
}
fn drive(
    options: &options::Options,
    state: &state::State,
    builder: &build::Builder,
    tool: &crate::worker_tools::VerifiedTool,
    cancel: &AtomicBool,
) -> io::Result<()> {
    let mut selected = generation(options, state, builder, cancel)?;
    if options.prepare_only {
        println!("{}",serde_json::to_string_pretty(&json!({
            "command":"worker-dev","service":options.service,"prepared":true,"started":false,
            "state":state.path(),"namespace":state.namespace(),"generation":selected.directory,"configuration":selected.config,
            "sourceSha256":selected.bundle.fingerprint,"compilerSha256":selected.bundle.compiler_sha256,
            "runtime":tool.receipt,"releaseEligible":false,
            "scope":"explicit owned local profile; no production bindings or credential discovery"
        })).map_err(invalid)?);
        return Ok(());
    }
    let listen = address(options)?;
    let mut worker = start(options, state, tool, &selected, listen, cancel)?;
    println!("bentoo/{} native Worker: http://{listen}/", options.service);
    println!("Persistent local state: {}", state.path().display());
    println!("Only literal loopback fetch destinations are admitted. Runtime logs are retained privately in each generation.");
    io::stdout().flush()?;
    let started = Instant::now();
    let mut last_scan = Instant::now();
    let mut warning = String::new();
    let mut attempted = selected.bundle.fingerprint.clone();
    let result = (|| -> io::Result<()> {
        while !cancel.load(Ordering::Acquire)
            && options
                .duration_ms
                .is_none_or(|limit| started.elapsed() < Duration::from_millis(limit))
        {
            state.check()?;
            if !worker.alive()? {
                return Err(invalid(format!(
                    "native Worker stopped unexpectedly; inspect private log {}",
                    worker.private_log().display()
                )));
            }
            if options.watch && last_scan.elapsed() >= Duration::from_millis(400) {
                last_scan = Instant::now();
                match builder.fingerprint(&options.service) {
                    Ok(fingerprint) if fingerprint == selected.bundle.fingerprint => {
                        attempted = fingerprint;
                        warning.clear();
                    }
                    Ok(fingerprint) if fingerprint != attempted => {
                        attempted = fingerprint;
                        match generation(options, state, builder, cancel) {
                            Ok(candidate) => {
                                attempted = candidate.bundle.fingerprint.clone();
                                worker.stop()?;
                                match start(options, state, tool, &candidate, listen, cancel) {
                                    Ok(replacement) => {
                                        worker = replacement;
                                        selected = candidate;
                                        warning.clear();
                                        println!(
                                            "Native Worker rebuilt: {}",
                                            selected.bundle.fingerprint
                                        );
                                        io::stdout().flush()?;
                                    }
                                    Err(error) => {
                                        if cancel.load(Ordering::Acquire) {
                                            break;
                                        }
                                        worker =
                                            start(options, state, tool, &selected, listen, cancel)?;
                                        if warning != error.to_string() {
                                            warning = error.to_string();
                                            eprintln!("Worker reload refused; previous code restored: {warning}");
                                        }
                                    }
                                }
                            }
                            Err(error) => {
                                if warning != error.to_string() {
                                    warning = error.to_string();
                                    eprintln!(
                                        "Worker build refused; previous code retained: {warning}"
                                    );
                                }
                            }
                        }
                    }
                    Ok(_) => {}
                    Err(error) => {
                        if warning != error.to_string() {
                            warning = error.to_string();
                            eprintln!("Worker source refused; previous code retained: {warning}");
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    })();
    let stopped = worker.stop();
    let verified = tool.verify().and_then(|_| state.check());
    result.and(stopped).and(verified)
}
