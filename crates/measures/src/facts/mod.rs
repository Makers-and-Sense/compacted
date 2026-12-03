//! Local event-level observations, for counting on this computer only.
mod artifacts;
mod prompt_words;
mod surface;
mod symbols;
use crate::{Corpus, SetupKind, setup, timestamp, tools};
use parsers::{Role, Turn};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::Write};
use symbols::Symbols;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn row(w: &mut impl Write, v: &Value) -> Result<()> {
    serde_json::to_writer(&mut *w, v)?;
    w.write_all(b"\n")?;
    Ok(())
}

fn role(r: Role) -> &'static str {
    match r {
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool_call",
        Role::ToolResult => "tool_result",
        Role::Event => "event",
        Role::UserShell => "user_shell",
    }
}

fn shape(v: &Value) -> Value {
    match v {
        Value::String(s) => json!(["string", s.len()]),
        Value::Array(a) => json!(["array", a.len()]),
        Value::Object(o) => json!(["object", o.len()]),
        Value::Bool(_) => json!(["boolean"]),
        Value::Number(_) => json!(["number"]),
        Value::Null => json!(["null"]),
    }
}

fn command(words: &[&str], sym: &mut Symbols) -> Option<Value> {
    let mut i = 0;
    while let Some(&s) = words.get(i) {
        if matches!(
            s,
            "env" | "command" | "sudo" | "time" | "exec" | "then" | "do"
        ) || s.split_once('=').is_some_and(|(k, _)| {
            !k.is_empty() && k.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric())
        }) {
            i += 1;
        } else {
            break;
        }
    }
    let name = words.get(i)?.rsplit(['/', '\\']).next()?;
    let mut args = words[i + 1..].iter().copied();
    let sub = if matches!(
        name,
        "git"
            | "cargo"
            | "npm"
            | "yarn"
            | "pnpm"
            | "bun"
            | "go"
            | "docker"
            | "swift"
            | "kubectl"
            | "uv"
            | "pip"
            | "gh"
            | "dotnet"
    ) {
        args.find(|s| !s.starts_with(['-', '+']))
            .and_then(symbols::operation)
    } else {
        None
    };
    Some(json!({"program":sym.id("program",name),"subcommand":sub,"argc":words.len()-i-1}))
}

fn observations(turn: &Turn, sym: &mut Symbols, cwd: Option<&str>, session: usize) -> Value {
    let name = turn
        .tool
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut data = json!({});
    if let Some(v) = &turn.tool_input {
        data["input_shape"] = shape(v);
        if let Some(o) = v.as_object() {
            data["fields"] = o
                .iter()
                .map(|(k, v)| json!([sym.id("argument", k), shape(v)]))
                .collect();
        }
    }
    if matches!(turn.role, Role::Tool | Role::UserShell) {
        let mut activity = tools::Activity::default();
        activity.observe(turn);
        let mut flags = Vec::new();
        for (flag, yes) in [
            ("edit_call", activity.edited),
            ("test_command", activity.tested),
            ("check_command", activity.checked),
            ("commit_command", activity.committed),
            ("push_command", activity.pushed),
            ("delegation", activity.delegations > 0),
        ] {
            if yes {
                flags.push(flag);
            }
        }
        if !flags.is_empty() {
            data["activity"] = json!(flags);
        }
        let mut cmds = Vec::new();
        tools::shell_programs(turn, &name, |words| {
            if let Some(c) = command(words, sym) {
                cmds.push(c)
            }
        });
        if !cmds.is_empty() {
            data["commands"] = Value::Array(cmds);
        }
        if let Some(v) = turn.tool_input.as_ref() {
            let rows = artifacts::collect(&name, v, sym, cwd, session);
            if !rows.is_empty() {
                data["artifacts"] = Value::Array(rows);
            }
            if name == "codemode" {
                let refs = surface::tool_refs(v, sym);
                if refs.as_array().is_some_and(|a| !a.is_empty()) {
                    data["code_tool_mentions"] = refs;
                }
            }
            if let Some(children) = v.get("tool_uses").and_then(Value::as_array) {
                let mut calls = Vec::new();
                for c in children {
                    if let Some(raw) = c.get("recipient_name").and_then(Value::as_str) {
                        let child = raw.strip_prefix("functions.").unwrap_or(raw);
                        let args = &c["parameters"];
                        calls.push(json!({"tool":sym.id("tool",child),"artifacts":artifacts::collect(&child.to_ascii_lowercase(),args,sym,cwd,session)}));
                    }
                }
                if !calls.is_empty() {
                    data["requested_children"] = calls.into();
                }
            }
            // These are native parameters, not an inference that a human chose the setting.
            if matches!(
                name.as_str(),
                "delegate" | "delegate_ctl" | "task" | "subagent" | "spawn_agent" | "agent"
            ) {
                for field in [
                    "backend",
                    "action",
                    "role",
                    "agent",
                    "model",
                    "thinking",
                    "context",
                    "runtime",
                    "mode",
                    "subagent_type",
                ] {
                    if let Some(s) = v.get(field).and_then(Value::as_str) {
                        data["delegation_parameters"][field] = sym
                            .id(
                                if field == "model" {
                                    "model"
                                } else {
                                    "delegate_parameter"
                                },
                                s,
                            )
                            .into();
                    }
                }
            }
        }
    }
    let mut setup_refs = Vec::new();
    setup::observations(turn, |kind, name, basis| {
        let k = match kind {
            SetupKind::Skill => "skill",
            SetupKind::ToolServer => "tool_server",
            SetupKind::CustomAgent => "agent_role",
        };
        setup_refs.push(json!({"kind":k,"item":sym.id(k,name),"basis":basis}));
    });
    if !setup_refs.is_empty() {
        data["setup"] = Value::Array(setup_refs);
    }
    data
}

/// Preserve normalized events. Only the private, collection-wide word ranking emits prompt vocabulary.
pub fn write(corpus: &Corpus, out: &mut impl Write) -> Result<u64> {
    let mut symbols = Symbols::default();
    let mut n = 0;
    let x = &corpus.parser_exclusions;
    let s = &corpus.selection_exclusions;
    row(
        out,
        &json!({"row":"collection","schema":"compacted.local-facts/1","version":env!("CARGO_PKG_VERSION"),"sessions":corpus.sessions().len(),"excluded":{"single_prompt":x.single_prompt,"subagent":x.subagent,"fork_copy":x.fork_copy,"scripted":x.scripted,"templated":x.templated,"injected":x.injected,"non_human":x.non_human,"project":s.projects,"date":s.dates}}),
    )?;
    for (idx, session) in corpus.sessions().iter().enumerate() {
        let sid = idx + 1;
        let cwd = session.working_directory.as_deref();
        let source = format!(
            "{:x}",
            Sha256::new()
                .chain_update(session.harness)
                .chain_update([0])
                .chain_update(&session.id)
                .finalize()
        );
        row(
            out,
            &json!({"row":"session","session":sid,"source_key":source,"harness":session.harness,"project":cwd.map(|v|symbols.id("project",v)),"account":session.account_id.as_deref().map(|v|symbols.id("account",v)),"events":session.turns.len(),"child_sessions":session.child_sessions}),
        )?;
        let mut ids = HashMap::<&str, usize>::new();
        let mut user = None;
        for (idx, t) in session.turns.iter().enumerate() {
            let seq = idx + 1;
            if t.role == Role::User {
                user = Some(seq);
            }
            let call = t.tool_id.as_deref().map(|key| {
                let next = ids.len() + 1;
                *ids.entry(key).or_insert(next)
            });
            let time = t
                .timestamp
                .as_deref()
                .map(timestamp)
                .transpose()?
                .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true));
            let mut e = observations(t, &mut symbols, cwd, sid);
            e["row"] = "event".into();
            e["session"] = sid.into();
            e["seq"] = seq.into();
            e["role"] = role(t.role).into();
            e["utc"] = json!(time);
            e["user_seq"] = json!(user);
            if let Some(call) = call {
                e["call"] = call.into();
            }
            if let Some(s) = &t.tool {
                e["tool"] = symbols.id("tool", s).into();
            }
            if let Some(s) = &t.model {
                e["model"] = symbols.id("model", s).into();
            }
            if let Some(s) = &t.result {
                e["status"] = symbols.id("status", s).into();
            }
            if let Some(c) = t.exit_code {
                e["exit_code"] = c.into();
            }
            for (key, value) in [
                ("fresh_input", t.input_tokens),
                ("cache_read", t.cached_tokens),
                ("cache_write", t.cache_write_tokens),
                ("output", t.output_tokens),
            ] {
                if let Some(n) = value {
                    e["tokens"][key] = n.into();
                }
            }
            if let Some(text) = &t.text {
                let mentions = surface::mentions(text);
                if mentions.as_array().is_some_and(|v| !v.is_empty()) {
                    e["literal_topics"] = mentions;
                }
                e["text_shape"] = json!({"bytes":text.len(),"chars":text.chars().count(),"lines":text.lines().count(),"words":text.split_whitespace().count(),"question_marks":text.matches('?').count(),"fence_markers":text.matches("```").count()});
            }
            for (key, on) in [
                ("attachment", t.has_attachment),
                ("compaction", t.compacted),
                ("interruption", t.interrupted),
            ] {
                if on {
                    e[key] = true.into();
                }
            }
            if !t.telemetry.is_empty() {
                e["native"] = json!(t.telemetry);
            }
            row(out, &e)?;
            n += 1;
        }
    }
    for words in prompt_words::collect(corpus) {
        row(out, &words)?;
    }
    let size = symbols.len();
    for entry in symbols.rows() {
        row(out, &entry)?;
    }
    row(
        out,
        &json!({"row":"end","sessions":corpus.sessions().len(),"events":n,"symbols":size}),
    )?;
    Ok(n)
}
