// SPDX-License-Identifier: MIT
//! An explicit finite CSS-only Node loader declaration. Native esbuild replaces
//! only these approved CSS imports with the original hook's empty module; raw
//! CSS bytes stay in the owned snapshot, fixed approvals and staged graph.
use super::*;
#[cfg(test)]
#[path = "migration12_css_tests.rs"]
mod tests;

pub(super) struct Contract {
    files: Vec<String>,
    inputs: Value,
    css: Value,
    modules: Vec<String>,
}
impl Contract {
    pub(super) fn capture(snapshot: &Snapshot, rig: &Rig) -> io::Result<Option<Self>> {
        if !registry::css_hooks(rig) {
            return Ok(None);
        }
        let files = rig
            .modules
            .iter()
            .map(|(name, _)| *name)
            .filter(|name| name.ends_with(".css"))
            .map(str::to_string)
            .collect::<Vec<_>>();
        let mut inputs = vec![];
        let mut css = vec![];
        for path in &files {
            let input = snapshot
                .files
                .get(path)
                .ok_or_else(|| invalid("missing approved original CSS bytes"))?;
            inputs.push(json!({"path":path,"sha256":input.sha256,"bytes":input.bytes}));
            css.push(json!({"url":snapshot.file_url(path)?}));
        }
        let modules = std::iter::once(entry_path(rig))
            .chain(
                rig.modules
                    .iter()
                    .filter(|(name, _)| !name.ends_with(".css"))
                    .map(|(name, _)| name.to_string()),
            )
            .map(|path| snapshot.file_url(&path))
            .collect::<io::Result<Vec<_>>>()?;
        Ok(Some(Self {
            files,
            inputs: json!(inputs),
            css: json!(css),
            modules,
        }))
    }
    pub(super) fn module(&self, key: &str, resolve_hook: bool) -> io::Result<String> {
        let config = if resolve_hook {
            json!({"key":key,"inputs":self.inputs,"css":self.css,"modules":self.modules,"resolve":true,"cssSpecifiers":["./pivot.css"]})
        } else {
            json!({"key":key,"inputs":self.inputs,"css":self.css,"modules":self.modules})
        };
        Ok(format!(
            "const spec={};\n{}",
            serde_json::to_string(&config).map_err(invalid)?,
            MODULE
        ))
    }
    pub(super) fn graph(&self, meta: &Value, stage: &Path) -> io::Result<()> {
        let actual = meta["inputs"]
            .as_object()
            .ok_or_else(|| invalid("CSS hook has no actual module graph"))?
            .keys()
            .filter(|name| name.ends_with(".css"))
            .map(|name| stage.join(name).canonicalize())
            .collect::<io::Result<BTreeSet<_>>>()?;
        let expected = self
            .files
            .iter()
            .map(|name| stage.join(name).canonicalize())
            .collect::<io::Result<BTreeSet<_>>>()?;
        if actual != expected {
            return Err(invalid(
                "actual CSS module graph differs from its complete approved CSS inputs",
            ));
        }
        Ok(())
    }
    pub(super) fn audit(&self, event: &Value, at: usize) -> io::Result<()> {
        if at != 0
            || event["seq"] != 1
            || event["kind"] != "source-file-audit"
            || event["path"] != "@css-hook"
            || event["inputs"] != self.inputs
            || event.as_object().is_none_or(|object| object.len() != 5)
        {
            return Err(invalid(
                "CSS-only hook registration evidence differs from the real approved graph",
            ));
        }
        Ok(())
    }
}

const MODULE: &str = r#"
const sink=globalThis.__bentooSourceFileAudit;
const ownKeys=Reflect.ownKeys,descriptors=Object.getOwnPropertyDescriptors,prototype=Object.getPrototypeOf,hasOwn=Object.hasOwn;
const ordinary=Object.prototype,freeze=Object.freeze,apply=Reflect.apply,toString=Function.prototype.toString,NativeProxy=Proxy;
const authored=[
  'load(url, context, next) {\n    if (url.endsWith(".css")) {\n      return { format: "module", source: "export {}", shortCircuit: true };\n    }\n    return next(url, context);\n  }',
  'load(url, context, next) {\n    if (url.endsWith(".css")) return { format: "module", source: "export {}", shortCircuit: true };\n    return next(url, context);\n  }',
  'load(url, context, next) {\n  return url.endsWith(".css") ? { format: "module", source: "export {}", shortCircuit: true } : next(url, context);\n}',
  'load(url, context, next) {\n      if (url.endsWith(".css")) return { format: "module", source: "export {}", shortCircuit: true };\n      return next(url, context);\n    }'
];
const authoredResolve='resolve(specifier, ctx, next) {\n  if (specifier.endsWith(".css")) return { url: "data:text/javascript,export default {}", shortCircuit: true };\n  return next(specifier, ctx);\n}';
const cssUrls=freeze(['file:///__bentoo_css_hook_control__.css',...spec.css.map(item=>item.url)]);
const moduleUrls=freeze(['file:///__bentoo_css_hook_control__.ts',...spec.modules]);
let registered=false;
const deny=()=>{sink(spec.key,{op:'denied'});throw Error('unapproved CSS-only module hook')};
if(typeof sink!=='function')throw Error('CSS hook has no authenticated source audit');
function fields(value,names){
  if(value===null||typeof value!=='object')return deny();
  const proto=prototype(value);if(proto!==ordinary&&proto!==null)return deny();
  const d=descriptors(value),keys=ownKeys(d);
  if(keys.length!==names.length)return deny();
  for(let i=0;i<names.length;i++){const name=names[i];if(!hasOwn(d,name)||!hasOwn(d[name],'value'))return deny();}
  return d;
}
export function registerHooks(hooks){
  try {
    if(arguments.length!==1||registered)return deny();
    if(spec.resolve===true){
      const d=fields(hooks,['resolve']),resolve=d.resolve.value;
      if(typeof resolve!=='function'||apply(toString,resolve,[])!==authoredResolve)return deny();
      const cssSpecifiers=freeze(['file:///__bentoo_css_hook_control__.css',...spec.cssSpecifiers]);
      const expected=freeze('data:text/javascript,export default {}');
      for(let i=0;i<cssSpecifiers.length;i++){
        const specifier=cssSpecifiers[i];
        const result=apply(resolve,hooks,[specifier,freeze({}),deny]);
        const r=fields(result,['url','shortCircuit']);
        if(r.url.value!==expected||r.shortCircuit.value!==true)return deny();
      }
      for(let i=0;i<moduleUrls.length;i++){
        const url=moduleUrls[i];
        const context=freeze({}),marker=freeze({});let delegates=0;
        const next=function(...args){if(args.length!==2||args[0]!==url||args[1]!==context||++delegates!==1)return deny();return marker};
        if(apply(resolve,hooks,[url,context,next])!==marker||delegates!==1)return deny();
      }
    }else{
      const d=fields(hooks,['load']),load=d.load.value;
      if(typeof load!=='function')return deny();
      const source=apply(toString,load,[]);if(source!==authored[0]&&source!==authored[1]&&source!==authored[2]&&source!==authored[3])return deny();
      for(let i=0;i<cssUrls.length;i++){
        const url=cssUrls[i];
        const result=apply(load,hooks,[url,freeze({}),deny]);
        const r=fields(result,['format','source','shortCircuit']);
        if(r.format.value!=='module'||r.source.value!=='export {}'||r.shortCircuit.value!==true)return deny();
      }
      for(let i=0;i<moduleUrls.length;i++){
        const url=moduleUrls[i];
        const context=freeze({}),marker=freeze({});let delegates=0;
        const next=function(...args){if(args.length!==2||args[0]!==url||args[1]!==context||++delegates!==1)return deny();return marker};
        if(apply(load,hooks,[url,context,next])!==marker||delegates!==1)return deny();
      }
    }
    registered=true;
    sink(spec.key,{op:'css-hook-registered',path:'@css-hook',inputs:spec.inputs});
    const control=freeze({deregister:deny});
    return new NativeProxy(control,{get(target,key){if(!hasOwn(target,key))return deny();return target[key]},set:deny,defineProperty:deny,deleteProperty:deny,setPrototypeOf:deny});
  }catch{ return deny(); }
}
"#;
