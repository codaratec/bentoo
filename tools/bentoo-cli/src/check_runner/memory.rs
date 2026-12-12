// SPDX-License-Identifier: MIT
//! Sampled resident memory is a scheduling estimate, never pass/release evidence.
//! Only the runner's owned process tree is measured. A missing or incomplete
//! measurement stays explicit and cannot reduce a future reservation.
use super::*;
use std::io::{Read, Write};
const MIB: u64 = 1024 * 1024;
const MAX_RSS: u64 = 1 << 50;
const MAX_RECORDS: usize = 4096;
const MAX_CACHE: u64 = 2 * 1024 * 1024;
const METRIC: &str = "sampled-process-tree-rss";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    pub metric: String,
    pub peak_rss_bytes: Option<u64>,
    pub samples: u32,
    pub complete: bool,
    pub notes: Vec<String>,
}
impl Default for Usage {
    fn default() -> Self {
        Self {
            metric: METRIC.into(),
            peak_rss_bytes: None,
            samples: 0,
            complete: false,
            notes: vec!["no resident-memory sample was observed".into()],
        }
    }
}
impl Usage {
    fn learnable(&self) -> bool {
        self.metric == METRIC
            && self.complete
            && (1..=1_000_000).contains(&self.samples)
            && self
                .peak_rss_bytes
                .is_some_and(|v| (1..=MAX_RSS).contains(&v))
            && self.notes.is_empty()
    }
}

/// Parent process drives this at 200 ms, then every second, and once before
/// stopping its owned group. Very short commands remain explicitly unmeasured.
pub(super) struct Sampler {
    usage: Usage,
    next: Duration,
    failed: bool,
}
impl Sampler {
    pub(super) fn new() -> Self {
        Self {
            usage: Usage::default(),
            next: Duration::from_millis(200),
            failed: false,
        }
    }
    pub(super) fn due(&self, elapsed: Duration) -> bool {
        elapsed >= self.next
    }
    pub(super) fn sample(&mut self, elapsed: Duration, value: io::Result<Option<u64>>) {
        self.next = elapsed.saturating_add(Duration::from_secs(1));
        match value {
            Ok(Some(value)) if (1..=MAX_RSS).contains(&value) => {
                self.usage.peak_rss_bytes = Some(self.usage.peak_rss_bytes.unwrap_or(0).max(value));
                self.usage.samples = self.usage.samples.saturating_add(1);
            }
            Ok(None) | Ok(Some(0)) => {}
            Ok(Some(_)) => self.failure("resident-memory measurement exceeded its bound".into()),
            Err(e) => self.failure(format!("resident-memory sample unavailable: {e}")),
        }
    }
    fn failure(&mut self, note: String) {
        self.failed = true;
        if self.usage.notes.len() < 16 && !self.usage.notes.contains(&note) {
            self.usage.notes.push(note);
        }
    }
    #[cfg(target_os = "linux")]
    pub(super) fn observation_only(&mut self) {
        self.failure("Linux /proc snapshots cannot prove ownership of unseen detached descendants; RSS is observation-only and cannot teach reservations".into());
    }
    pub(super) fn finish(mut self) -> Usage {
        if self.usage.samples > 0 {
            self.usage
                .notes
                .retain(|n| n != "no resident-memory sample was observed");
            self.usage.complete = !self.failed;
        }
        self.usage
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub platform: String,
    pub recipe_sha256: String,
    pub executable_sha256: String,
    pub environment_sha256: String,
}
impl Identity {
    pub fn current(root: &Path, executable: &Path) -> io::Result<Self> {
        Ok(Self {
            platform: platform(),
            recipe_sha256: evidence::current_recipe(root)?,
            executable_sha256: evidence::hash_file(executable)?,
            environment_sha256: evidence::environment()?,
        })
    }
    fn validate(&self) -> io::Result<()> {
        if self.platform.is_empty()
            || self.platform.len() > 128
            || !self
                .platform
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            || !hex(&self.recipe_sha256, &[64])
            || !hex(&self.executable_sha256, &[64])
            || !hex(&self.environment_sha256, &[64])
        {
            return Err(invalid("invalid native memory-cache identity"));
        }
        Ok(())
    }
}
fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}
fn hex(value: &str, lengths: &[usize]) -> bool {
    lengths.contains(&value.len())
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
pub(super) fn validate_weights(weights: &BTreeMap<String, usize>) -> io::Result<()> {
    if weights.len() > MAX_RECORDS
        || weights.iter().any(|(key, value)| {
            !hex(key, &[20, 64]) || *value == 0 || (*value as u128) > u128::from(MAX_RSS / MIB)
        })
    {
        return Err(invalid(
            "invalid or unbounded native memory reservation weights",
        ));
    }
    Ok(())
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    signature: String,
    // A native invocation currently has no admitted nested mutant workers;
    // each observation is one executed process tree (runs = 1).
    peaks_rss_bytes: Vec<u64>,
}
impl Record {
    fn validate(&self) -> io::Result<()> {
        if !hex(&self.signature, &[20, 64])
            || self.peaks_rss_bytes.is_empty()
            || self.peaks_rss_bytes.len() > 4
            || self
                .peaks_rss_bytes
                .iter()
                .any(|v| !(1..=MAX_RSS).contains(v))
        {
            return Err(invalid("invalid native memory-cache observation"));
        }
        Ok(())
    }
    fn push(&mut self, peak: u64) {
        self.peaks_rss_bytes.push(peak);
        if self.peaks_rss_bytes.len() > 4 {
            self.peaks_rss_bytes.remove(0);
        }
    }
    fn weight(&self) -> io::Result<usize> {
        let peak = self
            .peaks_rss_bytes
            .iter()
            .rev()
            .take(2)
            .copied()
            .max()
            .unwrap_or(0);
        usize::try_from(peak.div_ceil(MIB)).map_err(invalid)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cache {
    format: u32,
    metric: String,
    identity: Identity,
    records: BTreeMap<String, Record>,
}
impl Cache {
    fn validate(&self) -> io::Result<()> {
        if self.format != 1 || self.metric != METRIC || self.records.len() > MAX_RECORDS {
            return Err(invalid("unsupported or unbounded native memory cache"));
        }
        self.identity.validate()?;
        for (key, record) in &self.records {
            if !hex(key, &[64]) {
                return Err(invalid("invalid native memory-cache semantic key"));
            }
            record.validate()?;
        }
        Ok(())
    }
}
/// This cache cannot reuse a pass and never changes release eligibility.
pub struct Weights {
    identity: Identity,
    records: BTreeMap<String, Record>,
    pending: Vec<(String, String, u64)>,
    /// Missing/stale cache information is returned separately from runner
    /// diagnostics, so a valid check is not blocked by an outdated estimate.
    pub notes: Vec<String>,
}
impl Weights {
    pub fn load(path: &Path, identity: &Identity) -> io::Result<Self> {
        identity.validate()?;
        check_parent(path, false)?;
        let mut value = Self {
            identity: identity.clone(),
            records: BTreeMap::new(),
            pending: vec![],
            notes: vec![],
        };
        match read_cache(path)? {
            None => value
                .notes
                .push("native memory cache absent; using initial reservations".into()),
            Some(cache) if cache.identity != *identity => value
                .notes
                .push("native memory cache identity changed; stale estimates ignored".into()),
            Some(cache) => value.records = cache.records,
        }
        Ok(value)
    }
    /// The runner's existing reservation option is indexed by the original CI
    /// signature. Distinct semantic variants with that signature use their max.
    pub fn reservations(&self, plan: &ExecutionPlan) -> io::Result<BTreeMap<String, usize>> {
        let mut out: BTreeMap<String, usize> = BTreeMap::new();
        for item in &plan.items {
            if item.invocation.is_none() || !item.blocked.is_empty() {
                continue;
            }
            let key = job_key(item, plan.mode)?;
            if let Some(record) = self.records.get(&key) {
                if record.signature != item.step.signature {
                    return Err(invalid("native memory-cache signature mismatch"));
                }
                let weight = record.weight()?;
                out.entry(item.step.signature.clone())
                    .and_modify(|v| *v = (*v).max(weight))
                    .or_insert(weight);
            }
        }
        Ok(out)
    }
    /// A failed original run stays ineligible even if its diagnostic rerun
    /// passed. Dry-run/blocked/skipped/unmeasured results cannot learn.
    pub fn learn(&mut self, item: &Item, result: &ResultEntry, mode: Mode) -> io::Result<bool> {
        if result.status != Status::Passed
            || result.exit_code != Some(0)
            || result.flaky
            || result.rerun.is_some()
            || !result.memory.learnable()
            || item.invocation.is_none()
            || !item.blocked.is_empty()
        {
            return Ok(false);
        }
        if result.id != item.step.id
            || result.signature != item.step.signature
            || result.original_run != item.step.run
            || result.log.is_none()
            || !result.log_sha256.as_deref().is_some_and(|v| hex(v, &[64]))
            || !hex(&result.key, &[64])
            || serde_json::to_value(&result.native).map_err(invalid)?
                != serde_json::to_value(&item.invocation).map_err(invalid)?
        {
            return Err(invalid(
                "native memory observation does not match the executed item",
            ));
        }
        let key = job_key(item, mode)?;
        let peak = result.memory.peak_rss_bytes.unwrap();
        append(&mut self.records, &key, &item.step.signature, peak)?;
        self.pending.push((key, item.step.signature.clone(), peak));
        Ok(true)
    }
    /// OS-backed advisory lock + read/merge/write avoids losing another
    /// invocation's observations. The temporary file is never a partial cache.
    pub fn save_atomic(&mut self, path: &Path) -> io::Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        check_parent(path, true)?;
        let mut lock_name = path.as_os_str().to_os_string();
        lock_name.push(".lock");
        let lock_path = PathBuf::from(lock_name);
        reject_link(&lock_path)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)?;
        let began = Instant::now();
        loop {
            match lock.try_lock() {
                Ok(()) => break,
                Err(fs::TryLockError::WouldBlock) if began.elapsed() < Duration::from_secs(3) => {
                    thread::sleep(Duration::from_millis(20))
                }
                Err(e) => return Err(invalid(format!("native memory cache lock: {e}"))),
            }
        }
        let mut records = match read_cache(path)? {
            Some(cache) if cache.identity == self.identity => cache.records,
            _ => BTreeMap::new(),
        };
        for (key, signature, peak) in &self.pending {
            append(&mut records, key, signature, *peak)?;
        }
        let cache = Cache {
            format: 1,
            metric: METRIC.into(),
            identity: self.identity.clone(),
            records,
        };
        cache.validate()?;
        let bytes = serde_json::to_vec_pretty(&cache).map_err(invalid)?;
        if bytes.len() as u64 > MAX_CACHE {
            return Err(invalid("native memory cache byte budget exceeded"));
        }
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let parent = path
            .parent()
            .ok_or_else(|| invalid("native memory cache requires a parent directory"))?;
        let tmp = parent.join(format!(
            ".native-memory-{}-{}-{}.tmp",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(invalid)?
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let write = (|| {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            file.write_all(&bytes)?;
            file.write_all(b"\n")?;
            file.sync_all()?;
            drop(file);
            reject_link(path)?;
            fs::rename(&tmp, path)
        })();
        if write.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        write?;
        self.records = cache.records;
        self.pending.clear();
        Ok(())
    }
}
fn job_key(item: &Item, mode: Mode) -> io::Result<String> {
    if !hex(&item.step.signature, &[20, 64]) {
        return Err(invalid("invalid native memory job signature"));
    }
    digest(
        &json!({"format":1,"signature":item.step.signature,"platform":item.step.platform,
        "run":item.step.run,"definition":item.step.raw,"native":item.invocation,"cwd":item.step.wd,
        "env":item.step.env,"sweep_env":if mode==Mode::Affected {BTreeMap::new()} else {item.step.tier.sweep_env.clone()},
        "needs":item.needs,"mode":mode}),
    )
}
fn append(
    records: &mut BTreeMap<String, Record>,
    key: &str,
    signature: &str,
    peak: u64,
) -> io::Result<()> {
    if !records.contains_key(key) && records.len() >= MAX_RECORDS {
        return Err(invalid("native memory cache record budget exceeded"));
    }
    let record = records.entry(key.into()).or_insert_with(|| Record {
        signature: signature.into(),
        peaks_rss_bytes: vec![],
    });
    if record.signature != signature {
        return Err(invalid("native memory-cache signature collision"));
    }
    record.push(peak);
    record.validate()
}
fn reject_link(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() || !m.is_file() => {
            Err(invalid("native memory cache path is not a regular file"))
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}
fn check_parent(path: &Path, create: bool) -> io::Result<()> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let parent = absolute
        .parent()
        .ok_or_else(|| invalid("native memory cache requires a parent directory"))?;
    let mut current = PathBuf::new();
    for part in parent.components() {
        if matches!(part, std::path::Component::ParentDir) {
            return Err(invalid("native memory cache contains parent traversal"));
        }
        current.push(part);
        // A Windows drive/UNC prefix alone is not an openable directory.
        if matches!(part, std::path::Component::Prefix(_)) {
            continue;
        }
        match fs::symlink_metadata(&current) {
            Ok(m) if m.file_type().is_symlink() || !m.is_dir() => {
                return Err(invalid(
                    "native memory cache parent is not a regular directory",
                ))
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if create {
                    fs::create_dir(&current)?;
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
fn read_cache(path: &Path) -> io::Result<Option<Cache>> {
    reject_link(path)?;
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if file.metadata()?.len() > MAX_CACHE {
        return Err(invalid("native memory cache byte budget exceeded"));
    }
    let mut bytes = vec![];
    file.take(MAX_CACHE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_CACHE {
        return Err(invalid("native memory cache byte budget exceeded"));
    }
    let cache: Cache = serde_json::from_slice(&bytes).map_err(invalid)?;
    cache.validate()?;
    Ok(Some(cache))
}

#[cfg(any(target_os = "linux", test))]
#[path = "memory/linux.rs"]
pub(super) mod linux;
#[cfg(test)]
#[path = "memory/tests.rs"]
mod tests;
#[cfg(windows)]
#[path = "memory/windows.rs"]
pub(super) mod windows;
