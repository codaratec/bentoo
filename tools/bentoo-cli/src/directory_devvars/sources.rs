// SPDX-License-Identifier: AGPL-3.0-only
// Authority guards for the port of server/directory/lever.mjs and logkeys.mjs.
// See server/directory/LICENSE.
use super::*;
use crate::home_signing::InputSnapshot;
use sha2::{Digest, Sha256};
fn hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

pub(super) fn capture(root: &Path) -> io::Result<InputSnapshot> {
    let mut snapshot = InputSnapshot::new();
    for (path, pin) in [
        (
            "server/directory/lever.mjs",
            "d53c436948744dab1dea822e55d276b75f6859db5b0aafabaa64eb3969f28710",
        ),
        (
            "server/directory/logkeys.mjs",
            "68074a04bf01adc77253ded101dc4fe1e2af21ee9e2330865d7f1e589ec4986f",
        ),
        (
            "server/directory/src/vrf.js",
            "0fd997a18c94ba135799612f5e06f1d8a5a93bdfb4aa9fd428aafcec6eca5258",
        ),
        (
            "server/directory/src/rosterlog.js",
            "0065368f0a95cb8e28834783ddef265049b9dae8fe8326217b94c39ff8080d27",
        ),
        (
            "kernel/src/statements.ts",
            "224f29ec843cb88b80501d00cd52e0c6bb6c5068aee3284b6ea033d49361a6e1",
        ),
    ] {
        let source = snapshot
            .text(&root.join(path), 1024 * 1024)?
            .replace("\r\n", "\n");
        if source.contains('\r') || hash(&source) != pin {
            return Err(invalid(format!(
                "directory devvars reviewed authority changed: {path}"
            )));
        }
        if path.ends_with("lever.mjs") {
            let start = source
                .find("  if (o._[0] === 'devvars') {")
                .ok_or_else(|| invalid("devvars branch missing"))?;
            let end = source[start..]
                .find("  if (typeof o.directory !== 'string')")
                .map(|n| start + n)
                .ok_or_else(|| invalid("devvars branch end missing"))?;
            if hash(&source[start..end])
                != "f366aa8624139f22da4dcb8ed50e7bd4e0ec8dda60e4c6f9b9ff08fdda2824ab"
            {
                return Err(invalid("complete directory devvars branch changed"));
            }
        }
        if path.ends_with("logkeys.mjs") {
            let start = source
                .find("export async function mintLogKeys(")
                .ok_or_else(|| invalid("log mint helper missing"))?;
            let end = source[start..]
                .find("async function main(")
                .map(|n| start + n)
                .ok_or_else(|| invalid("log mint helper end missing"))?;
            if hash(&source[start..end])
                != "8dbbcf5f23c9de455f96fe912c308527380c11fa6b530a300ad6c5978278def3"
            {
                return Err(invalid("complete devvars log mint helper changed"));
            }
        }
    }
    Ok(snapshot)
}
