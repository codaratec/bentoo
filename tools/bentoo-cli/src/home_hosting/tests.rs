// SPDX-License-Identifier: MIT
use super::*;
use std::fs;
fn root() -> PathBuf {
    crate::default_root().unwrap().canonicalize().unwrap()
}
fn fixture() -> crate::deck_assets::Stage {
    let s = crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    fs::create_dir(s.path.join("library")).unwrap();
    fs::write(s.path.join("library/index.html"), "<!doctype html>").unwrap();
    fs::write(s.path.join("library/_headers"),"/\n  Content-Security-Policy: frame-ancestors 'none'\n/index.html\n  Content-Security-Policy: frame-ancestors 'none'\n").unwrap();
    s
}
#[test]
fn offline_checks_every_page_alias_and_preserves_individual_policy_headers() {
    let s = fixture();
    let r = home_web_hosting_problems(&root(), &s.path)
        .unwrap()
        .unwrap();
    assert!(r.problems.is_empty());
    assert_eq!(r.paths, vec!["/", "/index.html"]);
    fs::create_dir(s.path.join("library/nested")).unwrap();
    fs::write(s.path.join("library/nested/index.html"), "").unwrap();
    let r = home_web_hosting_problems(&root(), &s.path)
        .unwrap()
        .unwrap();
    assert_eq!(r.problems.len(), 2);
    assert!(r
        .problems
        .iter()
        .any(|s| s.contains("/nested/ (nested/index.html)")));
    fs::write(s.path.join("library/_headers"),"/\n  Content-Security-Policy: frame-ancestors 'none'\n  Content-Security-Policy: default-src *\n  Cross-Origin-Opener-Policy: same-origin\n  Cross-Origin-Opener-Policy: same-origin-allow-popups\n/index.html\n  Content-Security-Policy: frame-ancestors 'none'\n").unwrap();
    let r = home_web_hosting_problems(&root(), &s.path)
        .unwrap()
        .unwrap();
    assert!(r
        .problems
        .iter()
        .any(|s| s.contains("home-one-csp: / has 2")));
    assert!(r.problems.iter().any(|s| s.contains("home-coop: / sends")));
    assert!(r.problems.iter().any(|s| s.contains("home-coop: / has 2")));
}
#[test]
fn offline_crlf_reserved_names_webauthn_and_missing_build_are_explicit() {
    let s = fixture();
    assert!(home_web_hosting_problems(&root(), &s.path.join("missing"))
        .unwrap()
        .is_none());
    fs::write(s.path.join("library/_headers"),"/\r\n  Content-Security-Policy: frame-ancestors 'none'\r\n  Constructor: ignored\r\n/index.html\r\n  Content-Security-Policy: frame-ancestors 'none'\r\n").unwrap();
    let r = home_web_hosting_problems(&root(), &s.path)
        .unwrap()
        .unwrap();
    assert!(r
        .problems
        .iter()
        .any(|s| s.contains("has 0 Content-Security-Policy")));
    fs::create_dir(s.path.join("library/.well-known")).unwrap();
    fs::write(s.path.join("library/.well-known/webauthn"), "{}").unwrap();
    assert!(home_web_hosting_problems(&root(), &s.path)
        .unwrap()
        .unwrap()
        .problems
        .iter()
        .any(|s| s.starts_with("home-no-webauthn:")));
}
#[test]
fn shared_policy_keeps_first_directive_and_multiple_enforced_policies() {
    assert!(rp_html_csp_problem(Some("default-src 'none'; script-src 'self'"), false).is_some());
    assert!(rp_html_csp_problem(Some("default-src 'none'; script-src 'self'"), true).is_none());
    assert!(framing_problem(
        Some("frame-ancestors 'self'; frame-ancestors 'none'"),
        Some("DENY"),
        true
    )
    .is_some());
    assert!(framing_problem(
        Some("frame-ancestors 'self', frame-ancestors 'none'"),
        None,
        false
    )
    .is_none());
    assert!(
        coop_problem("home", Some("same-origin-allow-popups; report-to=here"))
            .unwrap()
            .is_none()
    );
    assert!(coop_problem("signin", Some("same-origin-allow-popups"))
        .unwrap()
        .is_some());
}
