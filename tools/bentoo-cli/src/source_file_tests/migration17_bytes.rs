// SPDX-License-Identifier: MIT
//! Exact ArrayBuffer/base64 profiles, plus the served rig's Uint8Array window.
use super::*;
use base64::{engine::general_purpose, Engine as _};
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

const LIMIT: usize = 8 * 1024 * 1024;
#[derive(Clone, Copy)]
struct Profile {
    name: &'static str,
    entry_pin: &'static str,
    byte_source: &'static str,
    encoding: &'static str,
    terminal: bool,
    uint8_view: bool,
}
impl Profile {
    fn for_name(name: &str) -> Option<Self> {
        Some(match name {
            "webext-release" => Self {
                name: "release-signature-arraybuffer",
                entry_pin: "0bc6a3d18ee9778be072f1408e5dc5635ab68fedbe42b188e38f753354478196",
                byte_source: "scripts/lib/release-sign.ts",
                encoding: "base64",
                terminal: false,
                uint8_view: false,
            },
            "webext-serve" => Self {
                name: "served-signature-arraybuffer",
                entry_pin: "c92023ddb930ee492297e60129091db4d11f31ae5f4d8a314c3f8c353a19a119",
                byte_source: "scripts/test-webext-serve.ts",
                encoding: "base64",
                terminal: true,
                uint8_view: true,
            },
            "devices" => Self {
                name: "device-digest-arraybuffer",
                entry_pin: "71329caf98cc27461d718caa7ec65d47de5ef654489f49d5039adc068f3c4eb5",
                byte_source: "scripts/test-devices.ts",
                encoding: "base64url",
                terminal: true,
                uint8_view: false,
            },
            _ => return None,
        })
    }
}
struct Audit<'a> {
    encoding: &'a str,
    references: usize,
    calls: usize,
}
impl Visit for Audit<'_> {
    fn visit_ident(&mut self, node: &Ident) {
        self.references += usize::from(node.sym == "Buffer");
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if byte_call(node, self.encoding) {
            self.calls += 1;
        }
        node.visit_children_with(self);
    }
}
fn byte_call(node: &CallExpr, encoding: &str) -> bool {
    if node.args.len() != 1
        || node.args[0].spread.is_some()
        || node.type_args.is_some()
        || !matches!(&*node.args[0].expr,Expr::Lit(Lit::Str(s)) if s.value.to_string_lossy()==encoding)
    {
        return false;
    }
    let Callee::Expr(callee) = &node.callee else {
        return false;
    };
    let Expr::Member(member) = &**callee else {
        return false;
    };
    if !matches!(&member.prop,MemberProp::Ident(p) if p.sym=="toString") {
        return false;
    }
    let Expr::Call(from) = &*member.obj else {
        return false;
    };
    if from.args.len() != 1 || from.args[0].spread.is_some() || from.type_args.is_some() {
        return false;
    }
    let Callee::Expr(from) = &from.callee else {
        return false;
    };
    matches!(&**from,Expr::Member(m) if matches!(&*m.obj,Expr::Ident(i) if i.sym=="Buffer") && matches!(&m.prop,MemberProp::Ident(p) if p.sym=="from"))
}
fn audit_source(source: &str, encoding: &str) -> io::Result<usize> {
    GLOBALS.set(&Globals::new(), || {
        let map: Lrc<SourceMap> = Default::default();
        let file = map.new_source_file(
            FileName::Custom("closed-bytes.ts".into()).into(),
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
            .map_err(|e| invalid(format!("byte source syntax: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("byte source recoverable syntax error"));
        }
        let mut audit = Audit {
            encoding,
            references: 0,
            calls: 0,
        };
        module.visit_with(&mut audit);
        if audit.references != audit.calls {
            return Err(invalid("unreviewed Buffer reference/call shape"));
        }
        Ok(audit.calls)
    })
}
pub(super) struct Contract {
    profile: Profile,
    pub(super) bootstrap: String,
}
impl Contract {
    pub(super) fn capture(rig: &Rig, snapshot: &Snapshot, key: &str) -> io::Result<Option<Self>> {
        let Some(profile) = Profile::for_name(rig.name) else {
            return Ok(None);
        };
        if rig.pin != profile.entry_pin || rig.terminal != profile.terminal {
            return Err(invalid("byte profile entry/terminal drift"));
        }
        approval(snapshot.text(&entry_path(rig))?, profile.entry_pin)?;
        for path in
            std::iter::once(entry_path(rig)).chain(rig.modules.iter().map(|(p, _)| p.to_string()))
        {
            let calls = audit_source(snapshot.text(&path)?, profile.encoding)?;
            if calls != usize::from(path == profile.byte_source) {
                return Err(invalid(format!("byte profile source site drift: {path}")));
            }
        }
        Ok(Some(Self::new(profile, key)?))
    }
    fn new(profile: Profile, key: &str) -> io::Result<Self> {
        if key.len() != 64
            || !key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(invalid("byte profile requires private audit key"));
        }
        let bootstrap = include_str!("migration17_bytes.js")
            .replace(
                "__AUDIT_KEY__",
                &serde_json::to_string(key).map_err(invalid)?,
            )
            .replace(
                "__PROFILE__",
                &serde_json::to_string(profile.name).map_err(invalid)?,
            )
            .replace("__LIMIT__", &LIMIT.to_string())
            .replace(
                "__UINT8_VIEW__",
                if profile.uint8_view { "true" } else { "false" },
            );
        Ok(Self { profile, bootstrap })
    }
    pub(super) fn evidence(&self) -> Value {
        json!({"id":self.profile.name,"input":if self.profile.uint8_view {"ArrayBuffer or Uint8Array visible byte window"}else{"ArrayBuffer"},"uint8_view":self.profile.uint8_view,"storage":"copied","max_input_bytes":LIMIT,"encodings":["base64","base64url"],"audit":"actual input hex and output independently checked by Rust; existing total audit transport limits also apply"})
    }
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let events = result["fileAudits"]
            .as_array()
            .ok_or_else(|| invalid("byte profile missing authenticated events"))?;
        let mut reads = Vec::new();
        let mut encodings = 0;
        for (at, event) in events.iter().enumerate() {
            if event["kind"] != "source-file-audit" || event["seq"].as_u64() != Some(at as u64 + 1)
            {
                return Err(invalid("byte profile audit ordering/shape drift"));
            }
            if event["op"] == "byte-encoded" {
                self.validate_encoding(event)?;
                encodings += 1;
            } else {
                let mut read = event.clone();
                read["seq"] = json!(reads.len() + 1);
                reads.push(read);
            }
        }
        if encodings == 0 {
            return Err(invalid(
                "byte profile did not actually encode a signature/digest",
            ));
        }
        let mut projected = result.clone();
        projected["fileAudits"] = Value::Array(reads);
        Ok(projected)
    }
    fn validate_encoding(&self, event: &Value) -> io::Result<()> {
        let object = event
            .as_object()
            .ok_or_else(|| invalid("byte encoding event is not a record"))?;
        if object.len() != 8
            || !object.keys().all(|key| {
                matches!(
                    key.as_str(),
                    "kind" | "op" | "path" | "encoding" | "bytes" | "input_hex" | "output" | "seq"
                )
            })
            || event["path"] != self.profile.name
        {
            return Err(invalid("unreviewed byte encoding event/profile"));
        }
        let encoding = event["encoding"]
            .as_str()
            .filter(|s| matches!(*s, "base64" | "base64url"))
            .ok_or_else(|| invalid("byte encoding not admitted"))?;
        let length = event["bytes"]
            .as_u64()
            .filter(|n| *n <= LIMIT as u64)
            .ok_or_else(|| invalid("byte input length not admitted"))?
            as usize;
        let hex = event["input_hex"]
            .as_str()
            .filter(|s| {
                s.len() == length * 2
                    && s.bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            })
            .ok_or_else(|| invalid("byte input hex/length mismatch"))?;
        let bytes = (0..length)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(invalid))
            .collect::<io::Result<Vec<_>>>()?;
        let expected = if encoding == "base64" {
            general_purpose::STANDARD.encode(bytes)
        } else {
            general_purpose::URL_SAFE_NO_PAD.encode(bytes)
        };
        if event["output"] != expected {
            return Err(invalid(
                "byte encoding differs from independent Rust implementation",
            ));
        }
        Ok(())
    }
}
#[cfg(test)]
#[path = "migration17_byte_tests.rs"]
mod tests;
