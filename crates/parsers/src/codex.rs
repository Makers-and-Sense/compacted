use super::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum UserSource {
    Response,
    ItemCompleted,
    Event,
}

struct Conversation {
    session: Session,
    turns: Vec<(Option<(UserSource, bool)>, Turn)>,
    user_source: Option<UserSource>,
    model: Option<String>,
    total: Option<[Option<u64>; 4]>,
}

fn provenance(meta: &Value, e: &mut Exclusions) -> bool {
    let source = &meta["source"];
    let origin = string(meta, "originator").unwrap_or_default();
    if source.get("subagent").is_some()
        || source.as_str() == Some("subagent")
        || string(meta, "parent_thread_id").is_some()
        || string(meta, "thread_source") == Some("subagent")
    {
        e.subagent += 1;
        return false;
    }
    let scripted = |name: &str| {
        name.split(['_', '-', ' '])
            .any(|part| matches!(part, "sdk" | "exec" | "acp" | "acpx" | "mcp"))
    };
    if source.get("internal").is_some()
        || source.as_str().is_some_and(scripted)
        || string(source, "custom").is_some_and(scripted)
        || scripted(origin)
    {
        e.scripted += 1;
        return false;
    }
    true
}

impl Conversation {
    fn push(&mut self, turn: Turn) {
        self.turns.push((None, turn));
    }

    fn user(
        &mut self,
        source: UserSource,
        mut turn: Turn,
        text: Option<String>,
        attachment: bool,
        stripped_context: bool,
    ) {
        if self.user_source.is_some_and(|previous| previous > source) {
            return;
        }
        self.user_source = Some(source);
        turn.text = text;
        turn.has_attachment = attachment;
        self.turns.push((Some((source, stripped_context)), turn));
    }

    fn finish(mut self, out: &mut ParseOutput) {
        self.session
            .turns
            .extend(self.turns.into_iter().filter_map(|(source, mut turn)| {
                if let Some((source, stripped_context)) = source {
                    if Some(source) != self.user_source {
                        return None;
                    }
                    out.exclusions.injected += u64::from(stripped_context);
                    turn.text = turn.text.filter(|text| !text.trim().is_empty());
                    if turn.text.is_none() && !turn.has_attachment {
                        return None;
                    }
                }
                Some(turn)
            }));
        out.include(self.session);
    }
}

// Codex puts generated context in user-role input_text blocks in the response
// history. Recognize complete blocks before joining; their bodies are verbatim.
fn is_response_context(text: &str) -> bool {
    const ENVELOPES: &[(&str, &str)] = &[
        ("<environment_context>", "</environment_context>"),
        ("<user_instructions>", "</user_instructions>"),
        ("<subagent_notification>", "</subagent_notification>"),
        ("<turn_aborted>", "</turn_aborted>"),
        ("<user_shell_command>", "</user_shell_command>"),
    ];
    let text = text.trim();
    ENVELOPES
        .iter()
        .any(|(open, close)| text.starts_with(open) && text.ends_with(close))
        || text
            .strip_prefix("# AGENTS.md instructions")
            .and_then(|rest| rest.split_once("\n\n<INSTRUCTIONS>\n"))
            .is_some_and(|(heading, body)| {
                (heading.is_empty() || heading.starts_with(" for ") && !heading.contains('\n'))
                    && body.ends_with("</INSTRUCTIONS>")
            })
}

fn response_user_text(content: &Value) -> (Option<String>, bool) {
    let mut text = None;
    let mut stripped_context = false;
    for block in content.as_str().into_iter().chain(
        blocks(content)
            .filter(|part| matches!(kind(part), "input_text" | "text"))
            .filter_map(|part| string(part, "text")),
    ) {
        if is_response_context(block) {
            stripped_context = true;
        } else {
            join_text(&mut text, block);
        }
    }
    (text, stripped_context)
}

fn token_counts(usage: &Value) -> [Option<u64>; 4] {
    [
        number(usage, "input_tokens"),
        number(usage, "cached_input_tokens"),
        number(usage, "cache_write_input_tokens"),
        number(usage, "output_tokens"),
    ]
}
fn attachments(msg: &Value) -> bool {
    ["images", "local_images", "file_ids", "audios"]
        .iter()
        .any(|field| {
            msg.get(field)
                .and_then(Value::as_array)
                .is_some_and(|list| !list.is_empty())
        })
        || blocks(&msg["content"]).any(|part| matches!(kind(part), "input_image" | "input_audio"))
}
fn exit_code(output: &Value) -> Option<i64> {
    if let Some(code) = output.get("exit_code").and_then(Value::as_i64) {
        return Some(code);
    }
    let text = output.as_str().or_else(|| string(output, "output"))?;
    if let Ok(json) = serde_json::from_str::<Value>(text)
        && let Some(code) = json.get("exit_code").and_then(Value::as_i64)
    {
        return Some(code);
    }
    text.lines().find_map(|line| {
        line.strip_prefix("Process exited with code ")
            .or_else(|| line.strip_prefix("Exit code: "))?
            .trim()
            .parse()
            .ok()
    })
}

/// Parse Codex rollout JSONL. Provenance and choice of user representation
/// reset at each session_meta. A native user event outranks a replayed response item.
pub fn parse_codex(path: impl AsRef<Path>) -> Result<ParseOutput, ParseError> {
    parse_store(path.as_ref(), false)
}

pub(super) fn parse_store(path: &Path, discover: bool) -> Result<ParseOutput, ParseError> {
    if discovery::nested(path, "codex") {
        let mut out = ParseOutput::default();
        out.exclusions.subagent = 1;
        return Ok(out);
    }
    let mut out = ParseOutput::default();
    let mut current: Option<Conversation> = None;
    let mut has_header = false;
    for record in records(path)? {
        let Some(row) = out.native_row(record, discover)? else {
            continue;
        };
        let timestamp = string(&row, "timestamp");
        let record_type = kind(&row);
        if record_type == "session_meta" {
            if let Some(conv) = current.take() {
                conv.finish(&mut out);
            }
            let meta = &row["payload"];
            let id = string(meta, "id")
                .or_else(|| string(meta, "session_id"))
                .ok_or(ParseError::Schema("missing Codex session ID"))?;
            has_header = true;
            if let Some(parent) = string(meta, "parent_thread_id") {
                out.child_links
                    .insert(("codex", parent.to_owned(), id.to_owned()));
            }
            if provenance(meta, &mut out.exclusions) {
                current = Some(Conversation {
                    session: Session::new(
                        id,
                        "codex",
                        string(meta, "creator_account_id")
                            .or_else(|| account(meta))
                            .or_else(|| string(meta, "creator_user_id")),
                        string(meta, "cwd"),
                    ),
                    turns: Vec::new(),
                    user_source: None,
                    model: None,
                    total: None,
                });
            }
            continue;
        }
        if !has_header {
            return Err(ParseError::Schema("missing Codex session_meta header"));
        }
        let Some(conv) = current.as_mut() else {
            continue;
        };
        let payload = &row["payload"];
        match (record_type, kind(payload)) {
            ("turn_context", _) => {
                conv.session.note_directory(string(payload, "cwd"));
                if let Some(model) = string(payload, "model") {
                    conv.model = Some(model.to_owned());
                }
            }
            ("event_msg", "user_message") => conv.user(
                UserSource::Event,
                Turn::new(Role::User, timestamp),
                string(payload, "message").map(str::to_owned),
                attachments(payload),
                false,
            ),
            ("event_msg", "item_completed") => {
                let item = &payload["item"];
                if matches!(kind(item), "user_message" | "UserMessage") {
                    conv.user(
                        UserSource::ItemCompleted,
                        Turn::new(Role::User, timestamp),
                        content_text(&item["content"], &["text", "input_text"]),
                        attachments(item),
                        false,
                    );
                }
            }
            ("response_item", "message") => match string(payload, "role") {
                Some("user") => {
                    let (text, stripped_context) = response_user_text(&payload["content"]);
                    conv.user(
                        UserSource::Response,
                        Turn::new(Role::User, timestamp),
                        text,
                        attachments(payload),
                        stripped_context,
                    );
                }
                Some("assistant") => {
                    let mut turn = Turn::new(Role::Assistant, timestamp);
                    turn.text = content_text(&payload["content"], &["output_text", "text"]);
                    turn.block_counts(&payload["content"]);
                    turn.model = conv.model.clone();
                    conv.push(turn);
                }
                _ => {}
            },
            ("response_item", "function_call" | "custom_tool_call" | "local_shell_call") => {
                let tool = string(payload, "name")
                    .or_else(|| (kind(payload) == "local_shell_call").then_some("local_shell"));
                let args = payload
                    .get("arguments")
                    .or_else(|| payload.get("input"))
                    .or_else(|| payload.get("action"));
                let decoded = args
                    .and_then(Value::as_str)
                    .and_then(|text| serde_json::from_str::<Value>(text).ok());
                conv.push(tool_event(
                    Role::Tool,
                    timestamp,
                    tool,
                    string(payload, "call_id"),
                    decoded.as_ref().or(args),
                ));
            }
            ("response_item", "function_call_output" | "custom_tool_call_output") => {
                let mut turn = tool_event(
                    Role::ToolResult,
                    timestamp,
                    None,
                    string(payload, "call_id"),
                    None,
                );
                turn.output_size(&payload["output"]);
                turn.exit_code = exit_code(&payload["output"]);
                turn.result = tool_status(turn.exit_code.map(|code| code != 0));
                conv.push(turn);
            }
            ("event_msg", "token_count") => {
                let info = &payload["info"];
                let counts = token_counts(&info["last_token_usage"]);
                let total = token_counts(&info["total_token_usage"]);
                let has_total = total.iter().any(Option::is_some);
                if counts.iter().any(Option::is_some) && (!has_total || conv.total != Some(total)) {
                    let mut turn = Turn::new(Role::Event, timestamp);
                    turn.model = conv.model.clone();
                    turn.numeric("model_context_window", &info["model_context_window"]);
                    turn.numeric(
                        "reasoning_tokens",
                        &info["last_token_usage"]["reasoning_output_tokens"],
                    );
                    turn.numeric("total_tokens", &info["last_token_usage"]["total_tokens"]);
                    let [input, cached, cache_write, output] = counts;
                    turn.input_tokens = input
                        .zip(cached)
                        .and_then(|(input, cached)| input.checked_sub(cached));
                    turn.cached_tokens = cached;
                    turn.cache_write_tokens = cache_write;
                    turn.output_tokens = output;
                    conv.push(turn);
                    if has_total {
                        conv.total = Some(total);
                    }
                }
            }
            ("event_msg", "turn_aborted") => {
                let mut turn = Turn::new(Role::Event, timestamp);
                turn.interrupted = true;
                conv.push(turn);
            }
            ("compacted", _) | ("event_msg", "context_compacted")
                if !conv.turns.last().is_some_and(|(_, t)| t.compacted) =>
            {
                let mut turn = Turn::new(Role::Event, timestamp);
                turn.compacted = true;
                conv.push(turn);
            }
            _ => {}
        }
    }
    if !has_header {
        return Err(ParseError::Schema("missing Codex session_meta header"));
    }
    if let Some(conv) = current {
        conv.finish(&mut out);
    }
    Ok(out)
}
