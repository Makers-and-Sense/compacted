//! The yearly registration record: the counts behind a year plus a fingerprint for each of its
//! sessions, sent only when the author opts in with `compacted register`. compacted.dev
//! keeps it with the author's account, records which account registered each session first,
//! and checks it for internal consistency. It never holds names of skills, projects, files or
//! models, transcripts, prompts, session IDs or timestamps.
use super::{Derived, Year};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashSet};

/// Shape of a registration record. Bump it when `Stats` changes shape.
pub const STATS_VERSION: u32 = 1;
/// Most sessions one record may register.
pub const MAX_FINGERPRINTS: usize = 200_000;

/// One session's fingerprint: 128 bits of SHA-256 over the harness, the session's own ID and its
/// first recorded timestamp, each length-prefixed. The same session gives the same fingerprint on
/// every machine and every run; the fingerprint reveals neither the ID nor the time.
pub fn fingerprint(harness: &str, session_id: &str, first_timestamp: &str) -> String {
    let mut h = Sha256::new().chain_update(b"compacted.dev/session/v1");
    for part in [harness, session_id, first_timestamp] {
        h.update((part.len() as u64).to_be_bytes());
        h.update(part);
    }
    let digest = h.finalize();
    digest[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Corpus-wide parser counts, over all history read, not only this year.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    /// Prompts kept as typed by a person.
    pub prompts: u64,
    /// Prompts dropped as repeated templates.
    pub templated: u64,
    /// Sessions dropped as scripted runs.
    pub scripted: u64,
    /// Records dropped as not typed by a person.
    pub non_human: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stats {
    pub v: u32,
    pub year: i32,
    /// The compacted version that made the record.
    pub client: String,
    pub sessions: u64,
    pub prompts: u64,
    pub projects: u64,
    pub active_days: u64,
    pub active_weeks: u64,
    pub months_active: u64,
    pub longest_streak: u64,
    pub tokens: u64,
    pub cache_read: u64,
    pub tokens_by_month: [u64; 12],
    pub max_day_tokens: u64,
    /// Prompts by local hour of the week, Monday 00:00 first.
    pub hour_of_week: Vec<u64>,
    /// Sessions by coding agent.
    pub agents: Vec<(String, u64)>,
    pub models: u64,
    pub skills_used: u64,
    /// Skills used in three or more sessions.
    pub skills_reused: u64,
    pub mechanisms: u64,
    pub multi_agent: u64,
    pub child_sessions: u64,
    pub parallel_peak: u64,
    pub parallel_prompts: u64,
    pub lines_added: u64,
    pub lines_removed: u64,
    pub files: u64,
    pub commits: u64,
    pub pushes: u64,
    /// Sessions matched to the author's own commits; None when the Git check was skipped.
    pub commit_matched: Option<u64>,
    /// Sessions by token total: under 10^4, then one bucket per power of ten, then 10^10 and up.
    pub session_tokens: [u64; 8],
    /// Sessions by days with a prompt: 1, 2, 3–7, 8–30, 31 and more.
    pub session_days: [u64; 5],
    pub history: History,
    /// One per session in `sessions`, sorted.
    pub fingerprints: Vec<String>,
}

const STATS_TAG: &str = r#"<script type="application/json" id="compacted-stats">"#;

/// A local page with its registration record embedded before the last `</body>`. The record is
/// kept apart from the year the page publishes, so it never travels with a draft.
pub fn embed(html: &str, s: &Stats) -> serde_json::Result<String> {
    let data = serde_json::to_string(s)?.replace('<', "\\u003c");
    let at = html.rfind("</body>").unwrap_or(html.len());
    let mut out = String::with_capacity(html.len() + STATS_TAG.len() + data.len() + 9);
    out.push_str(&html[..at]);
    out.push_str(STATS_TAG);
    out.push_str(&data);
    out.push_str("</script>");
    out.push_str(&html[at..]);
    Ok(out)
}

/// The registration record embedded in a local page.
pub fn embedded(html: &str) -> Option<&str> {
    let rest = &html[html.rfind(STATS_TAG)? + STATS_TAG.len()..];
    Some(&rest[..rest.find("</script>")?])
}

fn token_bucket(n: u64) -> usize {
    let mut b = 0;
    let mut edge = 10_000u64;
    while b < 7 && n >= edge {
        b += 1;
        edge = edge.saturating_mul(10);
    }
    b
}

fn day_bucket(n: usize) -> usize {
    match n {
        0 | 1 => 0,
        2 => 1,
        3..=7 => 2,
        8..=30 => 3,
        _ => 4,
    }
}

impl Stats {
    /// The record for a year already counted, localized and derived. `fingerprint` gives the
    /// fingerprint of a session by its number in the facts stream.
    pub fn new(
        y: &Year,
        d: &Derived,
        history: History,
        mut fingerprint: impl FnMut(u64) -> Option<String>,
    ) -> Self {
        use chrono::Datelike;
        let year_sessions = y.sessions();
        let days: Vec<chrono::NaiveDate> = y
            .prompt_days
            .iter()
            .filter_map(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
            .collect();
        let weeks: BTreeSet<(i32, u32)> = days
            .iter()
            .map(|d| (d.iso_week().year(), d.iso_week().week()))
            .collect();
        let (mut streak, mut run, mut last) = (0u64, 0u64, None);
        for d in &days {
            run = match last {
                Some(p) if *d - p == chrono::Duration::days(1) => run + 1,
                _ => 1,
            };
            streak = streak.max(run);
            last = Some(*d);
        }
        let mut by_month = [0u64; 12];
        for (m, n) in &y.tokens_by_month {
            if let Some(i) = m.get(5..7).and_then(|s| s.parse::<usize>().ok())
                && (1..=12).contains(&i)
            {
                by_month[i - 1] += n;
            }
        }
        let (mut session_tokens, mut session_days) = ([0u64; 8], [0u64; 5]);
        let mut fingerprints = Vec::with_capacity(year_sessions.len());
        for s in &year_sessions {
            session_tokens[token_bucket(y.session_tokens.get(s).copied().unwrap_or(0))] += 1;
            session_days[day_bucket(y.session_days.get(s).map_or(0, |d| d.len()))] += 1;
            if let Some(f) = fingerprint(*s) {
                fingerprints.push(f);
            }
        }
        fingerprints.sort_unstable();
        Self {
            v: STATS_VERSION,
            year: y.year.parse().unwrap_or_default(),
            client: concat!("compacted/", env!("CARGO_PKG_VERSION")).to_owned(),
            sessions: year_sessions.len() as u64,
            prompts: y.prompts.len() as u64,
            projects: d.projects as u64,
            active_days: days.len() as u64,
            active_weeks: weeks.len() as u64,
            months_active: y.active.values().filter(|s| !s.is_empty()).count() as u64,
            longest_streak: streak,
            tokens: y.token_parts.iter().sum(),
            cache_read: y.token_parts[1],
            tokens_by_month: by_month,
            max_day_tokens: y.tokens_by_day.values().copied().max().unwrap_or(0),
            hour_of_week: y.hour_of_week.clone(),
            agents: d.crew.iter().map(|(n, a)| (a.clone(), *n as u64)).collect(),
            models: y.model_tokens.values().filter(|n| **n > 0).count() as u64,
            skills_used: d.skills.len() as u64,
            skills_reused: d.skills.iter().filter(|s| s.sessions >= 3).count() as u64,
            mechanisms: d.mechanisms.len() as u64,
            multi_agent: d.multi_agent as u64,
            child_sessions: d.child_sessions,
            parallel_peak: d.parallel.peak.0 as u64,
            parallel_prompts: d.parallel.during as u64,
            lines_added: y.lines.0,
            lines_removed: y.lines.1,
            files: d.files as u64,
            commits: y.commits,
            pushes: y.pushes,
            commit_matched: y.git.as_ref().map(|g| g.sessions.len() as u64),
            session_tokens,
            session_days,
            history,
            fingerprints,
        }
    }

    /// Reject a record whose shape is wrong. Anything that parses and passes this is kept;
    /// doubts about its content are `flags`, not refusals.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.v != STATS_VERSION {
            return Err(
                "This registration was made by another version of compacted. Update it and try again.",
            );
        }
        if !(2000..=2100).contains(&self.year) {
            return Err("The year is out of range.");
        }
        if self.hour_of_week.len() != 168 {
            return Err("The hours of the week are malformed.");
        }
        let controls = |s: &str| s.chars().any(char::is_control);
        if self.client.len() > 40
            || controls(&self.client)
            || self.agents.len() > 64
            || self.agents.iter().any(|(a, _)| a.len() > 60 || controls(a))
        {
            return Err("The registration is malformed.");
        }
        if self.fingerprints.is_empty() || self.fingerprints.len() > MAX_FINGERPRINTS {
            return Err("A registration needs between one and 200,000 sessions.");
        }
        if !self.fingerprints.iter().all(|f| {
            f.len() == 32
                && f.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }) {
            return Err("A session fingerprint is malformed.");
        }
        Ok(())
    }

    /// Reasons to doubt a record, from the record alone. The site adds checks that need other
    /// records or the account. A flag marks a record for review; it never removes it.
    pub fn flags(&self) -> Vec<&'static str> {
        let mut flags = Vec::new();
        let sum = |v: &[u64]| v.iter().fold(0u64, |a, b| a.saturating_add(*b));
        let agents: u64 = self
            .agents
            .iter()
            .fold(0u64, |a, (_, n)| a.saturating_add(*n));
        let year_days = if chrono::NaiveDate::from_ymd_opt(self.year, 2, 29).is_some() {
            366
        } else {
            365
        };
        if sum(&self.tokens_by_month) != self.tokens
            || self.cache_read > self.tokens
            || self.max_day_tokens > self.tokens
            || sum(&self.hour_of_week) != self.prompts
            || sum(&self.session_tokens) != self.sessions
            || sum(&self.session_days) != self.sessions
            || agents != self.sessions
            || self.fingerprints.len() as u64 != self.sessions
            || self.sessions > self.prompts
            || self.active_days > self.prompts
            || self.active_days > year_days
            || self.longest_streak > self.active_days
            || self.active_weeks > self.active_days.min(54)
            || self.months_active > 12
            || self.multi_agent > self.sessions
            || self.parallel_prompts > self.prompts
            || self.commit_matched.is_some_and(|n| n > self.sessions)
        {
            flags.push("sum_mismatch");
        }
        if self.tokens > self.prompts.saturating_mul(20_000_000)
            || self.max_day_tokens > 20_000_000_000
            || self.prompts > self.active_days.saturating_mul(2_000)
            || self.lines_added > self.prompts.saturating_mul(5_000)
        {
            flags.push("implausible_rate");
        }
        if self.history.templated > self.history.prompts {
            flags.push("template_heavy");
        }
        if self.fingerprints.iter().collect::<HashSet<_>>().len() != self.fingerprints.len() {
            flags.push("duplicate_sessions");
        }
        flags
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn year() -> (Year, Derived) {
        let mut y = Year::new(2026);
        for (s, h) in [(1, "pi"), (2, "codex")] {
            y.row(json!({"row":"session","session":s,"harness":h,"project":s}));
        }
        let events = [
            (1, "2026-03-01T10:00:00Z", 5_000u64),
            (1, "2026-03-02T10:00:00Z", 7_000_000),
            (2, "2026-03-03T10:00:00Z", 30_000),
        ];
        for (s, t, n) in events {
            y.row(json!({"row":"event","session":s,"utc":t,"role":"user"}));
            y.row(json!({"row":"event","session":s,"utc":t,"role":"assistant","tokens":{"fresh_input":n,"cache_read":0,"cache_write":0,"output":0}}));
        }
        y.localize(&[]);
        let d = y.derive(chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        (y, d)
    }

    #[test]
    fn a_counted_year_is_consistent_and_names_nothing() {
        let (y, d) = year();
        let s = Stats::new(
            &y,
            &d,
            History {
                prompts: 3,
                ..History::default()
            },
            |n| Some(fingerprint("pi", &n.to_string(), "t")),
        );
        assert_eq!(s.check(), Ok(()));
        assert_eq!(s.flags(), Vec::<&str>::new());
        assert_eq!(
            (s.sessions, s.prompts, s.active_days, s.longest_streak),
            (2, 3, 3, 3)
        );
        assert_eq!(
            s.session_tokens,
            [0, 1, 0, 1, 0, 0, 0, 0],
            "a 30K and a 7M session"
        );
        assert_eq!(s.session_days, [1, 1, 0, 0, 0]);
        assert_eq!(s.tokens_by_month[2], 7_035_000);
        let text = serde_json::to_string(&s).unwrap();
        assert!(!text.contains("2026-03-01"), "no dates: {text}");
    }

    #[test]
    fn edited_numbers_are_flagged_not_refused() {
        let (y, d) = year();
        let mut s = Stats::new(&y, &d, History::default(), |n| {
            Some(fingerprint("pi", &n.to_string(), "t"))
        });
        s.tokens *= 10;
        s.fingerprints.push(s.fingerprints[0].clone());
        s.history = History {
            prompts: 1,
            templated: 9,
            ..History::default()
        };
        assert_eq!(s.check(), Ok(()));
        // Ten times the tokens is also over 20M a prompt.
        assert_eq!(
            s.flags(),
            [
                "sum_mismatch",
                "implausible_rate",
                "template_heavy",
                "duplicate_sessions"
            ]
        );
        s.fingerprints[0] = "XYZ".into();
        assert!(s.check().is_err());
    }

    #[test]
    fn control_characters_in_names_are_refused() {
        let (y, d) = year();
        let s = Stats::new(&y, &d, History::default(), |n| {
            Some(fingerprint("pi", &n.to_string(), "t"))
        });
        for bad in ["a\u{0}b", "line\nbreak", "\u{1b}[31m", "\u{7f}"] {
            let mut client = s.clone();
            client.client = bad.into();
            assert_eq!(
                client.check(),
                Err("The registration is malformed."),
                "{bad:?}"
            );
            let mut agent = s.clone();
            agent.agents[0].0 = bad.into();
            assert_eq!(
                agent.check(),
                Err("The registration is malformed."),
                "{bad:?}"
            );
        }
        let mut fine = s.clone();
        fine.agents[0].0 = "Claude Code · ünïcode".into();
        assert_eq!(fine.check(), Ok(()));
    }

    #[test]
    fn a_record_embeds_apart_from_the_year() {
        let (y, d) = year();
        let mut s = Stats::new(&y, &d, History::default(), |n| {
            Some(fingerprint("pi", &n.to_string(), "t"))
        });
        s.agents[0].0 = "</script><b>".into();
        let html = embed("<html><body>x</body></html>", &s).unwrap();
        assert!(html.ends_with("</script></body></html>") && !html.contains("</script><b>"));
        let back: Stats = serde_json::from_str(embedded(&html).unwrap()).unwrap();
        assert_eq!(back, s);
        assert!(crate::embedded(&html).is_none() && embedded("<body></body>").is_none());
    }

    #[test]
    fn fingerprints_are_stable_and_separate_harnesses() {
        let a = fingerprint("pi", "id", "2026-01-01T00:00:00Z");
        assert_eq!(a, fingerprint("pi", "id", "2026-01-01T00:00:00Z"));
        assert_ne!(a, fingerprint("codex", "id", "2026-01-01T00:00:00Z"));
        assert_ne!(fingerprint("pi", "a\0b", ""), fingerprint("pi", "a", "b"));
        assert_eq!(a.len(), 32);
    }
}
