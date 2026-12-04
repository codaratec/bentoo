// SPDX-License-Identifier: AGPL-3.0-only
// Full original logkeys entry and its actual minting authorities.
use super::*;
use sha2::{Digest, Sha256};
pub(super) fn capture(root: &Path) -> io::Result<crate::home_signing::InputSnapshot> {
    let mut snapshot = crate::home_signing::InputSnapshot::new();
    for (path, pin) in [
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
        if source.contains('\r') || format!("{:x}", Sha256::digest(source.as_bytes())) != pin {
            return Err(invalid(
                "reviewed complete directory logkeys authority changed",
            ));
        }
    }
    Ok(snapshot)
}
