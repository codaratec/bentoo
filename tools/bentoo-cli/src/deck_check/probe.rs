// SPDX-License-Identifier: MIT
//! Keep the complete original rendering/load/measurement algorithm. Only the
//! four template inputs and report transport differ from the Node supervisor.
use super::*;
const AUTHORITY: &str = "187646f8a4b3e4c8c40c357c8a5ea3eae3035c248198859fba1f29fe63582339";
const POST: &str = "const post = (body) => fetch('/report', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })";
pub(super) fn source(root: &Path, document: Option<&str>, png: bool) -> io::Result<String> {
    let original = text(&root.join("scripts/bento-check.mjs"))?.replace("\r\n", "\n");
    if deck_assets::sha256(original.as_bytes()) != AUTHORITY {
        return Err(invalid(
            "complete original bento-check source changed; review its probe contract",
        ));
    }
    let (_, rest) = original
        .split_once("const probeSrc = `\n")
        .ok_or_else(|| invalid("original probe template is absent"))?;
    let (template, _) = rest
        .split_once("\n`\nfs.writeFileSync")
        .ok_or_else(|| invalid("original probe template terminator changed"))?;
    let substitutions = [
        (
            "${JSON.stringify(exportImagesPath)}",
            json!("./slides/src/editor/exportimages.ts").to_string(),
        ),
        (
            "${JSON.stringify(exportDecisionsPath)}",
            json!("./slides/src/exportimages.ts").to_string(),
        ),
        ("${JSON.stringify(!!pngDir)}", json!(png).to_string()),
        (
            "${JSON.stringify(docJson)}",
            json!(document).to_string().replace('<', "\\u003c"),
        ),
    ];
    // Validate only authored template bytes. Document text may itself contain
    // template examples, marker spellings, or the original transport source.
    if template.matches(POST).count() != 1 {
        return Err(invalid("unreviewed original probe transport"));
    }
    let mut reviewed = template.to_string();
    for (from, _) in &substitutions {
        if reviewed.matches(from).count() != 1 {
            return Err(invalid("original probe input contract changed"));
        }
        reviewed = reviewed.replacen(from, "", 1);
    }
    if reviewed.contains("${") {
        return Err(invalid("unreviewed original probe template expression"));
    }
    let transport = "const post=(body)=>{const encoded=JSON.stringify(body);if(encoded.length>134217728)throw new Error('report exceeds 128 MiB');Object.defineProperty(globalThis,__deckKey,{value:encoded});return Promise.resolve();}";
    let mut source = template.replacen(POST, transport, 1);
    for (from, to) in substitutions {
        source = source.replacen(from, &to, 1);
    }
    Ok(source)
}
