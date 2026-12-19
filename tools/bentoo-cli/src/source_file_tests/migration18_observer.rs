// SPDX-License-Identifier: MIT
//! Source-pinned const-arrow helper initializers, never a generic script rewriter.
use super::*;
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, Spanned, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

#[derive(Clone, Copy)]
struct Profile {
    name: &'static str,
    pin: &'static str,
    helper: &'static str,
    params: &'static [&'static str],
    condition: usize,
    failures: &'static str,
    terminal: bool,
    /// The rig registers one reviewed resolve hook before its helper is
    /// initialized; that registration, and nothing else, may lead.
    hook_leads: bool,
}
impl Profile {
    fn for_name(name: &str) -> Option<Self> {
        Some(match name {
            "doc-layout" => Self {
                name: "doc-layout",
                pin: "751919338773d2255cf8fa26f90885eed95412fcbaaa6b1bae6c21f2501f2803",
                helper: "ok",
                params: &["cond", "name", "detail"],
                condition: 0,
                failures: "FAILS.length",
                terminal: true,
                hook_leads: false,
            },
            "anim-elements" => Self {
                name: "anim-elements",
                pin: "70f6da9ab473777917f428cab5643e0665377c0a9e0560fafb4ea82e8a697f6d",
                helper: "check",
                params: &["name", "cond"],
                condition: 1,
                failures: "FAILS.length",
                terminal: true,
                hook_leads: false,
            },
            "tokenize" => Self {
                name: "tokenize",
                pin: "d6b128885369830767435ec8aaa281ced8ca2c1b74a192ec6c370fccf01ca3fd",
                helper: "check",
                params: &["name", "cond"],
                condition: 1,
                failures: "FAILS.length",
                terminal: true,
                hook_leads: false,
            },
            "anim-inline" => Self {
                name: "anim-inline",
                pin: "fe49df844f5a91a41f7f5475c39290740d0226e6477d6b8cd8767794379b395f",
                helper: "check",
                params: &["name", "cond"],
                condition: 1,
                failures: "FAILS.length",
                terminal: true,
                hook_leads: false,
            },
            "codediff" => Self {
                name: "codediff",
                pin: "48e909368b7521d02019d261e3eef2fcd99d4181aa0153d3239d932652999b25",
                helper: "check",
                params: &["name", "cond"],
                condition: 1,
                failures: "FAILS.length",
                terminal: true,
                hook_leads: false,
            },
            "locale-resolve" => Self {
                name: "locale-resolve",
                pin: "99f2aaab4b932b5989cf06a3e8b480af926b16005e0daf758caefc21ed898c0b",
                helper: "ok",
                params: &["cond", "msg"],
                condition: 0,
                failures: "failed",
                terminal: false,
                hook_leads: false,
            },
            // Migration 59: the starter deck rig keeps a `failures` counter and
            // no `checks` binding. It registers the TypeScript resolve hook
            // before its helper is initialized.
            "slides-starterdeck" => Self {
                name: "slides-starterdeck",
                pin: "e587836db2f12bdc167b7b9ba4c9c76f20cbbbf91475b86dee97b200b37d67a2",
                helper: "ok",
                params: &["c", "msg"],
                condition: 0,
                failures: "failures",
                terminal: false,
                hook_leads: true,
            },
            _ => return None,
        })
    }
}
struct Audit {
    profile: Profile,
    bindings: usize,
    declarations: usize,
    references: usize,
    calls: usize,
    initializer: Option<(usize, usize)>,
    base: u32,
    bad: bool,
}
impl Visit for Audit {
    fn visit_binding_ident(&mut self, node: &BindingIdent) {
        if node.id.sym.as_ref() == self.profile.helper {
            self.bindings += 1;
        } else {
            node.visit_children_with(self);
        }
    }
    fn visit_ident(&mut self, node: &Ident) {
        self.references += usize::from(node.sym.as_ref() == self.profile.helper);
    }
    fn visit_var_decl(&mut self, node: &VarDecl) {
        for declaration in &node.decls {
            if !matches!(&declaration.name,Pat::Ident(id) if id.id.sym.as_ref()==self.profile.helper)
            {
                continue;
            }
            self.declarations += 1;
            if node.kind != VarDeclKind::Const || node.decls.len() != 1 {
                self.bad = true;
            }
            let Some(initializer) = &declaration.init else {
                self.bad = true;
                continue;
            };
            let Expr::Arrow(arrow) = &**initializer else {
                self.bad = true;
                continue;
            };
            if arrow.is_async
                || arrow.params.len() != self.profile.params.len()
                || !matches!(&*arrow.body, BlockStmtOrExpr::BlockStmt(_))
            {
                self.bad = true;
            }
            for (parameter, name) in arrow.params.iter().zip(self.profile.params) {
                if !matches!(parameter,Pat::Ident(id) if id.id.sym.as_ref()==*name) {
                    self.bad = true;
                }
            }
            let span = initializer.span();
            self.initializer = Some((
                (span.lo.0 - self.base) as usize,
                (span.hi.0 - self.base) as usize,
            ));
        }
        node.visit_children_with(self);
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if matches!(&node.callee,Callee::Expr(expr) if matches!(&**expr,Expr::Ident(i) if i.sym.as_ref()==self.profile.helper))
        {
            self.calls += 1;
            self.bad |= node.type_args.is_some()
                || node.args.iter().any(|arg| arg.spread.is_some())
                || !(2..=self.profile.params.len()).contains(&node.args.len());
        }
        node.visit_children_with(self);
    }
}
fn structural_audit(source: &str, profile: Profile) -> io::Result<(usize, usize, usize)> {
    if source.len() > 64 * 1024 {
        return Err(invalid("source helper byte budget"));
    }
    GLOBALS.set(&Globals::new(), || {
        let map: Lrc<SourceMap> = Default::default();
        let file = map.new_source_file(
            FileName::Custom("const-source-helper.ts".into()).into(),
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
            .map_err(|error| invalid(format!("source helper syntax: {error:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("source helper recoverable parse error"));
        }
        let mut audit = Audit {
            profile,
            bindings: 0,
            declarations: 0,
            references: 0,
            calls: 0,
            initializer: None,
            base: file.start_pos.0,
            bad: false,
        };
        module.visit_with(&mut audit);
        let Some((start, end)) = audit.initializer else {
            return Err(invalid("source helper initializer missing"));
        };
        if audit.bad
            || audit.bindings != 1
            || audit.declarations != 1
            || audit.references != audit.calls
            || audit.calls < 2
            || start >= end
            || end > source.len()
            || !source.is_char_boundary(start)
            || !source.is_char_boundary(end)
        {
            return Err(invalid(
                "unreviewed helper binding/initializer/direct-call shape",
            ));
        }
        Ok((start, end, audit.calls))
    })
}
fn token(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
/// Registry-visible membership probe for the migration tests; the contract
/// itself still captures per rig through `Contract::capture`.
#[cfg(test)]
pub(super) fn observed_profile(name: &str) -> bool {
    Profile::for_name(name).is_some()
}
pub(super) struct Contract {
    profile: Profile,
    key: String,
    initializer: (usize, usize),
    call_sites: usize,
    raw_source_sha256: String,
    initializer_sha256: String,
    pub(super) bootstrap: String,
}
impl Contract {
    pub(super) fn capture(rig: &Rig, source: &str, audit_key: &str) -> io::Result<Option<Self>> {
        let Some(profile) = Profile::for_name(rig.name) else {
            return Ok(None);
        };
        approval(source, profile.pin)?;
        if rig.pin != profile.pin || rig.terminal != profile.terminal {
            return Err(invalid("source helper profile/terminal drift"));
        }
        let (start, end, calls) = structural_audit(source, profile)?;
        let mut contract = Self::new(profile, audit_key)?;
        contract.initializer = (start, end);
        contract.call_sites = calls;
        contract.raw_source_sha256 = hash(source);
        contract.initializer_sha256 = hash(&source[start..end]);
        Ok(Some(contract))
    }
    fn new(profile: Profile, audit_key: &str) -> io::Result<Self> {
        if !token(audit_key) {
            return Err(invalid("source helper requires private audit key"));
        }
        let key = script_tests::terminal_registration_token()?;
        let bootstrap = include_str!("migration18_observer.js")
            .replace("__OBSERVER_KEY__", &json!(key).to_string())
            .replace("__AUDIT_KEY__", &json!(audit_key).to_string())
            .replace("__PROFILE__", &json!(profile.name).to_string())
            .replace("__HELPER__", &json!(profile.helper).to_string())
            .replace("__CONDITION_INDEX__", &profile.condition.to_string());
        Ok(Self {
            profile,
            key,
            initializer: (0, 0),
            call_sites: 0,
            raw_source_sha256: String::new(),
            initializer_sha256: String::new(),
            bootstrap,
        })
    }
    pub(super) fn entry(&self, source: &str, terminal: Option<&str>) -> io::Result<String> {
        approval(source, self.profile.pin)?;
        if hash(source) != self.raw_source_sha256 {
            return Err(invalid(
                "captured helper source bytes changed before transform",
            ));
        }
        if terminal.is_some() != self.profile.terminal
            || terminal.is_some_and(|value| !token(value))
        {
            return Err(invalid(
                "source helper terminal capture mode/token mismatch",
            ));
        }
        Ok(self.wrap(source, terminal))
    }
    fn wrap(&self, source: &str, terminal: Option<&str>) -> String {
        let (start, end) = self.initializer;
        // Only an outer call is inserted. The exact original arrow expression,
        // its full body, assertion arguments and call sites remain untouched.
        let wrapped = format!(
            "{}__bentooSourceConstHelperWrap({}, {}){}",
            &source[..start],
            json!(self.key),
            &source[start..end],
            &source[end..]
        );
        let body = wrapped
            .strip_prefix("#!")
            .and_then(|_| wrapped.split_once('\n').map(|(_, rest)| rest))
            .unwrap_or(&wrapped);
        let finish = format!(
            "__bentooSourceConstHelperFinish({}, {})",
            json!(self.key),
            self.profile.failures
        );
        if let Some(terminal) = terminal {
            format!(
                "__bentooSetTerminalCapture({},()=>{finish});\n{body}\n;__bentooTerminalFallthrough();\n",
                json!(terminal)
            )
        } else {
            format!("{body}\n;__bentooDone({finish});\n")
        }
    }
    pub(super) fn evidence(&self) -> Value {
        json!({"id":self.profile.name,"helper":self.profile.helper,"condition_index":self.profile.condition,"original_failures":self.profile.failures,"source_call_sites":self.call_sites,"initializer_sha256":self.initializer_sha256,"instrumentation":"only wraps the exact original arrow initializer; private call/bad counts must match original lexical failure counter"})
    }
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let frames = result["results"]
            .as_array()
            .filter(|frames| frames.len() == 1)
            .ok_or_else(|| invalid("source helper completion missing/repeated"))?;
        let frame = &frames[0];
        let count = frame["checks"]
            .as_u64()
            .filter(|count| *count > 0 && *count <= 10000)
            .ok_or_else(|| invalid("invalid observed source call count"))?;
        if frame["kind"] != "result" || frame["failures"] != 0 {
            return Err(invalid(
                "source helper did not pass its original failure counter",
            ));
        }
        let events = result["fileAudits"]
            .as_array()
            .filter(|events| events.len() >= 2)
            .ok_or_else(|| invalid("missing private source helper init/final evidence"))?;
        let mut initialized = false;
        let mut finalized = false;
        let mut reads = vec![];
        // One reviewed rig registers a resolve hook before its helper is
        // initialized (`slides-starterdeck` registers the TypeScript hook).
        // For it that one registration may lead; for every other rig nothing
        // may precede the helper. Whether the registration is present is the
        // hook contract's own audit, not this one's.
        let hooks = events
            .iter()
            .take_while(|event| {
                matches!(
                    event["op"].as_str(),
                    Some("ts-hook-registered" | "css-hook-registered")
                )
            })
            .count();
        if hooks > usize::from(self.profile.hook_leads) {
            return Err(invalid(
                "source helper is preceded by more than its reviewed hook registration",
            ));
        }
        for (at, event) in events.iter().enumerate() {
            if event["kind"] != "source-file-audit" || event["seq"].as_u64() != Some(at as u64 + 1)
            {
                return Err(invalid("source helper audit sequence/kind drift"));
            }
            if matches!(
                event["op"].as_str(),
                Some("source-helper-initialized" | "source-helper-finalized")
            ) {
                let object = event
                    .as_object()
                    .ok_or_else(|| invalid("source helper event not a record"))?;
                if object.len() != 7
                    || !object.keys().all(|key| {
                        matches!(
                            key.as_str(),
                            "kind" | "op" | "path" | "helper" | "count" | "failures" | "seq"
                        )
                    })
                    || event["path"] != self.profile.name
                    || event["helper"] != self.profile.helper
                    || event["failures"] != frame["failures"]
                {
                    return Err(invalid(
                        "unreviewed source helper event/fields/profile/counter",
                    ));
                }
                if event["op"] == "source-helper-initialized" {
                    if initialized || finalized || at != hooks || event["count"] != 0 {
                        return Err(invalid(
                            "source helper initializer must be unique and first after any hook registration",
                        ));
                    }
                    initialized = true;
                } else {
                    if !initialized
                        || finalized
                        || at != events.len() - 1
                        || event["count"].as_u64() != Some(count)
                    {
                        return Err(invalid(
                            "source helper finalizer must be unique, counted and last",
                        ));
                    }
                    finalized = true;
                }
            } else {
                let mut event = event.clone();
                event["seq"] = json!(reads.len() + 1);
                reads.push(event);
            }
        }
        if !initialized || !finalized {
            return Err(invalid("source helper lifecycle incomplete"));
        }
        let mut projected = result.clone();
        projected["fileAudits"] = Value::Array(reads);
        Ok(projected)
    }
}
#[cfg(test)]
#[path = "migration18_observer_tests.rs"]
mod tests;
