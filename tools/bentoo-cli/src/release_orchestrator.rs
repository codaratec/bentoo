// SPDX-License-Identifier: MIT
//! Native release orchestration for `scripts/release.mjs`.
//! It reuses the audited native artifact, pins, shell and build commands; it
//! never searches for a private key and never publishes. Every output tree must
//! be disjoint from the checkout and the published site before anything is
//! staged or signed.
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    env, fs, io,
    path::{Component, Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const APPS_PIN: &str = "9b9463db5460482f2a8b3458b4694d3d1ab0c1d36846f037b6587e7d551bce52";
const MARKER: &str = ".bento-release.json";
const USAGE: &str = "bentoo release --app slides|spaces|dash [--no-build] --key FILE [--out DIR] [--allow-missing-published] [--results DIR] [--print-notes] [--home-web --frame-origin URL [--home-web-out DIR] [--home-web-dev] [--home-web-first] [--home-web-identity]]\n  Native release.mjs orchestration. An explicit --key is required; no default key is searched.\n  Slides packs/site content and opt-in home/web are built natively. Nothing is published.";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

#[derive(Clone, Copy)]
struct App {
    key: &'static str,
    app_id: &'static str,
    dir: &'static str,
    shell: &'static str,
    tag_prefix: &'static str,
    label: &'static str,
    owns_site: bool,
    changelog: &'static str,
    agents: Option<&'static str>,
    packs: bool,
}

fn registry() -> [App; 3] {
    [
        App {
            key: "slides",
            app_id: "bento-slides",
            dir: "slides",
            shell: "Bento_Slides.bento.html",
            tag_prefix: "",
            label: "bento/slides",
            owns_site: true,
            changelog: "CHANGELOG.md",
            agents: Some("docs/agents.md"),
            packs: true,
        },
        App {
            key: "spaces",
            app_id: "bento-spaces",
            dir: "spaces",
            shell: "Bento_Spaces.bento.html",
            tag_prefix: "spaces-",
            label: "bento/spaces",
            owns_site: false,
            changelog: "spaces/CHANGELOG.md",
            agents: Some("docs/spaces-agents.md"),
            packs: false,
        },
        App {
            key: "dash",
            app_id: "bento-dash",
            dir: "dash",
            shell: "Bento_Dash.bento.html",
            tag_prefix: "dash-",
            label: "bento/dash",
            owns_site: false,
            changelog: "dash/CHANGELOG.md",
            agents: None,
            packs: false,
        },
    ]
}

fn check_registry(root: &Path) -> io::Result<()> {
    use sha2::{Digest, Sha256};
    let raw = fs::read_to_string(root.join("scripts/apps.mjs"))?;
    let normalized = raw.replace("\r\n", "\n");
    let digest = Sha256::digest(normalized.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if digest != APPS_PIN {
        return Err(invalid(
            "scripts/apps.mjs changed; review the native release registry before updating the pin",
        ));
    }
    Ok(())
}

fn clean_path(root: &Path, value: &str) -> PathBuf {
    let base = if Path::new(value).is_absolute() {
        PathBuf::from(value)
    } else {
        root.join(value)
    };
    let mut out = PathBuf::new();
    for part in base.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

struct Options {
    app: App,
    key: PathBuf,
    site: PathBuf,
    published: PathBuf,
    results: PathBuf,
    no_build: bool,
    allow_missing: bool,
    print_notes: bool,
    version: String,
    home: Option<crate::home_release::Options>,
}

fn value_of<'a>(args: &'a [String], at: usize, flag: &str) -> io::Result<&'a str> {
    args.get(at + 1)
        .filter(|next| !next.starts_with("--"))
        .map(String::as_str)
        .ok_or_else(|| invalid(format!("{flag} requires a value")))
}

fn parse(root: &Path, args: &[String]) -> io::Result<Options> {
    let root = crate::canonical_root(root.to_path_buf())?;
    let root = root.as_path();
    let mut app_key = "slides".to_owned();
    let mut key = None;
    let mut out = None;
    let mut results = None;
    let mut no_build = false;
    let mut allow_missing = false;
    let mut print_notes = false;
    let mut seen = BTreeSet::new();
    let mut at = 0;
    while at < args.len() {
        let flag = args[at].as_str();
        let once = |seen: &mut BTreeSet<String>| -> io::Result<()> {
            if !seen.insert(flag.to_owned()) {
                return Err(invalid(format!("repeated {flag}")));
            }
            Ok(())
        };
        match flag {
            "--app" => {
                once(&mut seen)?;
                app_key = value_of(args, at, flag)?.to_owned();
                at += 2;
            }
            "--key" => {
                once(&mut seen)?;
                key = Some(clean_path(root, value_of(args, at, flag)?));
                at += 2;
            }
            "--out" => {
                once(&mut seen)?;
                out = Some(clean_path(root, value_of(args, at, flag)?));
                at += 2;
            }
            "--results" => {
                once(&mut seen)?;
                results = Some(clean_path(root, value_of(args, at, flag)?));
                at += 2;
            }
            "--no-build" => {
                once(&mut seen)?;
                no_build = true;
                at += 1;
            }
            "--allow-missing-published" => {
                once(&mut seen)?;
                allow_missing = true;
                at += 1;
            }
            "--print-notes" => {
                once(&mut seen)?;
                print_notes = true;
                at += 1;
            }
            "--frame-origin" | "--home-web-out" => {
                once(&mut seen)?;
                value_of(args, at, flag)?;
                at += 2;
            }
            "--home-web" | "--home-web-dev" | "--home-web-first" | "--home-web-identity" => {
                once(&mut seen)?;
                at += 1;
            }
            _ => return Err(invalid(format!("unknown release option {flag}"))),
        }
    }
    let app = registry()
        .into_iter()
        .find(|item| item.key == app_key)
        .ok_or_else(|| {
            invalid(format!(
                "unknown --app \"{app_key}\". Known: slides, spaces, dash"
            ))
        })?;
    // No implicit key lookup, ever: the maintainer supplies the signing key.
    // Reading release notes never touches a key.
    let key = if print_notes {
        key.unwrap_or_default()
    } else {
        key.ok_or_else(|| {
            invalid("release requires --key FILE; no default signing key is searched")
        })?
    };
    let version = version_of(root, &app)?;
    let site = out.unwrap_or_else(|| root.join("site"));
    let published = env::var_os("BENTO_SITE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.parent().unwrap_or(root).join("bento-site"));
    if site == root || site.starts_with(&published) || published.starts_with(&site) {
        return Err(invalid(
            "release output must be a separate tree, not the checkout or the published tree",
        ));
    }
    let results = results.unwrap_or_else(|| root.join("tools/bentoo-cli/.cache/results"));
    let home = crate::home_release::home_web_options(args, &site)?;
    Ok(Options {
        app,
        key,
        site,
        published,
        results,
        no_build,
        allow_missing,
        print_notes,
        version,
        home,
    })
}

fn version_of(root: &Path, app: &App) -> io::Result<String> {
    let path = root.join(app.dir).join("package.json");
    let package: Value = serde_json::from_slice(&fs::read(&path)?)
        .map_err(|error| invalid(format!("{}: {error}", path.display())))?;
    let version = package
        .get("version")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(format!("{} has no version", path.display())))?;
    parse_version(version)?;
    Ok(version.to_owned())
}

fn parse_version(value: &str) -> io::Result<[i64; 3]> {
    let parts = value.split('.').collect::<Vec<_>>();
    if parts.len() != 3 {
        return Err(invalid(format!(
            "version {value} is not three numeric parts"
        )));
    }
    let mut out = [0; 3];
    for (at, part) in parts.iter().enumerate() {
        out[at] = part
            .parse::<i64>()
            .map_err(|_| invalid(format!("version {value} is not three numeric parts")))?;
    }
    Ok(out)
}

fn cmp_ver(a: &str, b: &str) -> io::Result<i64> {
    let a = parse_version(a)?;
    let b = parse_version(b)?;
    for at in 0..3 {
        if a[at] != b[at] {
            return Ok(a[at] - b[at]);
        }
    }
    Ok(0)
}

fn floor_check(root: &Path, app: &App, version: &str) -> io::Result<()> {
    if !app.owns_site {
        return Ok(());
    }
    let source = fs::read_to_string(root.join("convert/src/deliver.ts"))?;
    let marker = "export const MIN_SHELL_VERSION = '";
    let from = source
        .find(marker)
        .ok_or_else(|| invalid("convert/src/deliver.ts has no MIN_SHELL_VERSION"))?
        + marker.len();
    let to = source[from..]
        .find('\'')
        .ok_or_else(|| invalid("convert/src/deliver.ts has an unterminated MIN_SHELL_VERSION"))?
        + from;
    let floor = &source[from..to];
    if cmp_ver(version, floor)? < 0 {
        return Err(invalid(format!(
            "{} v{version} is below MIN_SHELL_VERSION {floor} (convert/src/deliver.ts): bento.page/import would refuse this release",
            app.app_id
        )));
    }
    Ok(())
}

fn changelog_path(root: &Path, app: &App) -> PathBuf {
    let by_convention = root.join(app.dir).join("CHANGELOG.md");
    if by_convention.is_file() {
        by_convention
    } else {
        root.join(app.changelog)
    }
}

struct Section {
    version: String,
    heads: Vec<String>,
}

fn changelog_sections(text: &str) -> Vec<Section> {
    let mut sections = Vec::new();
    let mut current: Option<Section> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## [") {
            if let Some(end) = rest.find(']') {
                let version = &rest[..end];
                if !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
                    if let Some(section) = current.take() {
                        if !section.heads.is_empty() {
                            sections.push(section);
                        }
                    }
                    current = Some(Section {
                        version: version.to_owned(),
                        heads: Vec::new(),
                    });
                    continue;
                }
            }
        }
        if let Some(section) = current.as_mut() {
            if let Some(rest) = line.strip_prefix("- **") {
                if let Some(end) = rest.find("**") {
                    let head = rest[..end].split_whitespace().collect::<Vec<_>>().join(" ");
                    section.heads.push(head);
                }
            }
        }
    }
    if let Some(section) = current.take() {
        if !section.heads.is_empty() {
            sections.push(section);
        }
    }
    sections
}

fn recent_sections<'a>(sections: &'a [Section], version: &str, span: usize) -> Vec<&'a Section> {
    sections
        .iter()
        .filter(|section| cmp_ver(&section.version, version).unwrap_or(1) <= 0)
        .take(span)
        .collect()
}

fn notes_string(sections: &[Section], version: &str) -> Option<String> {
    let recent = recent_sections(sections, version, 3);
    if recent.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    let mut total = 0;
    for section in &recent {
        for head in &section.heads {
            if total >= 6 {
                break;
            }
            lines.push(format!(
                "• {}{}",
                head,
                if section.version == version {
                    String::new()
                } else {
                    format!("  ({})", section.version)
                }
            ));
            total += 1;
        }
        if total >= 6 {
            break;
        }
    }
    let all = recent
        .iter()
        .map(|section| section.heads.len())
        .sum::<usize>();
    if all > total {
        lines.push(format!("…and {} more", all - total));
    }
    Some(lines.join("\n"))
}

fn notes_by_version(sections: &[Section], version: &str) -> Option<Value> {
    let mut out = serde_json::Map::new();
    for section in recent_sections(sections, version, 6) {
        out.insert(
            section.version.clone(),
            json!(section.heads.iter().take(8).collect::<Vec<_>>()),
        );
    }
    if out.is_empty() {
        None
    } else {
        Some(Value::Object(out))
    }
}

fn read_notes(root: &Path, options: &Options) -> (Option<String>, Option<Value>) {
    match fs::read_to_string(changelog_path(root, &options.app)) {
        Ok(text) => {
            let sections = changelog_sections(&text);
            (
                notes_string(&sections, &options.version),
                notes_by_version(&sections, &options.version),
            )
        }
        Err(_) => (None, None),
    }
}

fn git(root: &Path, args: &[&str]) -> io::Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()?;
    if !output.status.success() {
        return Err(invalid(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn check_gate(root: &Path, options: &Options) -> io::Result<Option<String>> {
    if options.site != root.join("site") {
        return Ok(None);
    }
    let head = git(root, &["rev-parse", "HEAD"])?;
    let dirty = git(root, &["status", "--porcelain", "--untracked-files=no"])?;
    if !dirty.is_empty() {
        return Err(invalid(format!(
            "tracked files differ from HEAD ({})",
            &head[..9]
        )));
    }
    if !crate::check_runner::sweep::is_green(&options.results, &head, Some(options.app.key))? {
        return Err(invalid(format!(
            "{head} has no green native release proof for {}; run native-sweep --release {} first",
            options.app.app_id, options.app.key
        )));
    }
    Ok(Some(head))
}

fn copy_seed(source: &Path, destination: &Path) -> io::Result<usize> {
    let mut files = 0;
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(invalid(format!(
                "refusing symlink in published tree: {}",
                entry.path().display()
            )));
        }
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let target = destination.join(&name);
        if kind.is_dir() {
            files += copy_seed(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &target)?;
            files += 1;
        }
    }
    Ok(files)
}

fn copy_file(source: &Path, target: &Path) -> io::Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(source, target)?;
    Ok(())
}

fn iso_now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = seconds.div_euclid(86_400);
    let clock = seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = year + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        clock / 3600,
        (clock % 3600) / 60,
        clock % 60
    )
}

fn stage(root: &Path, options: &Options) -> io::Result<PathBuf> {
    let app = &options.app;
    let site = &options.site;
    let meta = fs::symlink_metadata(site);
    match meta {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(invalid("release output must not be a symlink"))
        }
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(site)?,
        Ok(_) => return Err(invalid("release output must be a directory")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::create_dir_all(site)?;
    if options.published.is_dir() {
        let seeded = copy_seed(&options.published, site)?;
        println!("• seeded site/ from the published tree ({seeded} files) — this build overwrites what it produces");
    } else if options.allow_missing {
        println!(
            "⚠ no published tree at {} — building a site with ONLY this app's artifacts",
            options.published.display()
        );
    } else {
        return Err(invalid(format!(
            "no published tree at {}, so this release cannot restore the apps it is not building. Clone it beside this repo, set BENTO_SITE_DIR, or pass --allow-missing-published for the first release ever",
            options.published.display()
        )));
    }
    let shell_source = root.join(app.dir).join("dist-single").join(app.shell);
    let staged = site.join("releases").join(app.dir).join(app.shell);
    copy_file(&shell_source, &staged)?;
    copy_file(&shell_source, &site.join(app.dir).join("index.html"))?;
    if let Some(agents) = app.agents {
        let source = root.join(agents);
        if source.is_file() {
            let text = fs::read_to_string(&source)?.replace("__APP_VERSION__", &options.version);
            fs::write(site.join(app.dir).join("agents.md"), text)?;
        }
    }
    fs::write(site.join("CNAME"), "bento.page\n")?;
    fs::write(site.join(".nojekyll"), "")?;
    Ok(staged)
}

fn write_args(args: &mut Vec<String>, flag: &str, value: &Path) {
    args.push(flag.to_owned());
    args.push(value.to_string_lossy().into_owned());
}

fn build_shell(root: &Path, options: &Options) -> io::Result<()> {
    if options.no_build {
        return Ok(());
    }
    println!("Building {} v{}…", options.app.app_id, options.version);
    crate::commands::run(vec![
        "build".to_owned(),
        "--app".to_owned(),
        options.app.key.to_owned(),
        "--root".to_owned(),
        root.to_string_lossy().into_owned(),
    ])
}

/// The explicit key's public half is the trust root for the signed history.
/// With the maintainer's real key this equals the updater's embedded JWK; with
/// a throwaway rehearsal key it keeps the proof self-consistent.
fn public_key_file(key: &Path, directory: &Path) -> io::Result<PathBuf> {
    let meta = fs::symlink_metadata(key)
        .map_err(|error| invalid(format!("cannot read release key: {error}")))?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 1024 * 1024 {
        return Err(invalid("release key must be a bounded regular file"));
    }
    let value: Value = serde_json::from_slice(&fs::read(key)?)
        .map_err(|error| invalid(format!("invalid release key JSON: {error}")))?;
    let public = value
        .get("public")
        .filter(|value| value.is_object())
        .ok_or_else(|| invalid("release key has no public half"))?;
    let path = directory.join("public.json");
    fs::write(&path, serde_json::to_vec_pretty(public).map_err(invalid)?)?;
    Ok(path)
}

fn sign(
    root: &Path,
    options: &Options,
    staged: &Path,
    notes: Option<&str>,
    notes_from: Option<&Value>,
) -> io::Result<PathBuf> {
    let app = &options.app;
    let pins_dir = root
        .join("tools/bentoo-cli/.cache/release-pins")
        .join(app.key);
    fs::create_dir_all(&pins_dir)?;
    let pins = pins_dir.join("pins.json");
    let mut derive = vec!["derive-pins".to_owned()];
    write_args(&mut derive, "--shell", staged);
    write_args(&mut derive, "--out", &pins);
    write_args(&mut derive, "--root", root);
    crate::native_gates::run(&derive)?;

    let mut gate = vec![
        "shell-gate".to_owned(),
        staged.to_string_lossy().into_owned(),
    ];
    write_args(&mut gate, "--root", root);
    crate::shell_gate::run(&gate, root).map_err(|error| invalid(error.message))?;

    let manifest = staged.parent().unwrap_or(staged).join("manifest.json");
    let url = format!("https://bento.page/releases/{}/{}", app.dir, app.shell);
    let mut args = vec!["sign-release".to_owned()];
    write_args(&mut args, "--shell", staged);
    write_args(&mut args, "--app", Path::new(app.app_id));
    write_args(&mut args, "--version", Path::new(&options.version));
    write_args(&mut args, "--url", Path::new(&url));
    write_args(&mut args, "--key", &options.key);
    write_args(&mut args, "--pins", &pins);
    write_args(&mut args, "--out", &manifest);
    write_args(&mut args, "--root", root);
    if let Some(notes) = notes {
        write_args(&mut args, "--notes", Path::new(notes));
    }
    if let Some(notes) = notes_from {
        args.push("--notes-from".to_owned());
        args.push(serde_json::to_string(notes).map_err(invalid)?);
    }
    crate::release_commands::run(&args)?;

    let history = staged.parent().unwrap_or(staged).join("history.json");
    let mut history_args = vec!["sign-history".to_owned()];
    write_args(&mut history_args, "--app", Path::new(app.app_id));
    write_args(&mut history_args, "--version", Path::new(&options.version));
    write_args(&mut history_args, "--shell", staged);
    write_args(&mut history_args, "--pins", &pins);
    write_args(&mut history_args, "--key", &options.key);
    write_args(
        &mut history_args,
        "--public-key",
        &public_key_file(&options.key, &pins_dir)?,
    );
    write_args(&mut history_args, "--out", &history);
    write_args(&mut history_args, "--root", root);
    if history.is_file() {
        write_args(&mut history_args, "--held", &history);
    } else if options.published.join(".git").exists() {
        let seed = pins_dir.join("seed.json");
        let mut backfill = vec!["history-backfill".to_owned()];
        write_args(&mut backfill, "--site", &options.published);
        write_args(&mut backfill, "--dir", Path::new(app.dir));
        write_args(&mut backfill, "--app", Path::new(app.app_id));
        write_args(&mut backfill, "--out", &seed);
        write_args(&mut backfill, "--root", root);
        crate::history_backfill::run(&backfill, root).map_err(|error| invalid(error.message))?;
        write_args(&mut history_args, "--seed", &seed);
    } else {
        println!("⚠ no published history and no live repository to backfill from: the history starts at this release");
    }
    crate::release_commands::run(&history_args)?;
    Ok(manifest)
}

/// Seeding restores the previous release's packs. Old-version packs must go
/// before the new ones are emitted: `sign-packs` refuses two packs claiming
/// the same language, even when their filenames differ.
fn prune_old_packs(dir: &Path, version: &str) -> io::Result<usize> {
    if !dir.try_exists()? {
        return Ok(0);
    }
    let mut dropped = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(invalid("refusing symlink in the language pack directory"));
        }
        if !kind.is_file() {
            continue;
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("language pack filename is not UTF8"))?;
        let rest = name
            .strip_prefix("bento-slides-")
            .and_then(|value| value.strip_suffix(".pack.json"));
        let Some((old, language)) = rest.and_then(|value| value.split_once('-')) else {
            continue;
        };
        if language.is_empty() || parse_version(old).is_err() {
            continue;
        }
        if old != version {
            fs::remove_file(entry.path())?;
            dropped += 1;
        }
    }
    Ok(dropped)
}

fn stage_packs(root: &Path, options: &Options) -> io::Result<()> {
    if !options.app.packs {
        return Ok(());
    }
    let dir = options.site.join("releases/slides/packs");
    let dropped = prune_old_packs(&dir, &options.version)?;
    let emitted = crate::i18n::emit_packs(root, &options.version, &dir)?;
    println!(
        "language packs: emitted {emitted}, dropped {dropped} old-version file(s) → {}",
        dir.display()
    );
    let envelope =
        crate::release_artifacts::sign_packs(&crate::release_artifacts::SignPacksOptions {
            packs_dir: &dir,
            key: &options.key,
            version: Some(&options.version),
            url_base: "packs",
            at: &iso_now(),
        })?;
    if let Some(envelope) = envelope {
        let index = options.site.join("releases/slides/packs.json");
        fs::write(&index, envelope)?;
        println!("pack index: signed → {}", index.display());
    }
    Ok(())
}

fn write_skill_zip(source: &Path, target: &Path) -> io::Result<()> {
    use std::io::Write as _;
    let bytes = fs::read(source)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut archive = zip::ZipWriter::new(fs::File::create(target)?);
    archive.start_file(
        "bento-slides/SKILL.md",
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated),
    )?;
    archive.write_all(&bytes)?;
    archive.finish()?;
    Ok(())
}

fn stage_guestbook(root: &Path, site: &Path, staged: &Path) -> io::Result<()> {
    let source = root.join("working/guestbook-live/guestbook.bento.html");
    if !source.try_exists()? {
        println!("guestbook: not armed (working/guestbook-live/ empty) — skipped");
        return Ok(());
    }
    let shell = fs::read_to_string(staged)?;
    let current = fs::read_to_string(&source)?;
    let doc = crate::guestbook::extract_doc(&current)?;
    let reshelled = crate::guestbook::splice_doc(&shell, &doc)?;
    // The epoch file keeps the same room and walls; only its runtime changes.
    fs::write(&source, &reshelled)?;
    fs::write(site.join("guestbook.bento.html"), &reshelled)?;
    let room = doc["collab"]["room"]
        .as_str()
        .and_then(|value| value.rsplit('/').next())
        .unwrap_or("?");
    println!("guestbook: re-shelled current epoch onto the fresh shell (room {room})");
    Ok(())
}

fn stage_site_content(root: &Path, options: &Options, staged: &Path) -> io::Result<()> {
    if !options.app.owns_site {
        println!(
            "site content: owned by slides — left as published ({} release)",
            options.app.app_id
        );
        return Ok(());
    }
    let site = &options.site;
    let shell = root.join("slides/dist-single/Bento_Slides.bento.html");

    let args = vec![
        "site-assets".to_owned(),
        "--shell".to_owned(),
        shell.to_string_lossy().into_owned(),
        "--out".to_owned(),
        site.to_string_lossy().into_owned(),
        "--root".to_owned(),
        root.to_string_lossy().into_owned(),
    ];
    crate::codegen::run(&args)?;

    let decks = crate::deck_assets::build(
        root,
        &crate::deck_assets::Options {
            workspace: None,
            kind: crate::deck_assets::Kind::All,
            shell: Some(shell),
        },
    )?;
    for name in crate::deck_assets::GALLERY_FILES {
        copy_file(
            &decks.workspace.join(name),
            &site.join("gallery").join(name),
        )?;
    }
    copy_file(
        &decks.workspace.join("404.bento.html"),
        &site.join("404.bento.html"),
    )?;
    copy_file(
        &decks.workspace.join("the-announcement.bento.html"),
        &site.join("hello.bento.html"),
    )?;

    copy_file(&site.join("slides/agents.md"), &site.join("agents.md"))?;
    let skill = root.join("plugins/bento-slides/skills/bento-slides/SKILL.md");
    copy_file(&skill, &site.join("skills/bento-slides/SKILL.md"))?;
    copy_file(&skill, &site.join("skills/bento-deck/SKILL.md"))?;
    write_skill_zip(&skill, &site.join("skills/bento-slides.zip"))?;

    copy_file(&root.join("LICENSE"), &site.join("LICENSE"))?;
    copy_file(
        &root.join("site-src/help.html"),
        &site.join("help/index.html"),
    )?;
    let schema = site.join("schema");
    fs::create_dir_all(&schema)?;
    let mut schemas = fs::read_dir(root.join("schema"))?.collect::<Result<Vec<_>, _>>()?;
    schemas.sort_by_key(|entry| entry.file_name());
    for entry in schemas {
        if entry.file_type()?.is_file() && entry.path().extension().is_some_and(|ext| ext == "json")
        {
            copy_file(&entry.path(), &schema.join(entry.file_name()))?;
        }
    }
    copy_file(&root.join("site-src/llms.txt"), &site.join("llms.txt"))?;
    copy_file(&root.join("site-src/404.html"), &site.join("404.html"))?;

    let tools = crate::deps::prepare(root)?;
    crate::convert::build(root, &tools.esbuild, &site.join("convert/index.html"))?;
    copy_file(
        &root.join("site-src/import.html"),
        &site.join("import/index.html"),
    )?;
    crate::qr_page::build_checked(root, &site.join("q/index.html"))?;

    copy_file(
        &root.join("site-src/guestbook.html"),
        &site.join("guestbook/index.html"),
    )?;
    stage_guestbook(root, site, staged)?;
    println!("site content: rebuilt slides-derived pages and decks");
    Ok(())
}

fn home_release_args(root: &Path, options: &Options) -> Vec<String> {
    let home = options.home.as_ref().expect("home-web release options");
    let mut args = vec![
        "home-web-release-plan".to_owned(),
        "--root".to_owned(),
        root.to_string_lossy().into_owned(),
        "--site".to_owned(),
        options.site.to_string_lossy().into_owned(),
        "--published".to_owned(),
        options.published.to_string_lossy().into_owned(),
        "--key".to_owned(),
        options.key.to_string_lossy().into_owned(),
        "--pending".to_owned(),
        options.app.key.to_owned(),
        "--home-web".to_owned(),
        "--frame-origin".to_owned(),
        home.frame_origin.clone(),
        "--home-web-out".to_owned(),
        home.out.to_string_lossy().into_owned(),
    ];
    if home.dev {
        args.push("--home-web-dev".to_owned());
    }
    if home.first {
        args.push("--home-web-first".to_owned());
    }
    if home.identity {
        args.push("--home-web-identity".to_owned());
    }
    args
}

fn home_workspace(home: &crate::home_release::Options) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(home.out.to_string_lossy().as_bytes());
    format!(
        "release-{}",
        digest
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    )
}

fn native_home_build_args(
    root: &Path,
    home: &crate::home_release::Options,
    histories: &[crate::home_release::History],
    public_key: Option<&Path>,
    workspace: &str,
    check: bool,
) -> Vec<String> {
    let mut args = vec![
        "home-web-build".to_owned(),
        "--root".to_owned(),
        root.to_string_lossy().into_owned(),
        "--workspace".to_owned(),
        workspace.to_owned(),
        "--frame-origin".to_owned(),
        home.frame_origin.clone(),
    ];
    if let Some(origin) = home.library_origin.as_deref() {
        args.extend(["--library-origin".to_owned(), origin.to_owned()]);
    }
    for history in histories {
        args.extend([
            "--history".to_owned(),
            history.file.to_string_lossy().into_owned(),
        ]);
    }
    if home.dev {
        args.push("--dev".to_owned());
    }
    if let Some(key) = public_key {
        args.extend(["--key".to_owned(), key.to_string_lossy().into_owned()]);
    }
    if home.identity {
        args.push("--identity".to_owned());
    }
    if check {
        args.push("--check".to_owned());
    }
    args
}

fn home_public_key(root: &Path, options: &Options) -> io::Result<Option<PathBuf>> {
    if !options.home.as_ref().is_some_and(|home| home.dev) {
        return Ok(None);
    }
    let dir = root.join("tools/bentoo-cli/.cache/home-web");
    fs::create_dir_all(&dir)?;
    public_key_file(&options.key, &dir).map(Some)
}

fn home_preflight(root: &Path, options: &Options) -> io::Result<crate::home_release::Plan> {
    let args = home_release_args(root, options);
    let plan = crate::home_release::plan(&args, root)?;
    plan.verify_inputs()?;
    let home = options.home.as_ref().expect("home-web release options");
    let workspace = home_workspace(home);
    let public = home_public_key(root, options)?;
    if plan.histories.is_empty() && home.dev {
        println!("• home/web: no published history to check before signing; the full checked build runs after this release's history is signed");
    } else {
        let args = native_home_build_args(
            root,
            home,
            &plan.histories,
            public.as_deref(),
            &workspace,
            true,
        );
        let (_, checked) = crate::home_web_build::Options::parse(&args, root)?;
        crate::home_web_build::build(root, &checked)?;
        println!(
            "• home/web: original checked build passed; histories {}",
            plan.histories
                .iter()
                .map(|h| h.app_id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    Ok(plan)
}

fn home_build(root: &Path, options: &Options) -> io::Result<()> {
    let home = options.home.as_ref().expect("home-web release options");
    if crate::home_release::within(&home.out, &options.site)?
        || crate::home_release::within(&options.site, &home.out)?
        || crate::home_release::within(&home.out, &options.published)?
        || crate::home_release::within(&options.published, &home.out)?
    {
        return Err(invalid(
            "home/web output must stay disjoint from the site and published trees",
        ));
    }
    let histories = crate::home_release::published_histories(
        root,
        &options.site,
        &crate::home_release::registered_apps(),
        None,
    )?;
    let public = home_public_key(root, options)?;
    let workspace = home_workspace(home);
    let checked =
        native_home_build_args(root, home, &histories, public.as_deref(), &workspace, true);
    let (_, checked_options) = crate::home_web_build::Options::parse(&checked, root)?;
    crate::home_web_build::build(root, &checked_options)?;
    let args = native_home_build_args(root, home, &histories, public.as_deref(), &workspace, false);
    let (_, build_options) = crate::home_web_build::Options::parse(&args, root)?;
    let report = crate::home_web_build::build(root, &build_options)?;
    let built = PathBuf::from(
        report
            .output
            .ok_or_else(|| invalid("home/web build produced no output path"))?,
    );
    for name in crate::home_web_build::FILES {
        copy_file(&built.join(name), &home.out.join(name))?;
    }
    println!(
        "• home/web: {}build with {} histories, frame {} → {} (not deployed)",
        if home.dev { "DEVELOPMENT " } else { "" },
        histories
            .iter()
            .map(|h| h.app_id.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        home.frame_origin,
        home.out.display()
    );
    Ok(())
}

fn home_sign(root: &Path, options: &Options, plan: &crate::home_release::Plan) -> io::Result<()> {
    println!(
        "• home/web: signing the bento/home release list{} → releases/home-web/served.json",
        if options.home.as_ref().is_some_and(|h| h.first) {
            " (the first)"
        } else {
            ""
        }
    );
    crate::home_signing::run(&plan.native_served_args, root)
        .map_err(|error| invalid(error.to_string()))?;
    Ok(())
}

pub fn handles(argument: &str) -> bool {
    argument == "release"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    if args
        .iter()
        .skip(1)
        .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
    {
        println!("{USAGE}");
        return Ok(());
    }
    let root = crate::canonical_root(root.to_path_buf())?;
    let root = root.as_path();
    check_registry(root)?;
    let options = parse(root, &args[1..])?;
    floor_check(root, &options.app, &options.version)?;
    if options.print_notes {
        let path = changelog_path(root, &options.app);
        println!(
            "{} v{} — from {}\n",
            options.app.app_id,
            options.version,
            path.display()
        );
        let sections = fs::read_to_string(&path)
            .map(|text| changelog_sections(&text))
            .unwrap_or_default();
        println!(
            "{}",
            notes_string(&sections, &options.version).unwrap_or_else(|| {
                "(no notes — the changelog has no section for this version)".to_owned()
            })
        );
        return Ok(());
    }
    check_gate(root, &options)?;
    build_shell(root, &options)?;
    let staged = stage(root, &options)?;
    let home_plan = options
        .home
        .as_ref()
        .map(|_| home_preflight(root, &options))
        .transpose()?;
    let (notes, notes_from) = read_notes(root, &options);
    sign(
        root,
        &options,
        &staged,
        notes.as_deref(),
        notes_from.as_ref(),
    )?;
    stage_packs(root, &options)?;
    stage_site_content(root, &options, &staged)?;
    if let Some(plan) = home_plan.as_ref() {
        home_build(root, &options)?;
        home_sign(root, &options, plan)?;
    }
    let marker = json!({
        "app": options.app.key,
        "appId": options.app.app_id,
        "version": options.version,
        "at": iso_now(),
    });
    fs::write(
        options.site.join(MARKER),
        serde_json::to_vec_pretty(&marker).map_err(invalid)?,
    )?;
    println!(
        "\nSite assembled for {} — {} v{}:",
        options.app.label, options.app.app_id, options.version
    );
    println!(
        "Next: git push origin {}{} — then publish the staged tree with your own tooling.",
        options.app.tag_prefix, options.version
    );
    if let Some(home) = &options.home {
        println!(
            "Then, and only then, deploy {} (the site now carries its home/web release list).",
            home.out.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_matches_the_pinned_original_fields() {
        check_registry(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .as_path(),
        )
        .unwrap();
        let apps = registry();
        assert_eq!(apps.len(), 3);
        assert!(apps[0].owns_site && apps[0].packs);
        assert_eq!(apps[1].tag_prefix, "spaces-");
        assert_eq!(apps[2].label, "bento/dash");
    }

    #[test]
    fn version_and_notes_follow_the_original_shape() {
        assert_eq!(cmp_ver("1.2.3", "1.2.2").unwrap(), 1);
        assert_eq!(cmp_ver("0.1.0", "0.1.0").unwrap(), 0);
        assert!(cmp_ver("0.0.9", "0.1.0").unwrap() < 0);
        let text = "## [1.2.3] - today\n\n- **First thing**\n- **Second thing**\n\n## [1.2.2]\n\n- **Older head**\n";
        let sections = changelog_sections(text);
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].heads, vec!["First thing", "Second thing"]);
        let notes = notes_string(&sections, "1.2.3").unwrap();
        assert_eq!(
            notes,
            "• First thing\n• Second thing\n• Older head  (1.2.2)"
        );
        let by_version = notes_by_version(&sections, "1.2.3").unwrap();
        assert_eq!(by_version["1.2.3"][0], "First thing");
    }

    #[test]
    fn history_trust_root_comes_from_the_explicit_public_half() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            env::temp_dir().join(format!("bentoo-release-key-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let key = dir.join("key.json");
        fs::write(&key, json!({
            "kind": "bento-release-key-THROWAWAY",
            "public": {"kty": "EC", "crv": "P-256", "x": "x-value", "y": "y-value"},
            "private": {"kty": "EC", "crv": "P-256", "x": "x-value", "y": "y-value", "d": "secret"}
        }).to_string()).unwrap();
        let public = public_key_file(&key, &dir).unwrap();
        let value: Value = serde_json::from_slice(&fs::read(public).unwrap()).unwrap();
        assert_eq!(value["x"], "x-value");
        assert_eq!(value["y"], "y-value");
        assert!(value.get("private").is_none());
        assert!(value.get("d").is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_language_packs_are_pruned_without_touching_other_files() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("bentoo-pack-prune-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let old = dir.join("bento-slides-1.2.2-ar.pack.json");
        let current = dir.join("bento-slides-1.2.3-ar.pack.json");
        let regional = dir.join("bento-slides-1.2.3-zh-Hans.pack.json");
        let other = dir.join("notes.txt");
        for path in [&old, &current, &regional, &other] {
            fs::write(path, "{}").unwrap();
        }
        assert_eq!(prune_old_packs(&dir, "1.2.3").unwrap(), 1);
        assert!(!old.exists());
        assert!(current.exists());
        assert!(regional.exists());
        assert!(other.exists());
        assert_eq!(prune_old_packs(&dir, "1.2.3").unwrap(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn guestbook_epoch_is_reshelled_without_losing_its_document() {
        let open = "<script type=\"application/bento+json\" id=\"bento-doc\">";
        let close = concat!("</scr", "ipt>");
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            env::temp_dir().join(format!("bentoo-gb-reshell-{}-{nonce}", std::process::id()));
        let epoch = root.join("working/guestbook-live/guestbook.bento.html");
        let site = root.join("site");
        let staged = site.join("releases/slides/Bento_Slides.bento.html");
        fs::create_dir_all(epoch.parent().unwrap()).unwrap();
        fs::create_dir_all(staged.parent().unwrap()).unwrap();
        fs::write(
            &staged,
            format!("NEW-RUNTIME{open}{{\"docId\":\"kept\"}}{close}"),
        )
        .unwrap();
        fs::write(
            &epoch,
            format!(
                "OLD-RUNTIME{open}{{\"docId\":\"kept\",\"collab\":{{\"room\":\"ws://relay/d/live-room\"}},\"html\":\"<b>wall</b>\"}}{close}"
            ),
        )
        .unwrap();
        stage_guestbook(&root, &site, &staged).unwrap();
        let current = fs::read_to_string(&epoch).unwrap();
        let published = fs::read_to_string(site.join("guestbook.bento.html")).unwrap();
        assert_eq!(current, published);
        assert!(current.contains("NEW-RUNTIME"));
        assert!(!current.contains("OLD-RUNTIME"));
        let doc = crate::guestbook::extract_doc(&current).unwrap();
        assert_eq!(doc["docId"], "kept");
        assert_eq!(doc["html"], "<b>wall</b>");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn args_refuse_implicit_keys_and_unframed_home_web() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let missing_key = ["release".to_owned(), "--app".to_owned(), "dash".to_owned()];
        assert!(run(&missing_key, &root).is_err());
        let slides = [
            "release".to_owned(),
            "--app".to_owned(),
            "slides".to_owned(),
            "--key".to_owned(),
            "k.json".to_owned(),
        ];
        assert_eq!(parse(&root, &slides[1..]).unwrap().app.key, "slides");
        let home = [
            "release".to_owned(),
            "--app".to_owned(),
            "dash".to_owned(),
            "--key".to_owned(),
            "k.json".to_owned(),
            "--home-web".to_owned(),
        ];
        let error = run(&home, &root).unwrap_err();
        assert!(error.to_string().contains("--frame-origin"));
        let framed = [
            "release".to_owned(),
            "--app".to_owned(),
            "dash".to_owned(),
            "--key".to_owned(),
            "k.json".to_owned(),
            "--home-web".to_owned(),
            "--frame-origin".to_owned(),
            "https://frame.example".to_owned(),
        ];
        assert!(parse(&root, &framed[1..]).unwrap().home.is_some());
    }

    #[test]
    fn release_gate_accepts_only_a_native_release_sweep_proof() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = env::temp_dir().join(format!(
            "bentoo-release-gate-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let git = |args: &[&str]| {
            let output = std::process::Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "git {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap().trim().to_owned()
        };
        git(&["init", "-q"]);
        git(&["config", "user.email", "test@example.invalid"]);
        git(&["config", "user.name", "bentoo test"]);
        git(&["commit", "--allow-empty", "-q", "-m", "gate fixture"]);
        let head = git(&["rev-parse", "HEAD"]);
        let results = root.join("results");
        fs::create_dir_all(&results).unwrap();
        let source = "a".repeat(64);
        let staged_source = "b".repeat(64);
        let artifacts = "c".repeat(64);
        let definition = "d".repeat(64);
        let executable = "e".repeat(64);
        let recipe = "f".repeat(64);
        let environment = "0".repeat(64);
        let key = "1".repeat(64);
        let log = "2".repeat(64);
        let report: crate::check_runner::RunReport = serde_json::from_value(serde_json::json!({
            "format":1,"mode":"release","scope":"release-slides","base":"v1.2.3",
            "commit":head,"source_sha256":source,"staged_source_sha256":staged_source,
            "staged_artifacts_sha256":artifacts,"generated_inputs":{},
            "definition_sha256":definition,"executable_sha256":executable,
            "recipe_sha256":recipe,"environment_sha256":environment,
            "started_unix_ms":1,"milliseconds":1,"dry_run":false,"ok":true,
            "complete":true,"release_eligible":true,"cache_policy":"no-pass-reuse",
            "jobs":1,"memory_mb":128,"providers":[],
            "results":[{
                "id":"one","job":"j","name":"one","signature":"sig",
                "original_run":"scripts/test-one.ts","native":null,"status":"passed",
                "note":"","ms":1,"exit_code":0,"log":null,"log_sha256":log,
                "key":key,"flaky":false,"rerun":null
            }],
            "omitted":[],"diagnostics":[],"logs":null
        }))
        .unwrap();
        crate::check_runner::sweep::remember(&results, &report).unwrap();
        let options = Options {
            app: registry()
                .into_iter()
                .find(|app| app.key == "slides")
                .unwrap(),
            key: root.join("unused-key.json"),
            site: root.join("site"),
            published: root.parent().unwrap().join("bento-site"),
            results,
            no_build: true,
            allow_missing: true,
            print_notes: false,
            version: "1.2.3".to_owned(),
            home: None,
        };
        assert_eq!(check_gate(&root, &options).unwrap(), Some(head));
        fs::remove_dir_all(&root).unwrap();
    }
}
