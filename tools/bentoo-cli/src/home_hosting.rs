// SPDX-License-Identifier: MIT
//! Read-only hosting checks for the home build and the identity relying party.
mod commands;
mod evaluate;
mod evidence;
mod offline;
#[cfg(test)]
mod oracle;
mod policy;
mod repo;
#[cfg(test)]
mod tests;
mod transport;
pub use commands::{handles, run};
pub use evaluate::{evaluate, zone_rows, EvaluationOptions, Row};
pub use offline::{home_web_hosting_problems, HomeResult};
pub use policy::{
    coop_problem, framing_problem, parse_zone_listing, rp_html_csp_problem, webauthn_file_served,
    zone_problems, Record, ZoneResult,
};
pub use repo::{repo_rows, scan_apex_tree, ScanResult};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
};
pub use transport::{
    gather, gather_with, probes, DnsProbe, FetchOutcome, FetchProbe, GatherOptions, ProbeSet,
    Transport,
};
pub const RP: &str = "id.bento.page";
pub const SIGNIN: &str = "signin.id.bento.page";
pub const HOME: &str = "home.bento.page";
pub const APEX: &str = "bento.page";
pub const VOID_PATH: &str = "/void";
pub const NO_WILDCARD:&str="no wildcard name under id.bento.page or the sign-in host (DNS sees wildcards only; the zone listing covers explicit names)";
pub const ZONE_LISTING_STEP:&str="every deploy: export the zone's records from the DNS provider (dashboard export or API) and pass them with --zone; only id.bento.page and the sign-in host may exist under id.bento.page";
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
pub fn default_hosts() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("rp".into(), RP.into()),
        ("signin".into(), SIGNIN.into()),
        ("home".into(), HOME.into()),
        ("apex".into(), APEX.into()),
    ])
}
fn trim(s: &str) -> &str {
    s.trim_matches(crate::release_pins::js_space)
}
fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(crate::release_pins::js_space)
        .filter(|s| !s.is_empty())
}
