// SPDX-License-Identifier: MIT
//! Two whole-source-pinned assertion profiles; no generic custom-script API.
use super::*;
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Profile {
    Brand,
    Runtime,
}
impl Profile {
    fn for_name(name: &str) -> Option<Self> {
        match name {
            "bentoo-brand" => Some(Self::Brand),
            "rust-runtime" => Some(Self::Runtime),
            _ => None,
        }
    }
    fn pin(self) -> &'static str {
        match self {
            Self::Brand => "e1b226b5b0cdb91ad0618861fa34fb7de0fced6059a9521f0d9f7b01c19ae18e",
            Self::Runtime => "4ed74e707af6aad13c78748f110a3e15be9155cc3d5b9a7a813e16049800decb",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Brand => "strict-source-brand",
            Self::Runtime => "strict-source-runtime-disposed",
        }
    }
    fn alias(self) -> &'static str {
        match self {
            Self::Brand => "capabilities/assert-strict.ts",
            Self::Runtime => "capabilities/assert-runtime.mjs",
        }
    }
}
struct Audit {
    profile: Profile,
    imports: usize,
    refs: usize,
    calls: usize,
    throws: usize,
    bad: bool,
}
impl Visit for Audit {
    fn visit_import_decl(&mut self, node: &ImportDecl) {
        let source = node.src.value.to_string_lossy();
        if source == "node:assert/strict" {
            self.imports += 1;
            self.bad |= node.specifiers.len() != 1
                || !matches!(node.specifiers.first(),Some(ImportSpecifier::Default(d)) if d.local.sym=="assert");
        } else if source.starts_with("node:") {
            self.bad |= self.profile != Profile::Runtime
                || source != "node:fs"
                || node.specifiers.len() != 1
                || !matches!(node.specifiers.first(),Some(ImportSpecifier::Named(n)) if n.local.sym=="readFileSync"&&n.imported.is_none());
        }
        // The approved import binding is not an executable assertion read.
    }
    fn visit_ident(&mut self, node: &Ident) {
        if node.sym == "assert" {
            self.refs += 1;
        }
    }
    fn visit_binding_ident(&mut self, node: &BindingIdent) {
        if node.id.sym == "assert" {
            self.bad = true;
        }
        node.visit_children_with(self);
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        let method = match &node.callee {
            Callee::Expr(expr) => match &**expr {
                Expr::Ident(i) if i.sym == "assert" => Some("ok"),
                Expr::Member(m) if matches!(&*m.obj,Expr::Ident(i) if i.sym=="assert") => {
                    match &m.prop {
                        MemberProp::Ident(p) => Some(p.sym.as_ref()),
                        _ => None,
                    }
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(method) = method {
            self.calls += 1;
            self.bad |= node.args.iter().any(|a| a.spread.is_some()) || node.type_args.is_some();
            self.bad |= match method {
                "ok" => !(1..=2).contains(&node.args.len()),
                "equal" | "deepEqual" => !(2..=3).contains(&node.args.len()),
                "throws" => {
                    self.throws += 1;
                    self.profile != Profile::Runtime || !disposed_call(node)
                }
                _ => true,
            };
        }
        node.visit_children_with(self);
    }
}
fn disposed_call(call: &CallExpr) -> bool {
    if call.args.len() != 2 {
        return false;
    }
    let Expr::Arrow(arrow) = &*call.args[0].expr else {
        return false;
    };
    if !arrow.params.is_empty() || arrow.is_async {
        return false;
    }
    let BlockStmtOrExpr::Expr(expression) = &*arrow.body else {
        return false;
    };
    let Expr::Call(read) = &**expression else {
        return false;
    };
    if !read.args.is_empty() {
        return false;
    }
    let Callee::Expr(callee) = &read.callee else {
        return false;
    };
    if !matches!(&**callee,Expr::Member(m) if matches!(&*m.obj,Expr::Ident(i) if i.sym=="other")&&matches!(&m.prop,MemberProp::Ident(p) if p.sym=="read"))
    {
        return false;
    }
    matches!(&*call.args[1].expr,Expr::Lit(Lit::Regex(r)) if r.exp=="disposed"&&r.flags.is_empty())
}
fn structural_audit(source: &str, profile: Profile) -> io::Result<usize> {
    if source.len() > 64 * 1024 {
        return Err(invalid("assertion source byte budget"));
    }
    GLOBALS.set(&Globals::new(), || {
        let map: Lrc<SourceMap> = Default::default();
        let file = map.new_source_file(
            FileName::Custom("reviewed-source-assertions.ts".into()).into(),
            source.to_owned(),
        );
        let mut parser = Parser::new_from(Lexer::new(
            Syntax::Typescript(TsSyntax::default()),
            EsVersion::latest(),
            StringInput::from(&*file),
            None,
        ));
        let module = parser
            .parse_module()
            .map_err(|e| invalid(format!("assertion profile syntax: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("assertion profile recoverable syntax errors"));
        }
        let mut audit = Audit {
            profile,
            imports: 0,
            refs: 0,
            calls: 0,
            throws: 0,
            bad: false,
        };
        module.visit_with(&mut audit);
        if audit.bad
            || audit.imports != 1
            || audit.refs != audit.calls
            || audit.calls < 2
            || audit.throws != usize::from(profile == Profile::Runtime)
        {
            return Err(invalid("unreviewed assertion import/member/call shape"));
        }
        Ok(audit.calls)
    })
}
pub(super) struct Contract {
    profile: Profile,
    token: String,
    pub(super) bootstrap: String,
    pub(super) call_sites: usize,
}
impl Contract {
    pub(super) fn capture(rig: &Rig, source: &str, audit_key: &str) -> io::Result<Option<Self>> {
        let Some(profile) = Profile::for_name(rig.name) else {
            return Ok(None);
        };
        approval(source, profile.pin())?;
        if rig.pin != profile.pin() || rig.terminal {
            return Err(invalid("assertion profile source/terminal mismatch"));
        }
        let call_sites = structural_audit(source, profile)?;
        Ok(Some(Self::new(profile, call_sites, audit_key)?))
    }
    fn new(profile: Profile, call_sites: usize, audit_key: &str) -> io::Result<Self> {
        if audit_key.len() != 64
            || !audit_key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(invalid(
                "assertion completion requires a private SourceFS audit key",
            ));
        }
        let token = script_tests::terminal_registration_token()?;
        let encoded = serde_json::to_string(&token).map_err(invalid)?;
        let audit_key = serde_json::to_string(audit_key).map_err(invalid)?;
        let profile_name = serde_json::to_string(profile.name()).map_err(invalid)?;
        // This executes inside the existing private worker bootstrap, before
        // any subject import. The original assertion count is already private
        // there; expose only a keyed one-shot completion, never a mutable count.
        let bootstrap = format!(
            r#"
(()=>{{
  const key={encoded},auditKey={audit_key},profile={profile_name},sink=__bentooSourceFileAudit,done=__bentooDone,refuse=__bentooUnsupportedAssert,integer=Number.isSafeInteger;
  let completed=false;
  Object.defineProperty(globalThis,'__bentooCompleteSourceAssertions',{{value:(token)=>{{
    if(typeof token!=='string'||token!==key||completed||!integer(__bentooNodeAssertions)||__bentooNodeAssertions<2)
      return refuse('source assertion completion requires its private one-shot key and real calls');
    completed=true;sink(auditKey,{{op:'assertions-finalized',path:profile,count:__bentooNodeAssertions}});done({{checks:__bentooNodeAssertions,failures:0}});
  }},writable:false,configurable:false}});
}})();
"#
        );
        Ok(Self {
            profile,
            token,
            bootstrap,
            call_sites,
        })
    }
    pub(super) fn entry(&self, source: &str) -> io::Result<String> {
        approval(source, self.profile.pin())?;
        Ok(self.wrap(source))
    }
    fn wrap(&self, source: &str) -> String {
        let body = source
            .strip_prefix("#!")
            .and_then(|_| source.split_once('\n').map(|(_, rest)| rest))
            .unwrap_or(source);
        format!(
            "{body}\n;__bentooCompleteSourceAssertions({});\n",
            json!(self.token)
        )
    }
    pub(super) fn prepare(
        &self,
        stage: &Path,
        allowed: &mut BTreeMap<PathBuf, String>,
    ) -> io::Result<()> {
        write(
            stage,
            "capabilities/assert.ts",
            include_str!("../script_tests/assert.ts"),
            allowed,
        )?;
        write(
            stage,
            "capabilities/assert-strict.ts",
            include_str!("../script_tests/assert-strict.ts"),
            allowed,
        )?;
        if self.profile == Profile::Runtime {
            write(
                stage,
                "capabilities/assert-runtime.mjs",
                include_str!("migration16_throws.mjs"),
                allowed,
            )?;
        }
        Ok(())
    }
    pub(super) fn alias(&self) -> &'static str {
        self.profile.alias()
    }
    pub(super) fn name(&self) -> &'static str {
        self.profile.name()
    }
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let frames = result["results"]
            .as_array()
            .filter(|a| a.len() == 1)
            .ok_or_else(|| invalid("missing/duplicate source assertion completion"))?;
        let frame = &frames[0];
        if frame["kind"] != "result"
            || frame["failures"] != 0
            || frame["checks"].as_u64().is_none_or(|n| n < 2)
            || frame["checks"] != frame["nodeAssertions"]
        {
            return Err(invalid(
                "source assertion completion does not match real assertion calls",
            ));
        }
        let audits = result["fileAudits"]
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or_else(|| invalid("missing private assertion finalization"))?;
        let last = audits.last().unwrap();
        if last["kind"] != "source-file-audit"
            || last["op"] != "assertions-finalized"
            || last["path"] != self.name()
            || last["count"] != frame["nodeAssertions"]
            || last["seq"].as_u64() != Some(audits.len() as u64)
            || audits[..audits.len() - 1]
                .iter()
                .any(|a| a["op"] == "assertions-finalized")
        {
            return Err(invalid(
                "private assertion finalization must be unique, counted and last",
            ));
        }
        let object = last
            .as_object()
            .ok_or_else(|| invalid("assertion finalization is not a record"))?;
        if object.len() != 5
            || !object
                .keys()
                .all(|key| matches!(key.as_str(), "kind" | "op" | "path" | "count" | "seq"))
        {
            return Err(invalid("unreviewed assertion finalization field"));
        }
        let mut reads_only = result.clone();
        reads_only["fileAudits"] = Value::Array(audits[..audits.len() - 1].to_vec());
        Ok(reads_only)
    }
}
#[cfg(test)]
#[path = "migration16_assertion_tests.rs"]
mod tests;
