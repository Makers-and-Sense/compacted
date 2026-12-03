//! Local session discovery and parsing. Nothing here publishes transcript data.
mod claude;
mod codex;
pub mod discovery;
mod opencode;
mod pi;
mod telemetry;

pub use claude::parse_claude;
pub use codex::parse_codex;
pub use opencode::parse_opencode;
pub use pi::{parse_pi, parse_pi_store, parse_pi_store_with_aliases};

use serde_json::Value;
use std::{
    collections::HashMap,
    fs::File,
    io::{self, BufRead, BufReader},
    path::Path,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Exclusions {
    pub subagent: u64,
    pub single_prompt: u64,
    pub fork_copy: u64,
    pub scripted: u64,
    pub templated: u64,
    pub injected: u64,
    pub non_human: u64,
    pub malformed: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    Tool,
    ToolResult,
    UserShell,
    Event,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    /// Source timestamp: ISO text in JSONL or decimal Unix milliseconds in OpenCode.
    pub timestamp: Option<String>,
    pub role: Role,
    pub text: Option<String>,
    pub has_attachment: bool,
    /// Skill invocations explicitly recorded alongside this turn, not the injected skill text.
    pub skills: Vec<String>,
    pub model: Option<String>,
    pub input_tokens: Option<u64>,
    pub cached_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub tool: Option<String>,
    pub tool_id: Option<String>,
    pub tool_input: Option<Value>,
    pub result: Option<String>,
    pub exit_code: Option<i64>,
    pub compacted: bool,
    pub interrupted: bool,
    /// Commit IDs reported by `git commit` output in this tool result (local matching only).
    pub commits: Vec<String>,
    /// Selected native numeric or closed-vocabulary observations; missing means unreported.
    pub telemetry: std::collections::BTreeMap<&'static str, Value>,
}

impl Turn {
    fn new(role: Role, timestamp: Option<&str>) -> Self {
        Self {
            role,
            timestamp: timestamp.map(str::to_owned),
            text: None,
            has_attachment: false,
            skills: Vec::new(),
            model: None,
            input_tokens: None,
            cached_tokens: None,
            cache_write_tokens: None,
            output_tokens: None,
            tool: None,
            tool_id: None,
            tool_input: None,
            result: None,
            exit_code: None,
            compacted: false,
            interrupted: false,
            commits: Vec::new(),
            telemetry: Default::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub harness: &'static str,
    pub account_id: Option<String>,
    /// Local-only selection key from the recorded cwd or directory.
    pub working_directory: Option<String>,
    /// Other explicitly recorded workspaces; local opt-outs apply to the whole session.
    pub other_directories: Vec<String>,
    pub turns: Vec<Turn>,
    /// Raw local-only typed text with the UTC ms of each one-to-one, no-recorded-paste ledger match.
    pub matched_typed_inputs: Vec<(String, Vec<i64>)>,
    /// Distinct child agent sessions natively linked to this session (subagent stores, parent IDs).
    pub child_sessions: u64,
}

impl Session {
    fn new(
        id: &str,
        harness: &'static str,
        account: Option<&str>,
        working_directory: Option<&str>,
    ) -> Self {
        Self {
            id: id.to_owned(),
            harness,
            account_id: account.map(str::to_owned),
            working_directory: working_directory.map(str::to_owned),
            other_directories: Vec::new(),
            turns: Vec::new(),
            matched_typed_inputs: Vec::new(),
            child_sessions: 0,
        }
    }

    fn note_directory(&mut self, directory: Option<&str>) {
        if let Some(dir) = directory {
            match self.working_directory.as_deref() {
                None => self.working_directory = Some(dir.to_owned()),
                Some(first) if first != dir && !self.other_directories.iter().any(|p| p == dir) => {
                    self.other_directories.push(dir.to_owned())
                }
                _ => {}
            }
        }
    }

    fn note_account(&mut self, account: Option<&str>) {
        if self.account_id.is_none() {
            self.account_id = account.map(str::to_owned);
        }
    }

    fn has_human(&self) -> bool {
        self.turns.iter().any(|turn| turn.role == Role::User)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParseOutput {
    pub sessions: Vec<Session>,
    pub exclusions: Exclusions,
    /// (harness, parent session ID, child ID) from native child-session records.
    pub child_links: std::collections::BTreeSet<(&'static str, String, String)>,
}

impl ParseOutput {
    fn native_row(
        &mut self,
        record: Result<Value, ParseError>,
        discover: bool,
    ) -> Result<Option<Value>, ParseError> {
        match record {
            Err(ParseError::Json(_)) if discover => {
                self.exclusions.malformed += 1;
                Ok(None)
            }
            other => other.map(Some),
        }
    }

    fn include(&mut self, session: Session) {
        if session.has_human() {
            self.sessions.push(session);
        }
    }

    /// Combine parsed selections once, after Pi lineage has been resolved, and filter
    /// corpus-wide repeated prompts. No short prompt or attachment is treated as a template.
    pub fn assemble(outputs: impl IntoIterator<Item = Self>) -> Self {
        let mut all = Self::default();
        for parsed in outputs {
            all.sessions.extend(parsed.sessions);
            all.child_links.extend(parsed.child_links);
            let e = parsed.exclusions;
            all.exclusions.subagent += e.subagent;
            all.exclusions.single_prompt += e.single_prompt;
            all.exclusions.fork_copy += e.fork_copy;
            all.exclusions.scripted += e.scripted;
            all.exclusions.templated += e.templated;
            all.exclusions.injected += e.injected;
            all.exclusions.non_human += e.non_human;
            all.exclusions.malformed += e.malformed;
        }
        let mut frequency = HashMap::<_, u64>::new();
        // A one-prompt session must not even vote on another session's template.
        for turn in all
            .sessions
            .iter()
            .filter(|s| {
                if s.harness == "claude-code" {
                    claude::can_vote(s)
                } else {
                    s.turns
                        .iter()
                        .filter(|t| t.role == Role::User)
                        .nth(1)
                        .is_some()
                }
            })
            .flat_map(|session| &session.turns)
        {
            if let Some(key) = template_key(turn) {
                *frequency.entry(key).or_default() += 1;
            }
        }
        let mut children = HashMap::<(&str, &str), u64>::new();
        for (harness, parent, _) in &all.child_links {
            *children.entry((harness, parent.as_str())).or_default() += 1;
        }
        let children: HashMap<(&'static str, String), u64> = children
            .into_iter()
            .map(|((h, p), n)| ((h, p.to_owned()), n))
            .collect();
        all.sessions.retain_mut(|session| {
            session.child_sessions = children
                .get(&(session.harness, session.id.clone()))
                .copied()
                .unwrap_or(0);
            let mut in_template = false;
            session.turns.retain(|turn| {
                if turn.role == Role::User {
                    in_template = template_key(turn)
                        .is_some_and(|key| frequency.get(&key).is_some_and(|n| *n >= 4));
                    all.exclusions.templated += u64::from(in_template);
                }
                !in_template
            });
            if session.harness == "claude-code" {
                claude::resolve_cli_history(session);
            }
            match session
                .turns
                .iter()
                .filter(|t| t.role == Role::User)
                .take(2)
                .count()
            {
                2 => true,
                1 => {
                    all.exclusions.single_prompt += 1;
                    false
                }
                _ => false,
            }
        });
        all
    }
}

fn template_key(turn: &Turn) -> Option<String> {
    let text = turn.text.as_deref()?;
    if turn.role != Role::User
        || turn.telemetry.contains_key("cli_input_history")
        || turn.has_attachment
        || text.chars().take(40).count() < 40
    {
        return None;
    }
    let head_end = text
        .char_indices()
        .nth(80)
        .map_or(text.len(), |(end, _)| end);
    let head = &text[..head_end];
    let mut key = String::with_capacity(head.len());
    let mut opening = head.char_indices().peekable();
    while let Some((pos, c)) = opening.next() {
        if c.is_ascii_hexdigit()
            && head.as_bytes().get(pos..pos + 36).is_some_and(|id| {
                id.iter().enumerate().all(|(i, b)| match i {
                    8 | 13 | 18 | 23 => *b == b'-',
                    _ => b.is_ascii_hexdigit(),
                })
            })
        {
            key.push_str("<id>");
            while opening.next_if(|(offset, _)| *offset < pos + 36).is_some() {}
        } else if c.is_whitespace() {
            if !key.ends_with(' ') {
                key.push(' ');
            }
        } else if c.is_ascii_digit() {
            key.push('#');
            while opening.next_if(|(_, c)| c.is_ascii_digit()).is_some() {}
        } else {
            key.extend(
                match c {
                    '‘' | '’' => '\'',
                    '“' | '”' => '"',
                    _ => c,
                }
                .to_lowercase(),
            );
        }
    }
    Some(key)
}

#[derive(Debug)]
pub enum ParseError {
    Io(io::Error),
    Json(serde_json::Error),
    Sql(rusqlite::Error),
    Schema(&'static str),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => e.fmt(f),
            Self::Json(e) => e.fmt(f),
            Self::Sql(e) => e.fmt(f),
            Self::Schema(e) => f.write_str(e),
        }
    }
}
impl std::error::Error for ParseError {}
impl From<io::Error> for ParseError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<serde_json::Error> for ParseError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}
impl From<rusqlite::Error> for ParseError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sql(e)
    }
}

fn object(text: &str) -> Result<Value, ParseError> {
    let value: Value = serde_json::from_str(text)?;
    if !value.is_object() {
        return Err(ParseError::Schema("expected a JSON object"));
    }
    Ok(value)
}

fn records(path: &Path) -> Result<impl Iterator<Item = Result<Value, ParseError>>, ParseError> {
    Ok(BufReader::new(File::open(path)?)
        .lines()
        .filter_map(|line| match line {
            Ok(line) if line.trim().is_empty() => None,
            Ok(line) => Some(object(&line)),
            Err(error) => Some(Err(error.into())),
        }))
}

fn string<'a>(value: &'a Value, field: &str) -> Option<&'a str> {
    value.get(field)?.as_str().filter(|s| !s.is_empty())
}
fn kind(value: &Value) -> &str {
    string(value, "type").unwrap_or_default()
}
fn flag(value: &Value, field: &str) -> bool {
    value.get(field).and_then(Value::as_bool) == Some(true)
}
fn account(value: &Value) -> Option<&str> {
    string(value, "accountId").or_else(|| string(value, "account_id"))
}
fn number(value: &Value, field: &str) -> Option<u64> {
    value.get(field)?.as_u64()
}
fn model(provider: Option<&str>, id: Option<&str>) -> Option<String> {
    let id = id?;
    Some(match provider {
        Some(provider) => format!("{provider}/{id}"),
        None => id.to_owned(),
    })
}

fn blocks(content: &Value) -> impl Iterator<Item = &Value> {
    content.as_array().into_iter().flatten()
}
fn join_text(to: &mut Option<String>, text: &str) {
    if text.trim().is_empty() {
        return;
    }
    if let Some(to) = to {
        to.push('\n');
        to.push_str(text);
    } else {
        *to = Some(text.to_owned());
    }
}
fn content_text(content: &Value, text_kinds: &[&str]) -> Option<String> {
    let mut text = None;
    if let Some(raw) = content.as_str() {
        join_text(&mut text, raw);
    } else {
        for part in blocks(content).filter(|part| text_kinds.contains(&kind(part))) {
            if let Some(raw) = string(part, "text") {
                join_text(&mut text, raw);
            }
        }
    }
    text
}

/// Remove only balanced harness envelopes at a line boundary. A marker quoted
/// inside ordinary prose, and any text before or after an envelope, is retained.
fn strip_envelopes(text: &mut String, tags: &[&str]) -> bool {
    let mut changed = false;
    let mut from = 0;
    while let Some(next) = text[from..].find('<') {
        let start = from + next;
        from = start + 1;
        let Some(end_open) = text[from..].find(['>', '\n']) else {
            break;
        };
        if text.as_bytes()[from + end_open] != b'>' {
            continue;
        }
        let name = text[from..from + end_open].split_ascii_whitespace().next();
        if let Some(tag) = name.filter(|tag| tags.contains(tag))
            && text[..start]
                .rsplit('\n')
                .next()
                .unwrap_or_default()
                .trim()
                .is_empty()
        {
            let body = from + end_open + 1;
            let end = text[body..].match_indices("</").find_map(|(i, _)| {
                text[body + i + 2..]
                    .strip_prefix(tag)?
                    .starts_with('>')
                    .then_some(body + i + tag.len() + 3)
            });
            if let Some(end) = end {
                text.replace_range(start..end, "");
                changed = true;
                from = start;
            }
        }
    }
    changed
}

fn human_text(
    mut text: Option<String>,
    tags: &[&str],
    notices: &[&str],
    e: &mut Exclusions,
) -> Option<String> {
    let raw = text.as_mut()?;
    let stripped = strip_envelopes(raw, tags);
    let clean = raw.trim();
    let notice = notices.contains(&clean);
    e.injected += u64::from(stripped || notice);
    if notice || clean.is_empty() {
        None
    } else {
        raw.truncate(raw.trim_end().len());
        let leading = raw.len() - raw.trim_start().len();
        raw.drain(..leading);
        text
    }
}

fn tool_event(
    role: Role,
    timestamp: Option<&str>,
    name: Option<&str>,
    id: Option<&str>,
    input: Option<&Value>,
) -> Turn {
    let mut event = Turn::new(role, timestamp);
    event.tool = name.map(str::to_owned);
    event.tool_id = id.map(str::to_owned);
    event.tool_input = input.filter(|input| !input.is_null()).cloned();
    event
}

fn tool_status(error: Option<bool>) -> Option<String> {
    error.map(|error| if error { "error" } else { "ok" }.to_owned())
}
