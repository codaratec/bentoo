// SPDX-License-Identifier: MIT
//! Three complete relay rigs over the original exported check function/tally.
//! No added imports, changed import order, replaced host APIs or relay mocks.
use super::*;
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

pub(super) const HARNESS: &str = "scripts/lib/relay-harness.ts";
pub(super) const HARNESS_PIN: &str =
    "b384a7d5620727b495fc69daffeb91df6af6ed967787185547b8388e227e69ad";
pub(super) const WORKER: &str = "server/sync-worker/src/worker.js";
pub(super) const WORKER_PIN: &str =
    "a85c04dce7ce4988e18d536ef04c98feda83fa89eff29cbdf19d01d293fb24d3";
#[derive(Clone, Copy)]
struct Profile {
    name: &'static str,
    pin: &'static str,
    final_name: &'static str,
    call_sites: usize,
    dynamic: bool,
}
impl Profile {
    fn for_name(name: &str) -> Option<Self> {
        Some(match name {
            "relay-auth" => Self {
                name: "relay-auth",
                pin: "53d21589a2d8ad36d58cfc5819aeb2785f72edc5fed06c22f47c94dec062367d",
                final_name: "test-relay-auth",
                call_sites: 49,
                dynamic: false,
            },
            "relay-broadcast" => Self {
                name: "relay-broadcast",
                pin: "e77bd0aa06bba5398744c4713b111215cd6a3c134ba19369fc24679203b07c57",
                final_name: "test-relay-broadcast",
                call_sites: 91,
                dynamic: false,
            },
            "relay-blob-errors" => Self {
                name: "relay-blob-errors",
                pin: "b48bce627f9c6149b1543fa8a9c0f5a40477aa4f9e65c9a836af2eaa5e3a7280",
                final_name: "relay blob errors",
                call_sites: 9,
                dynamic: true,
            },
            _ => return None,
        })
    }
}
pub(super) fn is_relay(rig: &Rig) -> bool {
    Profile::for_name(rig.name).is_some()
}
fn parsed<T>(source: &str, run: impl FnOnce(&Module) -> io::Result<T>) -> io::Result<T> {
    GLOBALS.set(&Globals::new(), || {
        let map: Lrc<SourceMap> = Default::default();
        let file = map.new_source_file(
            FileName::Custom("relay-source-contract.ts".into()).into(),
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
            .map_err(|e| invalid(format!("relay source syntax: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("relay source recoverable parse error"));
        }
        run(&module)
    })
}
struct EntryAudit {
    profile: Profile,
    imports: usize,
    dynamic_harness: usize,
    dynamic_worker: usize,
    bindings: usize,
    ok_refs: usize,
    finish_refs: usize,
    process_refs: usize,
    calls: usize,
    finishes: usize,
    bad: bool,
}
impl Visit for EntryAudit {
    fn visit_import_decl(&mut self, node: &ImportDecl) {
        if node.src.value.to_string_lossy() == "./lib/relay-harness.ts" {
            for name in ["ok", "finish"] {
                let matches = node.specifiers.iter().filter(|s| {
                    matches!(s,ImportSpecifier::Named(n) if n.local.sym.as_ref()==name && n.imported.is_none() && !n.is_type_only)
                }).count();
                self.bad |= matches != 1;
            }
            self.imports += 1;
        } else {
            self.bad = true;
        }
        // Import bindings are declarations, not executable helper references.
    }
    fn visit_binding_ident(&mut self, node: &BindingIdent) {
        self.bindings += usize::from(matches!(node.id.sym.as_ref(), "ok" | "finish"));
    }
    fn visit_ident(&mut self, node: &Ident) {
        self.ok_refs += usize::from(node.sym == "ok");
        self.finish_refs += usize::from(node.sym == "finish");
        self.process_refs += usize::from(node.sym == "process");
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if matches!(node.callee, Callee::Import(_)) {
            if let Some(arg) = node.args.first().filter(|_| node.args.len() == 1) {
                if arg.spread.is_none() {
                    if let Expr::Lit(Lit::Str(s)) = &*arg.expr {
                        match s.value.to_string_lossy().as_ref() {
                            "./lib/relay-harness.ts" => self.dynamic_harness += 1,
                            "../server/sync-worker/src/worker.js" => self.dynamic_worker += 1,
                            _ => self.bad = true,
                        }
                    } else {
                        self.bad = true;
                    }
                } else {
                    self.bad = true;
                }
            } else {
                self.bad = true;
            }
        }
        if let Callee::Expr(callee) = &node.callee {
            if let Expr::Ident(id) = &**callee {
                if id.sym == "ok" {
                    self.calls += 1;
                    self.bad |= node.args.len() != 2
                        || node.type_args.is_some()
                        || node.args.iter().any(|arg| arg.spread.is_some());
                } else if id.sym == "finish" {
                    self.finishes += 1;
                    self.bad |= node.args.len() != 1
                        || node.type_args.is_some()
                        || !matches!(node.args.first(),Some(arg) if arg.spread.is_none() && matches!(&*arg.expr,Expr::Lit(Lit::Str(s)) if s.value.to_string_lossy()==self.profile.final_name));
                }
            }
        }
        node.visit_children_with(self);
    }
}
fn entry_audit(source: &str, profile: Profile) -> io::Result<()> {
    parsed(source, |module| {
        let mut audit = EntryAudit {
            profile,
            imports: 0,
            dynamic_harness: 0,
            dynamic_worker: 0,
            bindings: 0,
            ok_refs: 0,
            finish_refs: 0,
            process_refs: 0,
            calls: 0,
            finishes: 0,
            bad: false,
        };
        module.visit_with(&mut audit);
        let final_call = matches!(module.body.last(),Some(ModuleItem::Stmt(Stmt::Expr(s))) if matches!(&*s.expr,Expr::Call(c) if matches!(&c.callee,Callee::Expr(e) if matches!(&**e,Expr::Ident(i) if i.sym=="finish"))));
        if audit.bad
            || audit.imports != usize::from(!profile.dynamic)
            || audit.dynamic_harness != usize::from(profile.dynamic)
            || audit.dynamic_worker != usize::from(profile.dynamic)
            || audit.bindings != if profile.dynamic { 2 } else { 0 }
            || audit.ok_refs != audit.calls
            || audit.finish_refs != 1
            || audit.process_refs != 0
            || audit.calls != profile.call_sites
            || audit.finishes != 1
            || !final_call
        {
            return Err(invalid(
                "unreviewed relay helper import/binding/direct-call/final finish shape",
            ));
        }
        Ok(())
    })
}
#[derive(Default)]
struct ExitAudit {
    references: usize,
    calls: usize,
}
impl Visit for ExitAudit {
    fn visit_ident(&mut self, node: &Ident) {
        self.references += usize::from(node.sym == "process");
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if matches!(&node.callee,Callee::Expr(e) if matches!(&**e,Expr::Member(m) if matches!(&*m.obj,Expr::Ident(i) if i.sym=="process") && matches!(&m.prop,MemberProp::Ident(i) if i.sym=="exit")))
        {
            self.calls += usize::from(
                node.args.len() == 1
                    && node.args[0].spread.is_none()
                    && matches!(&*node.args[0].expr,Expr::Cond(c) if matches!(&*c.test,Expr::Member(m) if matches!(&*m.obj,Expr::Ident(i) if i.sym=="tally") && matches!(&m.prop,MemberProp::Ident(i) if i.sym=="failures")) && matches!(&*c.cons,Expr::Lit(Lit::Num(n)) if n.value==1.0) && matches!(&*c.alt,Expr::Lit(Lit::Num(n)) if n.value==0.0)),
            );
        }
        node.visit_children_with(self);
    }
}
fn harness_audit(source: &str) -> io::Result<()> {
    parsed(source, |module| {
        let mut ok = 0;
        let mut finish = 0;
        let mut tally = 0;
        for item in &module.body {
            if let ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) = item {
                match &export.decl {
                    Decl::Fn(f) if f.ident.sym == "ok" => {
                        ok += 1;
                        if f.function.is_async
                            || f.function.is_generator
                            || f.function.params.len() != 2
                            || !matches!(&f.function.params[0].pat,Pat::Ident(i) if i.id.sym=="cond")
                            || !matches!(&f.function.params[1].pat,Pat::Ident(i) if i.id.sym=="msg")
                        {
                            return Err(invalid("relay original ok signature drift"));
                        }
                    }
                    Decl::Fn(f) if f.ident.sym == "finish" => {
                        finish += 1;
                        if f.function.is_async
                            || f.function.is_generator
                            || f.function.params.len() != 1
                        {
                            return Err(invalid("relay original finish signature drift"));
                        }
                    }
                    Decl::Var(v) => {
                        tally += v
                            .decls
                            .iter()
                            .filter(|d| matches!(&d.name,Pat::Ident(i) if i.id.sym=="tally"))
                            .count();
                    }
                    _ => {}
                }
            }
        }
        let mut exits = ExitAudit::default();
        module.visit_with(&mut exits);
        if (ok, finish, tally, exits.references, exits.calls) != (1, 1, 1, 1, 1) {
            return Err(invalid(
                "relay exported helper/tally/unique original exit drift",
            ));
        }
        Ok(())
    })
}
fn token(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub(super) struct Contract {
    profile: Profile,
    key: String,
    raw_source: String,
    raw_harness: String,
    pub(super) bootstrap: String,
}
impl Contract {
    pub(super) fn capture(
        rig: &Rig,
        snapshot: &Snapshot,
        audit_key: &str,
    ) -> io::Result<Option<Self>> {
        let Some(profile) = Profile::for_name(rig.name) else {
            return Ok(None);
        };
        if rig.pin != profile.pin
            || !rig.terminal
            || !rig.reads.is_empty()
            || rig.modules != [(WORKER, WORKER_PIN), (HARNESS, HARNESS_PIN)]
        {
            return Err(invalid("relay whole-source profile/graph/terminal drift"));
        }
        let source = snapshot.text(&entry_path(rig))?;
        let harness = snapshot.text(HARNESS)?;
        approval(source, profile.pin)?;
        approval(harness, HARNESS_PIN)?;
        approval(snapshot.text(WORKER)?, WORKER_PIN)?;
        entry_audit(source, profile)?;
        harness_audit(harness)?;
        let mut contract = Self::new(profile, audit_key)?;
        contract.raw_source = hash(source);
        contract.raw_harness = hash(harness);
        Ok(Some(contract))
    }
    fn new(profile: Profile, audit_key: &str) -> io::Result<Self> {
        if !token(audit_key) {
            return Err(invalid("relay observer requires private audit key"));
        }
        let key = script_tests::terminal_registration_token()?;
        let bootstrap = include_str!("migration19_relay.js")
            .replace("__OBSERVER_KEY__", &json!(key).to_string())
            .replace("__AUDIT_KEY__", &json!(audit_key).to_string())
            .replace("__PROFILE__", &json!(profile.name).to_string());
        Ok(Self {
            profile,
            key,
            raw_source: String::new(),
            raw_harness: String::new(),
            bootstrap,
        })
    }
    pub(super) fn module(&self, path: &str, source: &str) -> io::Result<String> {
        if path != HARNESS {
            return Ok(source.to_string());
        }
        approval(source, HARNESS_PIN)?;
        if hash(source) != self.raw_harness {
            return Err(invalid("captured relay harness bytes changed"));
        }
        // Appending reassignment preserves the complete original function body,
        // every original import and its evaluation order. ESM imports retain the
        // same live exported binding; no synthetic import runs ahead of it.
        Ok(format!(
            "{source}\n;ok = __bentooRelayObserve({}, ok, () => tally);\n",
            json!(self.key)
        ))
    }
    pub(super) fn entry(&self, source: &str, terminal: Option<&str>) -> io::Result<String> {
        approval(source, self.profile.pin)?;
        if hash(source) != self.raw_source {
            return Err(invalid("captured relay entry bytes changed"));
        }
        let terminal = terminal
            .filter(|value| token(value))
            .ok_or_else(|| invalid("relay observer requires original exit capture"))?;
        let body = source
            .strip_prefix("#!")
            .and_then(|_| source.split_once('\n').map(|(_, r)| r))
            .unwrap_or(source);
        Ok(format!(
            "__bentooSetTerminalCapture({},()=>__bentooRelayFinalize({}));\n{body}\n;__bentooTerminalFallthrough();\n",
            json!(terminal),
            json!(self.key)
        ))
    }
    pub(super) fn evidence(&self) -> Value {
        json!({"id":self.profile.name,"helper":"exported ok/tally","source_call_sites":self.profile.call_sites,"harness":HARNESS,"harness_approval_sha256":HARNESS_PIN,"worker_approval_sha256":WORKER_PIN,"instrumentation":"appends one wrapper assignment after the unchanged original harness; no imports moved or added; private actual call/bad counts equal the original tally"})
    }
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let frames = result["results"]
            .as_array()
            .filter(|f| f.len() == 1)
            .ok_or_else(|| invalid("relay completion missing/repeated"))?;
        let frame = &frames[0];
        let count = frame["checks"]
            .as_u64()
            .filter(|n| *n > 0 && *n <= 10000)
            .ok_or_else(|| invalid("relay observed count invalid"))?;
        if frame["kind"] != "result" || frame["failures"] != 0 {
            return Err(invalid("relay original checks failed"));
        }
        let events = result["fileAudits"]
            .as_array()
            .filter(|e| e.len() >= 2)
            .ok_or_else(|| invalid("relay private lifecycle missing"))?;
        let mut initialized = false;
        let mut finalized = false;
        let mut remaining = vec![];
        for (at, event) in events.iter().enumerate() {
            if event["kind"] != "source-file-audit" || event["seq"].as_u64() != Some(at as u64 + 1)
            {
                return Err(invalid("relay audit sequence/kind drift"));
            }
            if matches!(
                event["op"].as_str(),
                Some("relay-helper-initialized" | "relay-helper-finalized")
            ) {
                let obj = event
                    .as_object()
                    .ok_or_else(|| invalid("relay observer event is not a record"))?;
                if obj.len() != 7
                    || !obj.keys().all(|k| {
                        matches!(
                            k.as_str(),
                            "kind" | "op" | "path" | "helper" | "count" | "failures" | "seq"
                        )
                    })
                    || event["path"] != self.profile.name
                    || event["helper"] != "ok/tally"
                    || event["failures"] != frame["failures"]
                {
                    return Err(invalid(
                        "relay observer fields/profile/original counter drift",
                    ));
                }
                if event["op"] == "relay-helper-initialized" {
                    if initialized || finalized || at != 0 || event["count"] != 0 {
                        return Err(invalid("relay initializer must be unique and first"));
                    }
                    initialized = true;
                } else {
                    if !initialized
                        || finalized
                        || at != events.len() - 1
                        || event["count"].as_u64() != Some(count)
                    {
                        return Err(invalid("relay finalizer must be unique, counted and last"));
                    }
                    finalized = true;
                }
            } else {
                let mut event = event.clone();
                event["seq"] = json!(remaining.len() + 1);
                remaining.push(event);
            }
        }
        if !initialized || !finalized {
            return Err(invalid("relay observer lifecycle incomplete"));
        }
        let mut projected = result.clone();
        projected["fileAudits"] = Value::Array(remaining);
        Ok(projected)
    }
}
#[cfg(test)]
#[path = "migration19_relay_tests.rs"]
mod tests;
