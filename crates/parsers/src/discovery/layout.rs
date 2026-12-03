//! Match native store partitions, not arbitrary descendants of a project or session.
use super::*;
use std::ffi::OsStr;

pub(super) const PROJECT: &[&str] = &["*"];
const DATE: &[&str] = &["YYYY", "MM", "DD"];

fn matches(part: &OsStr, pattern: &str) -> bool {
    if child_dir(part) {
        return false;
    }
    match pattern {
        "*" => true,
        "YYYY" | "MM" | "DD" => part
            .to_str()
            .is_some_and(|s| s.len() == pattern.len() && s.bytes().all(|c| c.is_ascii_digit())),
        name => part == name,
    }
}

/// Read files only in the specified native directory layout; never follow directory symlinks.
pub(super) fn files(
    root: &Path,
    layout: &[&str],
    accept: impl Fn(&Path) -> bool,
) -> Result<Vec<PathBuf>, ParseError> {
    let mut dirs = vec![root.to_owned()];
    for &pattern in layout {
        let mut next = Vec::new();
        for dir in dirs {
            for e in children(&dir)? {
                if e.file_type()?.is_dir() && matches(&e.file_name(), pattern) {
                    next.push(e.path());
                }
            }
        }
        dirs = next;
    }
    let mut paths = Vec::new();
    for dir in dirs {
        for e in children(&dir)? {
            if e.file_type()?.is_file() && accept(&e.path()) {
                paths.push(e.path());
            }
        }
    }
    Ok(paths)
}

fn partition(tool: &str) -> &'static [&'static str] {
    if tool == "codex" { DATE } else { PROJECT }
}

pub(super) fn transcripts(root: &Path, tool: &str) -> Result<Vec<PathBuf>, ParseError> {
    let mut paths = files(root, &[], jsonl)?;
    paths.extend(files(root, partition(tool), jsonl)?);
    Ok(paths)
}

// Explicit files may be exported anywhere. Enforce the same shape when the native
// storage root is identifiable, and honor known child directory markers anywhere.
pub(crate) fn nested(path: &Path, tool: &str) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    if dir.components().any(|p| child_dir(p.as_os_str())) {
        return true;
    }
    let (var, suffixes): (_, &[&str]) = match tool {
        "pi" => (
            "PI_CODING_AGENT_DIR",
            &[".pi/agent/sessions", "pi/sessions"],
        ),
        "claude" => (
            "CLAUDE_CONFIG_DIR",
            &[".claude/projects", "claude/projects"],
        ),
        "codex" => (
            "CODEX_HOME",
            &[
                ".codex/sessions",
                "codex/sessions",
                ".codex/archived_sessions",
                "codex/archived_sessions",
                "codex/archived-sessions",
            ],
        ),
        _ => return false,
    };
    let configured = env::var_os(var)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    for root in dir.ancestors() {
        if suffixes.iter().any(|s| root.ends_with(s))
            || configured.as_deref().is_some_and(|base| {
                root.parent() == Some(base)
                    && suffixes
                        .iter()
                        .any(|s| Path::new(s).file_name() == root.file_name())
            })
        {
            let mut parts = dir.strip_prefix(root).expect("ancestor").iter();
            return dir != root
                && !(partition(tool)
                    .iter()
                    .all(|pat| parts.next().is_some_and(|p| matches(p, pat)))
                    && parts.next().is_none());
        }
    }
    false
}

/// A Claude input ledger can outlive its transcript. Index only filenames below
/// the project level, so a known child ID cannot reappear as ledger-only input.
/// Also link each nested transcript to the session directory it sits under.
pub(super) fn claude_nested_ids(
    root: &Path,
    ids: &mut std::collections::HashSet<String>,
    links: &mut Links,
) -> Result<(), ParseError> {
    for (parent, p) in nested_files(root, &[])? {
        if let Some(id) = p.file_stem().and_then(OsStr::to_str) {
            let id = id.strip_prefix("agent-").unwrap_or(id);
            if let Some(parent) = parent {
                links.insert(("claude-code", parent, id.to_owned()));
            }
            ids.insert(id.to_owned());
        }
    }
    Ok(())
}

pub(super) type Links = std::collections::BTreeSet<(&'static str, String, String)>;

/// Pi child runs live below a directory named after the parent session file
/// (`<timestamp>_<session id>`). A child header may also name its parent file.
/// Artifact records are run output, not additional child sessions.
pub(super) fn pi_children(root: &Path, links: &mut Links) -> Result<(), ParseError> {
    let id = |stem: &str| stem.rsplit_once('_').map_or(stem, |(_, id)| id).to_owned();
    for (parent, p) in nested_files(root, &["subagent-artifacts"])? {
        let Some(child) = p.file_stem().and_then(OsStr::to_str) else {
            continue;
        };
        let header = first(&p).ok().flatten();
        let named = header
            .as_ref()
            .and_then(|h| string(h, "parentSession"))
            .and_then(|s| Path::new(s).file_stem()?.to_str())
            .map(id)
            .or_else(|| parent.as_deref().map(id));
        if let Some(parent) = named {
            links.insert(("pi", parent, child.to_owned()));
        }
    }
    Ok(())
}

// Files below the normal `<project>/<file>` level, with the first directory name under the project.
fn nested_files(root: &Path, skip: &[&str]) -> Result<Vec<(Option<String>, PathBuf)>, ParseError> {
    let mut pending = Vec::new();
    for project in children(root)? {
        if !project.file_type()?.is_dir() {
            continue;
        }
        if child_dir(&project.file_name()) {
            pending.push((None, project.path()));
            continue;
        }
        for entry in children(&project.path())? {
            if entry.file_type()?.is_dir() {
                let name = entry
                    .file_name()
                    .to_str()
                    .filter(|n| !child_dir(OsStr::new(n)))
                    .map(str::to_owned);
                pending.push((name, entry.path()));
            }
        }
    }
    let mut found = Vec::new();
    while let Some((parent, dir)) = pending.pop() {
        for entry in children(&dir)? {
            let ty = entry.file_type()?;
            let p = entry.path();
            if ty.is_dir() {
                if !entry
                    .file_name()
                    .to_str()
                    .is_some_and(|n| skip.contains(&n))
                {
                    pending.push((parent.clone(), p));
                }
            } else if ty.is_file() && jsonl(&p) {
                found.push((parent.clone(), p));
            }
        }
    }
    Ok(found)
}
