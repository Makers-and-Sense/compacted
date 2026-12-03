use super::*;
use rusqlite::Transaction;

pub(crate) fn parse(
    tx: &Transaction<'_>,
    selected: &str,
) -> Result<Option<ParseOutput>, ParseError> {
    let session = tx
        .query_row(
            "SELECT parent_id, fork_session_id IS NOT NULL, directory
         FROM session_v2 WHERE id = ?1",
            [selected],
            |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?;
    let Some((child, fork, directory)) = session else {
        return Ok(None);
    };
    let mut out = ParseOutput::default();
    if let Some(parent) = child {
        out.child_links
            .insert(("opencode", parent, selected.to_owned()));
        out.exclusions.subagent = 1;
        return Ok(Some(out));
    }
    let mut session = Session::new(selected, "opencode", None, Some(&directory));
    let mut stmt = tx.prepare(
        "SELECT id, type, seq, time_created, data FROM session_message
         WHERE session_id = ?1 ORDER BY seq",
    )?;
    let mut rows = stmt.query([selected])?;
    while let Some(row) = rows.next()? {
        let id = row
            .get_ref(0)?
            .as_str()
            .map_err(|_| ParseError::Schema("invalid OpenCode V2 message ID"))?;
        let kind = row
            .get_ref(1)?
            .as_str()
            .map_err(|_| ParseError::Schema("invalid OpenCode V2 message type"))?;
        if fork && copied(id, row.get(2)?) {
            if matches!(
                kind,
                "user" | "assistant" | "shell" | "skill" | "compaction"
            ) {
                out.exclusions.fork_copy += 1;
            }
            continue;
        }
        match kind {
            "synthetic" | "system" => {
                out.exclusions.injected += 1;
                continue;
            }
            "agent-switched" | "model-switched" | "location-switched" => continue,
            _ => {}
        }
        let at = row.get::<_, i64>(3)?.to_string();
        let raw = row
            .get_ref(4)?
            .as_str()
            .map_err(|_| ParseError::Schema("invalid OpenCode V2 message data"))?;
        let message = object(raw)?;
        session.note_account(account(&message));
        match kind {
            "user" => {
                let text = message["text"]
                    .as_str()
                    .ok_or(ParseError::Schema("missing OpenCode V2 user text"))?;
                let mut turn = Turn::new(Role::User, Some(&at));
                join_text(&mut turn.text, text);
                turn.has_attachment = message["files"]
                    .as_array()
                    .is_some_and(|files| !files.is_empty());
                turn.skills = blocks(&message["skills"])
                    .filter_map(|skill| string(skill, "name").map(str::to_owned))
                    .collect();
                if turn.text.is_some() || turn.has_attachment {
                    session.turns.push(turn);
                }
            }
            "assistant" => assistant(&mut session, &message, &at)?,
            "shell" => {
                let mut turn = tool_event(
                    Role::UserShell,
                    Some(&at),
                    Some("shell"),
                    string(&message, "shellID"),
                    message.get("command"),
                );
                turn.exit_code = message["exit"].as_i64();
                turn.result = string(&message, "status").map(str::to_owned);
                session.turns.push(turn);
            }
            "skill" => {
                let mut turn = Turn::new(Role::Event, Some(&at));
                if let Some(name) = string(&message, "name") {
                    turn.skills.push(name.to_owned());
                }
                session.turns.push(turn);
            }
            "compaction" => {
                let mut turn = Turn::new(Role::Event, Some(&at));
                turn.compacted = true;
                turn.model = v2_model(&message);
                record_usage(&mut turn, &message["tokens"]);
                session.turns.push(turn);
            }
            "idle" => {
                let mut turn = Turn::new(Role::Event, Some(&at));
                turn.interrupted = string(&message, "outcome") == Some("interrupted");
                session.turns.push(turn);
            }
            _ => return Err(ParseError::Schema("unsupported OpenCode V2 message type")),
        }
    }
    out.include(session);
    Ok(Some(out))
}

// The native V2 fork projector preserves seq and assigns copied rows
// `msg_<fork event id>_<seq>`. It does not reuse the original message ID.
fn copied(id: &str, seq: i64) -> bool {
    id.strip_prefix("msg_")
        .and_then(|id| id.rsplit_once('_'))
        .is_some_and(|(event, original_seq)| {
            !event.is_empty()
                && event.bytes().all(|b| b.is_ascii_alphanumeric())
                && original_seq.parse::<i64>() == Ok(seq)
        })
}

fn v2_model(message: &Value) -> Option<String> {
    model(
        string(&message["model"], "providerID"),
        string(&message["model"], "id"),
    )
}

fn record_usage(turn: &mut Turn, tokens: &Value) {
    // V2 zero-fills missing provider usage even for a completed response.
    let mut counts = usage(tokens);
    counts[3] = counts[3].and_then(|n| n.checked_add(number(tokens, "reasoning").unwrap_or(0)));
    if counts.iter().flatten().any(|&n| n > 0) || number(tokens, "reasoning").is_some_and(|n| n > 0)
    {
        [
            turn.input_tokens,
            turn.cached_tokens,
            turn.cache_write_tokens,
            turn.output_tokens,
        ] = counts;
    }
}

fn assistant(session: &mut Session, message: &Value, at: &str) -> Result<(), ParseError> {
    let mut turn = Turn::new(Role::Assistant, Some(at));
    turn.model = v2_model(message);
    record_usage(&mut turn, &message["tokens"]);
    let content = message["content"]
        .as_array()
        .ok_or(ParseError::Schema("missing OpenCode V2 assistant content"))?;
    let mut tools = Vec::new();
    for part in content {
        match kind(part) {
            "text" => {
                let text = part["text"]
                    .as_str()
                    .ok_or(ParseError::Schema("missing OpenCode V2 assistant text"))?;
                join_text(&mut turn.text, text);
            }
            "tool" => {
                let ts = number(&part["time"], "ran")
                    .or_else(|| number(&part["time"], "created"))
                    .map(|time| time.to_string());
                let state = &part["state"];
                let mut tool = tool_event(
                    Role::Tool,
                    ts.as_deref().or(Some(at)),
                    string(part, "name"),
                    string(part, "id"),
                    state.get("input"),
                );
                tool.result = string(state, "status").map(str::to_owned);
                tool.exit_code = state.pointer("/metadata/exit").and_then(Value::as_i64);
                tools.push(tool);
            }
            "reasoning" => {}
            _ => {
                return Err(ParseError::Schema(
                    "unsupported OpenCode V2 assistant content type",
                ));
            }
        }
    }
    session.turns.push(turn);
    session.turns.extend(tools);
    Ok(())
}
