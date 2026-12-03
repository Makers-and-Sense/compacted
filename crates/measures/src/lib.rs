//! Selected local session evidence and the private facts stream counted from it.
pub mod facts;
mod file_mix;
mod setup;
mod tools;

pub use parsers::Role;
pub use parsers::discovery::{Step, TOOLS as DISCOVERY_TOOLS};
use setup::SetupKind;

/// Skill names this turn recorded using (envelope, definition read, or skill tool). Local only:
/// names are raw and can be private.
pub fn skills_used<'a>(turn: &'a parsers::Turn, mut visit: impl FnMut(&'a str)) {
    setup::observations(turn, |kind, name, _| {
        if kind == SetupKind::Skill {
            visit(name)
        }
    });
}

use chrono::{DateTime, Datelike, Utc};
use parsers::{
    Exclusions, ParseError, ParseOutput, Session, parse_claude, parse_codex, parse_opencode,
    parse_pi, parse_pi_store_with_aliases,
};
use std::{
    collections::BTreeSet,
    ops::Range,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub enum MeasureError {
    Parse(ParseError),
    InvalidTimestamp,
    InvalidDateRange,
    UndatedSelection,
    SelectionChanged,
}

impl std::fmt::Display for MeasureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Parse(error) => return error.fmt(f),
            Self::InvalidTimestamp => "invalid recorded timestamp",
            Self::InvalidDateRange => "date exclusions must have a start before their end",
            Self::UndatedSelection => "cannot apply date exclusions to an undated session",
            Self::SelectionChanged => "a Pi session changed during date selection",
        })
    }
}
impl std::error::Error for MeasureError {}
impl From<ParseError> for MeasureError {
    fn from(error: ParseError) -> Self {
        Self::Parse(error)
    }
}

pub enum Store<'a> {
    Pi(&'a Path),
    Claude(&'a Path),
    Codex(&'a Path),
    OpenCode {
        database: &'a Path,
        session_id: &'a str,
    },
}

#[derive(Clone, Debug, Default)]
pub struct Selection {
    /// Private directory roots; omit unknown directories if a project opt-out is active.
    pub excluded_projects: BTreeSet<String>,
    /// UTC intervals; exclude a session if its recorded time span overlaps one.
    pub excluded_dates: Vec<Range<DateTime<Utc>>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectionExclusions {
    pub projects: u64,
    pub dates: u64,
}

pub struct Corpus {
    sessions: Vec<Session>,
    parser_exclusions: Exclusions,
    selection_exclusions: SelectionExclusions,
}

impl Corpus {
    /// Select before Pi fork ownership and corpus-wide template detection.
    pub fn select<'a>(
        inputs: impl IntoIterator<Item = Store<'a>>,
        selection: &Selection,
    ) -> Result<Self, MeasureError> {
        let mut outputs = Vec::new();
        let mut pi = Vec::new();
        for input in inputs {
            match input {
                Store::Pi(p) => pi.push(p),
                Store::Claude(p) => outputs.push(parse_claude(p)?),
                Store::Codex(p) => outputs.push(parse_codex(p)?),
                Store::OpenCode {
                    database,
                    session_id,
                } => outputs.push(parse_opencode(database, session_id)?),
            }
        }
        Self::assemble(pi, None, outputs, selection, &mut |_| {})
    }

    /// Read every supported local history not in `skip`, calling `step` as each tool's
    /// history is read and as sessions are put together.
    pub fn discover_with(
        skip: &BTreeSet<String>,
        selection: &Selection,
        step: &mut dyn FnMut(Step),
    ) -> Result<Self, MeasureError> {
        let found = parsers::discovery::discover_with(skip, step)?;
        step(Step::Sessions { done: 0, total: 0 });
        Self::assemble(
            found.pi.iter().map(PathBuf::as_path),
            Some(&found.pi_aliases),
            found.outputs,
            selection,
            step,
        )
    }

    fn assemble<'a>(
        pi_files: impl IntoIterator<Item = &'a Path>,
        aliases: Option<&std::collections::HashMap<PathBuf, PathBuf>>,
        outputs: Vec<ParseOutput>,
        selection: &Selection,
        step: &mut dyn FnMut(Step),
    ) -> Result<Self, MeasureError> {
        if selection.excluded_dates.iter().any(|r| r.start >= r.end) {
            return Err(MeasureError::InvalidDateRange);
        }
        let mut exclusions = SelectionExclusions::default();
        let mut sources = Vec::with_capacity(outputs.len() + 1);
        for mut parsed in outputs {
            let mut retained = Vec::new();
            for session in parsed.sessions {
                if project_excluded(session.working_directory.as_deref(), selection)
                    || session
                        .other_directories
                        .iter()
                        .any(|p| project_excluded(Some(p), selection))
                {
                    exclusions.projects += 1;
                } else if date_excluded(&session, selection)? {
                    exclusions.dates += 1;
                } else {
                    retained.push(session);
                }
            }
            parsed.sessions = retained;
            sources.push(parsed);
        }
        let pi = parse_pi_store_with_aliases::<MeasureError>(
            pi_files,
            aliases,
            |path, directory| {
                if project_excluded(directory, selection) {
                    exclusions.projects += 1;
                    return Ok(false);
                }
                if !selection.excluded_dates.is_empty()
                    && let Some(session) = parse_pi(path)?.sessions.first()
                    && date_excluded(session, selection)?
                {
                    exclusions.dates += 1;
                    return Ok(false);
                }
                Ok(true)
            },
            &mut |done, total| step(Step::Sessions { done, total }),
        )?;
        for session in &pi.sessions {
            if date_excluded(session, selection)? {
                return Err(MeasureError::SelectionChanged);
            }
        }
        sources.push(pi);
        let parsed = ParseOutput::assemble(sources);
        Ok(Self {
            sessions: parsed.sessions,
            parser_exclusions: parsed.exclusions,
            selection_exclusions: exclusions,
        })
    }

    pub fn malformed_records(&self) -> u64 {
        self.parser_exclusions.malformed
    }

    /// What the parsers dropped across all history read.
    pub fn parser_exclusions(&self) -> &Exclusions {
        &self.parser_exclusions
    }

    /// Raw selected evidence, for local processing only.
    pub fn sessions(&self) -> &[Session] {
        &self.sessions
    }
}

pub fn timestamp(value: &str) -> Result<DateTime<Utc>, MeasureError> {
    let date = if let Ok(ms) = value.parse::<i64>() {
        DateTime::from_timestamp_millis(ms).ok_or(MeasureError::InvalidTimestamp)?
    } else {
        DateTime::parse_from_rfc3339(value)
            .map_err(|_| MeasureError::InvalidTimestamp)?
            .with_timezone(&Utc)
    };
    if !(0..=9999).contains(&date.year()) {
        return Err(MeasureError::InvalidTimestamp);
    }
    Ok(date)
}

fn project_excluded(directory: Option<&str>, selection: &Selection) -> bool {
    !selection.excluded_projects.is_empty()
        && directory.is_none_or(|key| {
            selection
                .excluded_projects
                .iter()
                .any(|p| Path::new(key).starts_with(p))
        })
}

fn date_excluded(session: &Session, selection: &Selection) -> Result<bool, MeasureError> {
    if selection.excluded_dates.is_empty() {
        return Ok(false);
    }
    let (start, end) = recorded_span(session)?;
    Ok(selection
        .excluded_dates
        .iter()
        .any(|range| start < range.end && end >= range.start))
}

fn recorded_span(session: &Session) -> Result<(DateTime<Utc>, DateTime<Utc>), MeasureError> {
    let mut span = None::<(DateTime<Utc>, DateTime<Utc>)>;
    for turn in &session.turns {
        match turn.timestamp.as_deref() {
            Some(raw) => {
                let date = timestamp(raw)?;
                span = Some(span.map_or((date, date), |(start, end)| {
                    (start.min(date), end.max(date))
                }));
            }
            None if turn.role == Role::User => return Err(MeasureError::UndatedSelection),
            None => (),
        }
    }
    span.ok_or(MeasureError::UndatedSelection)
}
