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

#[test]
fn identity_zone_and_vacuity_rows_are_never_silent_success() {
    let empty = evaluate(&[], &EvaluationOptions::default()).unwrap();
    assert!(empty
        .iter()
        .any(|r| r.id == "rp-no-webauthn" && !r.fails.is_empty()));
    let live = evaluate(
        &[],
        &EvaluationOptions {
            live: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(live.last().unwrap().id, "reachable");
    assert_eq!(live.last().unwrap().fails.len(), 4);
    let records=parse_zone_listing("$ORIGIN bento.page.\nid 1 IN A 192.0.2.1\nsignin.id 1 IN CNAME service.example.\n_acme.id 1 IN TXT \"a;b\"\n").unwrap();
    assert!(zone_problems(&records, RP, SIGNIN).fails.is_empty());
    let bad =
        parse_zone_listing("id.bento.page. IN NS ns.example.\nstage.id.bento.page. IN A 192.0.2.2")
            .unwrap();
    let result = zone_problems(&bad, RP, SIGNIN);
    assert_eq!(result.fails.len(), 2);
    assert!(zone_rows(&[], true, &default_hosts()).unwrap()[0].fails[0].contains("no --zone"));
}
#[test]
fn identity_root_zone_origin_keeps_names_absolute_like_original_js_truthiness() {
    // norm('.') is the empty string. The original parser's !origin branch
    // therefore keeps the next name absolute instead of appending another dot.
    let records = parse_zone_listing(
        "$ORIGIN .\nid.bento.page 1 IN A 192.0.2.1\nsignin.id.bento.page 1 IN A 192.0.2.2\n",
    )
    .unwrap();
    assert_eq!(
        records.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        vec![RP, SIGNIN]
    );
    assert!(zone_problems(&records, RP, SIGNIN).fails.is_empty());
}
#[test]
fn identity_repo_and_staged_scans_use_actual_bytes_and_refuse_unreviewed_module_init() {
    let s = crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    for dir in ["site-src/id-host/well-known", "scripts"] {
        fs::create_dir_all(s.path.join(dir)).unwrap();
    }
    fs::write(s.path.join("site-src/index.html"), "<!doctype html>").unwrap();
    for name in ["apple-app-site-association", "assetlinks.json"] {
        fs::write(s.path.join("site-src/id-host/well-known").join(name), "{}").unwrap();
    }
    fs::write(
        s.path.join("scripts/well-known.mjs"),
        "export const RP_HOST='id.bento.page';",
    )
    .unwrap();
    let mut reads = evidence::ReadSet::new(&root()).unwrap();
    assert!(repo::repo(&mut reads, &s.path)
        .unwrap()
        .iter()
        .all(|r| r.fails.is_empty()));
    reads.verify().unwrap();
    fs::write(s.path.join("site-src/leak.json"), b"{\"origins\"\xa0:[]}").unwrap();
    let mut reads = evidence::ReadSet::new(&root()).unwrap();
    assert!(!repo::scan(
        &mut reads,
        &s.path.join("site-src"),
        Some(&s.path.join("site-src/id-host")),
        "fixture"
    )
    .unwrap()
    .fails
    .is_empty());
    fs::write(
        s.path.join("scripts/well-known.mjs"),
        "export const RP_HOST='id.bento.page';throw Error('must not be ignored');",
    )
    .unwrap();
    assert!(
        !repo::repo(&mut evidence::ReadSet::new(&root()).unwrap(), &s.path)
            .unwrap()
            .iter()
            .find(|r| r.id == "one-rp")
            .unwrap()
            .fails
            .is_empty()
    );
}
#[test]
fn identity_probe_plan_and_dns_http_seams_preserve_every_original_target() {
    struct FixtureTransport {
        fetches: Vec<String>,
        names: Vec<String>,
    }
    impl Transport for FixtureTransport {
        fn fetch(&mut self, p: &FetchProbe) -> io::Result<FetchOutcome> {
            self.fetches.push(p.url.clone());
            Ok(FetchOutcome::Answered {
                status: 404,
                headers: BTreeMap::new(),
                body: String::new(),
            })
        }
        fn resolve(&mut self, p: &DnsProbe) -> io::Result<(Vec<String>, Option<String>)> {
            self.names.push(p.host.clone());
            Ok((vec![], Some("ENOTFOUND".into())))
        }
    }
    let mut f = FixtureTransport {
        fetches: vec![],
        names: vec![],
    };
    let options = GatherOptions {
        label: Some("abc123".into()),
        ..Default::default()
    };
    let obs = gather_with(&default_hosts(), &options, &mut f).unwrap();
    assert_eq!(f.fetches.len(), 16);
    assert_eq!(
        f.names,
        vec![
            "xabc123.id.bento.page",
            "www.id.bento.page",
            "xabc123.signin.id.bento.page"
        ]
    );
    assert_eq!(obs.len(), 19);
    assert!(f.fetches.contains(&"https://id.bento.page/void".into()));
    assert!(f
        .fetches
        .contains(&"https://home.bento.page/bento-probe-abc123".into()));
    let mut hosts = default_hosts();
    hosts.insert("signin".into(), "secret@other.example".into());
    assert!(probes(&hosts, &options).is_err());
}
