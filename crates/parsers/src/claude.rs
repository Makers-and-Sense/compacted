mod typed;
use super::*;
use std::collections::{BTreeMap, HashSet};
use typed::TypedInputs;

const ENVELOPES: &[&str] = &[
    "system-reminder",
    "local-command-caveat",
    "local-command-stdout",
    "local-command-stderr",
    "command-name",
    "command-message",
    "command-args",
    "bash-input",
    "bash-stdout",
    "bash-stderr",
    "task-notification",
    "artifact",
    "user-prompt-submit-hook",
];

struct Conversation {
    session: Session,
    started_by_sdk: Option<bool>,
    typed: TypedInputs,
    assistant: HashMap<String, usize>,
    tools: HashSet<String>,
    users: HashSet<String>,
}

fn sdk_label(s: &str) -> bool {
    s == "sdk" || s.starts_with("sdk-") || s.starts_with("sdk_") || s == "agent-sdk"
}

/// Parse Claude Code JSONL, not a Claude Agent SDK message stream. Exclude
/// subagent stores and script-started sessions before including human evidence.
pub fn parse_claude(path: impl AsRef<Path>) -> Result<ParseOutput, ParseError> {
    let path = path.as_ref();
    parse_store(&[path.to_owned()], &[], false, HashSet::new())
}

pub(super) fn parse_store(
    paths: &[std::path::PathBuf],
    ledgers: &[std::path::PathBuf],
    discover: bool,
    mut blocked: HashSet<String>,
) -> Result<ParseOutput, ParseError> {
    let mut out = ParseOutput::default();
    let mut groups = BTreeMap::<_, Conversation>::new();
    let mut children = HashSet::new();
    for path in paths {
        if discovery::nested(path, "claude")
            || path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|s| s.starts_with("agent-"))
        {
            out.exclusions.subagent += 1;
            continue;
        }
        for record in records(path)? {
            let Some(row) = out.native_row(record, discover)? else {
                continue;
            };
            let record_type = kind(&row);
            let is_boundary =
                record_type == "system" && string(&row, "subtype") == Some("compact_boundary");
            if !is_boundary && !matches!(record_type, "user" | "assistant") {
                continue;
            }
            let id = string(&row, "sessionId")
                .ok_or(ParseError::Schema("missing Claude Code session ID"))?;
            if flag(&row, "isSidechain") || string(&row, "agentId").is_some() {
                // A sidechain may reuse its parent's sessionId; prefer its own agent ID.
                blocked.insert(id.to_owned());
                if let Some(agent) = string(&row, "agentId") {
                    out.child_links
                        .insert(("claude-code", id.to_owned(), agent.to_owned()));
                }
                if children.insert(string(&row, "agentId").unwrap_or(id).to_owned()) {
                    out.exclusions.subagent += 1;
                }
                continue;
            }
            let conv = groups.entry(id.to_owned()).or_insert_with(|| Conversation {
                session: Session::new(id, "claude-code", account(&row), string(&row, "cwd")),
                typed: TypedInputs::default(),
                started_by_sdk: None,
                assistant: HashMap::new(),
                tools: HashSet::new(),
                users: HashSet::new(),
            });
            if conv.started_by_sdk == Some(true) {
                continue;
            }
            conv.session.note_account(account(&row));
            conv.session.note_directory(string(&row, "cwd"));
            let timestamp = string(&row, "timestamp");
            if is_boundary || flag(&row, "isCompactSummary") {
                if is_boundary || !conv.session.turns.last().is_some_and(|turn| turn.compacted) {
                    let mut turn = Turn::new(Role::Event, timestamp);
                    turn.compacted = true;
                    conv.session.turns.push(turn);
                }
                continue;
            }
            let msg = row
                .get("message")
                .filter(|m| m.is_object())
                .ok_or(ParseError::Schema("missing Claude Code message object"))?;
            let content = &msg["content"];
            if record_type == "assistant" {
                // Key by API message ID, not the transcript line UUID. Claude can log
                // multiple content fragments with revised cumulative usage for one call.
                let key = string(msg, "id").or_else(|| string(&row, "uuid"));
                let i = if let Some(&i) = key.and_then(|key| conv.assistant.get(key)) {
                    i
                } else {
                    let i = conv.session.turns.len();
                    conv.session
                        .turns
                        .push(Turn::new(Role::Assistant, timestamp));
                    if let Some(key) = key {
                        conv.assistant.insert(key.to_owned(), i);
                    }
                    i
                };
                let turn = &mut conv.session.turns[i];
                if let Some(text) = content_text(content, &["text"]) {
                    match turn.text.as_ref() {
                        None => turn.text = Some(text),
                        Some(old) if text.starts_with(old) => turn.text = Some(text),
                        Some(old) if old.starts_with(&text) || old.ends_with(&text) => {}
                        Some(_) => join_text(&mut turn.text, &text),
                    }
                }
                if let Some(model) = string(msg, "model") {
                    turn.model = Some(model.to_owned());
                }
                turn.block_counts(content);
                turn.state("stop_reason", string(msg, "stop_reason"));
                let usage = &msg["usage"];
                turn.state("service_tier", string(usage, "service_tier"));
                for (path, key) in [
                    (
                        "/cache_creation/ephemeral_5m_input_tokens",
                        "cache_write_5m_tokens",
                    ),
                    (
                        "/cache_creation/ephemeral_1h_input_tokens",
                        "cache_write_1h_tokens",
                    ),
                    (
                        "/server_tool_use/web_search_requests",
                        "web_search_requests",
                    ),
                    ("/server_tool_use/web_fetch_requests", "web_fetch_requests"),
                ] {
                    if let Some(v) = usage.pointer(path) {
                        turn.numeric(key, v);
                    }
                }
                turn.input_tokens = number(usage, "input_tokens").or(turn.input_tokens);
                turn.cached_tokens =
                    number(usage, "cache_read_input_tokens").or(turn.cached_tokens);
                turn.cache_write_tokens =
                    number(usage, "cache_creation_input_tokens").or(turn.cache_write_tokens);
                turn.output_tokens = number(usage, "output_tokens").or(turn.output_tokens);
                for part in blocks(content).filter(|part| kind(part) == "tool_use") {
                    let id = string(part, "id");
                    if id.is_none_or(|id| conv.tools.insert(id.to_owned())) {
                        conv.session.turns.push(tool_event(
                            Role::Tool,
                            timestamp,
                            string(part, "name"),
                            id,
                            part.get("input"),
                        ));
                    }
                }
                continue;
            }
            if string(&row, "uuid").is_some_and(|uuid| !conv.users.insert(uuid.to_owned())) {
                continue;
            }
            let mut tool_result = false;
            for part in blocks(content).filter(|part| kind(part) == "tool_result") {
                tool_result = true;
                let mut turn = tool_event(
                    Role::ToolResult,
                    timestamp,
                    None,
                    string(part, "tool_use_id"),
                    None,
                );
                turn.output_size(&part["content"]);
                turn.result = tool_status(part.get("is_error").and_then(Value::as_bool));
                conv.session.turns.push(turn);
            }
            if tool_result {
                out.exclusions.non_human += 1;
                continue;
            }
            let text = content_text(content, &["text"]);
            if text.as_deref().is_some_and(|text| {
                matches!(
                    text.trim(),
                    "[Request interrupted by user]" | "[Request interrupted by user for tool use]"
                )
            }) {
                let mut turn = Turn::new(Role::Event, timestamp);
                turn.interrupted = true;
                conv.session.turns.push(turn);
                continue;
            }
            let source = string(&row, "promptSource");
            let origin = row.pointer("/origin/kind").and_then(Value::as_str);
            if flag(&row, "isMeta")
                || source == Some("system")
                || origin == Some("system")
                || text.as_deref().is_some_and(|text| {
                    text.starts_with("This session is being continued from a previous conversation")
                })
            {
                out.exclusions.injected += 1;
                continue;
            }
            let mut turn = Turn::new(Role::User, timestamp);
            turn.text = human_text(text, ENVELOPES, &[], &mut out.exclusions);
            turn.block_counts(content);
            turn.state("input_modality", string(&row, "inputModality"));
            turn.has_attachment =
                blocks(content).any(|part| matches!(kind(part), "image" | "document"));
            if turn.text.is_none() && !turn.has_attachment {
                continue;
            }
            let sdk = [source, origin, string(&row, "entrypoint")]
                .into_iter()
                .flatten()
                .any(sdk_label)
                || matches!(origin, Some("agent" | "script"));
            if sdk {
                if conv.started_by_sdk.is_none() {
                    conv.started_by_sdk = Some(true);
                    out.exclusions.scripted += 1;
                } else {
                    out.exclusions.non_human += 1;
                }
            } else if origin.is_some_and(|origin| origin != "human") {
                out.exclusions.non_human += 1;
            } else {
                conv.started_by_sdk = Some(false);
                if !ledgers.is_empty() {
                    conv.typed.transcript(&row);
                }
                conv.session.turns.push(turn);
            }
        }
    }
    if !ledgers.is_empty() {
        add_cli_history(&mut groups, ledgers, &blocked)?;
    }
    for mut conv in groups.into_values() {
        if conv.started_by_sdk == Some(false) {
            conv.session.matched_typed_inputs = conv.typed.matched();
            out.include(conv.session);
        }
    }
    Ok(out)
}

fn from_cli(t: &Turn) -> bool {
    t.telemetry.contains_key("cli_input_history")
}
fn time(t: &Turn) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    t.timestamp
        .as_deref()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
}
fn keep_input(session: &Session) -> impl Fn(&Turn) -> bool + use<> {
    let native_days: HashSet<_> = session
        .turns
        .iter()
        .filter(|t| t.role == Role::User && !from_cli(t))
        .filter_map(time)
        .map(|t| t.to_utc().date_naive())
        .collect();
    move |t| {
        !from_cli(t) || time(t).is_none_or(|ts| !native_days.contains(&ts.to_utc().date_naive()))
    }
}

pub(super) fn can_vote(session: &Session) -> bool {
    session
        .turns
        .iter()
        .filter(|t| t.role == Role::User)
        .filter(|t| !from_cli(t))
        .nth(1)
        .is_some()
        || session.turns.iter().any(from_cli) && {
            let keep = keep_input(session);
            session
                .turns
                .iter()
                .filter(|t| t.role == Role::User && keep(t))
                .nth(1)
                .is_some()
        }
}

pub(super) fn resolve_cli_history(session: &mut Session) {
    if !session.turns.iter().any(from_cli) {
        return;
    }
    session.turns.retain(keep_input(session));
    session.turns.sort_by_cached_key(time);
}

// Keep possible fallback inputs until AFTER corpus-wide template filtering.
fn add_cli_history(
    groups: &mut BTreeMap<String, Conversation>,
    paths: &[std::path::PathBuf],
    blocked: &HashSet<String>,
) -> Result<(), ParseError> {
    use chrono::{DateTime, SecondsFormat};
    let mut seen = HashSet::new();
    for path in paths {
        for row in records(path)? {
            let r = row?;
            let (Some(id), Some(ms), Some(text)) = (
                string(&r, "sessionId"),
                r["timestamp"].as_i64(),
                string(&r, "display"),
            ) else {
                continue;
            };
            if blocked.contains(id)
                && groups
                    .get(id)
                    .is_none_or(|g| g.started_by_sdk != Some(false))
            {
                continue;
            }
            let t = DateTime::from_timestamp_millis(ms)
                .ok_or(ParseError::Schema("invalid Claude history timestamp"))?;
            if let Some(c) = groups.get_mut(id) {
                c.session.note_directory(string(&r, "project"));
                c.typed.ledger(text, ms, &r["pastedContents"]);
            }
            // A ledger records terminal submissions too. A slash command alone is
            // not evidence of a model prompt. Do not let /status manufacture a second turn.
            let mut words = text.split_whitespace();
            let Some(first) = words.next() else { continue };
            if let Some(cmd) = first.strip_prefix('/')
                && (matches!(
                    cmd,
                    "status"
                        | "exit"
                        | "quit"
                        | "clear"
                        | "login"
                        | "logout"
                        | "model"
                        | "resume"
                        | "help"
                        | "cost"
                        | "context"
                        | "permissions"
                ) || words.next().is_none()
                    && !cmd.is_empty()
                    && cmd
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_:".contains(&b)))
            {
                continue;
            }
            if !seen.insert((id.to_owned(), ms, text.to_owned())) {
                continue;
            }
            let c = groups.entry(id.to_owned()).or_insert_with(|| Conversation {
                session: Session::new(id, "claude-code", None, string(&r, "project")),
                typed: TypedInputs::default(),
                started_by_sdk: None,
                assistant: HashMap::new(),
                tools: HashSet::new(),
                users: HashSet::new(),
            });
            if c.started_by_sdk == Some(true) {
                continue;
            }
            c.started_by_sdk = Some(false);
            let mut u = Turn::new(
                Role::User,
                Some(&t.to_rfc3339_opts(SecondsFormat::Millis, true)),
            );
            u.text = Some(text.to_owned());
            u.telemetry.insert("cli_input_history", true.into());
            c.session.turns.push(u);
        }
    }
    Ok(())
}
