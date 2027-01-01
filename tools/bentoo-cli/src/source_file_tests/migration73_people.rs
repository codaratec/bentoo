// SPDX-License-Identifier: MIT
//! The reviewed closed form of `scripts/test-slides-people-tiers.ts`'s mutant
//! harness. The rig writes pinned vouchstate copies (the base plus one edit
//! per reviewed mutant) into the virtual temp filesystem and imports each
//! fresh. The pure worker cannot run TypeScript, so this contract precomputes,
//! at capture time and from the pinned sources alone, the exact bytes every
//! reviewed write must carry and their esbuild-transformed JavaScript, which
//! the temp capability serves as the module behind `pathToFileURL`. The
//! kernel-identity import inside every copy is served as a blob module of the
//! transformed pinned identity source.
use super::*;

const ENTRY: &str = "scripts/test-slides-people-tiers.ts";
const PIN: &str = "ead3ff6f60d788ed10247206cab39ff4f1907bbc2a52753856f846de6a243ca9";
const VOUCHSTATE: &str = "slides/src/editor/vouchstate.ts";
const VOUCHSTATE_PIN: &str = "c812ecc939f21bf349679b32c839523b59a25858b021399fcd17fbc39aac0244";
const IDENTITY: &str = "kernel/src/identity.ts";
const IDENTITY_PIN: &str = "c2c2e8836e93066ff6a0ea5f016d8e97d99900cd1c76aa14f1af012c8560c4fd";
const REL_IMPORT: &str = "'../../../kernel/src/identity.ts'";
const DIR: &str = "people-tiers-bt0001";
const IDENTITY_PLACEHOLDER: &str = "__bentooPeopleIdentityModule";

/// One reviewed mutant row, parsed back out of the pinned rig source so the
/// table can never drift between the rig and this contract. The scanner
/// tokenizes the rig's JavaScript string literals (single and double quoted,
/// with the usual escapes) exactly as the engine reads them.
pub(crate) fn parse_mutants(rig: &str) -> io::Result<Vec<(String, String, String)>> {
    let anchor = "const MUTANTS: [string, string, string][] = [";
    let start = rig
        .find(anchor)
        .ok_or_else(|| invalid("mutant table anchor missing"))?
        + anchor.len();
    let bytes = rig.as_bytes();
    let mut at = start;
    let mut rows: Vec<(String, String, String)> = Vec::new();
    loop {
        while matches!(
            bytes.get(at),
            Some(b'\n') | Some(b' ') | Some(b'\r') | Some(b'\t')
        ) {
            at += 1;
        }
        while rig[at..].starts_with("//") {
            at += rig[at..]
                .find('\n')
                .ok_or_else(|| invalid("mutant table comment end"))?;
        }
        while matches!(
            bytes.get(at),
            Some(b'\n') | Some(b' ') | Some(b'\r') | Some(b'\t')
        ) {
            at += 1;
        }
        if bytes.get(at) == Some(&b']') {
            return Ok(rows);
        }
        if bytes.get(at) != Some(&b'[') {
            return Err(invalid(format!(
                "mutant row opener at {at}: {}",
                &rig[at..(at + 60).min(rig.len())]
            )));
        }
        at += 1;
        let mut fields = Vec::new();
        for _field_at in 0..3 {
            while matches!(
                bytes.get(at),
                Some(b' ') | Some(b'\n') | Some(b'\r') | Some(b'\t')
            ) {
                at += 1;
            }
            let quote = match bytes.get(at) {
                Some(b'\'') => b'\'',
                Some(b'"') => b'"',
                _ => return Err(invalid("mutant field quote")),
            };
            at += 1;
            let mut field = String::new();
            loop {
                let rest = &rig[at..];
                if rest.starts_with('\\') {
                    let second = bytes
                        .get(at + 1)
                        .copied()
                        .ok_or_else(|| invalid("mutant table escape"))?;
                    match second {
                        b'n' => field.push('\n'),
                        b't' => field.push('\t'),
                        b'r' => field.push('\r'),
                        b'b' => field.push('\u{8}'),
                        b'f' => field.push('\u{c}'),
                        b'v' => field.push('\u{b}'),
                        b'0' => field.push('\0'),
                        b'x' => {
                            if at + 4 > rig.len() {
                                return Err(invalid("mutant table escape"));
                            }
                            let code = u32::from_str_radix(&rig[at + 2..at + 4], 16)
                                .map_err(|_| invalid("mutant table escape"))?;
                            field.push(
                                char::from_u32(code)
                                    .ok_or_else(|| invalid("mutant table escape"))?,
                            );
                            at += 4;
                            continue;
                        }
                        b'u' => {
                            if rig[at + 2..].starts_with('{') {
                                let close = rig[at + 3..]
                                    .find('}')
                                    .ok_or_else(|| invalid("mutant table escape"))?
                                    + at
                                    + 3;
                                let code = u32::from_str_radix(&rig[at + 3..close], 16)
                                    .map_err(|_| invalid("mutant table escape"))?;
                                field.push(
                                    char::from_u32(code)
                                        .ok_or_else(|| invalid("mutant table escape"))?,
                                );
                                at = close + 1;
                                continue;
                            }
                            if at + 6 > rig.len() {
                                return Err(invalid("mutant table escape"));
                            }
                            let code = u32::from_str_radix(&rig[at + 2..at + 6], 16)
                                .map_err(|_| invalid("mutant table escape"))?;
                            field.push(
                                char::from_u32(code)
                                    .ok_or_else(|| invalid("mutant table escape"))?,
                            );
                            at += 6;
                            continue;
                        }
                        other => field.push(other as char),
                    }
                    at += 2;
                    continue;
                }
                if bytes.get(at) == Some(&quote) {
                    at += 1;
                    break;
                }
                let ch = rig[at..]
                    .chars()
                    .next()
                    .ok_or_else(|| invalid("mutant table end"))?;
                field.push(ch);
                at += ch.len_utf8();
            }
            fields.push(field);
            if fields.len() < 3 {
                while matches!(
                    bytes.get(at),
                    Some(b' ') | Some(b'\n') | Some(b'\r') | Some(b'\t')
                ) {
                    at += 1;
                }
                if bytes.get(at) != Some(&b',') {
                    return Err(invalid("mutant table separator"));
                }
                at += 1;
            }
        }
        rows.push((fields[0].clone(), fields[1].clone(), fields[2].clone()));
        while matches!(
            bytes.get(at),
            Some(b' ') | Some(b'\n') | Some(b'\r') | Some(b'\t')
        ) {
            at += 1;
        }
        if bytes.get(at) != Some(&b']') {
            return Err(invalid("mutant row closer"));
        }
        at += 1;
        while matches!(
            bytes.get(at),
            Some(b' ') | Some(b'\n') | Some(b'\r') | Some(b'\t')
        ) {
            at += 1;
        }
        if bytes.get(at) == Some(&b',') {
            at += 1;
        }
    }
}

fn transform_ts(esbuild: &Path, stage: &Path, tag: &str, text: &str) -> io::Result<String> {
    let input_name = format!("input-{tag}.ts");
    let output_name = format!("output-{tag}.js");
    fs::write(stage.join(&input_name), text)?;
    let run = Command::new(esbuild)
        .current_dir(stage)
        .arg(&input_name)
        .arg("--format=esm")
        .arg("--target=chrome120")
        .arg("--log-level=warning")
        .arg(format!("--outfile={output_name}"))
        .output()
        .map_err(invalid)?;
    if !run.status.success() {
        return Err(invalid(format!(
            "temp module transform failed: {}",
            String::from_utf8_lossy(&run.stderr)
        )));
    }
    String::from_utf8(fs::read(stage.join(&output_name))?)
        .map_err(|_| invalid("temp transform output"))
}

pub(super) struct Contract {
    modules_json: Value,
    expected_writes: Vec<(String, String)>,
    expected_modules: Vec<String>,
}
fn hex_of(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for byte in text.as_bytes() {
        out.push(char::from_digit((byte >> 4) as u32, 16).unwrap());
        out.push(char::from_digit((byte & 15) as u32, 16).unwrap());
    }
    out
}

impl Contract {
    pub(super) fn capture(
        rig: &Rig,
        snapshot: &Snapshot,
        esbuild: &Path,
    ) -> io::Result<Option<Self>> {
        if !super::registry::people_tiers(rig) {
            return Ok(None);
        }
        approval(snapshot.text(ENTRY)?, PIN)?;
        approval(snapshot.text(VOUCHSTATE)?, VOUCHSTATE_PIN)?;
        approval(snapshot.text(IDENTITY)?, IDENTITY_PIN)?;
        let orig = snapshot.text(VOUCHSTATE)?.replace("\r\n", "\n");
        let rig_source = snapshot.text(ENTRY)?.replace("\r\n", "\n");
        let mutants = parse_mutants(&rig_source)?;
        if orig.split(REL_IMPORT).count() != 2 {
            return Err(invalid("vouchstate kernel import shape"));
        }
        let root_url = snapshot.file_url(ENTRY)?;
        let kernel_id = reqwest::Url::parse(&root_url)
            .map_err(invalid)?
            .join("../kernel/src/identity.ts")
            .map_err(invalid)?
            .to_string();
        let stage = frontend::Stage::new()?;
        let identity_js = transform_ts(
            esbuild,
            &stage.path,
            "identity",
            &snapshot.text(IDENTITY)?.replace("\r\n", "\n"),
        )?;
        if identity_js.contains("from \"./") || identity_js.contains("from \"../") {
            return Err(invalid("identity blob module is not self-contained"));
        }
        let quoted_kernel = format!("\"{}\"", kernel_id);
        let mut modules = serde_json::Map::new();
        modules.insert(
            "@bentoo/kernel-identity".to_string(),
            Value::String(identity_js),
        );
        let mut expected_writes: Vec<(String, String)> = Vec::new();
        let mut expected_modules: Vec<String> = Vec::new();
        let mut texts: Vec<String> = Vec::new();
        texts.push(orig.clone());
        for (_, from, to) in &mutants {
            if orig.split(from.as_str()).count() != 2 {
                return Err(invalid(format!(
                    "mutant needle not found exactly once: {from}"
                )));
            }
            texts.push(orig.replacen(from.as_str(), to.as_str(), 1));
        }
        for (index, text) in texts.iter().enumerate() {
            if text.split(REL_IMPORT).count() != 2 {
                return Err(invalid("copy kernel import shape"));
            }
            let expected_ts = text.replacen(REL_IMPORT, &format!("'{}'", kernel_id), 1);
            let rel = format!("{DIR}/vouchstate-{index}.ts");
            expected_writes.push((rel.clone(), hex_of(&expected_ts)));
            expected_modules.push(rel.clone());
            let js = transform_ts(esbuild, &stage.path, &index.to_string(), &expected_ts)?;
            if js.matches(&quoted_kernel).count() != 1 {
                return Err(invalid("transformed kernel import shape"));
            }
            modules.insert(
                rel,
                Value::String(js.replacen(
                    &quoted_kernel,
                    &format!("\"{}\"", IDENTITY_PLACEHOLDER),
                    1,
                )),
            );
        }
        Ok(Some(Self {
            modules_json: Value::Object(modules),
            expected_writes,
            expected_modules,
        }))
    }

    pub(super) fn modules_json(&self) -> &Value {
        &self.modules_json
    }

    /// Pure sequence verification: the audited temp writes and module serves
    /// must walk the reviewed table in order. Everything stays in the event
    /// stream for the generic virtual-tree replay.
    pub(super) fn validate(&self, result: &Value) -> io::Result<()> {
        let events = result["fileAudits"]
            .as_array()
            .ok_or_else(|| invalid("people-tiers missing authenticated events"))?;
        let mut writes = 0usize;
        let mut served = 0usize;
        for event in events {
            match event["op"].as_str() {
                Some("temp-write") => {
                    let (path, hex) = self
                        .expected_writes
                        .get(writes)
                        .ok_or_else(|| invalid("unexpected people-tiers temp write"))?;
                    if event["path"] != Value::String(path.clone())
                        || event["hex"] != Value::String(hex.clone())
                    {
                        return Err(invalid("people-tiers temp write drift"));
                    }
                    writes += 1;
                }
                Some("temp-module") => {
                    let path = self
                        .expected_modules
                        .get(served)
                        .ok_or_else(|| invalid("unexpected people-tiers module serve"))?;
                    if event["path"] != Value::String(path.clone()) {
                        return Err(invalid("people-tiers module serve drift"));
                    }
                    served += 1;
                }
                _ => {}
            }
        }
        if writes != self.expected_writes.len() || served != self.expected_modules.len() {
            return Err(invalid("people-tiers temp exercise incomplete"));
        }
        Ok(())
    }
}
