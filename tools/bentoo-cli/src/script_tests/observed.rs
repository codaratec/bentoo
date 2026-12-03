// SPDX-License-Identifier: MIT
//! Explicit instrumentation for three pinned rigs whose original hoisted `ok`
//! helper has a failure counter but no call counter. Assertion text is intact.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ObservedHelper {
    Ok,
}
pub(crate) struct ObservedEntry {
    pub(crate) source: String,
    pub(crate) trusted_bootstrap: String,
}
pub(crate) fn source_entry_observed(
    source: &str,
    terminal_token: &str,
    helper: ObservedHelper,
    audit_key: &str,
) -> io::Result<ObservedEntry> {
    let token_valid = |value: &str| {
        value.len() == 64
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    if !token_valid(terminal_token) || !token_valid(audit_key) {
        return Err(invalid(
            "observed helpers require fresh primitive registration and audit tokens",
        ));
    }
    let ObservedHelper::Ok = helper;
    let source = source
        .strip_prefix("#!")
        .and_then(|_| source.split_once('\n').map(|(_, rest)| rest))
        .unwrap_or(source);
    let suffix = terminal_registration_token()?;
    if source.contains(&suffix) {
        return Err(invalid("observed helper private binding collision"));
    }
    let count = format!("__bentooObservedCount_{suffix}");
    let original = format!("__bentooObservedOriginal_{suffix}");
    let apply = format!("__bentooObservedApply_{suffix}");
    let args = format!("__bentooObservedArgs_{suffix}");
    let token = serde_json::to_string(terminal_token).map_err(invalid)?;
    let audit_key = serde_json::to_string(audit_key).map_err(invalid)?;
    let trusted_bootstrap = format!(
        r#"
(() => {{
  const expected={token},auditKey={audit_key},apply=Reflect.apply,integer=Number.isSafeInteger;
  const sink=globalThis.__bentooSourceFileAudit,fail=globalThis.__bentooUnsupportedAssert;
  if(typeof sink!=='function')fail('observed helper has no authenticated audit sink');
  let state=0;
  const get=(key)=>{{
    if(typeof key!=='string'||key!==expected||state!==0)fail('observed helper apply registration refused');
    state=1;sink(auditKey,{{op:'helper-consumed',path:'@observed/ok',helper:'ok',count:0}});
    return apply;
  }};
  const finish=(key,count)=>{{
    if(typeof key!=='string'||key!==expected||state!==1||!integer(count)||count<1||count>10000)fail('observed helper final getter refused');
    state=2;sink(auditKey,{{op:'helper-finalized',path:'@observed/ok',helper:'ok',count}});
  }};
  Object.defineProperties(globalThis,{{
    __bentooObservedHelperApply:{{value:get,writable:false,configurable:false}},
    __bentooObservedHelperFinish:{{value:finish,writable:false,configurable:false}}
  }});
}})();
"#
    );
    // Read and replace the original lexical function exactly once. Reflect's
    // real intrinsic comes from the trusted bootstrap BEFORE static imports.
    // The wrapper forwards this, all arguments, return values and thrown values.
    let entry = format!("let {count}=0;const {original}=ok;const {apply}=__bentooObservedHelperApply({token});ok=function(...{args}){{{count}++;return {apply}({original},this,{args})}};\n__bentooSetTerminalCapture({token},()=>{{__bentooObservedHelperFinish({token},{count});return{{checks:{count},failures}}}});\n{source}\n;__bentooTerminalFallthrough();\n");
    Ok(ObservedEntry {
        source: entry,
        trusted_bootstrap,
    })
}

#[cfg(test)]
#[path = "observed_tests.rs"]
mod tests;
