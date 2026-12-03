use super::*;
use chrono::{FixedOffset, NaiveDateTime, TimeZone};

pub(super) fn codex(base: &Path, known: &BTreeSet<String>) -> Result<ParseOutput, ParseError> {
    let mut out = ParseOutput::default();
    let state = base.join("state_5.sqlite");
    let history = base.join("thread_history_1.sqlite");
    if !regular(&state)? || !regular(&history)? {
        return Ok(out);
    }
    let db = sqlite(&state)?;
    let items = sqlite(&history)?;
    db.execute_batch("BEGIN")?;
    items.execute_batch("BEGIN")?;
    if !table(&db, "threads")? || !table(&items, "thread_items")? {
        return Ok(out);
    }
    let mut list=db.prepare("SELECT * FROM threads WHERE originator IN ('Codex Desktop','codex_work_desktop') AND source='vscode' ORDER BY id")?;
    let parent = list.column_index("attached_thread_parent_id").ok();
    let origin = list.column_index("thread_source").ok();
    let rollout = list.column_index("rollout_path").ok();
    let mut threads = list.query([])?;
    let mut select=items.prepare("SELECT created_at_ms,item_json FROM thread_items WHERE thread_id=?1 ORDER BY rollout_ordinal")?;
    while let Some(r) = threads.next()? {
        let optional = |i: Option<usize>| -> rusqlite::Result<Option<String>> {
            i.map(|i| r.get::<_, Option<String>>(i))
                .transpose()
                .map(Option::flatten)
        };
        if optional(parent)?.is_some()
            || optional(origin)?.as_deref() == Some("subagent")
            || optional(rollout)?.is_some_and(|p| nested(Path::new(&p), "codex"))
        {
            out.exclusions.subagent += 1;
            continue;
        }
        let id: String = r.get("id")?;
        if known.contains(&id) {
            continue;
        }
        let cwd: Option<String> = r.get("cwd")?;
        let mut s = Session::new(&id, "codex", None, cwd.as_deref());
        let mut rows = select.query([&id])?;
        while let Some(row) = rows.next()? {
            let t = row.get::<_, i64>(0)?.to_string();
            let j = object(&row.get::<_, String>(1)?)?;
            let call = string(&j, "id");
            match kind(&j) {
                "userMessage" => {
                    let mut u = Turn::new(Role::User, Some(&t));
                    u.text = content_text(&j["content"], &["text"]);
                    u.has_attachment =
                        blocks(&j["content"]).any(|p| matches!(kind(p), "image" | "localImage"));
                    if u.text.is_some() || u.has_attachment {
                        s.turns.push(u)
                    }
                }
                "commandExecution" => {
                    s.turns.push(tool_event(
                        Role::Tool,
                        Some(&t),
                        Some("exec_command"),
                        call,
                        Some(&serde_json::json!({"cmd":j["command"]})),
                    ));
                    if let Some(n) = j["exitCode"].as_i64() {
                        let mut u = tool_event(Role::ToolResult, Some(&t), None, call, None);
                        u.exit_code = Some(n);
                        u.result = Some(if n == 0 { "ok" } else { "error" }.into());
                        s.turns.push(u)
                    }
                }
                "mcpToolCall" => {
                    if let (Some(server), Some(name)) = (string(&j, "server"), string(&j, "tool")) {
                        s.turns.push(tool_event(
                            Role::Tool,
                            Some(&t),
                            Some(&format!("mcp__{server}__{name}")),
                            call,
                            j.get("arguments"),
                        ));
                    }
                }
                "agentMessage" => {
                    let mut u = Turn::new(Role::Assistant, Some(&t));
                    u.text = string(&j, "text").map(str::to_owned);
                    s.turns.push(u);
                }
                _ => {}
            }
        }
        let n: Option<i64> = r.get("tokens_used")?;
        let a = chrono::DateTime::from_timestamp(r.get("created_at")?, 0);
        let b = chrono::DateTime::from_timestamp(r.get("updated_at")?, 0);
        if let (Some(n), Some(a), Some(b)) = (n, a, b)
            && n > 0
            && a.format("%Y-%m").to_string() == b.format("%Y-%m").to_string()
        {
            let mut u = Turn::new(Role::Event, Some(&b.to_rfc3339()));
            u.numeric("native_total_only", &Value::from(n));
            s.turns.push(u);
        }
        out.include(s)
    }
    Ok(out)
}

fn cursor_time(s: &str) -> Option<String> {
    let stamp = other::wrapped(s, "timestamp")?;
    let (date, offset) = stamp.strip_suffix(')')?.rsplit_once(" (UTC")?;
    let sign = if offset.starts_with('-') { -1 } else { 1 };
    let raw = offset.trim_start_matches(['+', '-']);
    let (h, m) = raw.split_once(':').unwrap_or((raw, "0"));
    let seconds = h
        .parse::<i32>()
        .ok()?
        .checked_mul(3600)?
        .checked_add(m.parse::<i32>().ok()?.checked_mul(60)?)?;
    let zone = FixedOffset::east_opt(sign * seconds)?;
    let date = NaiveDateTime::parse_from_str(date, "%A, %b %d, %Y, %I:%M %p").ok()?;
    Some(
        zone.from_local_datetime(&date)
            .single()?
            .to_utc()
            .to_rfc3339(),
    )
}

/// Where desktop editors keep per-user application data on this platform.
pub(super) fn app_data(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else if cfg!(windows) {
        configured("APPDATA", home.join("AppData/Roaming"))
    } else {
        configured("XDG_CONFIG_HOME", home.join(".config"))
    }
}

pub(super) fn cursor_database(home: &Path) -> PathBuf {
    app_data(home).join("Cursor/User/globalStorage/state.vscdb")
}

pub(super) fn cursor(home: &Path) -> Result<ParseOutput, ParseError> {
    let db = cursor_database(home);
    let mut sessions = BTreeMap::new();
    let mut excluded = BTreeSet::new();
    let mut out = ParseOutput::default();
    if regular(&db)? {
        let c = sqlite(&db)?;
        c.execute_batch("BEGIN")?;
        let headers = table(&c, "composerHeaders")?;
        if headers {
            excluded = c
                .prepare("SELECT composerId FROM composerHeaders WHERE isSubagent")?
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<_>>()?;
        }
        if headers && table(&c, "cursorDiskKV")? {
            let roots = c
                .prepare("SELECT composerId FROM composerHeaders WHERE NOT isSubagent")?
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<BTreeSet<_>>>()?;
            let mut sel = c.prepare(
                "SELECT key,value FROM cursorDiskKV WHERE key LIKE 'bubbleId:%' ORDER BY key",
            )?;
            let mut rows = sel.query([])?;
            while let Some(row) = rows.next()? {
                let key: String = row.get(0)?;
                let Some(id) = key.split(':').nth(1).filter(|id| roots.contains(*id)) else {
                    continue;
                };
                let data = row
                    .get_ref(1)?
                    .as_bytes()
                    .map_err(|_| ParseError::Schema("invalid Cursor message data"))?;
                let j: Value = serde_json::from_slice(data)?;
                let s = sessions
                    .entry(id.to_owned())
                    .or_insert_with(|| Session::new(id, "Cursor", None, None));
                for path in blocks(&j["workspaceUris"])
                    .filter_map(Value::as_str)
                    .filter_map(|v| {
                        url::Url::parse(v)
                            .ok()?
                            .to_file_path()
                            .ok()?
                            .into_os_string()
                            .into_string()
                            .ok()
                    })
                {
                    s.note_directory(Some(&path));
                }
                let t = string(&j, "createdAt");
                match number(&j, "type") {
                    Some(1) => {
                        if let Some(text) = string(&j, "text") {
                            let mut u = Turn::new(Role::User, t);
                            u.text = Some(text.to_owned());
                            s.turns.push(u)
                        }
                    }
                    Some(2) => {
                        let mut u = Turn::new(Role::Assistant, t);
                        u.text = string(&j, "text").map(str::to_owned);
                        let v = &j["tokenCount"];
                        if ["inputTokens", "outputTokens"]
                            .iter()
                            .any(|k| number(v, k).is_some_and(|n| n > 0))
                        {
                            u.input_tokens = number(v, "inputTokens");
                            u.output_tokens = number(v, "outputTokens");
                        }
                        s.turns.push(u);
                        let call = &j["toolFormerData"];
                        if let (Some(n), Some(id)) =
                            (string(call, "name"), string(call, "toolCallId"))
                        {
                            let mut v = tool_event(Role::Tool, t, Some(n), Some(id), None);
                            v.tool_input = other::args(&call["rawArgs"]);
                            s.turns.push(v);
                            if let Some(status @ ("completed" | "failed")) = string(call, "status")
                            {
                                let mut v = tool_event(Role::ToolResult, t, None, Some(id), None);
                                v.result = Some(status.to_owned());
                                s.turns.push(v);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let root = home.join(".cursor/projects");
    for p in files(&root, &["*", "agent-transcripts", "*"], |p| {
        jsonl(p) && p.file_stem() == p.parent().and_then(Path::file_name)
    })? {
        let Some(id) = p
            .parent()
            .and_then(Path::file_name)
            .and_then(|v| v.to_str())
        else {
            continue;
        };
        if excluded.contains(id) || sessions.get(id).is_some_and(Session::has_human) {
            continue;
        }
        let mut s = Session::new(id, "Cursor", None, None);
        let mut machine = false;
        for row in records(&p)? {
            let r = row?;
            if string(&r, "role") != Some("user") {
                continue;
            }
            if let Some(text) = content_text(&r["message"]["content"], &["text"])
                && let Some(q) = other::wrapped(&text, "user_query")
            {
                machine |= other::relay(q);
                if let Some(t) = cursor_time(&text) {
                    let mut u = Turn::new(Role::User, Some(&t));
                    join_text(&mut u.text, q);
                    if u.text.is_some() {
                        s.turns.push(u)
                    }
                }
            }
        }
        if machine {
            out.exclusions.scripted += 1
        } else if s.has_human() {
            sessions.insert(id.to_owned(), s);
        }
    }
    for mut s in sessions.into_values() {
        s.turns.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
        out.include(s)
    }
    Ok(out)
}
