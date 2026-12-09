// SPDX-License-Identifier: MIT
use super::*;
const NODE_BINS: &[&str] = &[
    "node",
    "nodejs",
    "npm",
    "npx",
    "vite",
    "tsc",
    "tsx",
    "ts-node",
    "playwright",
    "wrangler",
    "cross-env",
];
fn base(word: &str) -> String {
    let word = word
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(word)
        .to_ascii_lowercase();
    word.strip_suffix(".cmd")
        .or_else(|| word.strip_suffix(".exe"))
        .or_else(|| word.strip_suffix(".bat"))
        .unwrap_or(&word)
        .to_string()
}
fn tokens(source: &str) -> Result<Vec<Vec<String>>, &'static str> {
    let mut parts = vec![];
    let mut words = vec![];
    let mut word = String::new();
    let mut quote = None;
    let mut active = false;
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
                continue;
            }
            if q == '"'
                && c == '\\'
                && chars
                    .peek()
                    .is_some_and(|n| matches!(n, '"' | '\\' | '$' | '`'))
            {
                word.push(chars.next().unwrap());
                continue;
            }
            if q == '"' && matches!(c, '$' | '`') {
                return Err("shell expansion/interpolation is unreviewed");
            }
            word.push(c);
            continue;
        }
        match c {
            '\'' | '"' => {
                quote = Some(c);
                active = true
            }
            '$' | '`' | '(' | ')' | '{' | '}' | '<' | '>' => {
                return Err("shell expansion/redirection/grouping is unreviewed")
            }
            '&' | '|' => {
                if chars.peek() != Some(&c) {
                    return Err("background/pipeline/invocation syntax is unreviewed");
                }
                chars.next();
                if active {
                    words.push(std::mem::take(&mut word));
                    active = false
                }
                if words.is_empty() {
                    return Err("empty shell clause");
                };
                parts.push(std::mem::take(&mut words));
            }
            ';' | '\n' => {
                if active {
                    words.push(std::mem::take(&mut word));
                    active = false
                }
                if !words.is_empty() {
                    parts.push(std::mem::take(&mut words));
                }
            }
            c if c.is_whitespace() => {
                if active {
                    words.push(std::mem::take(&mut word));
                    active = false
                }
            }
            '\\' if chars.peek().is_some_and(|n| {
                n.is_whitespace() || matches!(n, '\'' | '"' | '&' | '|' | ';')
            }) =>
            {
                word.push(chars.next().unwrap());
                active = true
            }
            _ => {
                word.push(c);
                active = true
            }
        }
    }
    if quote.is_some() {
        return Err("unterminated shell quote");
    }
    if active {
        words.push(word)
    }
    if !words.is_empty() {
        parts.push(words)
    }
    if parts.is_empty() {
        Err("empty command declaration")
    } else {
        Ok(parts)
    }
}
fn assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && name
                .bytes()
                .enumerate()
                .all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit()))
    })
}
pub(super) fn display(command: &Value) -> Value {
    let clauses = match command {
        Value::String(s) => match tokens(s) {
            Ok(v) => v,
            Err(_) => return json!("<unreviewed literal syntax; see source and receipt>"),
        },
        Value::Array(a) => vec![a
            .iter()
            .map(|v| v.as_str().unwrap_or("<nonliteral argument>").to_string())
            .collect()],
        _ => return json!("<nonliteral command; see source and receipt>"),
    };
    let mut redacted = false;
    let mut public = clauses.clone();
    for words in &mut public {
        let mut hide_next = false;
        for word in words {
            if hide_next {
                *word = "<redacted>".into();
                hide_next = false;
                redacted = true;
                continue;
            }
            if assignment(word) {
                let key = word.split_once('=').unwrap().0.to_string();
                *word = format!("{key}=<redacted>");
                redacted = true;
                continue;
            }
            let lower = word.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "--token"
                    | "--password"
                    | "--secret"
                    | "--api-key"
                    | "--authorization"
                    | "--credential"
            ) {
                hide_next = true;
            } else if [
                "--token=",
                "--password=",
                "--secret=",
                "--api-key=",
                "--authorization=",
                "--credential=",
            ]
            .iter()
            .any(|p| lower.starts_with(p))
            {
                let key = word.split_once('=').unwrap().0.to_string();
                *word = format!("{key}=<redacted>");
                redacted = true;
            }
        }
    }
    if redacted {
        json!({"redacted_clauses":public,"environment_or_credential_values_omitted":true})
    } else if command.is_array() {
        json!(public.remove(0))
    } else {
        command.clone()
    }
}
fn native(words: &[String]) -> bool {
    let Some(program) = words.first() else {
        return false;
    };
    let args = words.iter().skip(1).map(String::as_str).collect::<Vec<_>>();
    match base(program).as_str() {
        "bentoo"
            if matches!(
                program.replace('\\', "/").trim_end_matches(".exe"),
                "bentoo" | "tools/bentoo-cli/target/release/bentoo"
            ) =>
        {
            crate::native_tests::native_args(&args)
                || matches!(
                    args.as_slice(),
                    ["serve"]
                        | ["build", "--all"]
                        | ["build-checked", "--all"]
                        | ["check", "--all"]
                        | ["node-audit"]
                        | ["node-audit", "--json"]
                )
                || matches!(args.as_slice(),["build"|"check"|"typecheck","--app",a] if crate::serve::APPS.contains(a))
                || matches!(args.as_slice(),["dev","--app",a,"--host",host,"--port",port] if crate::serve::APPS.contains(a)
                && host.parse::<std::net::IpAddr>().is_ok_and(|a|a.is_loopback())
                && port.parse::<u16>().is_ok_and(|p|p==0||p>=1024))
                || matches!(args.as_slice(),["serve-dir","--dir",dir,"--host",host,"--port",port]
                if !dir.is_empty()
                && host.parse::<std::net::IpAddr>().is_ok_and(|a|a.is_loopback())
                && port.parse::<u16>().is_ok_and(|p|p>=1024))
        }
        "cargo" if matches!(program.as_str(), "cargo" | "cargo.exe") => {
            crate::native_tests::cargo_contract(&args).is_some()
                || crate::native_tests::gate_recipe(&words.join(" ")).is_some()
        }
        "nginx" if matches!(program.as_str(), "nginx" | "/usr/sbin/nginx") => matches!(
            args.as_slice(),
            [
                "-p",
                "/srv/bentoo/",
                "-c",
                "/etc/nginx/nginx.conf",
                "-g",
                "daemon off;"
            ]
        ),
        _ => false,
    }
}
pub(super) fn classify(command: &Value, cwd: &str, packages: &Packages) -> Value {
    let shell = command.is_string();
    let clauses = match command {
        Value::String(s) => tokens(s),
        Value::Array(args) => args
            .iter()
            .map(|v| v.as_str().map(str::to_owned).ok_or("nonliteral argv"))
            .collect::<Result<Vec<_>, _>>()
            .and_then(|a| {
                if a.is_empty() {
                    Err("empty argv")
                } else {
                    Ok(vec![a])
                }
            }),
        _ => Err("command must be literal text or argv"),
    };
    let clauses = match clauses {
        Ok(v) => v,
        Err(reason) => {
            return json!({"classification":"unreviewed","reason":reason,"execution_credit":false})
        }
    };
    let mut bindings = vec![];
    let mut all_native = true;
    let mut environment_prefix = false;
    for words in &clauses {
        let at = if shell {
            words.iter().take_while(|w| assignment(w)).count()
        } else {
            0
        };
        let args = &words[at..];
        environment_prefix |= at != 0;
        if args.is_empty() {
            all_native = false;
            continue;
        }
        let program = base(&args[0]);
        if NODE_BINS.contains(&program.as_str()) {
            bindings.push(json!({"program":args[0],"declared_node_cli":program,"locked_bins":packages.bin_evidence(cwd,&program),"claim":"literal Node/npm CLI declaration; package availability and execution are not certified"}));
        }
        all_native &= at == 0 && native(args);
    }
    json!({"classification":if !bindings.is_empty(){"node-bound"}else if all_native{"declared-native"}else{"unreviewed"},
        "reason":if !bindings.is_empty(){"literal executable requires Node"}else if all_native{"literal reviewed native command spelling; no physical tool or execution credit"}else{"command or wrapper is outside the finite reviewed native declarations"},
        "node_bindings":bindings,"environment_prefix_unreviewed":environment_prefix,"execution_credit":false})
}
