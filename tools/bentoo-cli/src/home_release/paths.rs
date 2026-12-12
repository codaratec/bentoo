// SPDX-License-Identifier: MIT
use super::*;
use std::fs;
pub(super) fn absolute(path: &Path) -> io::Result<PathBuf> {
    let p = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    crate::native_file_ops::normalized_file_path(&p)
}
#[derive(Clone, PartialEq, Eq)]
enum Identity {
    Directory(crate::deck_assets::DirectoryIdentity),
    File(crate::native_file_ops::FileIdentity),
}
#[derive(Clone)]
struct Observed {
    existing: PathBuf,
    canonical: PathBuf,
    identity: Identity,
    missing: Vec<PathBuf>,
}
#[derive(Default)]
pub(super) struct IdentitySnapshot {
    observed: Vec<Observed>,
}
fn identity(path: &Path) -> io::Result<Identity> {
    if fs::metadata(path)?.is_dir() {
        Ok(Identity::Directory(
            crate::deck_assets::directory_identity(path)?.1,
        ))
    } else {
        Ok(Identity::File(
            crate::native_file_ops::file_identity(path)?.1,
        ))
    }
}
impl IdentitySnapshot {
    fn observe(&mut self, path: &Path) -> io::Result<Observed> {
        let spelling = absolute(path)?;
        let mut existing = spelling.clone();
        let mut missing = vec![];
        loop {
            match fs::metadata(&existing) {
                Ok(_) => break,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    match fs::symlink_metadata(&existing){Ok(_)=>return Err(invalid(format!("{} runs through a symlink to nothing ({}): it could later reach anywhere, so it is refused",spelling.display(),existing.display()))),Err(e)if e.kind()==io::ErrorKind::NotFound=>{},Err(e)=>return Err(e)}
                    missing.push(existing.clone());
                    existing = existing
                        .parent()
                        .ok_or_else(|| invalid("release path has no existing ancestor"))?
                        .into()
                }
                Err(e) => return Err(e),
            }
        }
        let canonical = existing.canonicalize()?;
        // Existing Unicode names are decided by OS identities. For a missing
        // Windows tail there is no inode yet and ASCII folding cannot prove
        // NTFS Unicode case equivalence (e.g. Ä/ä). Refuse this unresolved
        // domain rather than issue a false safe preparation for a future site.
        if cfg!(windows)
            && missing.iter().any(|p| {
                p.file_name()
                    .is_some_and(|n| !n.to_string_lossy().is_ascii())
            })
        {
            return Err(invalid("unproven non-ASCII missing Windows release path component; create the directories first so containment can be checked by identity"));
        }
        let id = identity(&canonical)?;
        let result = Observed {
            existing,
            canonical,
            identity: id,
            missing,
        };
        self.observed.push(result.clone());
        Ok(result)
    }
    pub fn verify(&self) -> io::Result<()> {
        for o in &self.observed {
            if o.existing.canonicalize()? != o.canonical || identity(&o.canonical)? != o.identity {
                return Err(invalid(
                    "release output path identity changed during planning",
                ));
            }
            for p in &o.missing {
                match fs::symlink_metadata(p) {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                    Ok(_) => return Err(invalid("release output path appeared during planning")),
                }
            }
        }
        Ok(())
    }
    fn within(&mut self, path: &Path, dir: &Path) -> io::Result<bool> {
        let target = self.observe(dir)?;
        if !target.missing.is_empty() {
            return Ok(false);
        }
        let current = self.observe(path)?;
        let mut cur = current.canonical;
        loop {
            if identity(&cur)? == target.identity {
                return Ok(true);
            }
            let Some(up) = cur.parent() else {
                return Ok(false);
            };
            if up == cur {
                return Ok(false);
            }
            cur = up.into();
        }
    }
    fn eventual(&mut self, path: &Path) -> io::Result<PathBuf> {
        let o = self.observe(path)?;
        let mut resolved = o.canonical;
        for missing in o.missing.iter().rev() {
            resolved.push(
                missing
                    .file_name()
                    .ok_or_else(|| invalid("missing path has no name"))?,
            );
        }
        Ok(resolved)
    }
}
pub fn within(path: &Path, dir: &Path) -> io::Result<bool> {
    let mut snapshot = IdentitySnapshot::default();
    let answer = snapshot.within(path, dir)?;
    snapshot.verify()?;
    Ok(answer)
}
pub fn holds_earlier_build(dir: &Path) -> bool {
    let result = (|| -> io::Result<bool> {
        let mut inputs = InputSnapshot::new();
        let value = inputs.json(&dir.join("build.json"), 1024 * 1024)?;
        let answer = value.is_object()
            && [
                "frameOrigin",
                "libraryOrigin",
                "dev",
                "testKey",
                "histories",
            ]
            .iter()
            .all(|k| value.get(k).is_some());
        inputs.verify()?;
        Ok(answer)
    })();
    result.unwrap_or(false)
}
fn contains(path: &Path, parent: &Path) -> bool {
    let p = path.components().collect::<Vec<_>>();
    let d = parent.components().collect::<Vec<_>>();
    p.len() >= d.len()
        && p.iter().zip(d).all(|(a, b)| {
            if cfg!(windows) {
                a.as_os_str()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
            } else {
                *a == b
            }
        })
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preparation {
    pub site: PathBuf,
    pub out: PathBuf,
    pub published: Option<PathBuf>,
    pub site_exists: bool,
    pub out_exists: bool,
    pub earlier_build: bool,
    pub legacy_action: &'static str,
    pub native_action: &'static str,
    pub writes_performed: bool,
    pub retained_required: bool,
}
/// Admit all original containment and earlier-build rules without performing
/// the old mkdir/rm. A future executor must use the existing owned build journal
/// and retain prior output; this plan never authorizes arbitrary deletion.
pub fn prepare_home_web_out(
    site: &Path,
    out: &Path,
    published: Option<&Path>,
) -> io::Result<Preparation> {
    let mut context = Context {
        snapshot: InputSnapshot::new(),
        missing: BTreeSet::new(),
        directories: BTreeSet::new(),
        paths: IdentitySnapshot::default(),
    };
    let result = prepare(&mut context, site, out, published)?;
    context.verify()?;
    Ok(result)
}
pub(super) fn prepare(
    context: &mut Context,
    site: &Path,
    out: &Path,
    published: Option<&Path>,
) -> io::Result<Preparation> {
    let (site, out) = (absolute(site)?, absolute(out)?);
    let published = published.map(absolute).transpose()?;
    let site_exists = fs::metadata(&site).is_ok();
    if site_exists && !fs::metadata(&site)?.is_dir() {
        return Err(invalid("release site is not a folder"));
    }
    let resolved_site = context.paths.eventual(&site)?;
    let resolved_out = context.paths.eventual(&out)?;
    // Existing aliases are compared by OS identity. A missing site would be
    // created by the legacy helper; compare its future normalized destination
    // too, without creating that directory merely to obtain an inode.
    if context.paths.within(&out, &site)? || contains(&resolved_out, &resolved_site) {
        return Err(invalid(format!("--home-web-out {} is inside the site ({}), and the site is mirrored to bento.page: put it anywhere else",out.display(),site.display())));
    }
    if context.paths.within(&site, &out)? || contains(&resolved_site, &resolved_out) {
        return Err(invalid(format!("--home-web-out {} contains the site ({}): it is emptied before every build, so it must be a folder of its own",out.display(),site.display())));
    }
    if let Some(p) = &published {
        if context.paths.within(&out, p)? {
            return Err(invalid(format!("--home-web-out {} is inside the published tree ({}), which the next release copies into the site: put it anywhere else",out.display(),p.display())));
        }
        if context.paths.within(p, &out)? {
            return Err(invalid(format!("--home-web-out {} contains the published tree ({}): it is emptied before every build, so it must be a folder of its own",out.display(),p.display())));
        }
    }
    let out_exists = fs::metadata(&out).is_ok();
    let mut earlier = false;
    if out_exists {
        if !fs::metadata(&out)?.is_dir() {
            return Err(invalid(format!(
                "--home-web-out {} is not a folder",
                out.display()
            )));
        }
        let canonical = out.canonicalize()?;
        let entries = context.directory(&canonical)?;
        if !entries.is_empty() {
            let build = canonical.join("build.json");
            let value = if context.exists(&build)? {
                context.snapshot.json(&build, 1024 * 1024).ok()
            } else {
                None
            };
            earlier = value.is_some_and(|v| {
                v.is_object()
                    && [
                        "frameOrigin",
                        "libraryOrigin",
                        "dev",
                        "testKey",
                        "histories",
                    ]
                    .iter()
                    .all(|k| v.get(k).is_some())
            });
            if !earlier {
                return Err(invalid(format!("--home-web-out {} holds something other than an earlier home/web build (no build.json of one): it would be emptied, so pick an empty or new folder",out.display())));
            }
        }
    }
    Ok(Preparation {
        site,
        out,
        published,
        site_exists,
        out_exists,
        earlier_build: earlier,
        legacy_action: if out_exists {
            "remove-existing-output"
        } else {
            "no-output-to-remove"
        },
        native_action: if out_exists {
            "owned-retained-rebuild-required"
        } else {
            "fresh-owned-build-required"
        },
        writes_performed: false,
        retained_required: out_exists,
    })
}
