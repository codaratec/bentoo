// SPDX-License-Identifier: MIT
//! Parse the actual worker's data, rather than executing mutable server code.
//! The request algorithm remains independently pinned; unsupported expressions
//! cannot quietly substitute a different worker for the one this host ports.
use super::*;
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, Spanned, GLOBALS};
use swc_ecma_ast::{
    Callee, Decl, EsVersion, Expr, Lit, MemberProp, ModuleDecl, ModuleItem, Pat, Prop, PropName,
    PropOrSpread, Stmt, VarDeclKind,
};
use swc_ecma_parser::{lexer::Lexer, EsSyntax, Parser, StringInput, Syntax};
pub(super) const HANDLER_PIN: &str =
    "ee19420cd2db5edba0ff6ff8acda9a4ada49504a53c05cb10360da1d32d0b81b";
#[derive(Clone, Debug)]
enum Data {
    Text(String),
    Array(Vec<Data>),
    Object(Vec<(String, Data)>),
}
impl Data {
    fn text(&self) -> io::Result<&str> {
        match self {
            Self::Text(s) => Ok(s),
            _ => Err(invalid("sign-in data requires a string")),
        }
    }
}
pub(super) struct Worker {
    pub files: BTreeMap<String, (String, String)>,
    headers: Vec<(String, String)>,
}
impl Worker {
    pub fn headers(&self, kind: &str) -> Headers {
        let mut entries = self.headers.clone();
        if let Some((_, v)) = entries.iter_mut().find(|(k, _)| k == "content-type") {
            *v = kind.into();
        } else {
            entries.push(("content-type".into(), kind.into()));
        }
        let mut out = Headers::new();
        for (k, v) in entries {
            let v = v.trim_matches([' ', '\t', '\r', '\n']);
            out.entry(k.to_ascii_lowercase())
                .and_modify(|old| {
                    old.push_str(", ");
                    old.push_str(v)
                })
                .or_insert(v.into());
        }
        out
    }
}
fn string(s: &swc_ecma_ast::Str) -> io::Result<String> {
    s.value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| invalid("sign-in data contains an unpaired surrogate"))
}
fn member<'a>(expr: &'a Expr, name: &str) -> Option<&'a Expr> {
    let Expr::Member(m) = expr else { return None };
    if matches!(&m.prop,MemberProp::Ident(i) if i.sym==*name) {
        Some(&m.obj)
    } else {
        None
    }
}
fn evaluate(
    expr: &Expr,
    env: &BTreeMap<String, Data>,
    depth: usize,
    steps: &mut usize,
) -> io::Result<Data> {
    *steps += 1;
    if depth > 32 || *steps > 8192 {
        return Err(invalid("sign-in pure data expression budget exceeded"));
    }
    let mut next = |e: &Expr| evaluate(e, env, depth + 1, steps);
    match expr {
        Expr::Lit(Lit::Str(s)) => Ok(Data::Text(string(s)?)),
        Expr::Ident(i) => env
            .get(i.sym.as_ref())
            .cloned()
            .ok_or_else(|| invalid("sign-in data refers to an unknown constant")),
        Expr::Paren(p) => next(&p.expr),
        Expr::Array(a) => {
            let mut out = vec![];
            for item in &a.elems {
                let item = item
                    .as_ref()
                    .filter(|i| i.spread.is_none())
                    .ok_or_else(|| invalid("sign-in arrays cannot contain holes or spread"))?;
                out.push(next(&item.expr)?);
            }
            Ok(Data::Array(out))
        }
        Expr::Object(o) => {
            let mut out: Vec<(String, Data)> = vec![];
            for prop in &o.props {
                let PropOrSpread::Prop(p) = prop else {
                    return Err(invalid("sign-in data object spread is unsupported"));
                };
                let Prop::KeyValue(p) = &**p else {
                    return Err(invalid(
                        "sign-in data getters, setters and methods are unsupported",
                    ));
                };
                let key = match &p.key {
                    PropName::Str(s) => string(s)?,
                    PropName::Ident(i) => i.sym.to_string(),
                    _ => return Err(invalid("sign-in data keys must be literal strings")),
                };
                if key == "__proto__" {
                    return Err(invalid("sign-in prototype-setting data is unsupported"));
                }
                let value = next(&p.value)?;
                if let Some((_, old)) = out.iter_mut().find(|(k, _)| k == &key) {
                    *old = value;
                } else {
                    out.push((key, value));
                }
            }
            Ok(Data::Object(out))
        }
        Expr::Tpl(t) => {
            if t.quasis.len() != t.exprs.len() + 1 {
                return Err(invalid("invalid sign-in template data"));
            }
            let mut out = String::new();
            for (i, q) in t.quasis.iter().enumerate() {
                let q =
                    q.cooked.as_ref().and_then(|s| s.as_str()).ok_or_else(|| {
                        invalid("sign-in template has invalid Unicode or escapes")
                    })?;
                out.push_str(q);
                if let Some(expr) = t.exprs.get(i) {
                    out.push_str(next(expr)?.text()?);
                }
            }
            Ok(Data::Text(out))
        }
        Expr::Call(call)
            if call.args.len() == 1
                && call.args[0].spread.is_none()
                && call.type_args.is_none() =>
        {
            let Callee::Expr(callee) = &call.callee else {
                return Err(invalid("sign-in data dynamic calls are unsupported"));
            };
            if member(callee, "freeze")
                .is_some_and(|e| matches!(e,Expr::Ident(i)if i.sym==*"Object"))
            {
                return next(&call.args[0].expr);
            }
            if let Some(object) = member(callee, "join") {
                let array = next(object)?;
                let separator = next(&call.args[0].expr)?;
                let Data::Array(values) = array else {
                    return Err(invalid("sign-in join receiver must be a pure array"));
                };
                let parts = values
                    .iter()
                    .map(Data::text)
                    .collect::<io::Result<Vec<_>>>()?;
                return Ok(Data::Text(parts.join(separator.text()?)));
            }
            Err(invalid("sign-in data uses an unsupported call"))
        }
        _ => Err(invalid(
            "sign-in worker data must use finite pure string/array/object expressions",
        )),
    }
}
pub(super) fn parse(source: &str) -> io::Result<Worker> {
    let source = source.replace("\r\n", "\n");
    if source.len() > 256 * 1024 {
        return Err(invalid("sign-in worker exceeds its source budget"));
    }
    GLOBALS.set(&Globals::new(),||{
        let cm:Lrc<SourceMap>=Default::default();
        let file=cm.new_source_file(FileName::Custom("worker.js".into()).into(),source.clone());
        let syntax=Syntax::Es(EsSyntax::default());
        let lexer=Lexer::new(syntax,EsVersion::latest(),StringInput::from(&*file),None);
        let mut parser=Parser::new_from(lexer);
        let module=parser.parse_module().map_err(|e|invalid(format!("sign-in worker syntax refused: {e:?}")))?;
        if !parser.take_errors().is_empty()||module.body.len()!=6{return Err(invalid("sign-in worker must retain its four pure exports and reviewed handler"));}
        let mut env=BTreeMap::new();let mut steps=0;
        for(item,name)in module.body[..4].iter().zip(["DIRECTORY_ORIGIN","CSP","HEADERS","FILES"]){
            let ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export))=item else{return Err(invalid("sign-in worker data export shape changed"))};
            let Decl::Var(var)=&export.decl else{return Err(invalid("sign-in worker data exports must be const declarations"))};
            if var.kind!=VarDeclKind::Const||var.declare||var.decls.len()!=1{return Err(invalid("sign-in worker data export declaration changed"));}
            let decl=&var.decls[0];
            if !matches!(&decl.name,Pat::Ident(i)if i.id.sym==*name){return Err(invalid("sign-in worker data export names/order changed"));}
            let expr=decl.init.as_ref().ok_or_else(||invalid("sign-in worker data has no initializer"))?;
            let value=evaluate(expr,&env,0,&mut steps)?;
            env.insert(name.to_string(),value);
        }
        let ModuleItem::Stmt(Stmt::Decl(Decl::Var(answer)))=&module.body[4]else{return Err(invalid("sign-in answer handler declaration changed"))};
        if !matches!(answer.decls.as_slice(),[d]if matches!(&d.name,Pat::Ident(i)if i.id.sym==*"answer"))||!matches!(&module.body[5],ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultExpr(_))){return Err(invalid("sign-in worker request algorithm changed"));}
        let offset=answer.span().lo.0.checked_sub(file.start_pos.0).ok_or_else(||invalid("sign-in handler span is outside source"))?as usize;
        if source.get(offset..).is_none_or(|tail|hash(tail)!=HANDLER_PIN){return Err(invalid("complete original sign-in answer/default.fetch algorithm changed; native host refuses unreviewed worker logic"));}
        let Data::Object(header_data)=env.remove("HEADERS").unwrap()else{return Err(invalid("HEADERS must be a pure object"))};
        if header_data.len()>128{return Err(invalid("sign-in HEADERS exceeds128 entries"));}
        let headers=header_data.into_iter().map(|(k,v)|Ok((k,v.text()?.to_string()))).collect::<io::Result<Vec<_>>>()?;
        let Data::Object(file_data)=env.remove("FILES").unwrap()else{return Err(invalid("FILES must be a pure object"))};
        if file_data.is_empty()||file_data.len()>512{return Err(invalid("sign-in FILES count must be1 through512"));}
        let mut files=BTreeMap::new();
        for(route,value)in file_data{
            if route.len()>4096||route.contains(['\0','\r','\n']){return Err(invalid("sign-in route exceeds its safe string bound"));}
            let Data::Array(pair)=value else{return Err(invalid("sign-in FILES values must be [asset,type]"))};
            if pair.len()!=2{return Err(invalid("sign-in FILES tuple must contain exactly2 strings"));}
            let (asset,kind)=(pair[0].text()?,pair[1].text()?);
            if asset.len()>4096||kind.len()>4096{return Err(invalid("sign-in FILES tuple string exceeds its bound"));}
            files.insert(route,(asset.into(),kind.into()));
        }
        let worker=Worker{files,headers};
        // Validate every response shape before opening the listening socket.
        http::validate_local_headers(&worker.headers("text/plain; charset=utf-8"))?;
        for(_,kind)in worker.files.values(){http::validate_local_headers(&worker.headers(kind))?;}
        Ok(worker)
    })
}
