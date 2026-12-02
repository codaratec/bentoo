// SPDX-License-Identifier: MIT
//! Linux PID/start-time identities prevent a reused PID from becoming a member
//! of the owned tree. Previously observed descendants remain owned if reparented.
use super::*;
#[derive(Clone, Debug)]
pub(super) struct Stat {
    pid: u32,
    parent: u32,
    group: u32,
    start: u64,
    rss_pages: u64,
}
fn parse(pid: u32, text: &str) -> io::Result<Stat> {
    let (prefix, rest) = text
        .rsplit_once(')')
        .ok_or_else(|| invalid("invalid Linux process stat"))?;
    let declared = prefix
        .split_once('(')
        .ok_or_else(|| invalid("invalid Linux process name"))?
        .0
        .trim();
    if declared.parse::<u32>().map_err(invalid)? != pid {
        return Err(invalid("Linux process PID changed"));
    }
    let fields = rest.split_whitespace().collect::<Vec<_>>();
    if fields.len() < 22 {
        return Err(invalid("truncated Linux process stat"));
    }
    Ok(Stat {
        pid,
        parent: fields[1].parse().map_err(invalid)?,
        group: fields[2].parse().map_err(invalid)?,
        start: fields[19].parse().map_err(invalid)?,
        rss_pages: fields[21].parse().map_err(invalid)?,
    })
}
pub(in crate::check_runner) struct Tree {
    owned: BTreeMap<u32, u64>,
    root: u32,
    root_start: u64,
    initial_error: Option<String>,
}
impl Tree {
    #[cfg(target_os = "linux")]
    pub(in crate::check_runner) fn new(pid: u32) -> Self {
        match fs::read_to_string(format!("/proc/{pid}/stat")).and_then(|s| parse(pid, &s)) {
            Ok(stat) => Self {
                owned: BTreeMap::from([(pid, stat.start)]),
                root: pid,
                root_start: stat.start,
                initial_error: None,
            },
            Err(e) => Self {
                owned: BTreeMap::new(),
                root: pid,
                root_start: 0,
                initial_error: Some(format!("owned root identity unavailable: {e}")),
            },
        }
    }
    #[cfg(target_os = "linux")]
    pub(in crate::check_runner) fn sample(&mut self) -> io::Result<Option<u64>> {
        if let Some(error) = &self.initial_error {
            return Err(invalid(error));
        }
        let mut stats = BTreeMap::new();
        for (n, entry) in fs::read_dir("/proc")?.enumerate() {
            if n > 131_072 {
                return Err(invalid("Linux process scan budget exceeded"));
            }
            let entry = entry?;
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let path = entry.path().join("stat");
            match fs::read_to_string(path).and_then(|s| parse(pid, &s)) {
                Ok(stat) => {
                    stats.insert(pid, stat);
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                // If metadata cannot be read, membership of a newly spawned
                // descendant is uncertain. Keep this sample unlearnable.
                Err(e) => return Err(e),
            }
        }
        unsafe extern "C" {
            fn getpagesize() -> i32;
        }
        let page = unsafe { getpagesize() };
        if !(1024..=1024 * 1024).contains(&page) {
            return Err(invalid("invalid Linux page size"));
        }
        self.snapshot(&stats, page as u64)
    }
    fn snapshot(&mut self, stats: &BTreeMap<u32, Stat>, page: u64) -> io::Result<Option<u64>> {
        if let Some(error) = &self.initial_error {
            return Err(invalid(error));
        }
        self.owned
            .retain(|pid, start| stats.get(pid).is_some_and(|s| s.start == *start));
        // A helper may exit before any tick while its orphaned child remains
        // in our process group. Discover that child through the still-owned
        // group, even though no current PPID chain reaches the root anymore.
        let anchored = self.owned.keys().any(|pid| stats[pid].group == self.root);
        let candidates = stats
            .values()
            .filter(|s| s.group == self.root && s.start >= self.root_start)
            .collect::<Vec<_>>();
        if !candidates.is_empty() && !anchored {
            return Err(invalid(
                "owned Linux process-group identity is no longer anchored",
            ));
        }
        if stats
            .get(&self.root)
            .is_some_and(|s| s.start != self.root_start)
            && !candidates.is_empty()
        {
            return Err(invalid("owned Linux process-group leader PID was reused"));
        }
        for stat in candidates {
            self.owned.insert(stat.pid, stat.start);
        }
        let mut children: BTreeMap<u32, Vec<&Stat>> = BTreeMap::new();
        for stat in stats.values() {
            children.entry(stat.parent).or_default().push(stat);
        }
        let mut queue = VecDeque::from_iter(self.owned.keys().copied());
        while let Some(pid) = queue.pop_front() {
            let Some(parent_start) = self.owned.get(&pid).copied() else {
                continue;
            };
            for stat in children.get(&pid).into_iter().flatten() {
                if stat.start >= parent_start && !self.owned.contains_key(&stat.pid) {
                    self.owned.insert(stat.pid, stat.start);
                    queue.push_back(stat.pid);
                }
            }
        }
        let mut total = 0u64;
        for pid in self.owned.keys() {
            let stat = &stats[pid];
            total = total
                .checked_add(
                    stat.rss_pages
                        .checked_mul(page)
                        .ok_or_else(|| invalid("resident memory overflow"))?,
                )
                .ok_or_else(|| invalid("resident memory overflow"))?;
            if total > MAX_RSS {
                return Err(invalid("resident-memory byte budget exceeded"));
            }
        }
        Ok((total > 0).then_some(total))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proc_stat_accepts_complex_comm_and_rejects_truncation_negative_and_wrong_pid() {
        let mut fields = vec!["0"; 22];
        fields[0] = "S";
        fields[1] = "1";
        fields[19] = "900";
        fields[21] = "100";
        let text = format!("10 (name ) with spaces)) {}", fields.join(" "));
        let s = parse(10, &text).unwrap();
        assert_eq!((s.pid, s.parent, s.start, s.rss_pages), (10, 1, 900, 100));
        assert!(parse(11, &text).is_err());
        assert!(parse(10, "10 (short) S 1").is_err());
        assert!(parse(10, &text.replace("100", "-1")).is_err());
    }
    fn stat(pid: u32, parent: u32, start: u64, pages: u64) -> Stat {
        Stat {
            pid,
            parent,
            group: 0,
            start,
            rss_pages: pages,
        }
    }
    #[test]
    fn tree_excludes_unrelated_and_pid_reuse_and_retains_observed_reparented_child() {
        let mut t = Tree {
            owned: BTreeMap::from([(10, 100)]),
            root: 10,
            root_start: 100,
            initial_error: None,
        };
        let stats = BTreeMap::from([
            (10, stat(10, 1, 100, 1)),
            (11, stat(11, 10, 101, 2)),
            (12, stat(12, 11, 102, 3)),
            (20, stat(20, 1, 80, 10000)),
            (21, stat(21, 10, 99, 10000)),
        ]);
        assert_eq!(t.snapshot(&stats, 4096).unwrap(), Some(6 * 4096));
        let stats = BTreeMap::from([
            (10, stat(10, 1, 200, 10000)),
            (11, stat(11, 1, 101, 2)),
            (12, stat(12, 11, 102, 3)),
            (20, stat(20, 10, 201, 10000)),
        ]);
        assert_eq!(t.snapshot(&stats, 4096).unwrap(), Some(5 * 4096));
        assert!(!t.owned.contains_key(&10));
        assert!(!t.owned.contains_key(&20));
    }
    #[test]
    fn an_unobserved_reparented_grandchild_is_discovered_only_with_an_owned_group_anchor() {
        let mut t = Tree {
            owned: BTreeMap::from([(10, 100)]),
            root: 10,
            root_start: 100,
            initial_error: None,
        };
        let mut root = stat(10, 1, 100, 1);
        root.group = 10;
        let mut orphan = stat(12, 1, 102, 3);
        orphan.group = 10;
        let stats = BTreeMap::from([
            (10, root),
            (12, orphan.clone()),
            (20, stat(20, 1, 90, 10000)),
        ]);
        assert_eq!(t.snapshot(&stats, 4096).unwrap(), Some(4 * 4096));
        assert!(t.owned.contains_key(&12));
        let mut t = Tree {
            owned: BTreeMap::from([(10, 100)]),
            root: 10,
            root_start: 100,
            initial_error: None,
        };
        assert!(t.snapshot(&BTreeMap::from([(12, orphan)]), 4096).is_err());
    }
}
