// SPDX-License-Identifier: AGPL-3.0-only
// Original operator: server/directory/lever.mjs; see server/directory/LICENSE.
use super::*;
use engine::{Channel, Command, Reply};
use serde_json::{json, Value};
use std::{collections::VecDeque, fs};
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn owned() -> crate::deck_assets::Stage {
    crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap()
}
fn parsed(op: &str, apply: bool) -> options::Options {
    let mut argv = [
        "--directory",
        "http://127.0.0.1:9",
        "--key",
        "fixture.jwk",
        "--id",
        "incident",
        "--t0",
        "100",
        "--t1",
        "200",
        op,
    ]
    .map(String::from)
    .to_vec();
    if apply {
        argv.push("--apply".into())
    }
    match options::parse(&argv).unwrap_or_else(|_| panic!("valid fixture refused")) {
        options::Parsed::Operate(o) => o,
        _ => panic!("wrong fixture branch"),
    }
}
struct Mock {
    responses: VecDeque<Reply>,
    requests: Vec<Command>,
}
impl Mock {
    fn new(rows: Vec<(u16, Value)>) -> Self {
        Self {
            responses: rows
                .into_iter()
                .map(|(status, body)| Reply { status, body })
                .collect(),
            requests: vec![],
        }
    }
}
impl Channel for Mock {
    fn now(&mut self) -> io::Result<f64> {
        Ok(300.0)
    }
    fn send(&mut self, c: Command) -> io::Result<Reply> {
        self.requests.push(c);
        self.responses
            .pop_front()
            .ok_or_else(|| invalid("unexpected extra fixture command"))
    }
}

#[test]
fn lever_dry_default_and_plan_before_apply_resume_are_exact() {
    for op in ["open", "run", "close"] {
        let mut m = Mock::new(vec![
            (
                200,
                json!({"next":"next-page","counts":{"visited":2,"certificates":"3"}}),
            ),
            (200, json!({"next":null,"counts":{"visited":1,"held":true}})),
        ]);
        let r = engine::operate(&parsed(op, false), &mut m).unwrap();
        assert_eq!(r.code, 0);
        assert_eq!(r.totals.unwrap()[0], 3.0);
        assert_eq!(m.requests.len(), 2);
        assert!(m.requests.iter().all(|c| c.op == "plan"));
        assert_eq!(m.requests[0].cursor, "");
        assert!(r
            .logs
            .last()
            .unwrap()
            .contains(&format!("Add --apply to {op}.")));
    }
    let mut o = parsed("run", true);
    o.cursor = "resume-page".into();
    o.page = 2.5;
    let mut m = Mock::new(vec![
        (200, json!({"next":null,"counts":{}})),
        (200, json!({"next":"new-page","counts":{"held":1}})),
        (200, json!({"next":null,"counts":{"mailFailed":2}})),
    ]);
    let r = engine::operate(&o, &mut m).unwrap();
    assert_eq!(r.code, 3);
    assert_eq!(m.requests[0].op, "plan");
    assert_eq!(m.requests[0].cursor, "");
    assert_eq!(m.requests[1].op, "run");
    assert_eq!(m.requests[1].cursor, "resume-page");
    assert_eq!(m.requests[2].cursor, "new-page");
    assert_eq!(m.requests[2].n, 2.5);
    assert!(r.logs.iter().any(|s| s == "cursor new-page"));
    assert!(r.logs.last().unwrap().contains("3 account(s) not finished"));
}

#[test]
fn lever_open_close_apply_skip_plan_and_keep_default_n() {
    for op in ["open", "close"] {
        let mut m = Mock::new(vec![(
            200,
            json!({"record":{"id":"incident","from":100,"to":null}}),
        )]);
        let r = engine::operate(&parsed(op, true), &mut m).unwrap();
        assert_eq!(r.code, 0);
        assert_eq!(m.requests.len(), 1);
        assert_eq!(m.requests[0].op, op);
        assert_eq!(m.requests[0].n, 1.0);
        assert_eq!(m.requests[0].cursor, "");
        assert_eq!(
            m.requests[0].t1,
            if op == "open" { None } else { Some(200.0) }
        );
        assert!(r.logs[0].starts_with(&format!("{op} incident: 200 {{")));
    }
    let mut m = Mock::new(vec![(409, json!({"error":"exists"}))]);
    assert_eq!(
        engine::operate(&parsed("open", true), &mut m).unwrap().code,
        1
    );
}

#[test]
fn lever_plan_and_cursor_failures_never_grant_run_credit() {
    for body in [json!({"next":""}), json!({}), json!({"next":true})] {
        let mut m = Mock::new(vec![(200, body)]);
        let r = engine::operate(&parsed("run", true), &mut m).unwrap();
        assert_eq!(r.code, 1);
        assert_eq!(m.requests.len(), 1);
        assert!(r
            .logs
            .last()
            .unwrap()
            .contains("cursor did not move (start)"));
    }
    let mut m = Mock::new(vec![
        (200, json!({"next":null})),
        (200, json!({"next":"resume","counts":{"visited":3}})),
        (503, json!({"error":"unavailable"})),
    ]);
    let r = engine::operate(&parsed("run", true), &mut m).unwrap();
    assert_eq!(r.code, 1);
    assert_eq!(r.totals.unwrap()[0], 3.0);
    assert!(r
        .logs
        .iter()
        .any(|s| s.contains("resume with --cursor resume")));
    assert!(r.logs.last().unwrap().starts_with("run incident:"));
    let mut m = Mock::new(vec![(200, Value::Null)]);
    assert!(engine::operate(&parsed("run", false), &mut m).is_err());
}

#[test]
fn lever_exact_original_maximum_page_guard() {
    struct Endless {
        calls: usize,
    }
    impl Channel for Endless {
        fn now(&mut self) -> io::Result<f64> {
            Ok(300.0)
        }
        fn send(&mut self, _: Command) -> io::Result<Reply> {
            self.calls += 1;
            Ok(Reply {
                status: 200,
                body: json!({"next":self.calls.to_string(),"counts":{}}),
            })
        }
    }
    let mut m = Endless { calls: 0 };
    let r = engine::operate(&parsed("run", false), &mut m).unwrap();
    assert_eq!(r.code, 1);
    assert_eq!(m.calls, 100_001);
    assert_eq!(r.logs.last().unwrap(), "stopped: too many pages");
}

#[test]
fn lever_resume_cursor_is_emitted_before_requesting_the_next_page() {
    use std::{cell::RefCell, rc::Rc};
    struct Streaming {
        mock: Mock,
        visible: Rc<RefCell<Vec<String>>>,
    }
    impl Channel for Streaming {
        fn now(&mut self) -> io::Result<f64> {
            Ok(300.0)
        }
        fn send(&mut self, c: Command) -> io::Result<Reply> {
            if self.mock.requests.len() == 2 {
                assert!(
                    self.visible
                        .borrow()
                        .iter()
                        .any(|line| line == "cursor continued"),
                    "resume evidence must be visible before the next HTTP operation"
                )
            }
            self.mock.send(c)
        }
    }
    let visible = Rc::new(RefCell::new(vec![]));
    let mut channel = Streaming {
        mock: Mock::new(vec![
            (200, json!({"next":null})),
            (200, json!({"next":"continued"})),
            (200, json!({"next":null})),
        ]),
        visible: Rc::clone(&visible),
    };
    let mut emit = |line: &str| {
        visible.borrow_mut().push(line.to_string());
        Ok(())
    };
    let out = engine::operate_streaming(&parsed("run", true), &mut channel, &mut emit).unwrap();
    assert_eq!(out.code, 0);
    assert_eq!(out.logs, *visible.borrow());
}

#[test]
fn lever_iso_epoch_page_and_json_coercion_boundaries() {
    for (raw, expected) in [
        ("1767225600000", 1767225600000.0),
        ("2026-01-01", 1767225600000.0),
        ("2026-01-01T01:30:00+01:30", 1767225600000.0),
        ("2026-01-01T00:00:00.123456789Z", 1767225600123.0),
        ("2025-12-31T24:00Z", 1767225600000.0),
        ("1970-01-01", 0.0),
        ("1969-12-31T23:59:59Z", -1000.0),
    ] {
        assert_eq!(values::time(Some(raw)).unwrap(), Some(expected), "{raw}")
    }
    for raw in [
        "Jan 1 2026",
        "2026-01-01T00:00",
        "2025-02-29",
        "2026-01-01T24:01Z",
        "2026-01-01T00:00+24:00",
    ] {
        assert!(values::time(Some(raw)).is_err(), "unadmitted date: {raw}")
    }
    assert!(values::time(None).unwrap().is_none());
    assert_eq!(values::number("0x20000000000001"), 9007199254740992.0);
    assert_eq!(values::number(" 0b11 "), 3.0);
    assert!(values::number("inf").is_nan());
    assert_eq!(values::count(Some(&json!(["5"]))).unwrap(), 5.0);
    assert_eq!(values::count(Some(&json!(true))).unwrap(), 1.0);
    assert_eq!(values::count(Some(&json!({}))).unwrap(), 0.0);
    assert!(values::count(Some(&json!({"toString":0}))).is_err());
    for (raw, expected) in [
        ("0", 25.0),
        ("nonsense", 25.0),
        ("100", 50.0),
        ("-2", -2.0),
        ("2.5", 2.5),
    ] {
        let argv = [
            "--directory",
            "http://127.0.0.1:9",
            "--key",
            "fixture",
            "--id",
            "incident",
            "open",
            "--t0",
            "100",
            "--page",
            raw,
        ]
        .map(String::from);
        let options::Parsed::Operate(o) =
            options::parse(&argv).unwrap_or_else(|_| panic!("valid options refused"))
        else {
            panic!("wrong branch")
        };
        assert_eq!(o.page, expected)
    }
}

#[test]
fn lever_keygen_no_overwrite_real_p1363_signature_and_source_drift() {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use p256::ecdsa::{signature::Verifier, Signature};
    let stage = owned();
    let path = stage.path.join("test-only.jwk");
    let mut inputs = authorities(&root()).unwrap();
    let r = crypto::keygen(&path, &inputs).unwrap();
    assert_eq!(r.code, 0);
    assert!(r.logs[0].contains("LEVER_PUBKEY = "));
    assert!(!r.logs[0].contains("\"d\""));
    let before = hash(fs::read(&path).unwrap());
    assert_eq!(crypto::keygen(&path, &inputs).unwrap().code, 2);
    assert_eq!(hash(fs::read(&path).unwrap()), before);
    let key = crypto::read(&path, &mut inputs).unwrap();
    let c = Command {
        op: "run".into(),
        id: "incident".into(),
        t0: 100.0,
        t1: Some(200.0),
        cursor: "2026-01-01~".into(),
        n: 25.0,
    };
    let text = c.text(300.0, "abcdefghijklmnopqrstuvwx");
    assert_eq!(
        text,
        "lvr.run.incident.100.200.2026-01-01~.25.300.abcdefghijklmnopqrstuvwx"
    );
    let sig = URL_SAFE_NO_PAD.decode(crypto::sign(&key, &text)).unwrap();
    assert_eq!(sig.len(), 64);
    let sig = Signature::from_slice(&sig).unwrap();
    assert!(sig.normalize_s().is_none());
    key.verifying_key().verify(text.as_bytes(), &sig).unwrap();
    assert!(key.verifying_key().verify(b"changed", &sig).is_err());
    assert_eq!(crypto::nonce().unwrap().len(), 24);
    assert_ne!(crypto::nonce().unwrap(), crypto::nonce().unwrap());
    fs::write(&path, b"changed owned fixture key").unwrap();
    assert!(inputs.verify().is_err());
}

#[test]
fn lever_cli_unadmitted_scope_never_runs() {
    assert!(handles("directory-lever"));
    for argv in [
        vec![],
        vec!["--drill"],
        vec!["--unknown", "x"],
        vec!["keygen"],
        vec![
            "--directory",
            "http://127.0.0.1",
            "--key",
            "x",
            "--id",
            "id",
            "run",
            "--t0",
            "100",
        ],
    ] {
        assert!(options::parse(&argv.into_iter().map(String::from).collect::<Vec<_>>()).is_err())
    }
}
