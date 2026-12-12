// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Local template assets: native snapshots, document splicing and publication of
//! an immutable owned cache bundle. The pinned design functions run in Chrome
//! only while building, with bounded data capabilities and no network.
use crate::{
    browser::{Browser, Page},
    guestbook, pack, recipe_hash,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
pub const AUTHORITIES: [(&str, &str); 3] = [
    (
        "scripts/build-example-decks.mjs",
        "cd1af2ba2e944281a0efd381699f19978b12473e460f648397b8df184c30f505",
    ),
    (
        "scripts/build-404-deck.mjs",
        "468b7eae0708c9a53adf241bc96bbf2ad58bff1c4bcb0ece0fa9aeb18f833ced",
    ),
    (
        "scripts/build-announcement-deck.mjs",
        "66b89a18e20f37f6204704ca8e0740f0aaae31a5d2135448eddc4fa0f02d973e",
    ),
];
pub const MEDIA: [&str; 15] = [
    "scripts/gallery-photos/signal-press.jpg",
    "scripts/gallery-photos/signal-press2.jpg",
    "scripts/gallery-photos/terra-v1.jpg",
    "scripts/gallery-photos/terra-v2.jpg",
    "scripts/gallery-photos/terra-v3.jpg",
    "scripts/gallery-photos/orbital-stars.jpg",
    "scripts/gallery-photos/orbital-cubesats.jpg",
    "scripts/gallery-photos/orbital-jwst.jpg",
    "scripts/gallery-photos/picnic-fair.jpg",
    "scripts/gallery-photos/picnic-fairwide.jpg",
    "scripts/gallery-fonts/SpaceMono-400-latin.woff2",
    "scripts/gallery-fonts/SpaceMono-700-latin.woff2",
    "scripts/gallery-media/earth.mp4",
    "scripts/gallery-media/earth-poster.jpg",
    "scripts/gallery-media/chime.wav",
];
pub const GALLERY_FILES: [&str; 4] = [
    "signal-editorial-type.bento.html",
    "terra-premium-product.bento.html",
    "orbital-dark-immersive.bento.html",
    "picnic-playful.bento.html",
];
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
pub fn sha256(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn linked(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_type().is_symlink() || m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.file_type().is_symlink()
    }
}
pub(crate) fn direct(path: &Path) -> io::Result<()> {
    checked_direct_path(path).map(|_| ())
}

/// Reconstruct only after checking each actual ancestor. A Windows verbatim
/// spelling may contain slash-separated Normal components which Win32's open
/// does not itself accept; never canonicalize first and hide a link or '..'.
pub(crate) fn checked_direct_path(path: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute() {
        return Err(invalid("deck assets require an absolute local path"));
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        if matches!(component, Component::ParentDir | Component::CurDir) {
            return Err(invalid("relative components in deck asset path"));
        }
        // Rust keeps '/' inside a Normal component after a Windows verbatim
        // prefix. Win32 still resolves that separator; checking the whole
        // component would miss an intermediate junction or hidden '..'.
        #[cfg(windows)]
        if let Component::Normal(name) = component {
            let text = name
                .to_str()
                .ok_or_else(|| invalid("non-UTF8/WTF8 deck asset component"))?;
            for part in text.split(['/', '\\']) {
                if part.is_empty() || matches!(part, "." | "..") || part.contains(':') {
                    return Err(invalid("non-normal deck asset component"));
                }
                current.push(part);
                if linked(&fs::symlink_metadata(&current)?) {
                    return Err(invalid("deck asset links and reparse points are forbidden"));
                }
            }
            continue;
        }
        current.push(component);
        if matches!(component, Component::Prefix(_)) {
            continue;
        }
        if linked(&fs::symlink_metadata(&current)?) {
            return Err(invalid("deck asset links and reparse points are forbidden"));
        }
    }
    Ok(current)
}
fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let path = checked_direct_path(path)?;
    let meta = fs::symlink_metadata(&path)?;
    if !meta.is_file() || meta.len() > limit {
        return Err(invalid("deck asset must be a bounded regular file"));
    }
    let mut bytes = vec![];
    File::open(&path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid("deck asset grew beyond its budget"));
    }
    Ok(bytes)
}
fn text(bytes: &[u8]) -> io::Result<String> {
    String::from_utf8(bytes.to_vec()).map_err(invalid)
}
pub fn check_authorities(root: &Path) -> io::Result<()> {
    for (path, want) in AUTHORITIES {
        if sha256(text(&read(&root.join(path), 512 * 1024)?)?.replace("\r\n", "\n")) != want {
            return Err(invalid(format!(
                "original deck builder changed: {path}; review the complete source contract"
            )));
        }
    }
    Ok(())
}
pub fn check_recipe(root: &Path) -> io::Result<()> {
    if recipe_hash::fingerprint(&root.join("tools/bentoo-cli"))? != env!("BENTOO_COMPILED_RECIPE") {
        return Err(invalid(
            "native deck asset executable is stale; rebuild bentoo",
        ));
    }
    Ok(())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    All,
    Gallery,
    NotFound,
    Announcement,
}
impl Kind {
    pub fn parse(value: &str) -> io::Result<Self> {
        match value {
            "all" => Ok(Self::All),
            "gallery" => Ok(Self::Gallery),
            "404" => Ok(Self::NotFound),
            "announcement" => Ok(Self::Announcement),
            _ => Err(invalid(
                "deck kind must be all, gallery, 404, or announcement",
            )),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Gallery => "gallery",
            Self::NotFound => "404",
            Self::Announcement => "announcement",
        }
    }
    pub fn scripts(self) -> Vec<Self> {
        if self == Self::All {
            vec![Self::Gallery, Self::NotFound, Self::Announcement]
        } else {
            vec![self]
        }
    }
    fn authority(self) -> usize {
        match self {
            Self::Gallery => 0,
            Self::NotFound => 1,
            Self::Announcement => 2,
            Self::All => unreachable!(),
        }
    }
    pub fn files(self) -> Vec<&'static str> {
        match self {
            Self::All => self.scripts().into_iter().flat_map(Self::files).collect(),
            Self::Gallery => GALLERY_FILES.to_vec(),
            Self::NotFound => vec!["404.bento.html"],
            Self::Announcement => vec!["the-announcement.bento.html"],
        }
    }
}
#[derive(Clone, Serialize)]
pub struct Input {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Clone)]
pub struct Snapshot {
    pub inputs: BTreeMap<String, Vec<u8>>,
    pub shell: String,
    pub fonts: Value,
}
impl Snapshot {
    pub fn capture(root: &Path, kind: Kind, shell: Option<&Path>) -> io::Result<Self> {
        check_authorities(root)?;
        let dir = root.join("slides/dist-single");
        let shell = shell
            .map(Path::to_path_buf)
            .unwrap_or_else(|| dir.join("bentoo_slides.bento.html"));
        if shell.parent() != Some(dir.as_path())
            || !matches!(
                shell.file_name().and_then(|n| n.to_str()),
                Some("bentoo_slides.bento.html" | "Bento_Slides.bento.html")
            )
        {
            return Err(invalid(
                "deck assets require the local slides/dist-single template",
            ));
        }
        let shell_path = shell
            .strip_prefix(root)
            .map_err(invalid)?
            .to_string_lossy()
            .replace('\\', "/");
        let mut inputs = BTreeMap::new();
        for (path, _) in AUTHORITIES {
            inputs.insert(path.to_string(), read(&root.join(path), 512 * 1024)?);
        }
        inputs.insert(
            "slides/src/fontdata.ts".to_string(),
            read(&root.join("slides/src/fontdata.ts"), 4 * 1024 * 1024)?,
        );
        inputs.insert(shell_path.clone(), read(&shell, 64 * 1024 * 1024)?);
        let shell = text(&inputs[&shell_path])?;
        pack::gate_html(&shell).map_err(invalid)?;
        let from = shell
            .find(OPEN)
            .ok_or_else(|| invalid("template has no document block"))?
            + OPEN.len();
        let to = shell[from..]
            .find(CLOSE)
            .ok_or_else(|| invalid("template has no closing document tag"))?
            + from;
        if !shell[from..to].trim().is_empty()
            && guestbook::extract_doc(&shell)?["format"] != "bento/slides"
        {
            return Err(invalid("deck assets require a slides template"));
        }
        let fonts = guestbook::extract_fonts(&text(&inputs["slides/src/fontdata.ts"])?)?;
        if kind == Kind::All || kind == Kind::Gallery {
            for path in MEDIA {
                let bytes = read(&root.join(path), 16 * 1024 * 1024)?;
                validate_media(path, &bytes)?;
                inputs.insert(path.to_string(), bytes);
            }
        }
        if inputs.values().map(Vec::len).sum::<usize>() > 96 * 1024 * 1024 {
            return Err(invalid("deck inputs exceed the total budget"));
        }
        Ok(Self {
            inputs,
            shell,
            fonts,
        })
    }
    pub fn receipt(&self) -> Vec<Input> {
        self.inputs
            .iter()
            .map(|(path, b)| Input {
                path: path.clone(),
                bytes: b.len() as u64,
                sha256: sha256(b),
            })
            .collect()
    }
    pub fn recheck(&self, root: &Path) -> io::Result<()> {
        for (path, bytes) in &self.inputs {
            if sha256(read(&root.join(path), 64 * 1024 * 1024)?) != sha256(bytes) {
                return Err(invalid(format!(
                    "deck input changed during construction: {path}"
                )));
            }
        }
        Ok(())
    }
}
pub fn validate_media(path: &str, bytes: &[u8]) -> io::Result<()> {
    let valid = if path.ends_with(".jpg") {
        bytes.starts_with(&[0xff, 0xd8, 0xff])
    } else if path.ends_with(".woff2") {
        bytes.starts_with(b"wOF2")
    } else if path.ends_with(".mp4") {
        bytes.get(4..8) == Some(b"ftyp")
    } else if path.ends_with(".wav") {
        bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE")
    } else {
        false
    };
    if !valid {
        return Err(invalid(format!(
            "invalid original embedded media type: {path}"
        )));
    }
    Ok(())
}
pub fn definition(source: &str, kind: Kind) -> io::Result<&str> {
    if kind == Kind::All {
        return Err(invalid("choose one document builder"));
    }
    let canonical = source.replace("\r\n", "\n");
    if sha256(&canonical) != AUTHORITIES[kind.authority()].1 {
        return Err(invalid("unreviewed original document definition"));
    }
    let start = if kind == Kind::Gallery {
        "const FR ="
    } else {
        "const INK ="
    };
    let end = if kind == Kind::Gallery {
        "// ——— splice + write"
    } else {
        "\nconst blockRe ="
    };
    if source.matches(start).count() != 1 || source.matches(end).count() != 1 {
        return Err(invalid("original definition boundary changed"));
    }
    let from = source.find(start).unwrap();
    let to = source.find(end).unwrap();
    if from >= to {
        return Err(invalid("invalid original definition interval"));
    }
    Ok(&source[from..to])
}
pub fn worker_source(snapshot: &Snapshot, kind: Kind, modified: &str) -> io::Result<String> {
    let original = text(&snapshot.inputs[AUTHORITIES[kind.authority()].0])?.replace("\r\n", "\n");
    let body = definition(&original, kind)?;
    let binary: BTreeMap<_, _> = MEDIA
        .into_iter()
        .filter_map(|path| {
            snapshot
                .inputs
                .get(path)
                .map(|bytes| (format!("repo/{path}"), STANDARD.encode(bytes)))
        })
        .collect();
    let fonts = json!({"assets":{"font-fraunces":snapshot.fonts["fraunces"],"font-instrument":snapshot.fonts["instrument"]},"fonts":[{"family":"Fraunces","asset":"font-fraunces","weight":"900"},{"family":"Instrument Sans","asset":"font-instrument","weight":"100 900"}]});
    let mut script = format!(
        "const nativeInput={};\n",
        json!({"binary":binary,"faces":fonts,"modified":modified})
    );
    script.push_str(r#"
const denied=[],assetReads=[],deny=name=>{denied.push(name);throw Error('native deck capability refused: '+name)};
for(const name of ['fetch','importScripts'])Object.defineProperty(globalThis,name,{value:()=>deny(name)});
for(const name of ['WebSocket','XMLHttpRequest','WebTransport','EventSource','Worker'])Object.defineProperty(globalThis,name,{value:class{constructor(){deny(name)}}});
const NativeDate=Date;globalThis.Date=class extends NativeDate{constructor(...a){super(...(a.length?a:[nativeInput.modified]))}static now(){return NativeDate.parse(nativeInput.modified)}};
const root='repo',join=(...p)=>p.join('/'),FONTS=nativeInput.faces;
const font=name=>{if(name==='FRAUNCES_900')return FONTS.assets['font-fraunces'];if(name==='INSTRUMENT_VAR')return FONTS.assets['font-instrument'];return deny('font '+name)};
const readFileSync=path=>{if(!Object.hasOwn(nativeInput.binary,path))return deny('read '+path);assetReads.push(path);return{toString:encoding=>{if(encoding!=='base64')return deny('encoding '+encoding);return nativeInput.binary[path]}}};
"#);
    script.push_str(body);
    script.push('\n');
    if kind == Kind::Gallery {
        script.push_str("const documents=[['signal-editorial-type.bento.html',deckSignal],['terra-premium-product.bento.html',deckTerra],['orbital-dark-immersive.bento.html',deckOrbital],['picnic-playful.bento.html',deckPicnic]].map(([file,build])=>{uid=0;return{file,json:JSON.stringify(build())}});\n");
    } else {
        script.push_str(&format!(
            "const documents=[{{file:{},json:JSON.stringify(doc)}}];\n",
            json!(kind.files()[0])
        ));
    }
    script.push_str("self.postMessage({ok:true,documents,assetReads,denied});");
    Ok(script)
}
fn clean_events(page: &mut Page) -> io::Result<()> {
    for event in page.take_events() {
        if event["method"] == "Runtime.exceptionThrown" || event["method"] == "Fetch.requestPaused"
        {
            return Err(invalid(
                "deck construction raised a browser exception or attempted network access",
            ));
        }
    }
    Ok(())
}
pub fn execute(page: &mut Page, script: &str) -> io::Result<Value> {
    page.evaluate(&format!("(()=>{{window.__deckResults=[];window.__deckErrors=[];const w=new Worker(URL.createObjectURL(new Blob([{}],{{type:'text/javascript'}})),{{type:'module'}});w.onmessage=e=>{{__deckResults.push(e.data);w.terminate()}};w.onerror=e=>{{__deckErrors.push(String(e.message));w.terminate()}};return true}})()",json!(script)))?;
    page.wait("__deckResults.length>0||__deckErrors.length>0")?;
    if page.evaluate("__deckErrors.length")? != 0 {
        return Err(invalid(format!(
            "original deck constructor failed: {}",
            page.evaluate("__deckErrors")?
        )));
    }
    let result = page.evaluate("__deckResults[0]")?;
    clean_events(page)?;
    if result["ok"] != true || result.get("denied").is_none_or(|v| v != &json!([])) {
        return Err(invalid(
            "deck constructor did not provide clean capability evidence",
        ));
    }
    Ok(result)
}
pub fn brand_document(kind: Kind, doc: &mut Value) -> io::Result<Vec<String>> {
    let changes: &[(&str, &str)] = match kind {
        Kind::NotFound => &[("working Bento deck", "working bentoo deck")],
        Kind::Announcement => &[
            ("actual Bento editor", "actual bentoo editor"),
            ("SHOW HN — BENTO/SUITE", "SHOW HN — bentoo/suite"),
            (
                "that is Bento’s native transition",
                "that is bentoo’s native transition",
            ),
        ],
        _ => &[],
    };
    fn apply(v: &mut Value, path: &str, old: &str, new: &str, found: &mut Vec<String>) {
        match v {
            Value::String(s) if s.contains(old) => {
                found.push(path.to_string());
                *s = s.replacen(old, new, 1);
            }
            Value::Array(a) => {
                for (i, v) in a.iter_mut().enumerate() {
                    apply(v, &format!("{path}/{i}"), old, new, found);
                }
            }
            Value::Object(m) => {
                for (k, v) in m {
                    apply(v, &format!("{path}/{k}"), old, new, found);
                }
            }
            _ => {}
        }
    }
    let mut paths = vec![];
    for (old, new) in changes {
        let mut found = vec![];
        apply(doc, "", old, new, &mut found);
        if found.len() != 1 {
            return Err(invalid("reviewed deck branding text changed"));
        }
        paths.extend(found);
    }
    Ok(paths)
}
pub fn validate_document(doc: &Value) -> io::Result<()> {
    if doc["format"] != "bento/slides"
        || doc["version"] != 1
        || doc["template"] != true
        || doc.get("docId").is_some()
        || doc.get("collab").is_some()
        || doc["slides"].as_array().is_none_or(Vec::is_empty)
    {
        return Err(invalid(
            "original deck must remain an anonymous, dormant slides template",
        ));
    }
    let assets = doc["assets"]
        .as_object()
        .ok_or_else(|| invalid("template has no embedded assets"))?;
    if assets
        .values()
        .any(|v| v.as_str().is_none_or(|s| !s.starts_with("data:")))
    {
        return Err(invalid("template asset is not self-contained"));
    }
    for slide in doc["slides"].as_array().unwrap() {
        for element in slide["elements"]
            .as_array()
            .ok_or_else(|| invalid("invalid template elements"))?
        {
            for key in ["src", "poster"] {
                if let Some(v) = element.get(key) {
                    let s = v
                        .as_str()
                        .ok_or_else(|| invalid("invalid template media source"))?;
                    if !s.starts_with("data:")
                        && !s
                            .strip_prefix("asset:")
                            .is_some_and(|id| assets.contains_key(id))
                    {
                        return Err(invalid("external or unresolved template media"));
                    }
                }
            }
        }
    }
    Ok(())
}
#[derive(Clone)]
pub struct Options {
    pub workspace: Option<String>,
    pub kind: Kind,
    pub shell: Option<PathBuf>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            workspace: None,
            kind: Kind::All,
            shell: None,
        }
    }
}
#[derive(Serialize)]
pub struct Artifact {
    pub file: String,
    pub bytes: u64,
    pub sha256: String,
    pub document_sha256: String,
    pub slides: usize,
    pub branding_paths: Vec<String>,
}
#[derive(Serialize)]
pub struct Report {
    pub workspace: PathBuf,
    pub manifest: PathBuf,
    pub kind: String,
    pub modified: String,
    pub inputs: Vec<Input>,
    pub artifacts: Vec<Artifact>,
}
fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        && !RegexName::reserved(s)
}
struct RegexName;
impl RegexName {
    fn reserved(s: &str) -> bool {
        let name = s.to_ascii_uppercase();
        matches!(name.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ["COM", "LPT"].iter().any(|p| {
                name.strip_prefix(p).is_some_and(|n| {
                    matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
                })
            })
    }
}
fn token() -> io::Result<String> {
    use p256::elliptic_curve::rand_core::{OsRng, RngCore};
    let mut b = [0; 16];
    OsRng
        .try_fill_bytes(&mut b)
        .map_err(|_| invalid("operating-system randomness failed"))?;
    Ok(b.iter().map(|v| format!("{v:02x}")).collect())
}
fn create(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}
pub(crate) struct Stage {
    pub(crate) path: PathBuf,
    parent: PathBuf,
    identity: DirectoryIdentity,
    nonce: Vec<u8>,
    _handle: File,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DirectoryIdentity {
    volume: u64,
    id: [u8; 16],
}
pub(crate) fn directory_identity(path: &Path) -> io::Result<(File, DirectoryIdentity)> {
    let path = checked_direct_path(path)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x02000000 | 0x00200000);
    }
    let handle = options.open(&path)?;
    if !handle.metadata()?.is_dir() || linked(&handle.metadata()?) {
        return Err(invalid("stage is not a direct directory"));
    }
    let identity = handle_identity(&handle)?;
    Ok((handle, identity))
}

/// Identity of the already-opened filesystem object, without re-opening a
/// pathname. Callers retain their no-follow/ancestor and handle sharing policy.
pub(crate) fn handle_identity(handle: &File) -> io::Result<DirectoryIdentity> {
    let metadata = handle.metadata()?;
    if linked(&metadata) || !(metadata.is_file() || metadata.is_dir()) {
        return Err(invalid(
            "filesystem identity requires a direct regular object",
        ));
    }
    #[cfg(windows)]
    {
        use std::{ffi::c_void, os::windows::io::AsRawHandle};
        // FILE_ID_INFO / FileIdInfo=18. 128-bit IDs also cover ReFS.
        // https://learn.microsoft.com/windows/win32/api/winbase/ns-winbase-file_id_info
        // https://learn.microsoft.com/windows/win32/api/minwinbase/ne-minwinbase-file_info_by_handle_class
        #[repr(C)]
        struct FileIdInfo {
            volume: u64,
            id: [u8; 16],
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetFileInformationByHandleEx(
                handle: *mut c_void,
                class: i32,
                info: *mut c_void,
                size: u32,
            ) -> i32;
        }
        let mut info = FileIdInfo {
            volume: 0,
            id: [0; 16],
        };
        // SAFETY: live read handle and a correctly sized/aligned FILE_ID_INFO.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                handle.as_raw_handle(),
                18,
                (&mut info as *mut FileIdInfo).cast(),
                std::mem::size_of::<FileIdInfo>() as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(DirectoryIdentity {
            volume: info.volume,
            id: info.id,
        })
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = handle.metadata()?;
        let mut id = [0; 16];
        id[..8].copy_from_slice(&meta.ino().to_le_bytes());
        Ok(DirectoryIdentity {
            volume: meta.dev(),
            id,
        })
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = handle;
        Err(invalid(
            "directory identity is unsupported on this platform",
        ))
    }
}
impl Stage {
    pub(crate) fn owned(&self) -> io::Result<()> {
        if self.path.parent() != Some(self.parent.as_path())
            || !self
                .path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(".pending-"))
        {
            return Err(invalid("invalid owned deck staging location"));
        }
        if directory_identity(&self.path)?.1 != self.identity
            || read(&self.path.join(".bentoo-stage-owner"), 256)? != self.nonce
        {
            return Err(invalid(
                "deck staging directory identity or owner nonce changed",
            ));
        }
        Ok(())
    }
    pub(crate) fn publish(&self, target: &Path) -> io::Result<()> {
        self.owned()?;
        if target.parent() != Some(self.parent.as_path()) {
            return Err(invalid("deck publication escaped its owned cache"));
        }
        publish_no_replace(&self.path, target)
    }
}
fn publish_no_replace(source: &Path, target: &Path) -> io::Result<()> {
    direct(source)?;
    direct(
        target
            .parent()
            .ok_or_else(|| invalid("missing publication parent"))?,
    )?;
    if source.parent() != target.parent() {
        return Err(invalid(
            "deck publication must stay on one owned filesystem",
        ));
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        // No MOVEFILE_REPLACE_EXISTING or cross-volume fallback is enabled.
        // https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-movefileexw
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
        }
        let from: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
        let to: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: nul-terminated immutable UTF-16 paths remain live for the call.
        if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::{
            ffi::{c_char, c_int, c_uint, CString},
            os::unix::ffi::OsStrExt,
        };
        let from = CString::new(source.as_os_str().as_bytes()).map_err(invalid)?;
        let to = CString::new(target.as_os_str().as_bytes()).map_err(invalid)?;
        #[cfg(target_os = "linux")]
        {
            // https://man7.org/linux/man-pages/man2/renameat2.2.html
            unsafe extern "C" {
                fn renameat2(
                    from_fd: c_int,
                    from: *const c_char,
                    to_fd: c_int,
                    to: *const c_char,
                    flags: c_uint,
                ) -> c_int;
            }
            // SAFETY: live absolute C paths; RENAME_NOREPLACE=1, no fallback.
            if unsafe { renameat2(-100, from.as_ptr(), -100, to.as_ptr(), 1) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        #[cfg(target_os = "macos")]
        {
            // Apple's ABI/RENAME_EXCL=4:
            // https://github.com/apple-oss-distributions/xnu/blob/main/bsd/sys/stdio.h
            unsafe extern "C" {
                fn renamex_np(from: *const c_char, to: *const c_char, flags: c_uint) -> c_int;
            }
            // SAFETY: live C paths; exclusive atomic rename, no fallback.
            if unsafe { renamex_np(from.as_ptr(), to.as_ptr(), 4) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        Err(invalid(
            "exclusive directory publication is unsupported on this platform",
        ))
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        if self.owned().is_ok() {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
pub(crate) fn owned_stage(parent: &Path) -> io::Result<Stage> {
    direct(parent)?;
    let path = parent.join(format!(".pending-{}", token()?));
    guestbook::private_dir(&path)?;
    let (handle, identity) = directory_identity(&path)?;
    let nonce = token()?.into_bytes();
    create(&path.join(".bentoo-stage-owner"), &nonce)?;
    Ok(Stage {
        path,
        parent: parent.to_path_buf(),
        identity,
        nonce,
        _handle: handle,
    })
}
fn stage(root: &Path, name: Option<&str>) -> io::Result<(Stage, PathBuf)> {
    direct(root)?;
    let mut parent = root.to_path_buf();
    for part in ["tools", "bentoo-cli", ".cache", "deck-assets"] {
        parent.push(part);
        if !parent.exists() {
            fs::create_dir(&parent)?;
        }
        direct(&parent)?;
    }
    let name = name
        .map(str::to_string)
        .unwrap_or(format!("local-{}", token()?));
    if !safe_name(&name) {
        return Err(invalid("deck workspace must be a safe local name"));
    }
    let final_path = parent.join(name);
    match fs::symlink_metadata(&final_path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
        Ok(_) => {
            return Err(invalid(
                "deck asset workspace already exists; choose a fresh name",
            ))
        }
    }
    Ok((owned_stage(&parent)?, final_path))
}
pub fn build(root: &Path, options: &Options) -> io::Result<Report> {
    check_recipe(root)?;
    let snapshot = Snapshot::capture(root, options.kind, options.shell.as_deref())?;
    let modified = guestbook::iso_time(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_millis()
            .try_into()
            .map_err(invalid)?,
    )?;
    let (stage, workspace) = stage(root, options.workspace.as_deref())?;
    let driver = stage.path.join(".driver.html");
    create(
        &driver,
        b"<!doctype html><meta charset=utf-8><title>native local deck builder</title>",
    )?;
    let browser = Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap())?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
    )?;
    page.command("Page.navigate",json!({"url":reqwest::Url::from_file_path(&driver).map_err(|_|invalid("invalid local driver path"))?.as_str()}))?;
    page.wait("document.readyState==='complete'")?;
    let mut artifacts = vec![];
    for kind in options.kind.scripts() {
        let result = execute(&mut page, &worker_source(&snapshot, kind, &modified)?)?;
        let expected_reads = if kind == Kind::Gallery {
            MEDIA
                .iter()
                .map(|p| format!("repo/{p}"))
                .collect::<Vec<_>>()
        } else {
            vec![]
        };
        let mut reads: Vec<String> =
            serde_json::from_value(result["assetReads"].clone()).map_err(invalid)?;
        reads.sort();
        let mut expected_reads = expected_reads;
        expected_reads.sort();
        if reads != expected_reads {
            return Err(invalid(
                "document did not consume the exact original asset closure",
            ));
        }
        let docs = result["documents"]
            .as_array()
            .ok_or_else(|| invalid("missing original documents"))?;
        if docs.len() != kind.files().len() {
            return Err(invalid("original deck output set changed"));
        }
        for (d, file) in docs.iter().zip(kind.files()) {
            if d["file"] != file {
                return Err(invalid("original deck filename changed"));
            }
            let original = d["json"]
                .as_str()
                .ok_or_else(|| invalid("missing document JSON"))?;
            if original.len() > 32 * 1024 * 1024 {
                return Err(invalid("document exceeds its budget"));
            }
            let mut doc: Value = serde_json::from_str(original).map_err(invalid)?;
            validate_document(&doc)?;
            let branding_paths = brand_document(kind, &mut doc)?;
            let html = guestbook::splice_doc(&snapshot.shell, &doc)?;
            pack::gate_html(&html).map_err(invalid)?;
            create(&stage.path.join(file), html.as_bytes())?;
            artifacts.push(Artifact {
                file: file.into(),
                bytes: html.len() as u64,
                sha256: sha256(&html),
                document_sha256: sha256(doc.to_string()),
                slides: doc["slides"].as_array().unwrap().len(),
                branding_paths,
            });
        }
    }
    drop(page);
    drop(browser);
    fs::remove_file(driver)?;
    check_authorities(root)?;
    check_recipe(root)?;
    snapshot.recheck(root)?;
    let report = Report {
        manifest: workspace.join("manifest.json"),
        workspace: workspace.clone(),
        kind: options.kind.name().into(),
        modified,
        inputs: snapshot.receipt(),
        artifacts,
    };
    create(
        &stage.path.join(".bentoo-deck-assets.json"),
        b"{\"tool\":\"bentoo-native-deck-assets\",\"version\":1}",
    )?;
    create(
        &stage.path.join("manifest.json"),
        serde_json::to_string_pretty(&report)
            .map_err(invalid)?
            .as_bytes(),
    )?;
    direct(&stage.parent)?;
    if fs::symlink_metadata(&workspace).is_ok() {
        return Err(invalid(
            "deck asset workspace appeared while constructing; no replacement was performed",
        ));
    }
    stage.publish(&workspace)?;
    Ok(report)
}
pub fn handles(command: &str) -> bool {
    command == "deck-assets-build"
}
pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    if args.first().is_none_or(|v| !handles(v)) {
        return Err(invalid("expected deck-assets-build command"));
    }
    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h") {
        println!("bentoo deck-assets-build [--kind all|gallery|404|announcement] [--workspace NAME] [--shell PATH] [--json] [--root PATH]\nCreates a fresh immutable local cache bundle; never publishes templates.");
        return Ok(());
    }
    let mut root = root.to_path_buf();
    let mut options = Options::default();
    let mut json_output = false;
    let mut seen = std::collections::BTreeSet::new();
    let mut i = 1;
    while i < args.len() {
        if !seen.insert(args[i].as_str()) {
            return Err(invalid(format!(
                "duplicate deck asset argument: {}",
                args[i]
            )));
        }
        match args[i].as_str() {
            "--json" => json_output = true,
            "--workspace" | "--kind" | "--shell" | "--root" => {
                let flag = &args[i];
                i += 1;
                let value = args
                    .get(i)
                    .filter(|v| !v.is_empty() && !v.starts_with('-'))
                    .ok_or_else(|| invalid(format!("{flag} needs a value")))?;
                match flag.as_str() {
                    "--workspace" => options.workspace = Some(value.clone()),
                    "--kind" => options.kind = Kind::parse(value)?,
                    "--root" => root = PathBuf::from(value),
                    _ => options.shell = Some(PathBuf::from(value)),
                }
            }
            value => {
                return Err(invalid(format!(
                    "unknown deck-assets-build argument: {value}"
                )))
            }
        }
        i += 1;
    }
    let root = root.canonicalize()?;
    options.shell = options.shell.map(|p| root.join(p));
    let report = build(&root, &options)?;
    if json_output {
        println!("{}", serde_json::to_string(&report).map_err(invalid)?);
    } else {
        println!(
            "built {} self-contained template files → {}",
            report.artifacts.len(),
            report.workspace.display()
        );
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(windows)]
    fn decks_verbatim_components_check_each_real_ancestor_and_refuse_hidden_parents() {
        let fixture = Fixture::new();
        let canonical = fixture.path.canonicalize().unwrap();
        fs::create_dir_all(canonical.join("parent").join("child")).unwrap();
        let raw = |tail| PathBuf::from(format!("{}\\{tail}", canonical.display()));
        directory_identity(&raw("parent/child")).unwrap();
        assert!(directory_identity(&raw("parent/../parent/child")).is_err());
        assert!(directory_identity(&raw("parent/./child")).is_err());
    }
    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap()
    }
    struct Fixture {
        path: PathBuf,
        parent: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let parent = std::env::temp_dir().canonicalize().unwrap();
            let path = parent.join(format!("bentoo-deck-input-test-{}", token().unwrap()));
            fs::create_dir(&path).unwrap();
            Self { path, parent }
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            if self.path.parent() == Some(self.parent.as_path())
                && self
                    .path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("bentoo-deck-input-test-")
            {
                let _ = fs::remove_dir_all(&self.path);
            }
        }
    }
    #[test]
    fn decks_source_guards_cover_entire_bodies_and_exact_constructor_intervals() {
        check_authorities(&root()).unwrap();
        check_recipe(&root()).unwrap();
        let f = Fixture::new();
        fs::create_dir(f.path.join("scripts")).unwrap();
        for kind in [Kind::Gallery, Kind::NotFound, Kind::Announcement] {
            let (path, _) = AUTHORITIES[kind.authority()];
            let source = fs::read_to_string(root().join(path)).unwrap();
            let extracted = definition(&source, kind).unwrap();
            assert!(!extracted.contains("writeFileSync"));
            assert!(extracted.contains("format: 'bento/slides'"));
            assert!(definition(&(source.clone() + "\n// changed"), kind).is_err());
            fs::write(
                f.path.join(path),
                source.replace("\r\n", "\n").replace('\n', "\r\n"),
            )
            .unwrap();
        }
        check_authorities(&f.path).unwrap();
        let path = f.path.join(AUTHORITIES[2].0);
        fs::write(
            &path,
            fs::read_to_string(&path)
                .unwrap()
                .replace("template: true", "template: false"),
        )
        .unwrap();
        assert!(check_authorities(&f.path).is_err());
        assert!(check_recipe(&f.path).is_err());
    }
    #[test]
    fn decks_actual_snapshot_hash_and_media_type_changes_are_observable() {
        for path in MEDIA {
            validate_media(path, &read(&root().join(path), 16 * 1024 * 1024).unwrap()).unwrap();
            assert!(validate_media(path, b"incorrect media").is_err());
        }
        let f = Fixture::new();
        fs::write(f.path.join("asset.bin"), b"actual-one").unwrap();
        let mut snapshot = Snapshot {
            inputs: BTreeMap::from([("asset.bin".into(), b"actual-one".to_vec())]),
            shell: String::new(),
            fonts: Value::Null,
        };
        let old = snapshot.receipt();
        snapshot.recheck(&f.path).unwrap();
        fs::write(f.path.join("asset.bin"), b"actual-two").unwrap();
        assert!(snapshot.recheck(&f.path).is_err());
        snapshot
            .inputs
            .insert("asset.bin".into(), b"actual-two".to_vec());
        snapshot.recheck(&f.path).unwrap();
        assert_ne!(old[0].sha256, snapshot.receipt()[0].sha256);
    }
    #[test]
    fn decks_branding_is_exact_and_preserves_formats_urls_and_other_values() {
        let mut doc = json!({"format":"bento/slides","version":1,"template":true,"url":"https://bento.page","slides":[{"notes":"actual Bento editor","elements":[{"html":"SHOW HN — BENTO/SUITE"}]},{"notes":"that is Bento’s native transition","elements":[]}]});
        let mut expected = doc.clone();
        expected["slides"][0]["notes"] = json!("actual bentoo editor");
        expected["slides"][0]["elements"][0]["html"] = json!("SHOW HN — bentoo/suite");
        expected["slides"][1]["notes"] = json!("that is bentoo’s native transition");
        assert_eq!(
            brand_document(Kind::Announcement, &mut doc).unwrap(),
            [
                "/slides/0/notes",
                "/slides/0/elements/0/html",
                "/slides/1/notes"
            ]
        );
        assert_eq!(doc, expected);
        assert!(brand_document(Kind::Announcement, &mut doc).is_err());
        let mut missing = json!({});
        assert!(brand_document(Kind::NotFound, &mut missing).is_err());
    }
    #[test]
    fn decks_reject_external_media_shared_identity_and_unsafe_workspace_names() {
        let doc = json!({"format":"bento/slides","version":1,"template":true,"assets":{"picture":"data:image/jpeg;base64,AA=="},"slides":[{"elements":[{"src":"asset:picture","poster":"data:image/jpeg;base64,AQ=="}]}]});
        validate_document(&doc).unwrap();
        for field in ["docId", "collab"] {
            let mut bad = doc.clone();
            bad[field] = json!("not allowed in a fresh template");
            assert!(validate_document(&bad).is_err());
        }
        for source in [
            "https://example.invalid/picture.jpg",
            "file:///private/owner.json",
            "asset:missing",
        ] {
            let mut bad = doc.clone();
            bad["slides"][0]["elements"][0]["src"] = json!(source);
            assert!(validate_document(&bad).is_err());
        }
        let mut bad = doc.clone();
        bad["assets"]["picture"] = json!("https://example.invalid/x");
        assert!(validate_document(&bad).is_err());
        for name in [
            "../working",
            "a/b",
            "a\\b",
            "",
            ".",
            "CON",
            "COM1",
            "LPT9",
            "a:b",
        ] {
            assert!(!safe_name(name), "{name}");
        }
        assert!(Kind::parse("other").is_err());
        assert_eq!(Kind::All.files().len(), 6);
        assert!(run(&["--workspace".into()], &root()).is_err());
        assert!(run(&["--out".into(), "working".into()], &root()).is_err());
    }
    #[test]
    fn decks_cleanup_and_publish_refuse_replaced_directories_and_existing_destinations() {
        let f = Fixture::new();
        let s = owned_stage(&f.path).unwrap();
        let original = s.path.clone();
        let moved = f.path.join(".pending-relocated");
        assert_eq!(moved.parent(), Some(f.path.as_path()));
        publish_no_replace(&s.path, &moved).unwrap();
        guestbook::private_dir(&original).unwrap();
        create(
            &original.join("replacement-sentinel"),
            b"preserve replacement",
        )
        .unwrap();
        // Even copying the nonce cannot impersonate the original directory ID.
        create(&original.join(".bentoo-stage-owner"), &s.nonce).unwrap();
        assert!(s.owned().is_err());
        assert!(s.publish(&f.path.join("must-not-publish")).is_err());
        drop(s);
        assert_eq!(
            read(&original.join("replacement-sentinel"), 128).unwrap(),
            b"preserve replacement"
        );
        assert!(!f.path.join("must-not-publish").exists());
        assert!(moved.exists());
        let s = owned_stage(&f.path).unwrap();
        let path = s.path.clone();
        fs::write(path.join(".bentoo-stage-owner"), b"wrong nonce").unwrap();
        assert!(s.owned().is_err());
        fs::write(path.join(".bentoo-stage-owner"), &s.nonce).unwrap();
        drop(s);
        assert!(!path.exists());
        let s = owned_stage(&f.path).unwrap();
        let target = f.path.join("race-destination");
        fs::create_dir(&target).unwrap();
        let identity = directory_identity(&target).unwrap().1;
        // The OS operation itself sees an existing empty destination, rather
        // than relying on an existence preflight separated from rename.
        assert!(s.publish(&target).is_err());
        assert_eq!(directory_identity(&target).unwrap().1, identity);
        create(&target.join("sentinel"), b"never replace").unwrap();
        assert!(s.publish(&target).is_err());
        assert_eq!(
            read(&target.join("sentinel"), 128).unwrap(),
            b"never replace"
        );
        drop(s);
        let s = owned_stage(&f.path).unwrap();
        let target = f.path.join("new-success");
        create(&s.path.join("payload"), b"owned output").unwrap();
        s.publish(&target).unwrap();
        drop(s);
        assert_eq!(read(&target.join("payload"), 128).unwrap(), b"owned output");
    }
}
