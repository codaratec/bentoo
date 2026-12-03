// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Local guestbook minting. Every workspace is private and belongs only to this
//! builder; no production room, existing owner key, or remote endpoint is read.
use crate::recipe_hash;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::{
    ecdsa::{signature::Signer, Signature, SigningKey},
    elliptic_curve::{
        rand_core::{OsRng, RngCore},
        sec1::ToEncodedPoint,
    },
    pkcs8::EncodePrivateKey,
    SecretKey,
};
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const BUILDER_HASH: &str = "69183688edc155e8e3725033a83dad9666b8b641cf5ec32ba18a3cf0333d2e7c";
pub const DEFINITION_HASH: &str =
    "76b43757a5065bccce2be3d6cff05cd1b41adc1f4b72ddc995b73097be852ae3";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const MAX_EPOCH: u64 = 9_007_199_254_740_991;
const MARKER: &str = ".bentoo-guestbook-owner.json";
const PUBLIC: &str = "guestbook.bento.html";
const OWNER: &str = "guestbook-owner.bento.html";
const KEYS: &str = "guestbook-owner-keys.json";
const INK: &str = "#0D1B2E";
const PANEL: &str = "#16273E";
const PEACH: &str = "#FF9E8A";
const PAPER: &str = "#F2F0EA";
const STEEL: &str = "#5E7699";
const TILE: &str = "#F0EBE0";
const MIST: &str = "rgba(182,193,210,0.9)";
const MIST_DIM: &str = "rgba(182,193,210,0.5)";
const FR: &str = "Fraunces, Georgia, serif";
const IN: &str = "'Instrument Sans', 'Helvetica Neue', sans-serif";
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn digest(bytes: impl AsRef<[u8]>) -> String {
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
fn regular_path(path: &Path) -> io::Result<()> {
    let mut current = PathBuf::new();
    for component in path.components() {
        if matches!(component, Component::ParentDir | Component::CurDir) {
            return Err(invalid("guestbook path contains a relative component"));
        }
        current.push(component);
        // A Windows drive/UNC prefix alone is not an absolute filesystem path.
        if matches!(component, Component::Prefix(_)) {
            continue;
        }
        let m = fs::symlink_metadata(&current)?;
        if linked(&m) {
            return Err(invalid(
                "guestbook paths cannot contain links or reparse points",
            ));
        }
    }
    Ok(())
}
fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    regular_path(path)?;
    let m = fs::symlink_metadata(path)?;
    if !m.is_file() || m.len() > limit {
        return Err(invalid("guestbook input must be a bounded regular file"));
    }
    let mut b = vec![];
    File::open(path)?.take(limit + 1).read_to_end(&mut b)?;
    if b.len() as u64 > limit {
        return Err(invalid("guestbook input exceeds its budget"));
    }
    Ok(b)
}
fn text(path: &Path, limit: u64) -> io::Result<String> {
    String::from_utf8(read(path, limit)?).map_err(invalid)
}
pub fn check_authorities(root: &Path) -> io::Result<()> {
    for (rel, expected) in [
        ("scripts/build-guestbook.mjs", BUILDER_HASH),
        ("scripts/guestbook-deck.mjs", DEFINITION_HASH),
    ] {
        if digest(text(&root.join(rel), 64 * 1024)?.replace("\r\n", "\n")) != expected {
            return Err(invalid(format!(
                "original guestbook authority changed: {rel}; review the complete native contract"
            )));
        }
    }
    Ok(())
}
pub fn check_recipe(root: &Path) -> io::Result<()> {
    if recipe_hash::fingerprint(&root.join("tools/bentoo-cli"))? != env!("BENTOO_COMPILED_RECIPE") {
        return Err(invalid(
            "native guestbook executable is stale; rebuild bentoo",
        ));
    }
    Ok(())
}
pub fn validate_host(host: &str) -> io::Result<()> {
    let url = reqwest::Url::parse(host).map_err(|_| invalid("invalid guestbook relay URL"))?;
    if !matches!(url.scheme(), "wss" | "ws")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || host.ends_with('/')
        || host.contains(['<', '>', '\"', '\'', '$', '\\'])
        || host.chars().any(|c| c.is_whitespace() || c.is_control())
        || (url.scheme() == "ws"
            && !matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost")))
    {
        return Err(invalid("relay must be wss (or ws on loopback), without credentials, query, fragment, or a trailing slash"));
    }
    Ok(())
}
fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| invalid("operating-system random source failed"))?;
    Ok(bytes)
}
fn uuid() -> io::Result<String> {
    let mut b = random::<16>()?;
    b[6] = (b[6] & 15) | 64;
    b[8] = (b[8] & 63) | 128;
    let h = b.iter().map(|v| format!("{v:02x}")).collect::<String>();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    ))
}
fn keypair() -> io::Result<(String, String, SigningKey)> {
    for _ in 0..128 {
        if let Ok(secret) = SecretKey::from_slice(&random::<32>()?) {
            let public =
                URL_SAFE_NO_PAD.encode(secret.public_key().to_encoded_point(false).as_bytes());
            let private = URL_SAFE_NO_PAD.encode(
                secret
                    .to_pkcs8_der()
                    .map_err(|_| invalid("PKCS8 encoding failed"))?
                    .as_bytes(),
            );
            return Ok((public, private, SigningKey::from(secret)));
        }
    }
    Err(invalid("could not generate a valid P-256 key"))
}
/// Sensitive capabilities. Intentionally has no Debug or Serialize implementation.
pub struct Credentials {
    public: Value,
    owner: Value,
    invite_public: String,
}
impl Credentials {
    pub fn public_collab(&self) -> Value {
        self.public.clone()
    }
    pub fn owner_collab(&self) -> Value {
        self.owner.clone()
    }
    pub fn owner_keys(&self, epoch: u64) -> Value {
        json!({"epoch":epoch,"room":self.owner["room"],"key":self.owner["key"],"owner":self.owner["owner"],"ownerPriv":self.owner["ownerPriv"],"invitePub":self.invite_public})
    }
}
pub fn mint_credentials(host: &str) -> io::Result<Credentials> {
    validate_host(host)?;
    let (owner, owner_private, signing) = keypair()?;
    let (invite, invite_private, _) = keypair()?;
    let sig: Signature = signing.sign(format!("inv.{invite}.writer.0").as_bytes());
    let raw = URL_SAFE_NO_PAD
        .decode(&owner)
        .map_err(|_| invalid("internal public-key encoding failed"))?;
    let room = format!("{host}/d/w{}", URL_SAFE_NO_PAD.encode(Sha256::digest(raw)));
    let key = URL_SAFE_NO_PAD.encode(random::<32>()?);
    Ok(Credentials {
        public: json!({"room":room,"key":key,"on":true,"v":2,"owner":owner,"invite":{"pub":invite,"priv":invite_private,"role":"writer","sig":URL_SAFE_NO_PAD.encode(sig.to_bytes())}}),
        owner: json!({"room":room,"key":key,"on":true,"v":2,"owner":owner,"ownerPriv":owner_private}),
        invite_public: invite,
    })
}
/// ECMAScript-compatible UTC ISO milliseconds, without a timezone or JS process.
pub fn iso_time(milliseconds: u64) -> io::Result<String> {
    let seconds = milliseconds / 1000;
    let days = seconds / 86400;
    if days > 2_932_896 {
        return Err(invalid("guestbook timestamp exceeds four-digit UTC years"));
    }
    let z = days as i64 + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    Ok(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60,
        milliseconds % 1000
    ))
}
fn now() -> io::Result<String> {
    iso_time(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_millis()
            .try_into()
            .map_err(invalid)?,
    )
}
struct Elements {
    uid: u32,
}
impl Elements {
    fn id(&mut self, p: &str) -> String {
        self.uid += 1;
        let mut n = self.uid;
        let mut digits = vec![];
        while n > 0 {
            digits.push(char::from_digit(n % 36, 36).unwrap());
            n /= 36;
        }
        format!("{p}-{}", digits.into_iter().rev().collect::<String>())
    }
    fn text(&mut self, o: Value) -> Value {
        let id = o.get("id").cloned().unwrap_or_else(|| json!(self.id("t")));
        let get = |key: &str, default: Value| o.get(key).cloned().unwrap_or(default);
        let mut v = json!({"id":id,"type":"text","x":o["x"],"y":o["y"],"w":o["w"],"h":o["h"],
            "rotation":get("rotation",json!(0)),"opacity":get("opacity",json!(1)),"html":o["html"],
            "fontSize":get("fontSize",json!(24)),"fontFamily":get("fontFamily",json!(IN)),"fontWeight":get("fontWeight",json!(400)),
            "color":get("color",json!("#fff")),"align":get("align",json!("left")),"valign":get("valign",json!("top")),"lineHeight":get("lineHeight",json!(1.3))});
        if let Some(spacing) = o.get("letterSpacing") {
            v["letterSpacing"] = spacing.clone();
        }
        v
    }
    fn rect(&mut self, o: Value) -> Value {
        let id = o.get("id").cloned().unwrap_or_else(|| json!(self.id("s")));
        let get = |key: &str, default: Value| o.get(key).cloned().unwrap_or(default);
        let mut v = json!({"id":id,"type":"shape","shape":get("shape",json!("rect")),"x":o["x"],"y":o["y"],"w":o["w"],"h":o["h"],
            "rotation":get("rotation",json!(0)),"opacity":get("opacity",json!(1)),"fill":get("fill",json!("rgba(0,0,0,0)")),"stroke":get("stroke",json!("none")),"strokeWidth":get("strokeWidth",json!(0)),"radius":get("radius",json!(0))});
        if let Some(style) = o.get("strokeStyle") {
            v["strokeStyle"] = style.clone();
        }
        v
    }
    fn kick(&mut self, x: u32, y: u32, s: String, color: &str) -> Value {
        self.text(json!({"x":x,"y":y,"w":900,"h":24,"html":s,"fontSize":13,"fontWeight":700,"letterSpacing":5,"color":color}))
    }
}
/// Exact original definition, before the single reviewed brand correction.
pub fn original_document(
    epoch: u64,
    doc_id: &str,
    collab: Value,
    fonts: Value,
    modified: &str,
) -> Value {
    let mut e = Elements { uid: 0 };
    let welcome = json!({"id":"gb-welcome","background":INK,"transition":"none","notes":"The public guestbook: everyone holding this file is in the same live room, end-to-end encrypted. House rules on the slide. Epochs reset the room on a schedule — good walls are archived, vandalism simply evaporates.","elements":[
        e.rect(json!({"id":"gb-tile-a","x":980,"y":110,"w":170,"h":170,"fill":PEACH,"radius":30})),
        e.rect(json!({"id":"gb-tile-b","x":1080,"y":310,"w":100,"h":150,"fill":STEEL,"radius":22})),
        e.rect(json!({"id":"gb-tile-c","x":930,"y":330,"w":100,"h":100,"fill":TILE,"radius":20})),
        e.kick(96,90,format!("THE GUESTBOOK — EPOCH {epoch} · A PUBLIC EXPERIMENT"),PEACH),
        e.text(json!({"x":88,"y":140,"w":900,"h":220,"html":"Leave a mark.","fontSize":110,"fontFamily":FR,"fontWeight":900,"color":"#fff","lineHeight":1})),
        e.text(json!({"x":96,"y":360,"w":780,"h":100,"html":"Everyone with this file open is <b>in this deck with you, live</b> — end-to-end encrypted, no accounts. Pick a wall (→), add a note, a shape, a doodle. Set your name via the <b>Live</b> button so your cursor has one.","fontSize":19,"color":MIST,"lineHeight":1.6})),
        e.text(json!({"x":96,"y":500,"w":900,"h":120,"fontSize":16,"color":MIST_DIM,"lineHeight":1.9,"html":"<b>House rules:</b> add, don’t wipe · be kind · anything goes except cruelty<br>The room resets on a schedule — beautiful walls get archived forever, everything else evaporates. An archivist bot snapshots the room daily."})),
        e.text(json!({"x":96,"y":655,"w":1000,"h":24,"html":"→ THE WALLS ARE THAT WAY","fontSize":12,"fontWeight":700,"letterSpacing":3,"color":"rgba(255,158,138,0.85)"}))]});
    let seeds = [
        ("the file is the room 🤯".to_string(), PEACH, -3),
        (format!("hello from epoch {epoch}"), TILE, 2),
        ("no login. no cloud. just us.".to_string(), STEEL, -1),
        ("sign below ↓".to_string(), PEACH, 1),
        ("archive me, i’m beautiful".to_string(), TILE, -2),
        ("CRDTs are magic".to_string(), STEEL, 3),
    ];
    let mut slides = vec![welcome];
    for (i, (html, color, rotation)) in seeds.iter().enumerate() {
        let odd = i % 2 == 1;
        let n = i + 1;
        slides.push(json!({"id":format!("gb-wall-{n}"),"background":if odd{PANEL}else{INK},"transition":"fade","notes":format!("Wall {n} of 6. Everything here was left by someone holding this file. Add yours anywhere — double-click to write, or drop shapes from the toolbar."),"elements":[
            e.text(json!({"x":40,"y":40,"w":600,"h":200,"html":format!("{n:02}"),"fontSize":180,"fontFamily":FR,"fontWeight":900,"color":if odd{"rgba(255,255,255,0.05)"}else{"rgba(255,255,255,0.045)"}})),
            e.kick(96,84,format!("WALL {n:02} — SIGN ANYWHERE"),"rgba(255,158,138,0.6)"),
            e.rect(json!({"x":60,"y":130,"w":1160,"h":540,"stroke":"rgba(182,193,210,0.18)","strokeWidth":1.5,"radius":18,"strokeStyle":"dashed"})),
            e.text(json!({"x":140+(i*137)%700,"y":190+(i*211)%350,"w":420,"h":60,"html":html,"fontSize":30,"fontFamily":if odd{FR}else{IN},"fontWeight":if odd{900}else{700},"color":color,"rotation":rotation}))]}));
    }
    slides.push(json!({"id":"gb-how","background":PAPER,"transition":"fade","notes":"How it works: the collab keys live inside this file — possession is membership. The relay only ever sees ciphertext. Epochs: fresh keys are minted on reset, which orphans the old room instantly; saved copies keep working offline, which is rather the point.","elements":[
        e.kick(96,96,"HOW THIS WORKS".to_string(),"#C25A43"),
        e.text(json!({"x":90,"y":140,"w":1000,"h":110,"html":"The file is the room.","fontSize":64,"fontFamily":FR,"fontWeight":900,"color":INK,"lineHeight":1})),
        e.text(json!({"x":96,"y":280,"w":1040,"h":260,"fontSize":20,"color":"rgba(20,34,54,0.78)","lineHeight":1.85,"html":"· The encryption keys travel <b>inside this file</b> — opening it is joining it<br>· Edits sync end-to-end encrypted; the relay stores ciphertext and learns nothing<br>· Every reset mints fresh keys — the old room simply stops existing<br>· Your saved copy keeps working forever, offline, like any Bento deck"})),
        e.text(json!({"x":96,"y":600,"w":1000,"h":30,"html":"THIS IS THE SAME COLLAB THAT SHIPS IN EVERY DECK — NOTHING SPECIAL WAS BUILT FOR THIS STUNT","fontSize":12,"fontWeight":700,"letterSpacing":2.5,"color":"rgba(20,34,54,0.5)"}))]}));
    slides.push(json!({"id":"gb-close","background":INK,"transition":"fade","notes":"The pitch, quietly. Save a copy of the guestbook as a souvenir of this epoch — or start a deck of your own. (Deliberately NO shared ids with the welcome slide: in a live-collab deck, element ids must be unique across slides until the morph/CRDT id fix lands.)","elements":[
        e.rect(json!({"id":"gb-close-a","x":540,"y":110,"w":200,"h":200,"fill":PEACH,"radius":36})),
        e.rect(json!({"id":"gb-close-b","x":464,"y":230,"w":120,"h":180,"fill":STEEL,"radius":26})),
        e.rect(json!({"id":"gb-close-c","x":700,"y":250,"w":120,"h":120,"fill":TILE,"radius":24})),
        e.text(json!({"x":140,"y":380,"w":1000,"h":120,"html":"Make a deck of your own.","fontSize":66,"fontFamily":FR,"fontWeight":900,"color":"#fff","align":"center","lineHeight":1})),
        e.text(json!({"x":140,"y":520,"w":1000,"h":60,"html":"<b>bento.page</b> — templates, the app, the whole story. One file each.","fontSize":19,"color":MIST,"align":"center","lineHeight":1.6})),
        e.text(json!({"x":140,"y":620,"w":1000,"h":24,"html":format!("SAVE A COPY OF THIS GUESTBOOK — IT’S YOUR SOUVENIR OF EPOCH {epoch}"),"fontSize":12,"fontWeight":700,"letterSpacing":2.5,"color":"rgba(255,158,138,0.8)","align":"center"}))]}));
    json!({"format":"bento/slides","version":1,"title":format!("The Guestbook — epoch {epoch}"),"docId":doc_id,"collab":collab,"guestbookEpoch":epoch,"size":{"width":1280,"height":720},"theme":{"background":INK,"color":"#fff","accent":PEACH,"fontFamily":IN},"assets":{"font-fraunces":fonts["fraunces"],"font-instrument":fonts["instrument"]},"fonts":[{"family":"Fraunces","asset":"font-fraunces","weight":"900"},{"family":"Instrument Sans","asset":"font-instrument","weight":"100 900"}],"slides":slides,"modified":modified})
}
pub fn brand_document(doc: &mut Value) -> io::Result<()> {
    let html = doc
        .pointer("/slides/7/elements/2/html")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| invalid("reviewed guestbook branding field changed"))?;
    if html.matches("Bento deck").count() != 1 {
        return Err(invalid("reviewed guestbook branding text changed"));
    }
    doc["slides"][7]["elements"][2]["html"] = json!(html.replacen("Bento deck", "bentoo deck", 1));
    Ok(())
}
pub fn extract_doc(html: &str) -> io::Result<Value> {
    let start = html
        .find(OPEN)
        .ok_or_else(|| invalid("no #bento-doc block"))?
        + OPEN.len();
    let end = html[start..]
        .find(CLOSE)
        .ok_or_else(|| invalid("no #bento-doc closing tag"))?
        + start;
    serde_json::from_str(html[start..end].trim()).map_err(invalid)
}
/// Same first exact block and plaintext JSON contract. Literal replacement
/// intentionally avoids legacy JS replacement-string `$` metacharacters.
pub fn splice_doc(shell: &str, doc: &Value) -> io::Result<String> {
    let start = shell
        .find(OPEN)
        .ok_or_else(|| invalid("splice failed: no #bento-doc block"))?;
    let end = shell[start + OPEN.len()..]
        .find(CLOSE)
        .ok_or_else(|| invalid("splice failed: incomplete #bento-doc block"))?
        + start
        + OPEN.len()
        + CLOSE.len();
    let json = doc.to_string().replace('<', "\\u003c");
    let out = format!(
        "{}{}\n{}\n{}{}",
        &shell[..start],
        OPEN,
        json,
        CLOSE,
        &shell[end..]
    );
    if extract_doc(&out)? != *doc {
        return Err(invalid("splice verification failed"));
    }
    Ok(out)
}
pub fn extract_fonts(source: &str) -> io::Result<Value> {
    let mut values = vec![];
    for name in ["FRAUNCES_900", "INSTRUMENT_VAR"] {
        let re = Regex::new(&format!(r"export const {name}\s*=\s*'(data:[^']+)'")).unwrap();
        let found = re
            .captures(source)
            .ok_or_else(|| invalid(format!("missing guestbook font: {name}")))?;
        values.push(found[1].to_string());
    }
    Ok(json!({"fraunces":values[0],"instrument":values[1]}))
}

#[derive(Clone)]
pub struct Options {
    pub workspace: Option<String>,
    pub host: String,
    pub shell: Option<PathBuf>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            workspace: None,
            host: "wss://sync.bento.page".to_string(),
            shell: None,
        }
    }
}
#[derive(Serialize)]
pub struct Report {
    pub workspace: PathBuf,
    pub bundle: PathBuf,
    pub public_file: PathBuf,
    pub owner_file: PathBuf,
    pub owner_keys_file: PathBuf,
    pub archive: Option<PathBuf>,
    pub epoch: u64,
    pub doc_id: String,
    pub public_sha256: String,
}
fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        && !matches!(
            s.to_ascii_uppercase().as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
}
pub(crate) fn private_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let mut b = fs::DirBuilder::new();
        b.mode(0o700).create(path)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    fs::create_dir(path)?;
    protect_private_dir(path)
}
pub(crate) fn protect_private_dir(path: &Path) -> io::Result<()> {
    #[cfg(not(windows))]
    let _ = path;
    #[cfg(windows)]
    {
        use std::process::{Command, Stdio};
        let system =
            std::env::var_os("SystemRoot").ok_or_else(|| invalid("SystemRoot is missing"))?;
        let system = PathBuf::from(system).join("System32");
        let out = Command::new(system.join("whoami.exe"))
            .args(["/user", "/fo", "csv", "/nh"])
            .output()?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let sid = Regex::new(r"S-1-[0-9]+(?:-[0-9]+)+")
            .unwrap()
            .find(&stdout)
            .ok_or_else(|| invalid("could not determine current user SID"))?
            .as_str();
        if !out.status.success() {
            return Err(invalid("could not determine current user SID"));
        }
        let status = Command::new(system.join("icacls.exe"))
            .arg(path)
            .args(["/inheritance:r", "/grant:r", &format!("*{sid}:(OI)(CI)F")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        if !status.success() {
            return Err(invalid("could not protect private guestbook workspace ACL"));
        }
    }
    Ok(())
}
fn create_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
struct Lock {
    path: PathBuf,
    token: Vec<u8>,
}
impl Drop for Lock {
    fn drop(&mut self) {
        if read(&self.path, 256).ok().as_deref() == Some(self.token.as_slice()) {
            let _ = fs::remove_file(&self.path);
        }
    }
}
fn lock(workspace: &Path) -> io::Result<Lock> {
    let path = workspace.join(".lock");
    let token = uuid()?.into_bytes();
    create_file(&path, &token)
        .map_err(|_| invalid("guestbook workspace is locked; no output was changed"))?;
    Ok(Lock { path, token })
}
fn workspace(root: &Path, name: Option<&str>) -> io::Result<PathBuf> {
    if !root.is_absolute() {
        return Err(invalid("guestbook repository root must be absolute"));
    }
    regular_path(root)?;
    let mut parent = root.to_path_buf();
    for part in ["tools", "bentoo-cli", ".cache", "guestbooks"] {
        parent.push(part);
        if !parent.exists() {
            fs::create_dir(&parent)?;
        }
        regular_path(&parent)?;
        if !fs::metadata(&parent)?.is_dir() {
            return Err(invalid("guestbook cache ancestor is not a directory"));
        }
    }
    let name = name
        .map(str::to_string)
        .unwrap_or(format!("local-{}", uuid()?));
    if !safe_name(&name) {
        return Err(invalid("guestbook workspace must be a safe local name"));
    }
    let path = parent.join(name);
    if path.exists() {
        regular_path(&path)?;
        let marker: Value =
            serde_json::from_slice(&read(&path.join(MARKER), 1024)?).map_err(|_| {
                invalid("existing workspace is not owned by the native guestbook builder")
            })?;
        if marker != json!({"tool":"bentoo-native-guestbook","version":1}) {
            return Err(invalid("invalid guestbook workspace ownership marker"));
        }
    } else {
        private_dir(&path)?;
        create_file(
            &path.join(MARKER),
            b"{\"tool\":\"bentoo-native-guestbook\",\"version\":1}",
        )?;
    }
    Ok(path)
}
fn valid_bundle(name: &str, epoch: u64) -> bool {
    name.starts_with(&format!("epoch-{epoch}-")) && safe_name(name) && name.len() <= 80
}
fn previous(workspace: &Path) -> io::Result<Option<(u64, Vec<u8>)>> {
    let path = workspace.join("current.json");
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
        Ok(_) => {}
    }
    let current: Value = serde_json::from_slice(&read(&path, 2048)?).map_err(invalid)?;
    if current["version"] != 1 {
        return Err(invalid("unsupported guestbook current pointer"));
    }
    let epoch = current["epoch"]
        .as_u64()
        .filter(|v| *v > 0 && *v < MAX_EPOCH)
        .ok_or_else(|| invalid("invalid previous guestbook epoch"))?;
    let name = current["bundle"]
        .as_str()
        .filter(|s| valid_bundle(s, epoch))
        .ok_or_else(|| invalid("invalid previous guestbook bundle"))?;
    let public = read(&workspace.join(name).join(PUBLIC), 64 * 1024 * 1024)?;
    let html = std::str::from_utf8(&public).map_err(invalid)?;
    let doc = extract_doc(html)?;
    if name
        != format!(
            "epoch-{epoch}-{}",
            current["docId"].as_str().unwrap_or_default()
        )
        || current["publicSha256"] != digest(&public)
        || doc["format"] != "bento/slides"
        || doc["guestbookEpoch"] != epoch
        || doc["docId"] != current["docId"]
        || doc["collab"].get("ownerPriv").is_some()
    {
        return Err(invalid(
            "previous guestbook public document or identity was modified",
        ));
    }
    Ok(Some((epoch, public)))
}
fn shell(root: &Path, option: Option<&Path>) -> io::Result<String> {
    let dir = root.join("slides/dist-single");
    let path = option
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dir.join("bentoo_slides.bento.html"));
    if path.parent() != Some(dir.as_path())
        || !matches!(
            path.file_name().and_then(|n| n.to_str()),
            Some("bentoo_slides.bento.html" | "Bento_Slides.bento.html")
        )
    {
        return Err(invalid(
            "guestbook shell must be the local slides/dist-single app template",
        ));
    }
    let html = text(&path, 64 * 1024 * 1024)?;
    crate::pack::gate_html(&html).map_err(invalid)?;
    // Fresh native slides shells legitimately have an empty starter block.
    let from = html
        .find(OPEN)
        .ok_or_else(|| invalid("guestbook shell has no document block"))?
        + OPEN.len();
    let to = html[from..]
        .find(CLOSE)
        .ok_or_else(|| invalid("guestbook shell has no document closing tag"))?
        + from;
    if (!html[from..to].trim().is_empty() && extract_doc(&html)?["format"] != "bento/slides")
        || html.matches(OPEN).count() != 1
    {
        return Err(invalid("guestbook shell must contain one slides document"));
    }
    Ok(html)
}
/// Builds one fresh epoch. A successful current.json replacement is the commit
/// point. All previous epoch bundles remain immutable; owner files are not read.
pub fn build(root: &Path, options: &Options) -> io::Result<Report> {
    check_authorities(root)?;
    check_recipe(root)?;
    validate_host(&options.host)?;
    let shell = shell(root, options.shell.as_deref())?;
    let fonts = extract_fonts(&text(
        &root.join("slides/src/fontdata.ts"),
        4 * 1024 * 1024,
    )?)?;
    build_with_inputs(root, options, &shell, fonts)
}
fn build_with_inputs(
    root: &Path,
    options: &Options,
    shell: &str,
    fonts: Value,
) -> io::Result<Report> {
    let workspace = workspace(root, options.workspace.as_deref())?;
    let _lock = lock(&workspace)?;
    let old = previous(&workspace)?;
    let epoch = old.as_ref().map_or(1, |(e, _)| e + 1);
    let doc_id = uuid()?;
    let modified = now()?;
    let credentials = mint_credentials(&options.host)?;
    let mut doc = original_document(
        epoch,
        &doc_id,
        credentials.public_collab(),
        fonts,
        &modified,
    );
    brand_document(&mut doc)?;
    let public = splice_doc(shell, &doc)?;
    doc["collab"] = credentials.owner_collab();
    let owner = splice_doc(shell, &doc)?;
    let secret = credentials.owner_keys(epoch);
    let owner_private = secret["ownerPriv"].as_str().unwrap();
    if public.contains(owner_private) || public.contains("ownerPriv") {
        return Err(invalid("owner credential entered public guestbook"));
    }
    // Revalidate authority and recipe immediately before writing consumed data.
    check_authorities(root)?;
    check_recipe(root)?;
    let bundle_name = format!("epoch-{epoch}-{doc_id}");
    let bundle = workspace.join(&bundle_name);
    private_dir(&bundle)?;
    let public_file = bundle.join(PUBLIC);
    let owner_file = bundle.join(OWNER);
    let owner_keys_file = bundle.join(KEYS);
    create_file(&public_file, public.as_bytes())?;
    create_file(&owner_file, owner.as_bytes())?;
    create_file(
        &owner_keys_file,
        serde_json::to_string_pretty(&secret)
            .map_err(invalid)?
            .as_bytes(),
    )?;
    let archive = if let Some((old_epoch, bytes)) = old {
        let dir = workspace.join("archives");
        if !dir.exists() {
            private_dir(&dir)?;
        }
        regular_path(&dir)?;
        let stamp = modified[..16].replace(['T', ':'], "-");
        let archive = dir.join(format!("epoch-{old_epoch}-{stamp}-{doc_id}.bento.html"));
        create_file(&archive, &bytes)?;
        Some(archive)
    } else {
        None
    };
    let public_sha256 = digest(public.as_bytes());
    let pointer = json!({"version":1,"epoch":epoch,"bundle":bundle_name,"docId":doc_id,"publicSha256":public_sha256});
    let next = workspace.join(format!(".current-{doc_id}.json"));
    create_file(&next, pointer.to_string().as_bytes())?;
    regular_path(&workspace)?;
    let current = workspace.join("current.json");
    if fs::symlink_metadata(&current).is_ok() {
        regular_path(&current)?;
    }
    fs::rename(next, current)?;
    Ok(Report {
        workspace,
        bundle,
        public_file,
        owner_file,
        owner_keys_file,
        archive,
        epoch,
        doc_id,
        public_sha256,
    })
}
pub fn handles(command: &str) -> bool {
    command == "guestbook-build"
}
pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    if args.first().is_none_or(|s| !handles(s)) {
        return Err(invalid("expected guestbook-build command"));
    }
    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h") {
        println!("bentoo guestbook-build [--workspace NAME] [--host URL] [--shell PATH] [--json] [--root PATH]\nCreates fresh credentials and an immutable epoch in an owned local cache workspace.");
        return Ok(());
    }
    let mut root = root.to_path_buf();
    let mut options = Options::default();
    let mut json_output = false;
    let mut seen = std::collections::BTreeSet::new();
    let mut i = 1;
    while i < args.len() {
        if !seen.insert(args[i].as_str()) {
            return Err(invalid(format!("duplicate {}", args[i])));
        }
        match args[i].as_str(){
        "--json"=>json_output=true,
        "--workspace"|"--host"|"--shell"|"--root"=>{let flag=&args[i];i+=1;let value=args.get(i).filter(|v|!v.is_empty()&&!v.starts_with('-')).ok_or_else(||invalid(format!("{flag} needs a value")))?;match flag.as_str(){"--workspace"=>options.workspace=Some(value.clone()),"--host"=>options.host=value.clone(),"--root"=>root=PathBuf::from(value),_=>options.shell=Some(PathBuf::from(value))}},
        other=>return Err(invalid(format!("unknown guestbook-build argument: {other}; use --workspace NAME, --host URL, --shell PATH, --json"))),
    }
        i += 1;
    }
    let root = root.canonicalize()?;
    options.shell = options.shell.map(|path| root.join(path));
    let result = build(&root, &options)?;
    if json_output {
        println!("{}", serde_json::to_string(&result).map_err(invalid)?);
    } else {
        println!(
            "guestbook epoch {} → {}",
            result.epoch,
            result.public_file.display()
        );
        println!("private owner files → {}", result.bundle.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_requires_one_canonical_operation_without_ambiguous_flags() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for args in [
            vec![],
            vec!["other"],
            vec!["guestbook-build", "--workspace"],
            vec!["guestbook-build", "--root", ""],
            vec!["guestbook-build", "--json", "--json"],
            vec!["guestbook-build", "--workspace", "x", "--workspace", "y"],
            vec!["guestbook-build", "--root", "x", "--root", "y"],
            vec!["guestbook-build", "--out", "working/guestbook-live"],
        ] {
            assert!(run(
                &args.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                &root
            )
            .is_err());
        }
        assert!(run(&["guestbook-build".into(), "--help".into()], &root).is_ok());
    }
    use p256::{
        ecdsa::{signature::Verifier, VerifyingKey},
        pkcs8::DecodePrivateKey,
    };
    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap()
    }
    fn fixture() -> (Options, PathBuf) {
        let name = format!("test-{}", uuid().unwrap());
        let path = root()
            .join("tools/bentoo-cli/.cache/guestbooks")
            .join(&name);
        (
            Options {
                workspace: Some(name),
                host: "ws://127.0.0.1:9".into(),
                shell: None,
            },
            path,
        )
    }
    fn clean(path: &Path) {
        let parent = root().join("tools/bentoo-cli/.cache/guestbooks");
        assert_eq!(path.parent(), Some(parent.as_path()));
        assert!(path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("test-"));
        if path.exists() {
            regular_path(path).unwrap();
            fs::remove_dir_all(path).unwrap();
        }
    }
    fn minimal_shell() -> String {
        format!("before{OPEN}{{\"format\":\"bento/slides\"}}{CLOSE}after")
    }
    fn fonts() -> Value {
        json!({"fraunces":"data:font/woff2;base64,AA==","instrument":"data:font/woff2;base64,AQ=="})
    }
    #[test]
    fn guestbook_crypto_capabilities_are_distinct_and_verify_with_p1363_and_pkcs8() {
        let credentials = mint_credentials("ws://127.0.0.1:9").unwrap();
        let public = credentials.public_collab();
        let owner = credentials.owner_collab();
        let keys = credentials.owner_keys(7);
        assert!(public.get("ownerPriv").is_none());
        assert!(owner.get("invite").is_none());
        assert_ne!(public["owner"], public["invite"]["pub"]);
        assert_eq!(
            URL_SAFE_NO_PAD
                .decode(public["key"].as_str().unwrap())
                .unwrap()
                .len(),
            32
        );
        for (pubkey, private) in [
            (
                public["owner"].as_str().unwrap(),
                owner["ownerPriv"].as_str().unwrap(),
            ),
            (
                public["invite"]["pub"].as_str().unwrap(),
                public["invite"]["priv"].as_str().unwrap(),
            ),
        ] {
            let secret =
                SecretKey::from_pkcs8_der(&URL_SAFE_NO_PAD.decode(private).unwrap()).unwrap();
            assert_eq!(
                URL_SAFE_NO_PAD.encode(secret.public_key().to_encoded_point(false).as_bytes()),
                pubkey
            );
        }
        let raw = URL_SAFE_NO_PAD
            .decode(public["owner"].as_str().unwrap())
            .unwrap();
        let verify = VerifyingKey::from_sec1_bytes(&raw).unwrap();
        let msg = format!("inv.{}.writer.0", public["invite"]["pub"].as_str().unwrap());
        let signature = Signature::from_slice(
            &URL_SAFE_NO_PAD
                .decode(public["invite"]["sig"].as_str().unwrap())
                .unwrap(),
        )
        .unwrap();
        verify.verify(msg.as_bytes(), &signature).unwrap();
        assert!(verify.verify(b"inv.changed.writer.0", &signature).is_err());
        let wrong = SigningKey::from(SecretKey::from_slice(&[1; 32]).unwrap());
        assert!(wrong
            .verifying_key()
            .verify(msg.as_bytes(), &signature)
            .is_err());
        assert_eq!(
            public["room"],
            format!(
                "ws://127.0.0.1:9/d/w{}",
                URL_SAFE_NO_PAD.encode(Sha256::digest(raw))
            )
        );
        assert_eq!(
            keys.as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["epoch", "room", "key", "owner", "ownerPriv", "invitePub"]
        );
        assert!(!public
            .to_string()
            .contains(owner["ownerPriv"].as_str().unwrap()));
    }
    #[test]
    fn guestbook_native_definition_ids_brand_and_script_escape_preserve_document() {
        let mut doc =
            original_document(42, "fixed", json!({}), fonts(), "2026-12-02T00:01:02.003Z");
        let original = doc.clone();
        assert_eq!(doc["slides"].as_array().unwrap().len(), 9);
        let ids = doc["slides"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s["elements"].as_array().unwrap())
            .map(|e| e["id"].as_str().unwrap())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(ids.len(), 42);
        assert!(ids.contains("t-10"));
        assert!(ids.contains("s-s"));
        brand_document(&mut doc).unwrap();
        let mut expected = original.clone();
        expected["slides"][7]["elements"][2]["html"] = json!(original["slides"][7]["elements"][2]
            ["html"]
            .as_str()
            .unwrap()
            .replace("Bento deck", "bentoo deck"));
        assert_eq!(doc, expected);
        assert!(brand_document(&mut doc).is_err());
        let hostile = json!({"format":"bento/slides","docId":"unchanged","html":format!("{CLOSE}<SCRIPT>boom{} $& $` $' $$",CLOSE)});
        let spliced = splice_doc(&minimal_shell(), &hostile).unwrap();
        assert_eq!(extract_doc(&spliced).unwrap(), hostile);
        assert_eq!(spliced.matches(CLOSE).count(), 1);
        assert!(spliced.starts_with("before"));
        assert!(spliced.ends_with("after"));
        assert!(!spliced.contains("<SCRIPT>"));
        assert!(splice_doc("missing", &doc).is_err());
        assert!(splice_doc(OPEN, &doc).is_err());
        assert!(extract_doc("missing").is_err());
        assert_eq!(doc["docId"], "fixed");
        assert_eq!(doc["format"], "bento/slides");
    }
    #[test]
    fn guestbook_rejects_host_path_and_unowned_output_inputs() {
        for host in [
            "https://sync.bento.page",
            "ws://sync.bento.page",
            "wss://user:password@sync.bento.page",
            "wss://sync.bento.page/",
            "wss://sync.bento.page?secret=1",
            "wss://sync.bento.page#x",
            "wss://sync.bento.page/$&",
            "wss://sync.bento.page/\n",
        ] {
            assert!(validate_host(host).is_err(), "{host:?}");
        }
        for host in [
            "wss://sync.bento.page",
            "wss://relay.example.invalid/custom-prefix",
            "ws://127.0.0.1:9",
            "ws://[::1]:9",
        ] {
            validate_host(host).unwrap();
        }
        for name in [
            "../working",
            "absolute/path",
            "x\\y",
            ".",
            "",
            "con",
            "NUL",
            "COM1",
            "a:b",
        ] {
            assert!(workspace(&root(), Some(name)).is_err(), "{name}");
        }
        let (options, path) = fixture();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("unrelated"), b"keep").unwrap();
        assert!(workspace(&root(), options.workspace.as_deref()).is_err());
        assert_eq!(fs::read(path.join("unrelated")).unwrap(), b"keep");
        clean(&path);
        assert!(shell(
            &root(),
            Some(&root().join("working/guestbook-live/guestbook.bento.html"))
        )
        .is_err());
    }
    #[test]
    fn guestbook_roll_archives_exact_public_bytes_and_commits_fresh_identity_once() {
        let (options, path) = fixture();
        let first = build_with_inputs(&root(), &options, &minimal_shell(), fonts()).unwrap();
        let bytes = fs::read(&first.public_file).unwrap();
        let doc = extract_doc(std::str::from_utf8(&bytes).unwrap()).unwrap();
        assert_eq!(first.epoch, 1);
        assert!(first.archive.is_none());
        let owner = extract_doc(&fs::read_to_string(&first.owner_file).unwrap()).unwrap();
        assert_eq!(owner["docId"], doc["docId"]);
        assert_eq!(owner["guestbookEpoch"], 1);
        assert!(owner["collab"].get("invite").is_none());
        // Refresh must never read an old private file, even if it is no longer parseable.
        fs::write(
            &first.owner_keys_file,
            b"private file deliberately unavailable to refresh",
        )
        .unwrap();
        fs::write(
            &first.owner_file,
            b"private owner file deliberately unavailable to refresh",
        )
        .unwrap();
        let second = build_with_inputs(&root(), &options, &minimal_shell(), fonts()).unwrap();
        let next = extract_doc(&fs::read_to_string(&second.public_file).unwrap()).unwrap();
        assert_eq!(second.epoch, 2);
        assert_ne!(first.doc_id, second.doc_id);
        assert_ne!(doc["collab"]["room"], next["collab"]["room"]);
        assert_ne!(doc["collab"]["key"], next["collab"]["key"]);
        assert_eq!(fs::read(second.archive.unwrap()).unwrap(), bytes);
        assert_eq!(fs::read(&first.public_file).unwrap(), bytes);
        let before = fs::read(path.join("current.json")).unwrap();
        create_file(&path.join(".lock"), b"another invocation").unwrap();
        assert!(build_with_inputs(&root(), &options, &minimal_shell(), fonts()).is_err());
        assert_eq!(fs::read(path.join("current.json")).unwrap(), before);
        fs::remove_file(path.join(".lock")).unwrap();
        assert!(build_with_inputs(&root(), &options, "malformed", fonts()).is_err());
        assert_eq!(fs::read(path.join("current.json")).unwrap(), before);
        fs::write(&second.public_file, b"corrupt public file").unwrap();
        assert!(build_with_inputs(&root(), &options, &minimal_shell(), fonts()).is_err());
        assert_eq!(fs::read(path.join("current.json")).unwrap(), before);
        clean(&path);
    }
    #[test]
    fn guestbook_rejects_linked_workspace_without_reading_or_modifying_target() {
        let (options, path) = fixture();
        let first = build_with_inputs(&root(), &options, &minimal_shell(), fonts()).unwrap();
        let original = fs::read(path.join("current.json")).unwrap();
        let alias_name = format!("test-link-{}", uuid().unwrap());
        let alias = path.parent().unwrap().join(&alias_name);
        #[cfg(unix)]
        std::os::unix::fs::symlink(&path, &alias).unwrap();
        #[cfg(windows)]
        {
            if std::os::windows::fs::symlink_dir(&path, &alias).is_err() {
                let status = std::process::Command::new("cmd")
                    .args(["/d", "/c", "mklink", "/J"])
                    .arg(&alias)
                    .arg(&path)
                    .stdout(std::process::Stdio::null())
                    .status()
                    .unwrap();
                assert!(status.success());
            }
        }
        assert!(workspace(&root(), Some(&alias_name)).is_err());
        assert_eq!(fs::read(path.join("current.json")).unwrap(), original);
        assert_eq!(
            extract_doc(&fs::read_to_string(first.public_file).unwrap()).unwrap()["docId"],
            first.doc_id
        );
        #[cfg(unix)]
        fs::remove_file(alias).unwrap();
        #[cfg(windows)]
        fs::remove_dir(alias).unwrap();
        clean(&path);
    }
    #[test]
    fn guestbook_utc_time_matches_millisecond_and_leap_boundaries() {
        for (ms, want) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (951_782_400_123, "2000-02-29T00:00:00.123Z"),
            (1_709_251_199_999, "2024-02-29T23:59:59.999Z"),
            (253_402_300_799_999, "9999-12-31T23:59:59.999Z"),
        ] {
            assert_eq!(iso_time(ms).unwrap(), want);
        }
        assert!(iso_time(u64::MAX).is_err());
    }
}
