use super::*;
use std::collections::HashSet;

pub(super) fn at(r: &Value, key: &str) -> Option<String> {
    if let Some(s) = string(r, key) {
        return Some(s.to_owned());
    }
    let n = r[key].as_i64()?;
    let t = if n.abs_diff(0) > 100_000_000_000 {
        chrono::DateTime::from_timestamp_millis(n)
    } else {
        chrono::DateTime::from_timestamp(n, 0)
    };
    t.map(|t| t.to_rfc3339())
}
pub(super) fn args(v: &Value) -> Option<Value> {
    if let Some(s) = v.as_str() {
        Some(serde_json::from_str(s).unwrap_or_else(|_| v.clone()))
    } else {
        (!v.is_null()).then(|| v.clone())
    }
}
pub(super) fn wrapped<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let (_, s) = s.split_once(&format!("<{tag}>"))?;
    Some(s.split_once(&format!("</{tag}>"))?.0.trim())
}
// Some CLI transcripts are mirrors of another harness, not an additional human-led session.
pub(super) fn relay(s: &str) -> bool {
    let s = s
        .chars()
        .take(6000)
        .collect::<String>()
        .to_ascii_lowercase();
    s.contains("coding agent harness")
        || s.contains("<untrusted_page_content>")
        || s.contains("the conversation") && (s.contains("[user]") || s.contains("<conversation>"))
        || s.contains("pi session") && (s.contains("## task") || s.contains("context"))
}

pub(super) fn droid(root: &Path) -> Result<ParseOutput, ParseError> {
    let mut out = ParseOutput::default();
    for p in transcripts(root, "droid")? {
        let mut it = records(&p)?;
        let Some(h) = it.next().transpose()? else {
            continue;
        };
        if kind(&h) != "session_start" {
            continue;
        }
        if let Some(parent) = string(&h, "callingSessionId") {
            if let Some(id) = string(&h, "id") {
                out.child_links
                    .insert(("Droid", parent.to_owned(), id.to_owned()));
            }
            out.exclusions.subagent += 1;
            continue;
        }
        let mut s = Session::new(
            string(&h, "id").ok_or(ParseError::Schema("missing Droid session ID"))?,
            "Droid",
            None,
            string(&h, "cwd"),
        );
        let mut seen = HashSet::new();
        let mut months = BTreeSet::new();
        let mut last = None;
        for r in it {
            let r = r?;
            let m = &r["message"];
            if kind(&r) != "message" {
                continue;
            }
            let t = string(&r, "timestamp");
            if let Some(t) = t {
                last = Some(t.to_owned());
                months.insert(t.get(..7).unwrap_or_default().to_owned());
            }
            if m.get("hookEventName").is_some_and(|k| !k.is_null())
                || matches!(string(m, "visibility"), Some("user_only" | "llm_only"))
            {
                continue;
            }
            if let Some(id) = string(&r, "id")
                && !seen.insert(id.to_owned())
            {
                continue;
            }
            let role = match string(m, "role") {
                Some("user") => Role::User,
                Some("assistant") => Role::Assistant,
                _ => continue,
            };
            let mut u = Turn::new(role, t);
            u.text = content_text(&m["content"], &["text"]);
            u.model = string(m, "model").map(str::to_owned);
            u.has_attachment =
                blocks(&m["content"]).any(|b| matches!(kind(b), "image" | "document"));
            if role == Role::Assistant || u.text.is_some() || u.has_attachment {
                s.turns.push(u)
            }
            for b in blocks(&m["content"]) {
                match (role, kind(b)) {
                    (Role::Assistant, "tool_use") => s.turns.push(tool_event(
                        Role::Tool,
                        t,
                        string(b, "name"),
                        string(b, "id"),
                        b.get("input"),
                    )),
                    (Role::User, "tool_result") => {
                        let mut u =
                            tool_event(Role::ToolResult, t, None, string(b, "tool_use_id"), None);
                        u.result = Some(if flag(b, "is_error") { "error" } else { "ok" }.into());
                        s.turns.push(u)
                    }
                    _ => {}
                }
            }
        }
        let settings = p.with_extension("settings.json");
        if months.len() == 1 && regular(&settings)? {
            let j: Value = serde_json::from_reader(BufReader::new(File::open(settings)?))?;
            let v = &j["tokenUsage"];
            if let [Some(i), Some(r), Some(w), Some(o)] = [
                "inputTokens",
                "cacheReadTokens",
                "cacheCreationTokens",
                "outputTokens",
            ]
            .map(|k| number(v, k))
                && [i, r, w, o].iter().any(|&n| n > 0)
            {
                let mut u = Turn::new(Role::Event, last.as_deref());
                u.input_tokens = Some(i);
                u.cached_tokens = Some(r);
                u.cache_write_tokens = Some(w);
                u.output_tokens = Some(o);
                s.turns.push(u);
            }
        }
        out.include(s);
    }
    Ok(out)
}

pub(super) fn grok_child(j: &Value) -> bool {
    matches!(
        string(j, "session_kind"),
        Some("subagent" | "subagent_fork")
    )
}

pub(super) fn grok(root: &Path) -> Result<ParseOutput, ParseError> {
    let mut paths = files(root, &["*", "*"], |p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| matches!(n, "summary.json" | "updates.jsonl"))
    })?;
    paths.extend(files(root, PROJECT, |p| {
        p.ends_with("prompt_history.jsonl")
    })?);
    let mut excluded = HashSet::new();
    let mut child_links = BTreeSet::new();
    let mut dirs = HashMap::new();
    for p in paths.iter().filter(|p| p.ends_with("summary.json")) {
        let j: Value = serde_json::from_reader(BufReader::new(File::open(p)?))?;
        if grok_child(&j)
            && let Some(id) = string(&j["info"], "id")
        {
            if let Some(parent) = string(&j, "parent_session_id") {
                child_links.insert(("Grok CLI", parent.to_owned(), id.to_owned()));
            }
            excluded.insert(id.to_owned());
            continue;
        }
        if let (Some(id), Some(cwd)) = (string(&j["info"], "id"), string(&j["info"], "cwd")) {
            dirs.insert(id.to_owned(), cwd.to_owned());
        }
    }
    let mut sessions = BTreeMap::new();
    let mut inputs = HashSet::new();
    for p in paths.iter().filter(|p| p.ends_with("prompt_history.jsonl")) {
        for r in records(p)? {
            let r = r?;
            let (Some(id), Some(text), Some(t)) = (
                string(&r, "session_id"),
                string(&r, "prompt"),
                at(&r, "timestamp"),
            ) else {
                continue;
            };
            if excluded.contains(id)
                || text.trim().is_empty()
                || !inputs.insert((id.to_owned(), t.clone(), text.to_owned()))
            {
                continue;
            }
            let s = sessions.entry(id.to_owned()).or_insert_with(|| {
                Session::new(id, "Grok CLI", None, dirs.get(id).map(String::as_str))
            });
            let mut u = Turn::new(Role::User, Some(&t));
            u.text = Some(text.to_owned());
            s.turns.push(u);
        }
    }
    let mut seen = HashSet::new();
    for p in paths.iter().filter(|p| p.ends_with("updates.jsonl")) {
        for r in records(p)? {
            let r = r?;
            let pa = &r["params"];
            let Some(s) = string(pa, "sessionId").and_then(|id| sessions.get_mut(id)) else {
                continue;
            };
            let t = at(&r, "timestamp");
            let u = &pa["update"];
            let ev = string(u, "sessionUpdate");
            let mut once =
                |k: &str, id: &str| seen.insert((s.id.clone(), k.to_owned(), id.to_owned()));
            if matches!(ev, Some("tool_call" | "tool_call_update"))
                && let Some(id) = string(u, "toolCallId")
            {
                if let Some(n) = string(&u["_meta"]["x.ai/tool"], "name")
                    && u.get("rawInput").is_some()
                    && once("i", id)
                {
                    s.turns.push(tool_event(
                        Role::Tool,
                        t.as_deref(),
                        Some(n),
                        Some(id),
                        u.get("rawInput"),
                    ));
                }
                if let Some(st @ ("completed" | "failed")) = string(u, "status")
                    && once("o", id)
                {
                    let mut v = tool_event(Role::ToolResult, t.as_deref(), None, Some(id), None);
                    v.result = Some(st.to_owned());
                    s.turns.push(v)
                }
            }
            if ev == Some("turn_completed")
                && let Some(id) = string(u, "prompt_id")
            {
                let a = &u["usage"];
                if flag(a, "usageIsIncomplete")
                    || number(a, "totalTokens").unwrap_or(0) == 0
                    || !once("usage", id)
                {
                    continue;
                }
                let mut record = |z: &Value, model: Option<&str>| {
                    let mut v = Turn::new(Role::Event, t.as_deref());
                    v.model = model.map(str::to_owned);
                    v.cached_tokens = number(z, "cachedReadTokens");
                    v.input_tokens = number(z, "inputTokens")
                        .and_then(|n| n.checked_sub(v.cached_tokens.unwrap_or(0)));
                    v.output_tokens = number(z, "outputTokens");
                    s.turns.push(v)
                };
                if let Some(by) = a["modelUsage"].as_object()
                    && !by.is_empty()
                    && by
                        .values()
                        .try_fold(0u64, |n, v| n.checked_add(number(v, "totalTokens")?))
                        == number(a, "totalTokens")
                {
                    for (model, z) in by {
                        record(z, Some(model));
                    }
                } else {
                    record(a, None);
                }
            }
        }
    }
    let mut out = ParseOutput::default();
    out.exclusions.subagent += excluded.len() as u64;
    out.child_links = child_links;
    for mut s in sessions.into_values() {
        s.turns.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
        out.include(s);
    }
    Ok(out)
}

pub(super) fn antigravity(root: &Path) -> Result<ParseOutput, ParseError> {
    let mut out = ParseOutput::default();
    for p in files(root, &["*", ".system_generated", "logs"], |p| {
        p.ends_with("transcript_full.jsonl")
    })? {
        let id = p
            .ancestors()
            .nth(3)
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            .ok_or(ParseError::Schema("missing Antigravity session ID"))?;
        let mut s = Session::new(id, "Antigravity CLI", None, None);
        let mut machine = false;
        for r in records(&p)? {
            let r = r?;
            let t = string(&r, "created_at");
            match kind(&r) {
                "USER_INPUT" if string(&r, "source") == Some("USER_EXPLICIT") => {
                    let Some(q) = string(&r, "content").and_then(|v| wrapped(v, "USER_REQUEST"))
                    else {
                        continue;
                    };
                    machine |= relay(q);
                    let mut u = Turn::new(Role::User, t);
                    join_text(&mut u.text, q);
                    if u.text.is_some() {
                        s.turns.push(u)
                    }
                }
                "PLANNER_RESPONSE" => {
                    let mut u = Turn::new(Role::Assistant, t);
                    u.model = string(&r, "model").map(str::to_owned);
                    u.output_tokens = number(&r, "output_tokens").filter(|n| *n > 0);
                    s.turns.push(u);
                    for call in blocks(&r["tool_calls"]) {
                        if let Some(n) = string(call, "name") {
                            let mut v =
                                tool_event(Role::Tool, t, Some(n), string(call, "id"), None);
                            v.tool_input = args(&call["args"]);
                            s.turns.push(v);
                        }
                    }
                }
                _ => {}
            }
        }
        if machine {
            out.exclusions.scripted += 1
        } else {
            out.include(s)
        }
    }
    Ok(out)
}
