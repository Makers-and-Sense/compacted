//! Amp threads and the Cline family of editor extensions (Cline, Roo Code, Kilo Code).
use super::*;
use other::at;
use std::collections::HashSet;

/// A JSON document, or None when the file is not valid JSON (a partial write, say).
fn json(p: &Path) -> Result<Option<Value>, ParseError> {
    match serde_json::from_reader(BufReader::new(File::open(p)?)) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.is_io() => Err(e.into()),
        Err(_) => Ok(None),
    }
}

fn folder(uri: &str) -> Option<String> {
    url::Url::parse(uri)
        .ok()?
        .to_file_path()
        .ok()?
        .into_os_string()
        .into_string()
        .ok()
}

fn amp_threads(home: &Path) -> Result<Vec<PathBuf>, ParseError> {
    let root = configured("XDG_DATA_HOME", home.join(".local/share")).join("amp/threads");
    files(&root, &[], |p| p.extension().is_some_and(|e| e == "json"))
}

fn amp_folder(thread: &Value) -> Option<String> {
    blocks(&thread["env"]["initial"]["trees"]).find_map(|t| folder(string(t, "uri")?))
}

/// One thread per file. A thread with `mainThreadID` is a subagent's; a fork repeats its
/// origin's first `forkPointIndex` messages, which are not counted again.
pub(super) fn amp(home: &Path) -> Result<ParseOutput, ParseError> {
    let mut out = ParseOutput::default();
    for p in amp_threads(home)? {
        let Some(j) = json(&p)? else {
            out.exclusions.malformed += 1;
            continue;
        };
        let Some(id) = string(&j, "id") else { continue };
        if let Some(parent) = string(&j, "mainThreadID") {
            out.child_links
                .insert(("Amp", parent.to_owned(), id.to_owned()));
            out.exclusions.subagent += 1;
            continue;
        }
        let mut s = Session::new(id, "Amp", None, amp_folder(&j).as_deref());
        let copied = string(&j, "originThreadID")
            .and_then(|_| number(&j, "forkPointIndex"))
            .unwrap_or(0) as usize;
        let mut last = at(&j, "created");
        for (i, m) in blocks(&j["messages"]).enumerate() {
            let content = &m["content"];
            match string(m, "role") {
                Some("user") => {
                    let text = content_text(content, &["text"]);
                    if i < copied {
                        out.exclusions.fork_copy += u64::from(text.is_some());
                        continue;
                    }
                    if let Some(t) = at(&m["meta"], "sentAt") {
                        last = Some(t);
                    }
                    if let Some(text) = text {
                        let mut u = Turn::new(Role::User, last.as_deref());
                        u.text = Some(text);
                        u.has_attachment = blocks(content).any(|b| kind(b) == "image");
                        s.turns.push(u);
                    }
                    for b in blocks(content).filter(|b| kind(b) == "tool_result") {
                        let Some(status) = string(&b["run"], "status") else {
                            continue;
                        };
                        let mut u = tool_event(
                            Role::ToolResult,
                            last.as_deref(),
                            None,
                            string(b, "toolUseID"),
                            None,
                        );
                        u.result = Some(if status == "done" { "ok" } else { status }.to_owned());
                        s.turns.push(u);
                    }
                }
                Some("assistant") if i >= copied => {
                    let a = &m["usage"];
                    if let Some(t) = string(a, "timestamp") {
                        last = Some(t.to_owned());
                    }
                    let mut u = Turn::new(Role::Assistant, last.as_deref());
                    u.text = content_text(content, &["text"]);
                    u.model = string(a, "model").map(str::to_owned);
                    u.input_tokens = number(a, "inputTokens");
                    u.cached_tokens = number(a, "cacheReadInputTokens");
                    u.cache_write_tokens = number(a, "cacheCreationInputTokens");
                    u.output_tokens = number(a, "outputTokens");
                    s.turns.push(u);
                    for b in blocks(content).filter(|b| kind(b) == "tool_use") {
                        s.turns.push(tool_event(
                            Role::Tool,
                            last.as_deref(),
                            string(b, "name"),
                            string(b, "id"),
                            b.get("input"),
                        ));
                    }
                }
                _ => {}
            }
        }
        out.include(s);
    }
    Ok(out)
}

/// (tool, harness name, extension storage folders)
const FAMILY: [(&str, &str, &[&str]); 3] = [
    ("cline", "Cline", &["saoudrizwan.claude-dev", "cline.cline"]),
    ("roo", "Roo Code", &["rooveterinaryinc.roo-cline"]),
    ("kilo", "Kilo Code", &["kilocode.kilo-code"]),
];

/// Extension storage in each editor that can host these extensions.
fn stores(home: &Path, tool: &str) -> (&'static str, Vec<PathBuf>) {
    let (_, name, ids) = FAMILY
        .iter()
        .find(|f| f.0 == tool)
        .expect("a Cline-family tool");
    let base = desktop::app_data(home);
    let mut dirs = Vec::new();
    for editor in ["Code", "Code - Insiders", "Cursor", "Windsurf", "VSCodium"] {
        for id in *ids {
            dirs.push(base.join(editor).join("User/globalStorage").join(id));
        }
    }
    (name, dirs)
}

/// Task ID -> folder recorded for it. Cline keeps one history file; Roo Code one per task.
fn task_folders(store: &Path) -> Result<HashMap<String, String>, ParseError> {
    let mut found = HashMap::new();
    let history = store.join("state/taskHistory.json");
    if regular(&history)?
        && let Some(j) = json(&history)?
    {
        for item in blocks(&j) {
            if let (Some(id), Some(dir)) =
                (string(item, "id"), string(item, "cwdOnTaskInitialization"))
            {
                found.insert(id.to_owned(), dir.to_owned());
            }
        }
    }
    Ok(found)
}

fn tasks(store: &Path) -> Result<Vec<PathBuf>, ParseError> {
    Ok(children(&store.join("tasks"))?
        .into_iter()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect())
}

fn task_item(task: &Path) -> Result<Option<Value>, ParseError> {
    let p = task.join("history_item.json");
    if regular(&p)? { json(&p) } else { Ok(None) }
}

/// Each task folder's `ui_messages.json` is the session. The first message and every
/// `user_feedback` are prompts; `api_req_started` carries the request's token counts.
/// A task whose opening text is another task's `newTask` message is that task's subtask.
pub(super) fn family(home: &Path, tool: &str) -> Result<ParseOutput, ParseError> {
    let (harness, roots) = stores(home, tool);
    let mut out = ParseOutput::default();
    let mut seen = HashSet::new();
    let mut handed = HashSet::new();
    let mut parsed = Vec::new();
    for store in roots {
        let folders = task_folders(&store)?;
        for task in tasks(&store)? {
            let Some(id) = task.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let ui = task.join("ui_messages.json");
            if !regular(&ui)? || !seen.insert(id.to_owned()) {
                continue;
            }
            let Some(j) = json(&ui)? else {
                out.exclusions.malformed += 1;
                continue;
            };
            let item = task_item(&task)?.unwrap_or_default();
            if let Some(parent) = string(&item, "parentTaskId") {
                out.child_links
                    .insert((harness, parent.to_owned(), id.to_owned()));
                out.exclusions.subagent += 1;
                continue;
            }
            let cwd = string(&item, "workspace").or_else(|| folders.get(id).map(String::as_str));
            let mut s = Session::new(id, harness, None, cwd);
            let mut opening = None;
            for (i, m) in blocks(&j).enumerate() {
                if flag(m, "partial") {
                    continue;
                }
                let t = at(m, "ts");
                let text = string(m, "text");
                match (string(m, "say"), string(m, "ask")) {
                    (Some("task" | "text"), _) if i == 0 => {
                        opening = text.map(|t| t.trim().to_owned());
                        prompt(&mut s, m, t.as_deref());
                    }
                    (Some("user_feedback"), _) => prompt(&mut s, m, t.as_deref()),
                    (Some("api_req_started"), _) => {
                        let Some(v) = text.and_then(|t| serde_json::from_str::<Value>(t).ok())
                        else {
                            continue;
                        };
                        let Some(input) = number(&v, "tokensIn") else {
                            continue;
                        };
                        let (read, wrote) = (number(&v, "cacheReads"), number(&v, "cacheWrites"));
                        // OpenAI-style requests report cached tokens inside the input count.
                        let cached = read.unwrap_or(0) + wrote.unwrap_or(0);
                        let fresh = if string(&v, "apiProtocol") == Some("openai") {
                            input.checked_sub(cached).unwrap_or(input)
                        } else {
                            input
                        };
                        let mut u = Turn::new(Role::Assistant, t.as_deref());
                        u.model = string(&m["modelInfo"], "modelId").map(str::to_owned);
                        u.input_tokens = Some(fresh);
                        u.cached_tokens = read;
                        u.cache_write_tokens = wrote;
                        u.output_tokens = number(&v, "tokensOut");
                        s.turns.push(u);
                    }
                    (Some("tool"), _) | (_, Some("tool")) => {
                        let Some(v) = text.and_then(|t| serde_json::from_str::<Value>(t).ok())
                        else {
                            continue;
                        };
                        let Some(name) = string(&v, "tool") else {
                            continue;
                        };
                        let input = if name == "newTask" {
                            if let Some(message) = string(&v, "content") {
                                handed.insert(message.trim().to_owned());
                            }
                            serde_json::json!({"tool": name, "mode": v["mode"], "message": v["content"]})
                        } else {
                            v.clone()
                        };
                        s.turns.push(tool_event(
                            Role::Tool,
                            t.as_deref(),
                            Some(name),
                            None,
                            Some(&input),
                        ));
                    }
                    (_, Some("command")) => {
                        if let Some(command) = text {
                            s.turns.push(tool_event(
                                Role::Tool,
                                t.as_deref(),
                                Some("execute_command"),
                                None,
                                Some(&serde_json::json!({"command": command})),
                            ));
                        }
                    }
                    _ => {}
                }
            }
            parsed.push((opening, s));
        }
    }
    for (opening, s) in parsed {
        if opening.is_some_and(|o| handed.contains(&o)) {
            out.exclusions.subagent += 1;
        } else {
            out.include(s);
        }
    }
    Ok(out)
}

fn prompt(s: &mut Session, m: &Value, t: Option<&str>) {
    let mut u = Turn::new(Role::User, t);
    u.text = string(m, "text").map(str::to_owned);
    u.has_attachment = blocks(&m["images"]).next().is_some();
    if u.text.is_some() || u.has_attachment {
        s.turns.push(u);
    }
}

/// Text of a Gemini `PartListUnion`: a string, one part, or a list of either.
fn parts_text(v: &Value) -> Option<String> {
    let mut text = None;
    let mut add = |p: &Value| {
        if let Some(s) = p.as_str().or_else(|| string(p, "text")) {
            join_text(&mut text, s);
        }
    };
    match v.as_array() {
        Some(parts) => parts.iter().for_each(&mut add),
        None => add(v),
    }
    text
}

fn gemini_root(home: &Path) -> PathBuf {
    home.join(".gemini/tmp")
}

/// The project folder Gemini CLI recorded for one of its per-project directories.
fn gemini_folder(project: &Path) -> Option<String> {
    let s = fs::read_to_string(project.join(".project_root")).ok()?;
    Some(s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// Replay one session file into its surviving messages. Current files are JSON lines: a
/// metadata record, then messages, rewinds, patches and `$set` updates. Older files are one
/// JSON document with a `messages` list.
fn gemini_messages(p: &Path, out: &mut ParseOutput) -> Result<(Value, Vec<Value>), ParseError> {
    let (mut meta, mut messages) = (Value::Null, Vec::<Value>::new());
    if p.extension().is_some_and(|e| e == "json") {
        if let Some(mut j) = json(p)? {
            messages = j["messages"]
                .as_array_mut()
                .map(std::mem::take)
                .unwrap_or_default();
            meta = j;
        } else {
            out.exclusions.malformed += 1;
        }
        return Ok((meta, messages));
    }
    let at =
        |messages: &[Value], id: &str| messages.iter().position(|m| string(m, "id") == Some(id));
    for r in records(p)? {
        let mut r = match r {
            Ok(r) => r,
            Err(ParseError::Json(_)) => {
                out.exclusions.malformed += 1;
                continue;
            }
            Err(e) => return Err(e),
        };
        if let Some(id) = string(&r, "$rewindTo") {
            let keep = at(&messages, id).unwrap_or(0);
            messages.truncate(keep);
        } else if r.get("$patch").is_some() {
            for id in blocks(&r["$patch"]["removeIds"]).filter_map(Value::as_str) {
                messages.retain(|m| string(m, "id") != Some(id));
            }
        } else if r.get("$set").is_some() {
            if let Some(all) = r["$set"]["messages"].as_array_mut() {
                messages = std::mem::take(all);
            }
            if string(&r["$set"], "kind").is_some() {
                meta["kind"] = r["$set"]["kind"].take();
            }
        } else if let Some(id) = string(&r, "id") {
            match at(&messages, id) {
                Some(i) => messages[i] = r,
                None => messages.push(r),
            }
        } else if string(&r, "sessionId").is_some() {
            if let Some(all) = r["messages"].as_array_mut() {
                messages = std::mem::take(all);
            }
            meta = r;
        }
    }
    Ok((meta, messages))
}

/// Gemini CLI keeps one folder per project under `~/.gemini/tmp`, with session files in
/// `chats`. Subagent sessions sit one folder deeper and are not read. `logs.json` holds the
/// prompts of sessions that have no chat file (older versions); those carry no token counts.
pub(super) fn gemini(home: &Path) -> Result<ParseOutput, ParseError> {
    let mut out = ParseOutput::default();
    let mut seen = HashSet::new();
    let root = gemini_root(home);
    for p in files(&root, &["*", "chats"], |p| {
        p.extension().is_some_and(|e| e == "json" || e == "jsonl")
    })? {
        let (meta, messages) = gemini_messages(&p, &mut out)?;
        let Some(id) = string(&meta, "sessionId") else {
            continue;
        };
        if string(&meta, "kind") == Some("subagent") {
            out.exclusions.subagent += 1;
            continue;
        }
        // A resumed legacy `.json` session is rewritten as `.jsonl`; count it once.
        if !seen.insert(id.to_owned()) {
            continue;
        }
        let cwd = p.ancestors().nth(2).and_then(gemini_folder);
        let mut s = Session::new(id, "Gemini CLI", None, cwd.as_deref());
        for m in &messages {
            let t = string(m, "timestamp");
            match kind(m) {
                "user" => {
                    let mut u = Turn::new(Role::User, t);
                    u.text = parts_text(&m["content"]);
                    if u.text.is_some() {
                        s.turns.push(u);
                    }
                }
                "gemini" => {
                    let k = &m["tokens"];
                    let mut u = Turn::new(Role::Assistant, t);
                    u.text = parts_text(&m["content"]);
                    u.model = string(m, "model").map(str::to_owned);
                    // The prompt count includes cached tokens; thoughts are billed as output.
                    u.cached_tokens = number(k, "cached");
                    u.input_tokens =
                        number(k, "input").map(|n| n.saturating_sub(u.cached_tokens.unwrap_or(0)));
                    u.output_tokens =
                        number(k, "output").map(|n| n + number(k, "thoughts").unwrap_or(0));
                    s.turns.push(u);
                    for call in blocks(&m["toolCalls"]) {
                        let (id, at) = (string(call, "id"), string(call, "timestamp").or(t));
                        s.turns.push(tool_event(
                            Role::Tool,
                            at,
                            string(call, "name"),
                            id,
                            call.get("args"),
                        ));
                        if let Some(status) = string(call, "status") {
                            let mut u = tool_event(Role::ToolResult, at, None, id, None);
                            u.result =
                                Some(if status == "success" { "ok" } else { status }.to_owned());
                            s.turns.push(u);
                        }
                    }
                }
                _ => {}
            }
        }
        out.include(s);
    }
    let mut logged = BTreeMap::<String, Session>::new();
    for p in files(&root, &["*"], |p| p.ends_with("logs.json"))? {
        let Some(j) = json(&p)? else {
            out.exclusions.malformed += 1;
            continue;
        };
        let cwd = p.parent().and_then(gemini_folder);
        for m in blocks(&j).filter(|m| kind(m) == "user") {
            let (Some(id), Some(text)) = (string(m, "sessionId"), string(m, "message")) else {
                continue;
            };
            if seen.contains(id) {
                continue;
            }
            let s = logged
                .entry(id.to_owned())
                .or_insert_with(|| Session::new(id, "Gemini CLI", None, cwd.as_deref()));
            let mut u = Turn::new(Role::User, string(m, "timestamp"));
            u.text = Some(text.to_owned());
            s.turns.push(u);
        }
    }
    for s in logged.into_values() {
        out.include(s);
    }
    Ok(out)
}

/// Session event logs: `<id>/events.jsonl`, or `<id>.jsonl` before Copilot CLI 1.0.11.
fn copilot_logs(home: &Path) -> Result<Vec<PathBuf>, ParseError> {
    let root = configured("COPILOT_HOME", home.join(".copilot")).join("session-state");
    let mut paths = files(&root, &[], |p| p.extension().is_some_and(|e| e == "jsonl"))?;
    paths.extend(files(&root, &["*"], |p| p.ends_with("events.jsonl"))?);
    Ok(paths)
}

/// One event log per session. Sub-agent turns are in the same log, marked with `agentId` or
/// `parentToolCallId`, and are skipped. Per-request usage is not written to disk; token totals
/// come from each `session.shutdown` (one per run of the session), or, when a log has none,
/// from the output count on each reply.
pub(super) fn copilot(home: &Path) -> Result<ParseOutput, ParseError> {
    let mut out = ParseOutput::default();
    for p in copilot_logs(home)? {
        let name = if p.ends_with("events.jsonl") {
            p.parent().and_then(Path::file_name)
        } else {
            p.file_stem()
        };
        let Some(name) = name.and_then(|n| n.to_str()) else {
            continue;
        };
        let mut s = Session::new(name, "Copilot CLI", None, None);
        let (mut model, mut totals) = (None::<String>, Vec::new());
        for r in records(&p)? {
            let r = match r {
                Ok(r) => r,
                Err(ParseError::Json(_)) => {
                    out.exclusions.malformed += 1;
                    continue;
                }
                Err(e) => return Err(e),
            };
            let (d, t) = (&r["data"], string(&r, "timestamp"));
            let sub = string(&r, "agentId").is_some() || string(d, "parentToolCallId").is_some();
            match kind(&r) {
                "session.start" => {
                    if let Some(id) = string(d, "sessionId") {
                        s.id = id.to_owned();
                    }
                    s.working_directory = string(&d["context"], "cwd").map(str::to_owned);
                    model = string(d, "selectedModel").map(str::to_owned);
                }
                "session.model_change" => {
                    if let Some(m) = string(d, "newModel") {
                        model = Some(m.to_owned());
                    }
                }
                "user.message" if !sub => {
                    let mut u = Turn::new(Role::User, t);
                    u.text = string(d, "content").map(str::to_owned);
                    u.has_attachment = blocks(&d["attachments"]).next().is_some();
                    if u.text.is_some() || u.has_attachment {
                        s.turns.push(u);
                    }
                }
                "assistant.message" if !sub => {
                    let mut u = Turn::new(Role::Assistant, t);
                    u.text = string(d, "content").map(str::to_owned);
                    u.model = model.clone();
                    u.output_tokens = number(d, "outputTokens");
                    s.turns.push(u);
                }
                "tool.execution_start" if !sub => s.turns.push(tool_event(
                    Role::Tool,
                    t,
                    string(d, "toolName"),
                    string(d, "toolCallId"),
                    d.get("arguments"),
                )),
                "tool.execution_complete" if !sub => {
                    let mut u =
                        tool_event(Role::ToolResult, t, None, string(d, "toolCallId"), None);
                    u.result = Some(if flag(d, "success") { "ok" } else { "error" }.to_owned());
                    s.turns.push(u);
                }
                "session.shutdown" => {
                    for (m, v) in d["modelMetrics"].as_object().into_iter().flatten() {
                        let k = &v["usage"];
                        let mut u = Turn::new(Role::Event, t);
                        u.model = Some(m.clone());
                        u.cached_tokens = number(k, "cacheReadTokens");
                        u.cache_write_tokens = number(k, "cacheWriteTokens");
                        u.input_tokens = number(k, "inputTokens");
                        u.output_tokens = number(k, "outputTokens")
                            .map(|n| n + number(k, "reasoningTokens").unwrap_or(0));
                        totals.push(u);
                    }
                }
                _ => {}
            }
        }
        if !totals.is_empty() {
            for u in &mut s.turns {
                u.output_tokens = None;
            }
            s.turns.append(&mut totals);
        }
        out.include(s);
    }
    Ok(out)
}
