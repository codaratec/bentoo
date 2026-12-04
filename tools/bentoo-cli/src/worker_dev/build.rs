// SPDX-License-Identifier: MIT
//! A fixed native Go compiler over the exact staged, relative Worker graph.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Builder {
    root: PathBuf,
    native: crate::deps::NativeDeps,
}
pub(super) struct Bundle {
    pub javascript: String,
    pub fingerprint: String,
    pub receipts: Vec<graph::Receipt>,
    pub compiler_sha256: String,
    pub ready_path: String,
    pub ready_nonce: String,
}
pub(super) fn ready_entry(service: &str, nonce: &str) -> io::Result<(String, String)> {
    let path = format!("/__bentoo_worker_ready/{nonce}");
    let names = graph::classes(service).join(",");
    let exports = if names.is_empty() {
        String::new()
    } else {
        format!("export {{{names}}} from './{}';\n", graph::entry(service)?)
    };
    let code = format!(
        r#"
import original from './{}';
{exports}
if(!original||typeof original!=='object'||typeof original.fetch!=='function')throw Error('local Worker profile requires its original object fetch handler');
const wrapped=Object.create(Object.getPrototypeOf(original),Object.getOwnPropertyDescriptors(original));
Object.defineProperty(wrapped,'fetch',{{value:function(request,env,context){{
 if(request.method==='GET'&&new URL(request.url).pathname==={})return Response.json({{nonce:{},service:{}}});
 return Reflect.apply(original.fetch,original,[request,env,context]);
}},enumerable:true,writable:true,configurable:true}});
export default wrapped;
"#,
        graph::entry(service)?,
        json!(path),
        json!(nonce),
        json!(service)
    );
    Ok((code, path))
}
impl Builder {
    #[cfg(test)]
    pub(super) fn with_source_root_for_test(mut self, root: &Path) -> Self {
        self.root = root.to_path_buf();
        self
    }
    pub fn new(root: &Path, no_download: bool) -> io::Result<Self> {
        let native = if no_download {
            crate::deps::verify_installed(root)?
        } else {
            crate::deps::prepare(root)?
        };
        let this = Self {
            root: root.to_path_buf(),
            native,
        };
        this.verify()?;
        Ok(this)
    }
    fn verify(&self) -> io::Result<()> {
        let actual = crate::home_web_serve::read_verified_file(&self.native.esbuild, 64 << 20)?
            .ok_or_else(|| invalid("native Worker compiler disappeared"))?;
        if hash(actual) != self.native.esbuild_sha256 {
            return Err(invalid(
                "native Worker compiler differs from its archive-derived digest",
            ));
        }
        Ok(())
    }
    pub fn fingerprint(&self, service: &str) -> io::Result<String> {
        Ok(graph::Graph::capture(&self.root, service)?.fingerprint)
    }
    pub fn build(&self, service: &str, cancel: &AtomicBool) -> io::Result<Bundle> {
        self.verify()?;
        let graph = graph::Graph::capture(&self.root, service)?;
        let stage = crate::frontend::Stage::new()?;
        graph.stage(&stage.path)?;
        let nonce = crate::script_tests::terminal_registration_token()?;
        let (entry, ready_path) = ready_entry(service, &nonce)?;
        let generated = BTreeMap::from([
            ("entry.mjs", entry),
            ("package.json", "{\"type\":\"module\"}".into()),
            (
                "tsconfig.json",
                "{\"compilerOptions\":{\"useDefineForClassFields\":true}}".into(),
            ),
        ]);
        for (name, body) in &generated {
            fs::write(stage.path.join(name), body)?;
        }
        let executable = stage.path.join(if cfg!(windows) {
            "esbuild.exe"
        } else {
            "esbuild"
        });
        let compiler = crate::home_web_serve::read_verified_file(&self.native.esbuild, 64 << 20)?
            .ok_or_else(|| invalid("native Worker compiler missing"))?;
        if hash(&compiler) != self.native.esbuild_sha256 {
            return Err(invalid("native Worker compiler changed before staging"));
        }
        fs::write(&executable, &compiler)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&executable, fs::Permissions::from_mode(0o700))?;
        }
        let args = vec![
            "entry.mjs".into(),
            "--bundle".into(),
            "--platform=browser".into(),
            "--format=esm".into(),
            "--target=es2022".into(),
            "--tsconfig=tsconfig.json".into(),
            "--log-level=warning".into(),
            "--metafile=meta.json".into(),
            "--outfile=worker.js".into(),
            "--supported:inline-script=true".into(),
            format!("--banner:js={}", include_str!("network.js")),
        ];
        let result = crate::check_runner::test_child(
            &executable,
            &args,
            &stage.path,
            &BTreeMap::new(),
            &stage.path.join("compiler.log"),
            60_000,
            cancel,
        )?;
        if result.status != crate::check_runner::Status::Passed
            || result.code != Some(0)
            || !result.stderr.is_empty()
        {
            return Err(invalid(format!(
                "native Worker compiler failed: {}",
                String::from_utf8_lossy(&result.stderr)
                    .chars()
                    .take(4096)
                    .collect::<String>()
            )));
        }
        let metadata: Value =
            serde_json::from_slice(&fs::read(stage.path.join("meta.json"))?).map_err(invalid)?;
        let inputs = metadata["inputs"]
            .as_object()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid("native Worker compiler has no source graph"))?;
        let expected = graph
            .files
            .keys()
            .filter(|p| !p.ends_with(".toml"))
            .cloned()
            .chain(["entry.mjs".into()])
            .collect::<BTreeSet<_>>();
        let actual = inputs.keys().cloned().collect::<BTreeSet<_>>();
        if actual != expected {
            return Err(invalid(format!("native Worker compiler source graph differs from staged runtime closure: expected {expected:?}; actual {actual:?}")));
        }
        for (name, item) in inputs {
            let bytes = if name == "entry.mjs" {
                generated["entry.mjs"].as_bytes()
            } else {
                graph.files[name].as_slice()
            };
            if item["bytes"].as_u64() != Some(bytes.len() as u64)
                || item["imports"].as_array().is_none_or(|imports| {
                    imports
                        .iter()
                        .any(|i| i["external"].as_bool() == Some(true))
                })
            {
                return Err(invalid(
                    "native Worker compiler input size or external provider changed",
                ));
            }
            if fs::read(stage.path.join(name))? != bytes {
                return Err(invalid("staged Worker source changed during compilation"));
            }
        }
        if metadata["outputs"].as_object().is_none_or(|outputs| {
            outputs.len() != 1
                || outputs
                    .values()
                    .any(|o| o["imports"].as_array().is_none_or(|v| !v.is_empty()))
        }) {
            return Err(invalid(
                "native Worker output has unexpected modules or external imports",
            ));
        }
        for (name, body) in generated {
            if fs::read(stage.path.join(name))? != body.as_bytes() {
                return Err(invalid("native Worker generated compiler boundary changed"));
            }
        }
        let javascript =
            crate::home_web_serve::read_verified_file(&stage.path.join("worker.js"), 16 << 20)?
                .ok_or_else(|| invalid("native Worker output missing"))?;
        let javascript = String::from_utf8(javascript).map_err(invalid)?;
        if !javascript.starts_with(include_str!("network.js"))
            || javascript
                .to_ascii_lowercase()
                .contains(concat!("</scr", "ipt>"))
        {
            return Err(invalid(
                "native Worker banner or inline output boundary changed",
            ));
        }
        graph.verify()?;
        self.verify()?;
        if hash(fs::read(executable)?) != self.native.esbuild_sha256 {
            return Err(invalid("staged native compiler changed"));
        }
        Ok(Bundle {
            javascript,
            fingerprint: graph.fingerprint,
            receipts: graph.receipts,
            compiler_sha256: self.native.esbuild_sha256.clone(),
            ready_path,
            ready_nonce: nonce,
        })
    }
}
