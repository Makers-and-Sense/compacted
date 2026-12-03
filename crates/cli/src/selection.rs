//! Which local history to read: everything discovered, or an explicit selection file.
use super::Result;
use measures::{Corpus, Selection, Store};
use serde::Deserialize;
use std::{
    collections::{BTreeSet, HashSet},
    fs,
    path::{Path, PathBuf},
};

/// A selection file: exclusions over discovered history, or an explicit list of stores.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct SelectionFile {
    sources: Option<Vec<Source>>,
    #[serde(default)]
    exclude_tools: BTreeSet<String>,
    #[serde(default)]
    exclude_projects: BTreeSet<String>,
    #[serde(default)]
    exclude_dates: Vec<DateRange>,
}

#[derive(Deserialize, PartialEq, Eq, Hash)]
#[serde(tag = "harness", rename_all = "snake_case", deny_unknown_fields)]
enum Source {
    Pi { path: PathBuf },
    Claude { path: PathBuf },
    Codex { path: PathBuf },
    Opencode { path: PathBuf, session_id: String },
}

impl Source {
    fn name(&self) -> &'static str {
        match self {
            Self::Pi { .. } => "pi",
            Self::Claude { .. } => "claude",
            Self::Codex { .. } => "codex",
            Self::Opencode { .. } => "opencode",
        }
    }

    fn resolve(&mut self, directory: &Path) -> std::io::Result<()> {
        let path = match self {
            Self::Pi { path } => {
                // Pi needs the original alias as well as the canonical path to resolve fork parents.
                *path = directory.join(&*path);
                return Ok(());
            }
            Self::Claude { path } | Self::Codex { path } | Self::Opencode { path, .. } => path,
        };
        *path = directory.join(&*path).canonicalize()?;
        Ok(())
    }

    fn store(&self) -> Store<'_> {
        match self {
            Self::Pi { path } => Store::Pi(path),
            Self::Claude { path } => Store::Claude(path),
            Self::Codex { path } => Store::Codex(path),
            Self::Opencode { path, session_id } => Store::OpenCode {
                database: path,
                session_id,
            },
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DateRange {
    start: String,
    end: String,
}

fn tool_name(name: &str) -> Result<&str> {
    let name = match name {
        "claude-code" => "claude",
        "grok-cli" => "grok",
        "antigravity-cli" => "antigravity",
        "roo-code" => "roo",
        "kilo-code" => "kilo",
        "gemini-cli" => "gemini",
        "copilot-cli" => "copilot",
        s => s,
    };
    if !measures::DISCOVERY_TOOLS.contains(&name) {
        return Err(format!(
            "Unknown tool '{name}'. Expected one of: {}.",
            measures::DISCOVERY_TOOLS.join(", ")
        )
        .into());
    }
    Ok(name)
}

/// A tool's name for people.
pub(super) fn tool_title(id: &str) -> &str {
    match id {
        "pi" => "Pi",
        "claude" => "Claude Code",
        "codex" => "Codex",
        "opencode" => "OpenCode",
        "grok" => "Grok CLI",
        "antigravity" => "Antigravity CLI",
        "droid" => "Droid",
        "cursor" => "Cursor",
        "amp" => "Amp",
        "cline" => "Cline",
        "roo" => "Roo Code",
        "kilo" => "Kilo Code",
        "gemini" => "Gemini CLI",
        "copilot" => "Copilot CLI",
        _ => id,
    }
}

/// The sessions to count: those in the selection file at `input` (or all discovered history),
/// less the tools and projects excluded on the command line. `step` reports reading progress
/// (see `Corpus::discover_with`).
pub(super) fn corpus(
    input: Option<&Path>,
    tools: BTreeSet<String>,
    projects: BTreeSet<String>,
    step: &mut dyn FnMut(measures::Step),
) -> Result<Corpus> {
    let mut config: SelectionFile = if let Some(p) = input {
        let bytes = fs::read(p).map_err(|error| format!("Cannot read selection: {error}"))?;
        serde_json::from_slice(&bytes).map_err(|error| format!("Invalid selection: {error}"))?
    } else {
        SelectionFile::default()
    };
    let mut skip = BTreeSet::new();
    for name in config.exclude_tools.into_iter().chain(tools) {
        skip.insert(tool_name(&name)?.to_owned());
    }
    config.exclude_projects.extend(projects);
    if config.exclude_projects.contains("") {
        return Err("Project exclusions cannot be empty.".into());
    }
    let selection = Selection {
        excluded_projects: config.exclude_projects,
        excluded_dates: config
            .exclude_dates
            .iter()
            .map(|date| Ok(measures::timestamp(&date.start)?..measures::timestamp(&date.end)?))
            .collect::<std::result::Result<_, measures::MeasureError>>()?,
    };
    let Some(mut sources) = config.sources else {
        return Ok(Corpus::discover_with(&skip, &selection, step)?);
    };
    sources.retain(|s| !skip.contains(s.name()));
    let directory = input.and_then(Path::parent).unwrap_or(Path::new("."));
    for source in &mut sources {
        source
            .resolve(directory)
            .map_err(|error| format!("Cannot open a selected session store: {error}"))?;
    }
    let mut selected = HashSet::new();
    Ok(Corpus::select(
        sources
            .iter()
            .filter(|source| selected.insert(*source))
            .map(Source::store),
        &selection,
    )?)
}
