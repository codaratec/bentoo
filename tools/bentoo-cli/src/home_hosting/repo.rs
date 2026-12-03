// SPDX-License-Identifier: MIT
use super::*;
use evidence::ReadSet;
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ScanResult {
    pub checked: usize,
    pub fails: Vec<String>,
}
fn walk(
    reads: &mut ReadSet,
    dir: &Path,
    skip: Option<&Path>,
    depth: usize,
    out: &mut Vec<PathBuf>,
) -> io::Result<()> {
    if depth > 64 {
        return Err(invalid("apex scan depth exceeds64"));
    }
    if !reads.exists(dir)? {
        return Ok(());
    }
    for (name, directory) in reads.directory(dir)? {
        let full = dir.join(&name);
        if matches!(name.as_str(), ".git" | "node_modules") || skip == Some(full.as_path()) {
            continue;
        }
        if directory {
            walk(reads, &full, skip, depth + 1, out)?;
        } else {
            out.push(full);
            if out.len() > 8192 {
                return Err(invalid("apex scan file count exceeds8192"));
            }
        }
    }
    Ok(())
}
pub(super) fn scan(
    reads: &mut ReadSet,
    dir: &Path,
    skip: Option<&Path>,
    label: &str,
) -> io::Result<ScanResult> {
    let mut files = vec![];
    walk(reads, dir, skip, 0, &mut files)?;
    let mut fails = vec![];
    for file in &files {
        let rel = file
            .strip_prefix(dir)
            .map_err(invalid)?
            .to_str()
            .ok_or_else(|| invalid("apex relative path not UTF8"))?
            .replace('\\', "/");
        let pieces = rel.split('/').collect::<Vec<_>>();
        let name = pieces.last().copied().unwrap_or("");
        if pieces[..pieces.len().saturating_sub(1)]
            .iter()
            .any(|s| matches!(*s, "well-known" | ".well-known"))
            || matches!(
                name,
                "apple-app-site-association" | "assetlinks.json" | "webauthn"
            )
        {
            fails.push(format!(
                "{label}/{rel}: an association file in the bento.page tree"
            ));
            continue;
        }
        let meta = std::fs::symlink_metadata(file)?;
        if meta.len() > 4 * 1024 * 1024 {
            continue;
        }
        let bytes = reads.snapshot.read(file, 4 * 1024 * 1024)?;
        let text = bytes.iter().map(|b| char::from(*b)).collect::<String>();
        if evaluate::association_content(&text) {
            fails.push(format!(
                "{label}/{rel}: carries passkey association content"
            ));
        }
        if matches!(name, "_headers" | "_redirects") && text.contains(".well-known") {
            fails.push(format!("{label}/{rel}: routes /.well-known/ on bento.page"));
        }
    }
    Ok(ScanResult {
        checked: files.len(),
        fails,
    })
}
pub fn scan_apex_tree(root: &Path, dir: &Path, label: &str) -> io::Result<ScanResult> {
    let mut reads = ReadSet::new(root)?;
    let r = scan(&mut reads, dir, None, label)?;
    reads.verify()?;
    Ok(r)
}
fn rp_export(source: &str) -> io::Result<String> {
    // The actual complete legacy module is a pinned, known side-effect-free
    // import. Its CLI guard is false when imported by the hosting checker.
    if hash(source.replace("\r\n", "\n"))
        == "6febc7b52be956cb6791c4d85acd07bbfc52a0a12d72b243f7345118a3d775af"
    {
        return Ok(RP.into());
    }
    // Fixture/rehearsal modules may be one literal exported constant. Do not
    // regex-pick a declaration and silently ignore throwing initialization.
    use swc_common::{sync::Lrc, FileName, SourceMap};
    use swc_ecma_ast::{Decl, Expr, ModuleDecl, ModuleItem, Pat, VarDeclKind};
    use swc_ecma_parser::{lexer::Lexer, EsSyntax, Parser, StringInput, Syntax};
    let map: Lrc<SourceMap> = Default::default();
    let file = map.new_source_file(
        FileName::Custom("well-known.mjs".into()).into(),
        source.to_string(),
    );
    let lexer = Lexer::new(
        Syntax::Es(EsSyntax::default()),
        swc_ecma_ast::EsVersion::latest(),
        StringInput::from(&*file),
        None,
    );
    let mut parser = Parser::new_from(lexer);
    let module = parser
        .parse_module()
        .map_err(|_| invalid("RP_HOST module is not supported syntax"))?;
    if !parser.take_errors().is_empty() || module.body.len() != 1 {
        return Err(invalid("RP_HOST module has unreviewed initialization"));
    }
    let ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(decl)) = &module.body[0] else {
        return Err(invalid("RP_HOST module is not a literal export"));
    };
    let Decl::Var(var) = &decl.decl else {
        return Err(invalid("RP_HOST module is not a const export"));
    };
    if var.kind != VarDeclKind::Const || var.decls.len() != 1 {
        return Err(invalid("RP_HOST module is not a single const"));
    }
    let d = &var.decls[0];
    let Pat::Ident(name) = &d.name else {
        return Err(invalid("RP_HOST export uses a binding pattern"));
    };
    if name.id.sym != "RP_HOST" {
        return Err(invalid("RP_HOST export is missing"));
    }
    let Some(Expr::Lit(swc_ecma_ast::Lit::Str(value))) = d.init.as_deref() else {
        return Err(invalid("RP_HOST export must be literal string data"));
    };
    value
        .value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid("RP_HOST contains ill-formed UTF16"))
}
pub(super) fn repo(reads: &mut ReadSet, root: &Path) -> io::Result<Vec<evaluate::Row>> {
    let source = root.join("site-src");
    let id_host = source.join("id-host");
    let mut apex = scan(reads, &source, Some(&id_host), "site-src")?;
    if apex.checked == 0 {
        apex.fails
            .push("no bento.page source file was scanned: a pass here would be vacuous".into());
    }
    let mut rows = vec![evaluate::Row::plain(
        "apex-sources",
        "bento.page sources carry no passkey association",
        apex.checked,
        apex.fails,
    )];
    let mut failures = vec![];
    for name in ["apple-app-site-association", "assetlinks.json"] {
        if !reads.exists(&id_host.join("well-known").join(name))? {
            failures.push(format!("site-src/id-host/well-known/{name} is missing"));
        }
    }
    rows.push(evaluate::Row::plain(
        "rp-templates",
        "the association templates are the rp host's",
        2,
        failures,
    ));
    let path = root.join("scripts/well-known.mjs");
    let rp = if reads.exists(&path)? {
        match rp_export(&reads.text(&path, 1024 * 1024)?) {
            Ok(rp) => rp,
            Err(e) => format!("unloadable: {e}"),
        }
    } else {
        "unloadable: RP_HOST module is missing".into()
    };
    rows.push(evaluate::Row::plain(
        "one-rp",
        "well-known.mjs names the same rp",
        1,
        if rp == RP {
            vec![]
        } else {
            vec![format!(
                "well-known.mjs RP_HOST is {rp}, this check's is {RP}"
            )]
        },
    ));
    Ok(rows)
}
pub fn repo_rows(root: &Path) -> io::Result<Vec<evaluate::Row>> {
    let mut reads = ReadSet::new(root)?;
    let r = repo(&mut reads, root)?;
    reads.verify()?;
    Ok(r)
}
