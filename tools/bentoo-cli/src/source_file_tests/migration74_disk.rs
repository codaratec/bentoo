// SPDX-License-Identifier: MIT
//! The reviewed closed form of `scripts/test-disk-change.ts`'s mutant
//! harness. The rig writes pinned save.ts copies (the base plus one edit per
//! reviewed mutant, their relative kernel imports rewritten to file URLs)
//! into the virtual temp filesystem and imports each fresh. The pure worker
//! cannot run TypeScript, so this contract precomputes, at capture time and
//! from the pinned sources alone, the exact bytes every reviewed write must
//! carry and their esbuild-transformed JavaScript, which the temp capability
//! serves as the module behind `pathToFileURL`. The copy's kernel imports are
//! served as blob modules of the transformed pinned kernel sources, with
//! their own relative imports rewritten the same way (the save → app/net →
//! brand/storage graph).
use super::*;
use crate::source_file_tests::migration73_people::parse_mutants;

const ENTRY: &str = "scripts/test-disk-change.ts";
const PIN: &str = "d1752951907fc1940c32d9a4a56ee194f96b27058af3c32030f89c4ce4e13ffd";
const SAVE: &str = "kernel/src/save.ts";
const SAVE_PIN: &str = "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba";
const UPDATE: &str = "kernel/src/update.ts";
const UPDATE_PIN: &str = "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b";
/// The kernel modules the mutant copies import at runtime, in dependency
/// order. `doc.ts` is a type-only import and never reaches the JavaScript.
const KERNEL_MODULES: &[(&str, &str)] = &[
    (
        "doc.ts",
        "fc6279d51367071afb03279e92c50b765c44321ee4f3b3084ab5c405148fa537",
    ),
    (
        "app.ts",
        "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
    ),
    (
        "net.ts",
        "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
    ),
    (
        "brand.ts",
        "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
    ),
    (
        "storage.ts",
        "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
    ),
];
const DIR: &str = "bento-disk-change-bt0001";
const KERNEL_PREFIX: &str = "__bentooKernelModule__";

pub(super) struct Contract {
    modules_json: Value,
    expected_writes: Vec<(String, String)>,
    expected_modules: Vec<String>,
    expected_kernel_hrefs: Vec<String>,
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
        if !super::registry::disk_change(rig) {
            return Ok(None);
        }
        approval(snapshot.text(ENTRY)?, PIN)?;
        approval(snapshot.text(SAVE)?, SAVE_PIN)?;
        approval(snapshot.text(UPDATE)?, UPDATE_PIN)?;
        let orig = snapshot.text(SAVE)?.replace("\r\n", "\n");
        let rig_source = snapshot.text(ENTRY)?.replace("\r\n", "\n");
        // The disk-change rig declares the table with an `Array<...>` type
        // annotation; normalize it to the shape parse_mutants anchors on.
        let rig_table = rig_source.replace(
            "const MUTANTS: Array<[string, string, string]> = [",
            "const MUTANTS: [string, string, string][] = [",
        );
        let mutants = parse_mutants(&rig_table)?;
        // The reviewed import rewrite: every relative kernel import becomes a
        // file URL under the real kernel/src directory.
        let kernel_src_url =
            reqwest::Url::from_file_path(host_path(&snapshot.root).join("kernel/src"))
                .map_err(|_| invalid("kernel src path"))?
                .to_string();
        let rewrite = {
            let re = regex::Regex::new(r#"from '\./([^']+)'"#).map_err(invalid)?;
            let kernel_src_url = kernel_src_url.clone();
            move |text: &str| -> io::Result<String> {
                let mut out = String::new();
                let mut last = 0;
                for capture in re.captures_iter(text) {
                    let whole = capture.get(0).unwrap();
                    let p = capture.get(1).unwrap().as_str();
                    out.push_str(&text[last..whole.start()]);
                    out.push_str(&format!("from '{kernel_src_url}/{p}'"));
                    last = whole.end();
                }
                out.push_str(&text[last..]);
                Ok(out)
            }
        };
        let stage = frontend::Stage::new()?;
        // The kernel dependency graph, transformed with their own relative
        // imports rewritten to placeholders the adapter binds to lazy blobs.
        let mut modules = serde_json::Map::new();
        let re_kernel = regex::Regex::new(r#"from "\./([^"]+)""#).map_err(invalid)?;
        for (name, pin) in KERNEL_MODULES {
            let path = format!("kernel/src/{name}");
            approval(snapshot.text(&path)?, pin)?;
            let js = transform_ts(
                esbuild,
                &stage.path,
                &format!("kernel-{name}"),
                &snapshot.text(&path)?.replace("\r\n", "\n"),
            )?;
            let js = re_kernel
                .replace_all(&js, format!("from \"{}{}\"", KERNEL_PREFIX, "$1").as_str())
                .to_string();
            modules.insert(name.to_string(), Value::String(js));
        }
        let kernel_href_for = |p: &str| format!("{kernel_src_url}/{p}");
        let expected_kernel_hrefs: Vec<String> = {
            let re = regex::Regex::new(r#"from '\./([^']+)'"#).map_err(invalid)?;
            re.captures_iter(&orig)
                .map(|capture| kernel_href_for(capture.get(1).unwrap().as_str()))
                .collect()
        };
        // The rig's own table starts with the unmutated control: there is no
        // separate base write.
        let mut texts: Vec<String> = Vec::new();
        for (_, from, to) in &mutants {
            if from.is_empty() {
                texts.push(orig.clone());
                continue;
            }
            if orig.split(from.as_str()).count() != 2 {
                return Err(invalid(format!(
                    "mutant needle not found exactly once: {from}"
                )));
            }
            texts.push(orig.replacen(from.as_str(), to.as_str(), 1));
        }
        let mut expected_writes: Vec<(String, String)> = Vec::new();
        let mut expected_modules: Vec<String> = Vec::new();
        // The runtime kernel imports (with their reviewed file URLs): the
        // esbuild-transformed copy keeps these as quoted specifiers, while
        // type-only imports (doc.ts) are erased and legitimately absent.
        let kernel_imports: Vec<(String, String)> = expected_kernel_hrefs
            .iter()
            .map(|href| (href.rsplit('/').next().unwrap().to_string(), href.clone()))
            .collect();
        for (index, text) in texts.iter().enumerate() {
            let rewritten = rewrite(text)?;
            let rel = format!("{DIR}/save-mutant-{index}.ts");
            expected_writes.push((rel.clone(), hex_of(&rewritten)));
            expected_modules.push(rel.clone());
            let js = transform_ts(esbuild, &stage.path, &index.to_string(), &rewritten)?;
            let mut js = js;
            for (p, href) in &kernel_imports {
                let quoted = format!("\"{}\"", href);
                let placeholder = format!("\"{}{}\"", KERNEL_PREFIX, p);
                match js.matches(&quoted).count() {
                    0 => {}
                    1 => js = js.replacen(&quoted, &placeholder, 1),
                    _ => return Err(invalid(format!("transformed kernel import shape: {p}"))),
                }
            }
            modules.insert(rel.clone(), Value::String(js));
        }
        Ok(Some(Self {
            modules_json: Value::Object(modules),
            expected_writes,
            expected_modules,
            expected_kernel_hrefs,
        }))
    }

    pub(super) fn modules_json(&self) -> &Value {
        &self.modules_json
    }

    /// Pure sequence verification over the audited events; everything stays in
    /// the stream for the generic virtual-tree replay.
    pub(super) fn validate(&self, result: &Value) -> io::Result<()> {
        let events = result["fileAudits"]
            .as_array()
            .ok_or_else(|| invalid("disk-change missing authenticated events"))?;
        let mut writes = 0usize;
        let mut served = 0usize;
        let mut hrefs = 0usize;
        for event in events {
            match event["op"].as_str() {
                Some("temp-write") => {
                    let (path, hex) = self
                        .expected_writes
                        .get(writes)
                        .ok_or_else(|| invalid("unexpected disk-change temp write"))?;
                    if event["path"] != Value::String(path.clone())
                        || event["hex"] != Value::String(hex.clone())
                    {
                        return Err(invalid("disk-change temp write drift"));
                    }
                    writes += 1;
                }
                Some("temp-module") => {
                    let path = self
                        .expected_modules
                        .get(served)
                        .ok_or_else(|| invalid("unexpected disk-change module serve"))?;
                    if event["path"] != Value::String(path.clone()) {
                        return Err(invalid("disk-change module serve drift"));
                    }
                    served += 1;
                }
                Some("temp-kernel-href") => {
                    let path = self
                        .expected_kernel_hrefs
                        .get(hrefs)
                        .ok_or_else(|| invalid("unexpected disk-change kernel href"))?;
                    if event["path"] != Value::String(path.clone()) {
                        return Err(invalid("disk-change kernel href drift"));
                    }
                    hrefs += 1;
                }
                _ => {}
            }
        }
        if writes != self.expected_writes.len()
            || served != self.expected_modules.len()
            || hrefs != self.expected_kernel_hrefs.len()
        {
            return Err(invalid("disk-change temp exercise incomplete"));
        }
        Ok(())
    }
}
