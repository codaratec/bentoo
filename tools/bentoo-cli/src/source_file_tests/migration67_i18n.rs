// SPDX-License-Identifier: MIT
//! Exact-pin closed catalog bridge for `type-i18n`. The original rig evaluates
//! its generated catalog object literal with `Function(...)`; the native worker
//! refuses dynamic evaluation, so the reviewed object literal is parsed here
//! from the same pinned snapshot bytes and supplied as a plain object. The
//! original still reads every catalog file and sweeps every `t()` key; only
//! the dynamic evaluation is replaced.
use super::*;

const PIN: &str = "0d70e1a4c5492968953e855f0155c4feacdea9ef493077fcf00550f72cc7918d";
const CATALOG_DIR: &str = "type/src/i18n";
const LOCALES: &[&str] = &["de", "es", "fr", "it", "ja", "pt", "zh-Hans", "zh-Hant"];

pub(super) struct Contract {
    catalog: serde_json::Map<String, serde_json::Value>,
    entries: usize,
}
impl Contract {
    pub(super) fn capture(snapshot: &Snapshot, rig: &Rig) -> io::Result<Option<Self>> {
        if !registry::type_i18n_catalogs(rig) {
            return Ok(None);
        }
        if rig.pin != PIN {
            return Err(invalid(
                "type-i18n catalog bridge is bound to the reviewed entry pin",
            ));
        }
        let mut catalog = serde_json::Map::new();
        let mut entries = 0usize;
        for code in LOCALES {
            let path = format!("{CATALOG_DIR}/{code}.ts");
            let object = parse_catalog(snapshot.text(&path)?)?;
            entries += object.len();
            catalog.insert((*code).to_string(), serde_json::Value::Object(object));
        }
        Ok(Some(Self { catalog, entries }))
    }
    pub(super) fn module(&self) -> io::Result<String> {
        Ok(format!(
            "const __bentooTypeI18nCatalogTable = {};\nexport function catalog(code) {{\n  if (arguments.length !== 1 || typeof code !== 'string' || !Object.prototype.hasOwnProperty.call(__bentooTypeI18nCatalogTable, code)) return undefined;\n  return __bentooTypeI18nCatalogTable[code];\n}}\n",
            serde_json::to_string(&self.catalog).map_err(invalid)?
        ))
    }
    pub(super) fn evidence(&self) -> serde_json::Value {
        json!({"locales": LOCALES, "entries": self.entries})
    }
}

fn parse_catalog(source: &str) -> io::Result<serde_json::Map<String, serde_json::Value>> {
    let head = source
        .find("export const ")
        .ok_or_else(|| invalid("type-i18n catalog has no export const"))?;
    let start = source[head..]
        .find('{')
        .map(|at| head + at)
        .ok_or_else(|| invalid("type-i18n catalog has no object literal"))?;
    let end = source
        .rfind('}')
        .ok_or_else(|| invalid("type-i18n catalog has no closing brace"))?;
    if end < start {
        return Err(invalid("type-i18n catalog object literal is empty"));
    }
    let literal = strip_line_comments(&source[start..=end]);
    let literal = remove_trailing_commas(&literal);
    let object: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&literal)
        .map_err(|_| invalid("type-i18n catalog is not a plain object literal"))?;
    if object.values().any(|value| !value.is_string()) {
        return Err(invalid(
            "type-i18n catalog bridge admits only string translations",
        ));
    }
    Ok(object)
}

fn strip_line_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0usize;
    while at < bytes.len() {
        if bytes[at] == b'"' {
            let start = at;
            at += 1;
            while at < bytes.len() {
                if bytes[at] == b'\\' {
                    at += 2;
                    continue;
                }
                if bytes[at] == b'"' {
                    at += 1;
                    break;
                }
                at += 1;
            }
            let stop = at.min(bytes.len());
            out.extend_from_slice(&bytes[start..stop]);
            continue;
        }
        if bytes.get(at..at + 2) == Some(b"//") {
            while at < bytes.len() && bytes[at] != b'\n' {
                at += 1;
            }
            continue;
        }
        out.push(bytes[at]);
        at += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| String::new())
}

fn remove_trailing_commas(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0usize;
    while at < bytes.len() {
        if bytes[at] == b',' {
            let mut probe = at + 1;
            while probe < bytes.len() && bytes[probe].is_ascii_whitespace() {
                probe += 1;
            }
            if matches!(bytes.get(probe), Some(b'}') | Some(b']')) {
                at += 1;
                continue;
            }
        }
        out.push(bytes[at]);
        at += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reviewed_catalogs_parse_to_the_same_plain_string_objects() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let snapshot = Snapshot::capture(
            &root,
            LOCALES
                .iter()
                .map(|code| format!("{CATALOG_DIR}/{code}.ts"))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        for code in LOCALES {
            let object =
                parse_catalog(&snapshot.text(&format!("{CATALOG_DIR}/{code}.ts")).unwrap())
                    .unwrap();
            assert_eq!(object.len(), 520);
            assert!(object.values().all(|value| value.is_string()));
        }
    }
}
