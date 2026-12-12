// SPDX-License-Identifier: MIT
//! OS-lock leases for one native-check run, not a global cross-run policy.
//! Contexts are explicitly issued by create_owned; no environment path is ever
//! consumed here. Nested mutant capacity remains unimplemented and blocked.
use super::*;
use p256::elliptic_curve::rand_core::{OsRng, RngCore};
use std::io::{Read, Write};

const FORMAT: u32 = 1;
const PREFIX: &str = "bentoo-native-slots-";
const MAX_META: u64 = 32 * 1024;
const TICK: Duration = Duration::from_millis(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileId {
    device: u64,
    index: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
    format: u32,
    scope: String,
    platform: String,
    path: PathBuf,
    nonce: String,
    capacity: usize,
    directory: FileId,
    files: BTreeMap<String, FileId>,
}
impl Context {
    pub fn capacity(&self) -> usize {
        self.capacity
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    fn validate(&self) -> io::Result<()> {
        let expected = names(self.capacity);
        if self.format != FORMAT
            || self.scope != "per-native-check-run"
            || self.platform != platform()
            || !(1..=64).contains(&self.capacity)
            || self.nonce.len() != 64
            || !self
                .nonce
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || !self.path.is_absolute()
            || self
                .path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            || self
                .path
                .file_name()
                .is_none_or(|n| n.to_string_lossy() != format!("{PREFIX}{}", self.nonce))
            || !self.files.keys().eq(expected.iter())
        {
            return Err(invalid("invalid owned native slot context"));
        }
        let ids = self
            .files
            .values()
            .map(|v| (v.device, v.index))
            .collect::<BTreeSet<_>>();
        if ids.len() != self.files.len() {
            return Err(invalid("slot context aliases distinct lock files"));
        }
        Ok(())
    }
}
fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}
fn names(capacity: usize) -> BTreeSet<String> {
    let mut values = BTreeSet::from([
        "pool.json".into(),
        "owner.lock".into(),
        "entry.lock".into(),
        "gate.lock".into(),
    ]);
    values.extend((0..capacity.min(64)).map(|n| format!("slot-{n}.lock")));
    values
}
struct Inner {
    context: Context,
    owner: Option<Arc<fs::File>>,
}
#[derive(Clone)]
pub struct Pool {
    inner: Arc<Inner>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Shared,
    Exclusive,
}
pub enum Acquire {
    Lease(Lease),
    Cancelled,
    Deadline,
    OwnerGone,
}
pub struct Lease {
    // Slot closes before the gate; entry intent is retained only by exclusive
    // leases. Each handle was independently opened, never File::try_clone().
    _slot: fs::File,
    _gate: fs::File,
    _intent: Option<fs::File>,
    _owner: Option<Arc<fs::File>>,
    kind: Kind,
    index: usize,
}
impl Lease {
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn index(&self) -> usize {
        self.index
    }
}
impl Pool {
    /// Parent must be an existing, explicitly selected run directory. Capacity
    /// belongs to this context forever; callers cannot resize a live pool.
    /// Small lock files are retained as run artifacts. No lock path is deleted
    /// while another process might still hold its inode/handle.
    pub fn create_owned(parent: &Path, capacity: usize) -> io::Result<Self> {
        if !(1..=64).contains(&capacity) {
            return Err(invalid("native slot capacity must be 1..64"));
        }
        no_links(parent)?;
        let parent = parent.canonicalize()?;
        let mut random = [0u8; 32];
        OsRng.try_fill_bytes(&mut random).map_err(invalid)?;
        let nonce = random
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let path = parent.join(format!("{PREFIX}{nonce}"));
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let mut builder = builder;
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path)?;
        private_directory(&path)?;
        let directory = file_id(&directory_handle(&path)?)?;
        let mut files = BTreeMap::new();
        let mut handles = BTreeMap::new();
        for name in names(capacity) {
            let mut options = fs::OpenOptions::new();
            options.read(true).write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let file = options.open(path.join(&name))?;
            files.insert(name.clone(), file_id(&file)?);
            handles.insert(name, file);
        }
        let owner = handles.remove("owner.lock").unwrap();
        owner.try_lock().map_err(lock_error)?;
        let context = Context {
            format: FORMAT,
            scope: "per-native-check-run".into(),
            platform: platform(),
            path,
            nonce,
            capacity,
            directory,
            files,
        };
        context.validate()?;
        let mut manifest = handles.remove("pool.json").unwrap();
        serde_json::to_writer(&mut manifest, &context).map_err(invalid)?;
        manifest.write_all(b"\n")?;
        manifest.sync_all()?;
        Ok(Self {
            inner: Arc::new(Inner {
                context,
                owner: Some(Arc::new(owner)),
            }),
        })
    }
    pub fn context(&self) -> Context {
        self.inner.context.clone()
    }
    /// Only an explicit context issued through the parent's admitted operation
    /// may reach this API. Legacy BENTO_JOB_SLOTS and arbitrary env contexts are
    /// deliberately neither imported nor interpreted.
    pub fn attach(context: &Context) -> io::Result<Self> {
        context.validate()?;
        let pool = Self {
            inner: Arc::new(Inner {
                context: context.clone(),
                owner: None,
            }),
        };
        pool.validate_directory()?;
        let mut bytes = vec![];
        pool.open("pool.json")?
            .take(MAX_META + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_META {
            return Err(invalid("slot manifest byte budget exceeded"));
        }
        let actual: Context = serde_json::from_slice(&bytes).map_err(invalid)?;
        if actual != *context {
            return Err(invalid(
                "owned slot manifest differs from the issued context",
            ));
        }
        for name in names(context.capacity) {
            pool.open(&name)?;
        }
        if !pool.owner_alive()? {
            return Err(invalid("native slot context owner is gone"));
        }
        Ok(pool)
    }
    pub fn acquire(
        &self,
        kind: Kind,
        cancel: &AtomicBool,
        deadline: Option<Instant>,
    ) -> io::Result<Acquire> {
        let mut intent = None;
        loop {
            if cancel.load(Ordering::Acquire) {
                return Ok(Acquire::Cancelled);
            }
            if deadline.is_some_and(|t| Instant::now() >= t) {
                return Ok(Acquire::Deadline);
            }
            if !self.owner_alive()? {
                return Ok(Acquire::OwnerGone);
            }
            // An exclusive waiter keeps the entry gate while existing jobs
            // drain. New shared jobs cannot continuously overtake an alone rig.
            if kind == Kind::Exclusive && intent.is_none() {
                let entry = self.open("entry.lock")?;
                if try_lock(&entry, false)? {
                    intent = Some(entry);
                } else {
                    thread::sleep(TICK);
                    continue;
                }
            }
            let entry = if kind == Kind::Shared {
                let file = self.open("entry.lock")?;
                if !try_lock(&file, true)? {
                    thread::sleep(TICK);
                    continue;
                }
                Some(file)
            } else {
                None
            };
            let gate = self.open("gate.lock")?;
            if try_lock(&gate, kind == Kind::Shared)? {
                for index in 0..self.inner.context.capacity {
                    let slot = self.open(&format!("slot-{index}.lock"))?;
                    if try_lock(&slot, false)? {
                        // Do not publish a lease after cancellation/owner loss
                        // merely because a slot became free on the same tick.
                        if cancel.load(Ordering::Acquire) {
                            return Ok(Acquire::Cancelled);
                        }
                        if deadline.is_some_and(|t| Instant::now() >= t) {
                            return Ok(Acquire::Deadline);
                        }
                        if !self.owner_alive()? {
                            return Ok(Acquire::OwnerGone);
                        }
                        return Ok(Acquire::Lease(Lease {
                            _slot: slot,
                            _gate: gate,
                            _intent: intent,
                            _owner: self.inner.owner.clone(),
                            kind,
                            index,
                        }));
                    }
                }
            }
            drop(gate);
            drop(entry);
            thread::sleep(TICK);
        }
    }
    fn owner_alive(&self) -> io::Result<bool> {
        self.validate_directory()?;
        if self.inner.owner.is_some() {
            return Ok(true);
        }
        let file = self.open("owner.lock")?;
        // Shared probes do not block one another after owner death. An
        // exclusive probe could itself momentarily impersonate the dead owner.
        Ok(!try_lock(&file, true)?)
    }
    fn validate_directory(&self) -> io::Result<()> {
        no_links(&self.inner.context.path)?;
        private_directory(&self.inner.context.path)?;
        if file_id(&directory_handle(&self.inner.context.path)?)? != self.inner.context.directory {
            return Err(invalid("native slot directory identity changed"));
        }
        Ok(())
    }
    fn open(&self, name: &str) -> io::Result<fs::File> {
        let expected = self
            .inner
            .context
            .files
            .get(name)
            .ok_or_else(|| invalid("unknown slot context file"))?;
        self.validate_directory()?;
        let path = self.inner.context.path.join(name);
        no_links(&path)?;
        let file = fs::OpenOptions::new().read(true).write(true).open(path)?;
        if !file.metadata()?.is_file() || file_id(&file)? != *expected {
            return Err(invalid("native slot file identity changed"));
        }
        Ok(file)
    }
}
fn lock_error(e: fs::TryLockError) -> io::Error {
    match e {
        fs::TryLockError::Error(e) => e,
        fs::TryLockError::WouldBlock => invalid("new native slot owner lock unexpectedly busy"),
    }
}
fn try_lock(file: &fs::File, shared: bool) -> io::Result<bool> {
    match if shared {
        file.try_lock_shared()
    } else {
        file.try_lock()
    } {
        Ok(()) => Ok(true),
        Err(fs::TryLockError::WouldBlock) => Ok(false),
        Err(fs::TryLockError::Error(e)) => Err(e),
    }
}
fn no_links(path: &Path) -> io::Result<()> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut current = PathBuf::new();
    for part in absolute.components() {
        if matches!(part, std::path::Component::ParentDir) {
            return Err(invalid("slot path contains parent traversal"));
        }
        current.push(part);
        if matches!(part, std::path::Component::Prefix(_)) {
            continue;
        }
        let metadata = fs::symlink_metadata(&current)?;
        #[cfg(windows)]
        let reparse = {
            use std::os::windows::fs::MetadataExt;
            metadata.file_attributes() & 0x400 != 0
        };
        #[cfg(not(windows))]
        let reparse = false;
        if metadata.file_type().is_symlink() || reparse {
            return Err(invalid("slot context contains a symlink/junction"));
        }
    }
    Ok(())
}
fn private_directory(path: &Path) -> io::Result<()> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_dir() {
        return Err(invalid("slot context is not a directory"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        unsafe extern "C" {
            fn geteuid() -> u32;
        }
        if metadata.uid() != unsafe { geteuid() } || metadata.permissions().mode() & 0o077 != 0 {
            return Err(invalid(
                "slot context directory must be private to the current user",
            ));
        }
    }
    Ok(())
}
fn directory_handle(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0200_0000 | 0x0020_0000);
    }
    options.open(path)
}
#[cfg(unix)]
fn file_id(file: &fs::File) -> io::Result<FileId> {
    use std::os::unix::fs::MetadataExt;
    let m = file.metadata()?;
    Ok(FileId {
        device: m.dev(),
        index: m.ino(),
    })
}
#[cfg(windows)]
fn file_id(file: &fs::File) -> io::Result<FileId> {
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    #[repr(C)]
    struct Information {
        attributes: u32,
        creation: FileTime,
        access: FileTime,
        write: FileTime,
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandle(handle: *mut std::ffi::c_void, info: *mut Information)
            -> i32;
    }
    let mut info: Information = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(FileId {
        device: u64::from(info.volume),
        index: (u64::from(info.index_high) << 32) | u64::from(info.index_low),
    })
}

#[cfg(test)]
#[path = "slots/tests.rs"]
mod tests;
