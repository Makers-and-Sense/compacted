//! Compacted: aggregate one year of private facts and render the year in review.
//! The local file is the cart player (`player`); compacted.dev renders the page (`page`).
pub mod cart;
pub mod edits;
pub mod github;
pub mod player;
pub mod prune;
pub mod stats;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    io::{self, Write},
};

/// Everything the page needs, aggregated from the private facts stream for one UTC year.
/// Fields the page does not read are not serialized, so a published year carries only what
/// its page can show.
#[derive(Default, Serialize, Deserialize)]
pub struct Year {
    pub year: String,
    #[serde(skip)]
    labels: HashMap<u64, Option<String>>,
    #[serde(skip)]
    harness: HashMap<u64, String>,
    #[serde(skip)]
    project: HashMap<u64, u64>,
    pub children: HashMap<u64, u64>,
    pub tokens_by_month: BTreeMap<String, u64>,
    pub tokens_by_day: HashMap<String, u64>,
    /// fresh input, cache read, cache write, output
    pub token_parts: [u64; 4],
    #[serde(skip)]
    model_tokens: HashMap<u64, u64>,
    pub session_tokens: HashMap<u64, u64>,
    pub active: BTreeMap<String, HashSet<u64>>,
    pub prompt_days: BTreeSet<String>,
    /// (unix seconds, session) of each prompt this year, for parallel-session detection.
    #[serde(skip)]
    prompts: Vec<(i64, u64)>,
    /// Prompts by local hour of the week, Monday 00:00 first (see `localize`).
    pub hour_of_week: Vec<u64>,
    /// Prompts whose local time came from one of your commits within 12 hours.
    pub placed_by_commit: usize,
    pub lines: (u64, u64),
    #[serde(skip)]
    files: HashSet<u64>,
    #[serde(skip)]
    lines_by_format: HashMap<String, u64>,
    pub commits: u64,
    pub pushes: u64,
    /// Session -> UTC days with a prompt this year.
    pub session_days: HashMap<u64, BTreeSet<String>>,
    /// None when the local Git check was skipped.
    pub git: Option<Matched>,
    pub first_prompt: HashMap<u64, String>,
    /// Raw skill name -> (first use in all history, sessions using it this year).
    #[serde(skip)]
    pub skills: HashMap<String, (String, usize)>,
    pub delegating: HashSet<u64>,
    pub delegations_by_month: BTreeMap<String, u64>,
    #[serde(skip)]
    delegation_tools: HashMap<u64, HashSet<u64>>,
    /// Session -> earliest prompt in all history, to say how far back each agent's history reaches.
    #[serde(skip)]
    reach: HashMap<u64, String>,
    /// Claude Code's `cleanupPeriodDays`, when its settings file sets one.
    pub claude_keep_days: Option<u64>,
}

impl Year {
    pub fn new(year: i32) -> Self {
        Self {
            year: year.to_string(),
            hour_of_week: vec![0; 168],
            ..Self::default()
        }
    }

    pub fn row(&mut self, r: Value) {
        let num = |v: &Value| v.as_u64();
        match r["row"].as_str() {
            Some("symbol") => {
                if let Some(id) = num(&r["id"]) {
                    self.labels
                        .insert(id, r["label"].as_str().map(str::to_owned));
                }
            }
            Some("session") => {
                let Some(s) = num(&r["session"]) else { return };
                if let Some(h) = r["harness"].as_str() {
                    self.harness.insert(s, h.to_owned());
                }
                if let Some(p) = num(&r["project"]) {
                    self.project.insert(s, p);
                }
                if let Some(c) = num(&r["child_sessions"]).filter(|c| *c > 0) {
                    self.children.insert(s, c);
                }
            }
            Some("event") => self.event(&r),
            _ => {}
        }
    }

    fn event(&mut self, r: &Value) {
        let (Some(utc), Some(s)) = (r["utc"].as_str(), r["session"].as_u64()) else {
            return;
        };
        if r["role"] == "user" {
            let first = self.reach.entry(s).or_insert_with(|| utc.to_owned());
            if utc < first.as_str() {
                *first = utc.to_owned();
            }
        }
        if !utc.starts_with(&self.year) {
            return;
        }
        let month = &utc[..7];
        if let Some(t) = r["tokens"].as_object() {
            let get = |k: &str| t.get(k).and_then(Value::as_u64).unwrap_or(0);
            let parts = [
                get("fresh_input"),
                get("cache_read"),
                get("cache_write"),
                get("output"),
            ];
            let n: u64 = parts.iter().sum();
            for (total, part) in self.token_parts.iter_mut().zip(parts) {
                *total += part;
            }
            *self.tokens_by_month.entry(month.to_owned()).or_default() += n;
            *self.tokens_by_day.entry(utc[..10].to_owned()).or_default() += n;
            *self.session_tokens.entry(s).or_default() += n;
            if let Some(m) = r["model"].as_u64() {
                *self.model_tokens.entry(m).or_default() += n;
            }
        }
        if r["role"] == "user" {
            self.active.entry(month.to_owned()).or_default().insert(s);
            self.prompt_days.insert(utc[..10].to_owned());
            if let Ok(t) = chrono::DateTime::parse_from_rfc3339(utc) {
                self.prompts.push((t.to_utc().timestamp(), s));
            }
            self.session_days
                .entry(s)
                .or_default()
                .insert(utc[..10].to_owned());
            let first = self.first_prompt.entry(s).or_insert_with(|| utc.to_owned());
            if utc < first.as_str() {
                *first = utc.to_owned();
            }
        }
        for a in r["activity"].as_array().into_iter().flatten() {
            self.commits += u64::from(a == "commit_command");
            self.pushes += u64::from(a == "push_command");
        }
        for a in r["artifacts"].as_array().into_iter().flatten() {
            if a["operation"] == "read" {
                continue;
            }
            if let Some(f) = a["file"].as_u64() {
                self.files.insert(f);
            }
            let added = a["line_delta"]["added"].as_u64().unwrap_or(0);
            self.lines.0 += added;
            self.lines.1 += a["line_delta"]["removed"].as_u64().unwrap_or(0);
            if let Some(f) = a["format"].as_str() {
                *self.lines_by_format.entry(f.to_owned()).or_default() += added;
            }
        }
        if r["activity"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == "delegation"))
        {
            self.delegating.insert(s);
            *self
                .delegations_by_month
                .entry(month.to_owned())
                .or_default() += 1;
            if let Some(t) = r["tool"].as_u64() {
                self.delegation_tools.entry(t).or_default().insert(s);
            }
        }
    }

    fn label(&self, id: u64) -> Option<&str> {
        self.labels.get(&id).and_then(Option::as_deref)
    }

    pub fn sessions(&self) -> HashSet<u64> {
        self.active.values().flatten().copied().collect()
    }
}

/// Parse each JSON line as `facts::write` produces it, without keeping the stream.
pub struct Lines<'a> {
    pub pending: Vec<u8>,
    pub year: &'a mut Year,
    /// Called with the session number as each session's rows begin.
    pub session: &'a mut dyn FnMut(u64),
}
impl Write for Lines<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(bytes);
        let mut start = 0;
        while let Some(end) = self.pending[start..].iter().position(|b| *b == b'\n') {
            let line = &self.pending[start..start + end];
            let row: Value = serde_json::from_slice(line).map_err(io::Error::other)?;
            if row["row"] == "session"
                && let Some(n) = row["session"].as_u64()
            {
                (self.session)(n);
            }
            self.year.row(row);
            start += end + 1;
        }
        self.pending.drain(..start);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Skills named in the page's cloud: the most-used ones in rotation.
pub(crate) const SHOWN_SKILLS: usize = 48;

/// The skills drawn in the cloud, most sessions first. `skills` is sorted that way.
pub(crate) fn cloud(skills: &[SkillRow]) -> impl Iterator<Item = &SkillRow> {
    skills.iter().filter(|s| s.sessions >= 3).take(SHOWN_SKILLS)
}

/// The new skill picked up fastest, outside the top three.
pub(crate) fn takeoff(skills: &[SkillRow]) -> Option<&SkillRow> {
    skills
        .iter()
        .skip(3)
        .filter(|s| s.new && s.sessions >= 5)
        .max_by(|a, b| a.pace.total_cmp(&b.pace))
}

#[derive(Serialize, Deserialize)]
pub struct SkillRow {
    pub name: String,
    pub sessions: usize,
    pub first: String,
    pub new: bool,
    /// Sessions per month since the skill entered use (or since January 1).
    pub pace: f64,
}
#[derive(Serialize, Deserialize)]
pub struct Derived {
    pub sessions: usize,
    pub projects: usize,
    pub billion_days: usize,
    pub multi_agent: usize,
    pub child_sessions: u64,
    pub median_tokens: (u64, u64),
    pub adopted: Option<String>,
    pub mechanisms: Vec<(usize, String)>,
    pub skills: Vec<SkillRow>,
    pub crew: Vec<(usize, String)>,
    pub models: Vec<(u64, String)>,
    pub files: usize,
    pub formats: Vec<(u64, String)>,
    pub parallel: Parallel,
    /// Agent name -> UTC day of its earliest prompt still on this machine.
    pub coverage: Vec<(String, String)>,
    pub has_claude: bool,
}

const NEARBY_SECS: i64 = 12 * 3600;

impl Year {
    /// Put each prompt on the local clock of where you were. A commit of yours within 12 hours
    /// carries the UTC offset your clock had then; otherwise this machine's time zone is used,
    /// with its daylight-saving rules for that date.
    pub fn localize(&mut self, zones: &[(i64, i32)]) {
        use chrono::{Datelike, Offset, TimeZone, Timelike};
        for (t, _) in &self.prompts {
            let at = zones.partition_point(|z| z.0 < *t);
            let near = [at.checked_sub(1), Some(at)]
                .into_iter()
                .flatten()
                .filter_map(|i| zones.get(i))
                .map(|z| ((z.0 - t).abs(), z.1))
                .filter(|z| z.0 <= NEARBY_SECS)
                .min();
            let Some(utc) = chrono::DateTime::from_timestamp(*t, 0) else {
                continue;
            };
            let offset = match near {
                Some((_, secs)) => {
                    self.placed_by_commit += 1;
                    secs
                }
                None => chrono::Local
                    .offset_from_utc_datetime(&utc.naive_utc())
                    .fix()
                    .local_minus_utc(),
            };
            let local = utc.naive_utc() + chrono::Duration::seconds(offset.into());
            let slot = local.weekday().num_days_from_monday() * 24 + local.hour();
            self.hour_of_week[slot as usize] += 1;
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Parallel {
    pub prompts: usize,
    /// Prompts sent while switching between sessions (see `Year::parallel`).
    pub during: usize,
    pub days: usize,
    pub sessions: usize,
    /// Most sessions prompted within one 30-minute window, and the UTC day it happened.
    pub peak: (usize, String),
}

const WINDOW_SECS: i64 = 30 * 60;

impl Year {
    /// A switch is: prompt session A, prompt a different session, then prompt A again, all
    /// within 30 minutes. The three prompts count as sent in parallel.
    fn parallel(&self) -> Parallel {
        let mut p = self.prompts.clone();
        p.sort_unstable();
        let day = |t: i64| {
            chrono::DateTime::from_timestamp(t, 0)
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default()
        };
        let mut last: HashMap<u64, usize> = HashMap::new();
        let mut during = vec![false; p.len()];
        let mut sessions = HashSet::new();
        for i in 0..p.len() {
            let (t, s) = p[i];
            if let Some(&j) = last.get(&s)
                && t - p[j].0 <= WINDOW_SECS
                && let Some(k) = (j + 1..i).find(|k| p[*k].1 != s)
            {
                for x in [j, k, i] {
                    during[x] = true;
                }
                sessions.extend([s, p[k].1]);
            }
            last.insert(s, i);
        }
        let days: HashSet<String> = p
            .iter()
            .zip(&during)
            .filter(|(_, d)| **d)
            .map(|((t, _), _)| day(*t))
            .collect();
        let (mut peak, mut lo) = ((0, String::new()), 0);
        let mut open: HashMap<u64, usize> = HashMap::new();
        for hi in 0..p.len() {
            *open.entry(p[hi].1).or_default() += 1;
            while p[hi].0 - p[lo].0 > WINDOW_SECS {
                let n = open.get_mut(&p[lo].1).expect("counted");
                *n -= 1;
                if *n == 0 {
                    open.remove(&p[lo].1);
                }
                lo += 1;
            }
            if open.len() > peak.0 {
                peak = (open.len(), day(p[hi].0));
            }
        }
        Parallel {
            prompts: p.len(),
            during: during.iter().filter(|d| **d).count(),
            days: days.len(),
            sessions: sessions.len(),
            peak,
        }
    }
}

fn median(mut v: Vec<u64>) -> u64 {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    let m = v.len() / 2;
    if !v.len().is_multiple_of(2) {
        v[m]
    } else {
        (v[m - 1] + v[m]) / 2
    }
}

impl Year {
    pub fn derive(&self, today: chrono::NaiveDate) -> Derived {
        let year = self.sessions();
        // A session counts if it handed a task to another agent or recorded a linked child agent.
        let multi: HashSet<u64> = self
            .delegating
            .iter()
            .chain(self.children.keys())
            .copied()
            .filter(|s| year.contains(s))
            .collect();
        let tokens = |s: &u64| self.session_tokens.get(s).copied().filter(|n| *n > 0);
        let with = multi.iter().filter_map(tokens).collect();
        let without = year.difference(&multi).filter_map(tokens).collect();
        let adopted = multi
            .iter()
            .filter_map(|s| self.first_prompt.get(s))
            .min()
            .cloned();
        let tool = |t: &str| match t {
            "agent" => "Claude Code agents",
            "task" => "Task tools (OpenCode, Amp)",
            "newtask" => "Roo and Kilo subtasks",
            "subagent" => "Pi subagents",
            "delegate" => "Pi delegate",
            "spawn_agent" => "Codex agents",
            _ => "Extension tools",
        };
        let mut mechanisms: BTreeMap<&str, HashSet<u64>> = BTreeMap::new();
        for (t, sessions) in &self.delegation_tools {
            mechanisms
                .entry(tool(self.label(*t).unwrap_or_default()))
                .or_default()
                .extend(sessions);
        }
        let mut mechanisms: Vec<_> = mechanisms
            .into_iter()
            .map(|(n, s)| (s.len(), n.to_owned()))
            .collect();
        mechanisms.sort_unstable_by(|a, b| b.cmp(a));

        let start = format!("{}-01-01", self.year);
        let mut skills: Vec<_> = self
            .skills
            .iter()
            .filter(|(_, (_, n))| *n > 0)
            .map(|(name, (first, n))| {
                let from = chrono::NaiveDate::parse_from_str(
                    first.get(..10).unwrap_or(&start).max(&start),
                    "%Y-%m-%d",
                )
                .ok();
                let days = from.map_or(30, |f| (today - f).num_days().max(30));
                SkillRow {
                    name: name.clone(),
                    sessions: *n,
                    new: first.as_str() >= start.as_str(),
                    first: first.clone(),
                    pace: *n as f64 * 30.44 / days as f64,
                }
            })
            .collect();
        skills.sort_unstable_by(|a, b| b.sessions.cmp(&a.sessions).then(a.name.cmp(&b.name)));
        // Keep only the names the page shows; the rest still count, but travel nameless.
        let shown: HashSet<String> = skills
            .iter()
            .take(3)
            .chain(cloud(&skills))
            .chain(takeoff(&skills))
            .map(|s| s.name.clone())
            .collect();
        for s in &mut skills {
            if !shown.contains(&s.name) {
                s.name.clear();
            }
        }

        let names = |h: &str| match h {
            "pi" => "Pi".to_owned(),
            "claude-code" => "Claude Code".to_owned(),
            "codex" => "Codex".to_owned(),
            "opencode" => "OpenCode".to_owned(),
            other => other.to_owned(),
        };
        let mut crew: HashMap<String, usize> = HashMap::new();
        for s in &year {
            if let Some(h) = self.harness.get(s) {
                *crew.entry(names(h)).or_default() += 1;
            }
        }
        let mut reach: BTreeMap<String, &str> = BTreeMap::new();
        for (s, first) in &self.reach {
            if let Some(h) = self.harness.get(s) {
                let day = &first[..10.min(first.len())];
                let at = reach.entry(names(h)).or_insert(day);
                if day < *at {
                    *at = day;
                }
            }
        }
        let mut crew: Vec<_> = crew.into_iter().map(|(n, c)| (c, n)).collect();
        crew.sort_unstable_by(|a, b| b.cmp(a));
        // Same order as the crew list: most sessions first.
        let coverage = crew
            .iter()
            .filter_map(|(_, n)| Some((n.clone(), (*reach.get(n)?).to_owned())))
            .collect();
        let mut models: Vec<_> = self
            .model_tokens
            .iter()
            .map(|(m, n)| (*n, self.label(*m).unwrap_or("Unnamed model").to_owned()))
            .collect();
        models.sort_unstable_by(|a, b| b.cmp(a));
        models.truncate(6);
        let mut formats: Vec<_> = self
            .lines_by_format
            .iter()
            .filter(|(f, n)| **n > 0 && f.as_str() != "Other file formats")
            .map(|(f, n)| (*n, f.clone()))
            .collect();
        formats.sort_unstable_by(|a, b| b.cmp(a));
        formats.truncate(5);
        Derived {
            sessions: year.len(),
            projects: year
                .iter()
                .filter_map(|s| self.project.get(s))
                .collect::<BTreeSet<_>>()
                .len(),
            billion_days: self
                .tokens_by_day
                .values()
                .filter(|n| **n >= 1_000_000_000)
                .count(),
            child_sessions: multi.iter().filter_map(|s| self.children.get(s)).sum(),
            multi_agent: multi.len(),
            median_tokens: (median(with), median(without)),
            adopted,
            mechanisms,
            skills,
            crew,
            models,
            files: self.files.len(),
            formats,
            parallel: self.parallel(),
            coverage,
            has_claude: self.harness.values().any(|h| h == "claude-code"),
        }
    }
}

/// Sessions tied to one of your commits by the local Git check.
#[derive(Default, Serialize, Deserialize)]
pub struct Matched {
    pub sessions: HashSet<u64>,
    /// Sessions matched only through commit IDs saved in the session's own history.
    pub by_saved_id: usize,
    pub in_repo: usize,
    /// Sorted (time, UTC offset seconds) of your commits: evidence of your local time that day.
    #[serde(skip)]
    pub zones: Vec<(i64, i32)>,
}

/// Schema of a published year. Bump it when `Published` changes shape.
pub const SCHEMA: u32 = 1;

/// Everything needed to render one year's page again, exactly as it was made locally.
#[derive(Serialize, Deserialize)]
pub struct Published {
    pub schema: u32,
    pub year: Year,
    pub derived: Derived,
    pub github: Option<github::Contributions>,
    /// When the page was made; the page reads as of this moment wherever it is rendered.
    pub made: chrono::DateTime<chrono::Utc>,
}

/// The year embedded in a local file (see `player::local_player`).
pub fn embedded(html: &str) -> Option<&str> {
    let start = html.find(r#"<script type="application/json" id="compacted-data">"#)?;
    let rest = &html[start..];
    let rest = &rest[rest.find('>')? + 1..];
    Some(&rest[..rest.find("</script>")?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_skill_names_the_page_shows_are_kept() {
        let mut y = Year::new(2026);
        for (name, n) in [("a", 9), ("b", 8), ("c", 7), ("d", 4), ("e", 1), ("f", 1)] {
            y.skills
                .insert(name.into(), ("2026-03-01T00:00:00Z".into(), n));
        }
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let d = y.derive(today);
        let names: Vec<&str> = d.skills.iter().map(|s| s.name.as_str()).collect();
        // Top three, the cloud (three or more sessions), then the takeoff; one-offs go nameless.
        assert_eq!(names, ["a", "b", "c", "d", "", ""]);
        assert_eq!(d.skills.len(), 6, "every skill still counts");
    }
}
