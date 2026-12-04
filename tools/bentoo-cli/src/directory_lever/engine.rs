// SPDX-License-Identifier: AGPL-3.0-only
// Complete normal main/sweep algorithm from server/directory/lever.mjs.
use super::*;
use serde_json::Value;
pub(super) const COUNTS: [&str; 11] = [
    "visited",
    "accounts",
    "certificates",
    "voids",
    "reverts",
    "words",
    "mails",
    "held",
    "already",
    "skipped",
    "mailFailed",
];
pub(super) struct Command {
    pub op: String,
    pub id: String,
    pub t0: f64,
    pub t1: Option<f64>,
    pub cursor: String,
    pub n: f64,
}
impl Command {
    pub fn text(&self, issued: f64, nonce: &str) -> String {
        format!(
            "lvr.{}.{}.{}.{}.{}.{}.{}.{}",
            self.op,
            self.id,
            values::display(self.t0),
            self.t1.map(values::display).unwrap_or_default(),
            self.cursor,
            values::display(self.n),
            values::display(issued),
            nonce
        )
    }
}
pub(super) struct Reply {
    pub status: u16,
    pub body: Value,
}
pub(super) trait Channel {
    fn now(&mut self) -> io::Result<f64>;
    fn send(&mut self, command: Command) -> io::Result<Reply>;
}
struct State<'a> {
    logs: Vec<String>,
    bytes: usize,
    emit: &'a mut dyn FnMut(&str) -> io::Result<()>,
}
impl State<'_> {
    fn say(&mut self, s: String) -> io::Result<()> {
        self.bytes += s.len();
        if self.bytes > 32 * 1024 * 1024 {
            return Err(invalid("lever output exceeds32MiB"));
        }
        (self.emit)(&s)?;
        self.logs.push(s);
        Ok(())
    }
    fn show(&mut self, label: &str, totals: &[f64; 11]) -> io::Result<()> {
        self.say(format!(
            "{label}: {}",
            COUNTS
                .iter()
                .zip(totals)
                .map(|(k, v)| format!("{k} {}", values::display(*v)))
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }
}
fn error(body: &Value) -> io::Result<String> {
    match body.get("error") {
        Some(v) if !v.is_null() => values::string(v),
        _ => Ok(String::new()),
    }
}
fn sweep(
    options: &options::Options,
    channel: &mut dyn Channel,
    state: &mut State<'_>,
    op: &str,
    t1: f64,
    mut cursor: String,
) -> io::Result<(bool, [f64; 11])> {
    let mut totals = [0.0; 11];
    for calls in 0.. {
        if calls > 100_000 {
            state.say("stopped: too many pages".into())?;
            return Ok((false, totals));
        }
        let r = channel.send(Command {
            op: op.into(),
            id: options.id.clone(),
            t0: options.t0,
            t1: Some(t1),
            cursor: cursor.clone(),
            n: options.page,
        })?;
        if r.body.is_null() {
            return Err(invalid(
                "directory answered null JSON; original CLI cannot read its properties",
            ));
        }
        if r.status != 200 {
            state.say(format!(
                "{op}: {} {}{}",
                r.status,
                error(&r.body)?,
                if cursor.is_empty() {
                    String::new()
                } else {
                    format!(" (resume with --cursor {cursor})")
                }
            ))?;
            return Ok((false, totals));
        }
        for (i, k) in COUNTS.iter().enumerate() {
            totals[i] += values::count(r.body.get("counts").and_then(|v| v.get(*k)))?
        }
        match r.body.get("next") {
            Some(Value::Null) => return Ok((true, totals)),
            Some(Value::String(next)) if next != &cursor => {
                if next.len() > 4096 {
                    return Err(invalid("directory cursor exceeds4096bytes"));
                }
                cursor = next.clone();
                if op == "run" {
                    state.say(format!("cursor {cursor}"))?
                }
            }
            _ => {
                state.say(format!(
                    "{op}: the directory's cursor did not move ({}); stopped",
                    if cursor.is_empty() { "start" } else { &cursor }
                ))?;
                return Ok((false, totals));
            }
        }
    }
    unreachable!()
}
#[cfg(test)]
pub(super) fn operate(o: &options::Options, channel: &mut dyn Channel) -> io::Result<Outcome> {
    operate_streaming(o, channel, &mut |_| Ok(()))
}
pub(super) fn operate_streaming(
    o: &options::Options,
    channel: &mut dyn Channel,
    emit: &mut dyn FnMut(&str) -> io::Result<()>,
) -> io::Result<Outcome> {
    let mut state = State {
        logs: vec![],
        bytes: 0,
        emit,
    };
    if o.op == "run" || !o.apply {
        let end = match o.t1 {
            Some(v) => v,
            None => channel.now()?,
        };
        let (ok, totals) = sweep(o, channel, &mut state, "plan", end, String::new())?;
        if !ok {
            return Ok(Outcome {
                code: 1,
                logs: state.logs,
                totals: None,
            });
        }
        state.show(
            &format!(
                "plan {} [{}, {}]",
                o.id,
                values::display(o.t0),
                o.t1.map(values::display).unwrap_or("now".into())
            ),
            &totals,
        )?;
        state.say("(a dry run marks nothing, so an account with events on several days of the window is counted once per day)".into())?;
        if !o.apply {
            state.say(format!(
                "dry run: nothing was changed. Add --apply to {}.",
                o.op
            ))?;
            return Ok(Outcome {
                code: 0,
                logs: state.logs,
                totals: Some(totals),
            });
        }
    }
    if o.op == "open" || o.op == "close" {
        let r = channel.send(Command {
            op: o.op.clone(),
            id: o.id.clone(),
            t0: o.t0,
            t1: if o.op == "close" { o.t1 } else { None },
            cursor: String::new(),
            n: 1.0,
        })?;
        if r.body.is_null() {
            return Err(invalid("directory answered null JSON"));
        }
        let value = r
            .body
            .get("record")
            .filter(|v| !v.is_null())
            .or_else(|| r.body.get("error").filter(|v| !v.is_null()))
            .cloned()
            .unwrap_or(Value::String(String::new()));
        state.say(format!(
            "{} {}: {} {}",
            o.op,
            o.id,
            r.status,
            crate::release_artifacts::payload_json(&value)?
        ))?;
        return Ok(Outcome {
            code: if r.status == 200 { 0 } else { 1 },
            logs: state.logs,
            totals: None,
        });
    }
    let (ok, totals) = sweep(
        o,
        channel,
        &mut state,
        "run",
        o.t1.unwrap(),
        o.cursor.clone(),
    )?;
    state.show(&format!("run {}", o.id), &totals)?;
    let left = totals[7] + totals[10];
    if ok && left > 0.0 {
        state.say(format!("{} account(s) not finished (another mail was going out, or the incident mail failed): run the same command again later; it acts only on what is left.",values::display(left)))?
    }
    Ok(Outcome {
        code: if !ok {
            1
        } else if left > 0.0 {
            3
        } else {
            0
        },
        logs: state.logs,
        totals: Some(totals),
    })
}
