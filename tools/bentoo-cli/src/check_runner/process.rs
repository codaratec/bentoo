// SPDX-License-Identifier: MIT
//! Bounded native child supervision. Only the current CLI is admitted by the
//! public runner; the internal engine is also exercised with Rust test children.
use super::*;
use std::{
    io::Read,
    process::{Child, Command, Stdio},
};
const LOG_LIMIT: usize = 16 * 1024 * 1024;
pub(super) struct Outcome {
    pub status: Status,
    pub code: Option<i32>,
    pub ms: u64,
    pub note: String,
    pub memory: memory::Usage,
}
#[allow(clippy::too_many_arguments)]
pub(super) fn execute_leased(
    program: &Path,
    args: &[String],
    cwd: &Path,
    env: &BTreeMap<String, String>,
    log: &Path,
    timeout_ms: u64,
    cancel: &AtomicBool,
    pool: &slots::Pool,
    kind: slots::Kind,
    deadline: Option<Instant>,
) -> io::Result<Outcome> {
    let began = Instant::now();
    let acquired = pool.acquire(kind, cancel, deadline)?;
    let (status, note) = match acquired {
        slots::Acquire::Lease(lease) => {
            // execute returns only after stopping the owned group, joining its
            // output capture and writing evidence. Keep capacity through all
            // of that cleanup, including failures and cancellation.
            let _lease = lease;
            return execute(program, args, cwd, env, log, timeout_ms, cancel);
        }
        slots::Acquire::Cancelled => (
            Status::Cancelled,
            "cancelled while waiting for an owned native job slot",
        ),
        slots::Acquire::Deadline => (
            Status::Deferred,
            "not started: affected deadline expired while waiting for an owned native job slot",
        ),
        slots::Acquire::OwnerGone => (
            Status::Blocked,
            "not started: owned native job-slot context ended",
        ),
    };
    fs::write(log, format!("native runner: {note}\n"))?;
    Ok(Outcome {
        status,
        code: None,
        ms: began.elapsed().as_millis() as u64,
        note: note.into(),
        memory: memory::Usage::default(),
    })
}
struct Capture {
    bytes: Vec<u8>,
    overflow: bool,
    error: Option<String>,
}
fn capture(mut stream: impl Read + Send + 'static) -> thread::JoinHandle<Capture> {
    thread::spawn(move || {
        let mut bytes = vec![];
        let mut buffer = [0u8; 8192];
        let mut overflow = false;
        loop {
            match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    let room = LOG_LIMIT.saturating_sub(bytes.len());
                    bytes.extend_from_slice(&buffer[..n.min(room)]);
                    overflow |= n > room;
                }
                Err(e) => {
                    return Capture {
                        bytes,
                        overflow,
                        error: Some(e.to_string()),
                    }
                }
            }
        }
        Capture {
            bytes,
            overflow,
            error: None,
        }
    })
}
pub(super) fn execute(
    program: &Path,
    args: &[String],
    cwd: &Path,
    env: &BTreeMap<String, String>,
    log: &Path,
    timeout_ms: u64,
    cancel: &AtomicBool,
) -> io::Result<Outcome> {
    let started = Instant::now();
    if cancel.load(Ordering::Acquire) {
        fs::write(log, b"native step cancelled before spawn\n")?;
        return Ok(Outcome {
            status: Status::Cancelled,
            code: None,
            ms: 0,
            note: "cancelled before spawn".into(),
            memory: memory::Usage::default(),
        });
    }
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for key in [
        "BENTO_MUTANT_ANCHORS",
        "BENTO_JOB_SLOTS",
        "BENTO_JOB_SLOTS_N",
        "BENTO_JOB_MEMORY",
        "BENTO_JOB_MEMORY_MB",
        "BENTO_JOB_RUN_MB",
        "BENTO_JOB_RUNS_FILE",
        "BENTO_MUTANT_CACHE",
        "BENTO_MUTANT_SINCE",
        "BENTO_MUTANT_SINCE_LABEL",
        "BENTO_MUTANT_JOBS",
    ] {
        command.env_remove(key);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Keep the primary thread suspended until its JobObject is assigned;
        // otherwise immediate descendants could escape before assignment.
        command.creation_flags(0x0800_0000 | 0x0000_0004);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => {
            fs::write(log, format!("native process could not start: {e}\n"))?;
            return Ok(Outcome {
                status: Status::Failed,
                code: None,
                ms: started.elapsed().as_millis() as u64,
                note: format!("native process spawn failed: {e}"),
                memory: memory::Usage::default(),
            });
        }
    };
    let mut group = match Group::new(&child) {
        Ok(group) => group,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            fs::write(log, format!("native process isolation failed: {e}\n"))?;
            return Err(e);
        }
    };
    let stdout = capture(
        child
            .stdout
            .take()
            .ok_or_else(|| invalid("native child stdout missing"))?,
    );
    let stderr = capture(
        child
            .stderr
            .take()
            .ok_or_else(|| invalid("native child stderr missing"))?,
    );
    let mut stopped = None;
    let mut sampler = memory::Sampler::new();
    #[cfg(target_os = "linux")]
    sampler.observation_only();
    let exit = loop {
        if sampler.due(started.elapsed()) {
            sampler.sample(started.elapsed(), group.memory());
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancel.load(Ordering::Acquire) {
            stopped = Some(Status::Cancelled);
            if started.elapsed() >= Duration::from_millis(200) {
                sampler.sample(started.elapsed(), group.memory());
            }
            group.stop(&mut child)?;
            break child.wait()?;
        }
        if started.elapsed().as_millis() >= timeout_ms as u128 {
            stopped = Some(Status::TimedOut);
            if started.elapsed() >= Duration::from_millis(200) {
                sampler.sample(started.elapsed(), group.memory());
            }
            group.stop(&mut child)?;
            break child.wait()?;
        }
        thread::sleep(Duration::from_millis(10));
    };
    // Closing a successful parent's own group also terminates descendants it
    // left running, so their inherited output pipes cannot stall the runner.
    if stopped.is_none() && started.elapsed() >= Duration::from_millis(200) {
        sampler.sample(started.elapsed(), group.memory());
    }
    group.stop(&mut child)?;
    let out = stdout
        .join()
        .map_err(|_| invalid("native stdout capture panicked"))?;
    let err = stderr
        .join()
        .map_err(|_| invalid("native stderr capture panicked"))?;
    let mut output = out.bytes;
    output.extend_from_slice(b"\n[native stderr]\n");
    output.extend_from_slice(&err.bytes);
    let overflow = out.overflow || err.overflow || output.len() > LOG_LIMIT;
    output.truncate(LOG_LIMIT);
    let mut status = stopped.unwrap_or_else(|| {
        if exit.success() {
            Status::Passed
        } else {
            Status::Failed
        }
    });
    let mut note = String::new();
    if overflow || out.error.is_some() || err.error.is_some() {
        status = Status::Failed;
        note = format!(
            "native output evidence incomplete: budget={overflow}, stdout={:?}, stderr={:?}",
            out.error, err.error
        );
    } else if status == Status::Passed && has_skip(&String::from_utf8_lossy(&output)) {
        status = Status::Skipped;
        note = "native command reported an unexecuted/skip result".into();
    }
    if status == Status::TimedOut {
        note = format!(
            "native command timed out after {timeout_ms} ms; only its process group was stopped"
        );
    }
    if status == Status::Cancelled {
        note = "native command cancelled; only its process group was stopped".into();
    }
    if !note.is_empty() {
        output.extend_from_slice(format!("\n[native runner] {note}\n").as_bytes());
    }
    fs::write(log, &output)?;
    Ok(Outcome {
        status,
        code: exit.code(),
        ms: started.elapsed().as_millis() as u64,
        note,
        memory: sampler.finish(),
    })
}
pub(super) fn has_skip(text: &str) -> bool {
    let ansi = regex::Regex::new(r"\x1b\[[0-9;]*m").unwrap();
    let pass = regex::Regex::new(r"^(ok|✓|PASS|FAIL|===)(\s|$)").unwrap();
    let skip=regex::Regex::new(r"(?-u:\bSKIP(?:PED)?\b)|(?i:^(?:skip|skipped)\b|^(?:--|\.\.)\s+skipped\b|—\s*skipped\b|\(skipped\))").unwrap();
    text.lines().any(|line| {
        let line = ansi.replace_all(line, "");
        let line = line.trim();
        !pass.is_match(line) && skip.is_match(line)
    })
}
#[cfg(unix)]
pub(crate) struct Group {
    pid: i32,
    stopped: bool,
    #[cfg(target_os = "linux")]
    memory: memory::linux::Tree,
}
#[cfg(unix)]
impl Group {
    pub(crate) fn new(child: &Child) -> io::Result<Self> {
        Ok(Self {
            pid: child.id().try_into().map_err(invalid)?,
            stopped: false,
            #[cfg(target_os = "linux")]
            memory: memory::linux::Tree::new(child.id()),
        })
    }
    fn memory(&mut self) -> io::Result<Option<u64>> {
        #[cfg(target_os = "linux")]
        {
            self.memory.sample()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "native resident-memory sampling is available on Windows/Linux",
            ))
        }
    }
    pub(crate) fn stop(&mut self, child: &mut Child) -> io::Result<()> {
        if self.stopped {
            return Ok(());
        }
        self.stopped = true;
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        // This child was spawned with process_group(0), and cannot target an
        // unrelated group. SIGKILL is bounded and also closes descendant pipes.
        let result = unsafe { kill(-self.pid, 9) };
        if result != 0 {
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(3) {
                let _ = child.kill();
                return Err(e);
            }
        }
        Ok(())
    }
}
#[cfg(unix)]
impl Drop for Group {
    fn drop(&mut self) {
        if !self.stopped {
            unsafe extern "C" {
                fn kill(pid: i32, signal: i32) -> i32;
            }
            unsafe {
                kill(-self.pid, 9);
            }
        }
    }
}
#[cfg(windows)]
pub(crate) struct Group {
    handle: *mut std::ffi::c_void,
    stopped: bool,
}
#[cfg(windows)]
#[repr(C)]
struct BasicLimit {
    per_process: i64,
    per_job: i64,
    flags: u32,
    min_working: usize,
    max_working: usize,
    active: u32,
    affinity: usize,
    priority: u32,
    scheduling: u32,
}
#[cfg(windows)]
#[repr(C)]
struct IoCounters {
    read_operations: u64,
    write_operations: u64,
    other_operations: u64,
    read_bytes: u64,
    write_bytes: u64,
    other_bytes: u64,
}
#[cfg(windows)]
#[repr(C)]
struct ExtendedLimit {
    basic: BasicLimit,
    io: IoCounters,
    process_memory: usize,
    job_memory: usize,
    peak_process_memory: usize,
    peak_job_memory: usize,
}
#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(
        attributes: *const std::ffi::c_void,
        name: *const u16,
    ) -> *mut std::ffi::c_void;
    fn SetInformationJobObject(
        handle: *mut std::ffi::c_void,
        class: i32,
        information: *const std::ffi::c_void,
        length: u32,
    ) -> i32;
    fn AssignProcessToJobObject(job: *mut std::ffi::c_void, process: *mut std::ffi::c_void) -> i32;
    fn TerminateJobObject(job: *mut std::ffi::c_void, code: u32) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut std::ffi::c_void;
    fn Thread32First(snapshot: *mut std::ffi::c_void, entry: *mut ThreadEntry) -> i32;
    fn Thread32Next(snapshot: *mut std::ffi::c_void, entry: *mut ThreadEntry) -> i32;
    fn OpenThread(access: u32, inherit: i32, thread_id: u32) -> *mut std::ffi::c_void;
    fn GetProcessIdOfThread(thread: *mut std::ffi::c_void) -> u32;
    fn ResumeThread(thread: *mut std::ffi::c_void) -> u32;
    fn WaitForSingleObject(handle: *mut std::ffi::c_void, milliseconds: u32) -> u32;
}
#[cfg(windows)]
#[repr(C)]
struct ThreadEntry {
    size: u32,
    usage: u32,
    thread_id: u32,
    owner_pid: u32,
    base_priority: i32,
    delta_priority: i32,
    flags: u32,
}
#[cfg(windows)]
struct OwnedHandle(*mut std::ffi::c_void);
#[cfg(windows)]
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
#[cfg(windows)]
fn resume_owned(child: &Child) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    // Stable Rust 1.95 does not expose the primary thread handle. Enumerate
    // thread metadata, then open/resume only a thread verified as this still
    // suspended child. No other process's threads are touched.
    let raw = unsafe { CreateToolhelp32Snapshot(4, 0) };
    if raw as isize == -1 {
        return Err(io::Error::last_os_error());
    }
    let snapshot = OwnedHandle(raw);
    let mut entry: ThreadEntry = unsafe { std::mem::zeroed() };
    entry.size = std::mem::size_of::<ThreadEntry>() as u32;
    let mut next = unsafe { Thread32First(snapshot.0, &mut entry) };
    let mut threads = vec![];
    let mut scanned = 0usize;
    while next != 0 {
        scanned += 1;
        if scanned > 131_072 {
            return Err(invalid("native thread metadata budget exceeded"));
        }
        if entry.size < 16 {
            return Err(invalid("truncated native thread identity"));
        }
        if entry.owner_pid == child.id() {
            let raw = unsafe { OpenThread(0x0002 | 0x0800, 0, entry.thread_id) };
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            let handle = OwnedHandle(raw);
            if unsafe { GetProcessIdOfThread(handle.0) } != child.id() {
                return Err(invalid("native child thread identity changed"));
            }
            threads.push(handle);
        }
        entry.size = std::mem::size_of::<ThreadEntry>() as u32;
        next = unsafe { Thread32Next(snapshot.0, &mut entry) };
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(18) {
        return Err(error);
    }
    if threads.len() != 1 || unsafe { WaitForSingleObject(child.as_raw_handle(), 0) } != 258 {
        return Err(invalid(
            "native suspended child primary thread is not uniquely owned",
        ));
    }
    if unsafe { ResumeThread(threads[0].0) } != 1 {
        return Err(invalid(
            "native child did not resume from its initial suspended state",
        ));
    }
    Ok(())
}
#[cfg(windows)]
impl Group {
    pub(crate) fn new(child: &Child) -> io::Result<Self> {
        use std::os::windows::io::AsRawHandle;
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let group = Self {
            handle,
            stopped: false,
        };
        let mut info: ExtendedLimit = unsafe { std::mem::zeroed() };
        info.basic.flags = 0x2000;
        if unsafe {
            SetInformationJobObject(
                handle,
                9,
                &info as *const _ as *const _,
                std::mem::size_of::<ExtendedLimit>() as u32,
            )
        } == 0
            || unsafe { AssignProcessToJobObject(handle, child.as_raw_handle()) } == 0
        {
            let error = io::Error::last_os_error();
            drop(group);
            return Err(error);
        }
        resume_owned(child)?;
        Ok(group)
    }
    fn memory(&mut self) -> io::Result<Option<u64>> {
        memory::windows::sample(self.handle)
    }
    pub(crate) fn stop(&mut self, _child: &mut Child) -> io::Result<()> {
        if self.stopped {
            return Ok(());
        }
        self.stopped = true;
        if unsafe { TerminateJobObject(self.handle, 137) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
#[cfg(windows)]
impl Drop for Group {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}
#[cfg(not(any(windows, unix)))]
compile_error!("native check process isolation requires Windows jobs or Unix process groups");
