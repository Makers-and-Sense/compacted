//! Enumerate native stores, never project trees. Parsing and all file access stay local.
mod copies;
mod layout;
pub(crate) use layout::nested;
use layout::{PROJECT, files, transcripts};
mod desktop;
mod extra;
mod open_store;
mod other;

use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::PathBuf,
};

pub const TOOLS: &[&str] = &[
    "pi",
    "claude",
    "codex",
    "opencode",
    "droid",
    "grok",
    "antigravity",
    "cursor",
    "amp",
    "cline",
    "roo",
    "kilo",
    "gemini",
    "copilot",
];

#[derive(Default)]
pub struct Discovered {
    pub pi: Vec<PathBuf>,
    pub pi_aliases: HashMap<PathBuf, PathBuf>,
    pub outputs: Vec<ParseOutput>,
    // Own merged JSONL files until Pi finishes resolving forks.
    scratch: copies::Scratch,
}

fn configured(name: &str, default: PathBuf) -> PathBuf {
    env::var_os(name)
        .filter(|v| !v.is_empty())
        .map_or(default, PathBuf::from)
}

fn children(path: &Path) -> Result<Vec<fs::DirEntry>, ParseError> {
    let dir = match fs::read_dir(path) {
        Ok(dir) => dir,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    };
    let mut items = dir.collect::<io::Result<Vec<_>>>()?;
    items.sort_by_key(fs::DirEntry::file_name);
    Ok(items)
}

fn child_dir(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(|s| {
        matches!(s, "subagents" | "subsessions" | "subagent-artifacts")
            || s.strip_prefix("run-")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

fn jsonl(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "jsonl")
}

fn regular(p: &Path) -> Result<bool, ParseError> {
    match fs::metadata(p) {
        Ok(m) => Ok(m.is_file()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
fn sqlite(p: &Path) -> Result<rusqlite::Connection, ParseError> {
    Ok(rusqlite::Connection::open_with_flags(
        p,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)
}
fn table(c: &rusqlite::Connection, name: &str) -> Result<bool, ParseError> {
    Ok(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1)",
        [name],
        |r| r.get(0),
    )?)
}
fn first(p: &Path) -> Result<Option<Value>, ParseError> {
    records(p)?.next().transpose()
}

fn home() -> Result<PathBuf, ParseError> {
    env::home_dir().ok_or(ParseError::Schema("Cannot find the local home directory."))
}
fn backups(home: &Path) -> Result<Vec<PathBuf>, ParseError> {
    Ok(children(&home.join(".agent-session-backups/raw"))?
        .into_iter()
        .filter_map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => Some(Ok(e.path())),
            Ok(_) => None,
            Err(e) => Some(Err(e)),
        })
        .collect::<io::Result<Vec<_>>>()?)
}
fn transcript_roots(home: &Path, backups: &[PathBuf], tool: &str) -> (PathBuf, Vec<PathBuf>) {
    let (base, sub, relative) = match tool {
        "pi" => (
            configured("PI_CODING_AGENT_DIR", home.join(".pi/agent")),
            "sessions",
            "pi/sessions",
        ),
        "claude" => (
            configured("CLAUDE_CONFIG_DIR", home.join(".claude")),
            "projects",
            "claude/projects",
        ),
        "codex" => (
            configured("CODEX_HOME", home.join(".codex")),
            "sessions",
            "codex/sessions",
        ),
        _ => unreachable!(),
    };
    let mut roots = vec![base.join(sub)];
    if tool == "codex" {
        roots.push(base.join("archived_sessions"));
    }
    for b in backups {
        roots.push(b.join(relative));
        if tool == "codex" {
            roots.extend([
                b.join("codex/archived-sessions"),
                b.join("codex/archived_sessions"),
            ]);
        }
    }
    (base, roots)
}

/// Claude Code stores that Claude.app's Cowork (local agent mode) keeps, one per session:
/// `Claude/local-agent-mode-sessions/<org>/<user>/<session>/.claude/projects` in the app's data
/// folder on macOS, Windows and Linux. Their transcripts are Claude Code's own. Directory
/// symlinks are not followed.
fn cowork_roots(home: &Path) -> Result<Vec<PathBuf>, ParseError> {
    let mut dirs = vec![desktop::app_data(home).join("Claude/local-agent-mode-sessions")];
    for _ in 0..3 {
        let mut next = Vec::new();
        for d in dirs {
            for e in children(&d)? {
                if e.file_type()?.is_dir() {
                    next.push(e.path());
                }
            }
        }
        dirs = next;
    }
    Ok(dirs
        .into_iter()
        .map(|d| d.join(".claude/projects"))
        .filter(|p| p.is_dir() && !p.is_symlink() && p.parent().is_some_and(|c| !c.is_symlink()))
        .collect())
}

fn claude_ledgers(base: &Path, backups: &[PathBuf]) -> Result<Vec<PathBuf>, ParseError> {
    let mut ledgers = vec![];
    let native = base.join("history.jsonl");
    if regular(&native)? {
        ledgers.push(native)
    }
    for b in backups {
        ledgers.extend(files(&b.join("claude/history"), &[], jsonl)?)
    }

    Ok(ledgers)
}

/// Where a long read has got to, for progress displays.
#[derive(Clone, Copy)]
pub enum Step {
    /// Reading this tool's history has begun.
    Tool(&'static str),
    /// Sessions are being put together; `done` of `total` session files read so far.
    Sessions { done: usize, total: usize },
}

/// Read every supported local history not in `skip`, calling `step` as reading each tool's
/// history begins.
pub fn discover_with(
    skip: &BTreeSet<String>,
    step: &mut dyn FnMut(Step),
) -> Result<Discovered, ParseError> {
    let home = home()?;
    let need = |tool: &str| !skip.contains(tool);
    let mut at = |tool: &'static str| {
        let go = need(tool);
        if go {
            step(Step::Tool(tool));
        }
        go
    };
    let backups = if ["pi", "claude", "codex", "opencode"].into_iter().any(need) {
        backups(&home)?
    } else {
        vec![]
    };
    let mut found = Discovered::default();
    for tool in ["pi", "claude", "codex"] {
        if !at(tool) {
            continue;
        }
        let (base, mut roots) = transcript_roots(&home, &backups, tool);
        if tool == "claude" {
            roots.extend(cowork_roots(&home)?);
        }
        let live = roots[0].clone();
        let mut groups = BTreeMap::<std::ffi::OsString, Vec<PathBuf>>::new();
        let mut aliases = BTreeMap::<std::ffi::OsString, Vec<PathBuf>>::new();
        let mut nested_ids = std::collections::HashSet::new();
        let mut links = layout::Links::new();
        for root in roots {
            match tool {
                "claude" => layout::claude_nested_ids(&root, &mut nested_ids, &mut links)?,
                "pi" => layout::pi_children(&root, &mut links)?,
                _ => {}
            }
            for p in transcripts(&root, tool)? {
                // Empty session files contain no records. Do not parse plugin/worker logs as sessions.
                let key = match tool {
                    "pi" | "codex" => {
                        let Some(h) = first(&p)? else { continue };
                        let id = if tool == "pi" && kind(&h) == "session" {
                            string(&h, "id")
                        } else if tool == "codex" && kind(&h) == "session_meta" {
                            string(&h["payload"], "id")
                                .or_else(|| string(&h["payload"], "session_id"))
                        } else {
                            continue;
                        };
                        std::ffi::OsString::from(
                            id.ok_or(ParseError::Schema("native session header has no ID"))?,
                        )
                    }
                    _ => p
                        .strip_prefix(&root)
                        .expect("walked root")
                        .as_os_str()
                        .to_owned(),
                };
                if tool == "pi" {
                    let names = aliases.entry(key.clone()).or_default();
                    names.push(live.join(p.strip_prefix(&root).expect("walked root")));
                    names.push(p.clone());
                }
                groups.entry(key).or_default().push(p);
            }
        }
        let mut paths = Vec::with_capacity(groups.len());
        for (key, group) in groups {
            let p = copies::reconcile(tool, group, &mut found.scratch)?;
            if tool == "pi" {
                let canonical = fs::canonicalize(&p)?;
                for alias in aliases.remove(&key).unwrap_or_default() {
                    found.pi_aliases.insert(alias, canonical.clone());
                }
            }
            paths.push(p);
        }
        found.outputs.push(ParseOutput {
            child_links: links,
            ..ParseOutput::default()
        });
        match tool {
            "pi" => found.pi = paths,
            "claude" => {
                let ledgers = claude_ledgers(&base, &backups)?;
                found
                    .outputs
                    .push(claude::parse_store(&paths, &ledgers, true, nested_ids)?)
            }
            _ => {
                let mut ids = BTreeSet::new();
                for p in paths {
                    let out = codex::parse_store(&p, true)?;
                    ids.extend(out.sessions.iter().map(|s| s.id.clone()));
                    found.outputs.push(out)
                }
                found.outputs.push(desktop::codex(&base, &ids)?);
            }
        }
    }
    if at("opencode") {
        found.outputs.extend(open_store::read(&home, &backups)?);
    }
    if at("droid") {
        found
            .outputs
            .push(other::droid(&home.join(".factory/sessions"))?);
    }
    if at("grok") {
        found
            .outputs
            .push(other::grok(&home.join(".grok/sessions"))?);
    }
    if at("cursor") {
        found.outputs.push(desktop::cursor(&home)?);
    }
    if at("antigravity") {
        found.outputs.push(other::antigravity(
            &home.join(".gemini/antigravity-cli/brain"),
        )?);
    }
    if at("amp") {
        found.outputs.push(extra::amp(&home)?);
    }
    if at("gemini") {
        found.outputs.push(extra::gemini(&home)?);
    }
    if at("copilot") {
        found.outputs.push(extra::copilot(&home)?);
    }
    for tool in ["cline", "roo", "kilo"] {
        if at(tool) {
            found.outputs.push(extra::family(&home, tool)?);
        }
    }
    Ok(found)
}
