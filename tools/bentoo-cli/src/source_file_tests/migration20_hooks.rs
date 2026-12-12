// SPDX-License-Identifier: MIT
//! An explicit finite TypeScript resolve-hook declaration. The original hook
//! only maps extensionless relative specifiers to `.ts` and transforms
//! TypeScript through esbuild; the native bundler already does both for the
//! whole graph. Only the reviewed registration is acknowledged, never run.
use super::*;

pub(super) struct Contract {
    pub(super) sha256: String,
    pub(super) bytes: usize,
    pub(super) url: String,
}
pub(super) const HOOK: &str = "scripts/lib/ts-resolve-hooks.mjs";
/// Reviewed with the migration 20 admissions; LF-normalized original bytes.
pub(super) const PIN: &str = "2973cdc61a17526d6b696f0722b460f2b2c280af4a6419625161bc38068ad5e1";
impl Contract {
    pub(super) fn capture(snapshot: &Snapshot, rig: &Rig) -> io::Result<Option<Self>> {
        if !registry::ts_hooks(rig) {
            return Ok(None);
        }
        if hash(snapshot.text(HOOK)?.replace("\r\n", "\n")) != PIN {
            return Err(invalid(
                "approved TypeScript resolve hook source changed; review its complete body before updating the pin",
            ));
        }
        let input = &snapshot.files[HOOK];
        Ok(Some(Self {
            sha256: input.sha256.clone(),
            bytes: input.bytes,
            url: snapshot.file_url(HOOK)?,
        }))
    }
    pub(super) fn module(&self, key: &str) -> io::Result<String> {
        let config = json!({"key":key,"hook":self.url,"sha256":self.sha256,"bytes":self.bytes});
        Ok(format!(
            "const spec={};\n{}",
            serde_json::to_string(&config).map_err(invalid)?,
            MODULE
        ))
    }
    pub(super) fn audit(&self, event: &Value, at: usize) -> io::Result<()> {
        if at != 0
            || event["seq"] != 1
            || event["kind"] != "source-file-audit"
            || event["path"] != "@ts-hook"
            || event["sha256"] != self.sha256
            || event["bytes"] != self.bytes
            || event.as_object().is_none_or(|object| object.len() != 6)
        {
            return Err(invalid(
                "TypeScript resolve-hook registration evidence differs from the reviewed hook",
            ));
        }
        Ok(())
    }
}

const MODULE: &str = r#"
const sink=globalThis.__bentooSourceFileAudit;
const deny=()=>{sink(spec.key,{op:'denied'});throw Error('unapproved TypeScript resolve-hook registration')};
if(typeof sink!=='function')throw Error('TypeScript hook has no authenticated source audit');
let registered=false;
export function register(specifier,parentURL){
  try {
    // Exactly the reviewed relative registration from the reviewed entry.
    if(arguments.length!==2||registered)return deny();
    if(typeof specifier!=='string'||specifier!=='./lib/ts-resolve-hooks.mjs')return deny();
    let resolved;
    try{resolved=new URL(specifier,parentURL).href}catch{return deny()}
    if(resolved!==spec.hook)return deny();
    registered=true;
    sink(spec.key,{op:'ts-hook-registered',path:'@ts-hook',sha256:spec.sha256,bytes:spec.bytes});
    return undefined;
  }catch{ return deny(); }
}
"#;
