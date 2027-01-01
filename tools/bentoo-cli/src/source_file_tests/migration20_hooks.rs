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
    pub(super) max_registrations: usize,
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
            max_registrations: usize::from(registry::ts_hooks_double(rig)) + 1,
        }))
    }
    pub(super) fn module(&self, key: &str, fake_idb: bool) -> io::Result<String> {
        let config = json!({"key":key,"hook":self.url,"sha256":self.sha256,"bytes":self.bytes,"max":self.max_registrations});
        Ok(format!(
            "const spec={};\n{}{}",
            serde_json::to_string(&config).map_err(invalid)?,
            MODULE,
            if fake_idb { FAKE_IDB_MODULE } else { "" }
        ))
    }
    pub(super) fn audit(&self, event: &Value, at: usize) -> io::Result<()> {
        if at >= self.max_registrations
            || event["seq"] != at + 1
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
let registered=0;
export function register(specifier,parentURL){
  try {
    // Only the reviewed relative registration from the reviewed entry.
    if(arguments.length!==2||registered>=spec.max)return deny();
    if(typeof specifier!=='string'||specifier!=='./lib/ts-resolve-hooks.mjs')return deny();
    let resolved;
    try{resolved=new URL(specifier,parentURL).href}catch{return deny()}
    if(resolved!==spec.hook)return deny();
    registered++;
    sink(spec.key,{op:'ts-hook-registered',path:'@ts-hook',sha256:spec.sha256,bytes:spec.bytes});
    return undefined;
  }catch{ return deny(); }
}
"#;
/// Only sync-session asks for `fake-indexeddb` through a finite reviewed
/// `createRequire`/`pathToFileURL` pair; the returned URL is a blob module
/// exporting the worker's in-memory IndexedDB shape. No arbitrary path or
/// package name can be resolved, and no audit event is emitted.
/// The `createRequire`/`pathToFileURL` bridge alone, for a reviewed rig that
/// reaches `fake-indexeddb` without registering a TypeScript resolve hook.
pub(super) fn fake_idb_module() -> &'static str {
    FAKE_IDB_MODULE
}

const FAKE_IDB_MODULE: &str = r#"
const __bentooFakeIdbMarker='__bentoo_fake_indexeddb__';
export function createRequire(parent) {
  if (arguments.length !== 1) throw new Error('unapproved createRequire');
  const text = parent instanceof URL ? parent.href : parent;
  if (typeof text !== 'string' || !/(?:^|\/)(?:slides|type|spaces|dash)\/package\.json$/.test(text))
    throw new Error('unapproved createRequire parent');
  const require = function (name) {
    if (arguments.length !== 1 || name !== 'fake-indexeddb') throw new Error('unapproved require');
    return __bentooFakeIdbMarker;
  };
  require.resolve = function (name) {
    if (arguments.length !== 1 || name !== 'fake-indexeddb') throw new Error('unapproved require.resolve');
    return __bentooFakeIdbMarker;
  };
  return require;
}
"#;
