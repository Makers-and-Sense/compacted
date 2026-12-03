use super::*;
pub(super) mod v2;
use rusqlite::{Connection, OpenFlags, OptionalExtension};

fn usage(tokens: &Value) -> [Option<u64>; 4] {
    [
        number(tokens, "input"),
        number(&tokens["cache"], "read"),
        number(&tokens["cache"], "write"),
        number(tokens, "output"),
    ]
}

/// Read a single v1 OpenCode session from a consistent, read-only SQLite snapshot.
/// Roles and part kinds are JSON fields, not SQL columns.
pub fn parse_opencode(path: impl AsRef<Path>, selected: &str) -> Result<ParseOutput, ParseError> {
    let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = db.transaction()?;
    parse_v1(&tx, selected)
}

pub(super) fn parse_v1(
    tx: &rusqlite::Transaction<'_>,
    selected: &str,
) -> Result<ParseOutput, ParseError> {
    let (parent, directory): (Option<String>, String) = tx
        .query_row(
            "SELECT parent_id, directory FROM session WHERE id = ?1",
            [selected],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or(ParseError::Schema("selected OpenCode session not found"))?;
    let mut out = ParseOutput::default();
    if let Some(parent) = parent {
        out.child_links
            .insert(("opencode", parent, selected.to_owned()));
        out.exclusions.subagent = 1;
        return Ok(out);
    }

    let mut messages = tx.prepare(
        "SELECT id, time_created, data FROM message WHERE session_id = ?1 ORDER BY time_created, id"
    )?;
    let mut message_rows = messages.query([selected])?;
    let mut parts = tx.prepare(
        "SELECT time_created, data FROM part WHERE message_id = ?1 AND session_id = ?2 ORDER BY time_created, id"
    )?;
    let mut session = Session::new(selected, "opencode", None, Some(&directory));
    while let Some(row) = message_rows.next()? {
        let id = row
            .get_ref(0)?
            .as_str()
            .map_err(|_| ParseError::Schema("invalid OpenCode message ID"))?;
        let time = row.get::<_, i64>(1)?.to_string();
        let raw = row
            .get_ref(2)?
            .as_str()
            .map_err(|_| ParseError::Schema("invalid OpenCode message data"))?;
        let message = object(raw)?;
        session.note_account(account(&message));
        let role = match string(&message, "role") {
            Some("user") => Role::User,
            Some("assistant") => Role::Assistant,
            _ => return Err(ParseError::Schema("invalid OpenCode message role")),
        };
        let mut turn = Turn::new(role, Some(&time));
        let mut events = Vec::new();
        let mut measured = None;
        if role == Role::Assistant {
            turn.model = model(string(&message, "providerID"), string(&message, "modelID"));
            turn.numeric("cost_total", &message["cost"]);
            turn.numeric("reasoning_tokens", &message["tokens"]["reasoning"]);
            turn.numeric("completed_ms", &message["time"]["completed"]);
            turn.state("stop_reason", string(&message, "finish"));
            turn.interrupted = message.pointer("/error/name").and_then(Value::as_str)
                == Some("MessageAbortedError");
        } else {
            let selected_model = &message["model"];
            turn.model = model(
                string(selected_model, "providerID"),
                string(selected_model, "modelID"),
            );
        }

        let mut part_rows = parts.query([id, selected])?;
        while let Some(p) = part_rows.next()? {
            let raw = p
                .get_ref(1)?
                .as_str()
                .map_err(|_| ParseError::Schema("invalid OpenCode part data"))?;
            let part = object(raw)?;
            if flag(&part, "synthetic") || flag(&part, "ignored") {
                out.exclusions.injected += 1;
                continue;
            }
            match kind(&part) {
                "text" => {
                    let text = part
                        .get("text")
                        .and_then(Value::as_str)
                        .ok_or(ParseError::Schema("missing OpenCode text part content"))?;
                    join_text(&mut turn.text, text);
                }
                "file" if role == Role::User => turn.has_attachment = true,
                "tool" if role == Role::Assistant => {
                    let ts = p.get::<_, i64>(0)?.to_string();
                    let state = &part["state"];
                    let mut tool = tool_event(
                        Role::Tool,
                        Some(&ts),
                        string(&part, "tool"),
                        string(&part, "callID"),
                        state.get("input"),
                    );
                    tool.output_size(&state["output"]);
                    tool.numeric("started_ms", &state["time"]["start"]);
                    tool.numeric("completed_ms", &state["time"]["end"]);
                    tool.result = string(state, "status").map(str::to_owned);
                    tool.exit_code = state.pointer("/metadata/exit").and_then(Value::as_i64);
                    events.push(tool);
                }
                "step-finish" if role == Role::Assistant => {
                    let step = usage(&part["tokens"]);
                    if step.iter().any(Option::is_some) {
                        measured = Some(measured.map_or(step, |prior: [Option<u64>; 4]| {
                            std::array::from_fn(|i| {
                                prior[i].zip(step[i]).and_then(|(a, b)| a.checked_add(b))
                            })
                        }));
                    }
                }
                "compaction" => {
                    let ts = p.get::<_, i64>(0)?.to_string();
                    let mut event = Turn::new(Role::Event, Some(&ts));
                    event.compacted = true;
                    events.push(event);
                }
                "" => return Err(ParseError::Schema("missing OpenCode part type")),
                _ => {}
            }
        }
        if role == Role::Assistant {
            // An assistant row exists before inference with zero-filled counters.
            // Prefer reported steps (also persisted before the message update).
            let counts = measured.unwrap_or_else(|| {
                let legacy = usage(&message["tokens"]);
                if legacy.iter().flatten().any(|&n| n > 0) {
                    legacy
                } else {
                    [None; 4]
                }
            });
            [
                turn.input_tokens,
                turn.cached_tokens,
                turn.cache_write_tokens,
                turn.output_tokens,
            ] = counts;
        }
        if role == Role::Assistant || turn.text.is_some() || turn.has_attachment {
            session.turns.push(turn);
        }
        session.turns.extend(events);
    }
    out.include(session);
    Ok(out)
}
