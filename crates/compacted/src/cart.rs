//! `compacted.year/1`: the year as a cart sees it. Totals and short lists only, computed from a
//! published year; no session IDs, prompts, paths or project names. Carts read it as `Y`.
//! Add fields freely; never rename or remove one without a new schema name.
use super::{Published, github::Contributions};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const CART_SCHEMA: &str = "compacted.year/1";

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct CartYear {
    pub schema: String,
    pub year: i32,
    /// Whose page this is: the publishing author on compacted.dev, else the first GitHub
    /// account named, else none.
    pub login: Option<String>,
    /// UTC day the year was counted, `YYYY-MM-DD`. Days after it have no data yet.
    pub made: String,
    pub tokens: Tokens,
    pub sessions: u64,
    pub projects: u64,
    /// Days with at least one prompt.
    pub prompt_days: u64,
    pub prompts: u64,
    /// Prompts by local hour of the week, Monday 00:00 first.
    pub hour_of_week: Vec<u64>,
    /// Share of prompts whose local time came from a nearby commit rather than this machine.
    pub placed_by_commit: f64,
    pub lines: Lines,
    pub commits: u64,
    pub pushes: u64,
    /// `[agent, sessions]`, most sessions first.
    pub crew: Vec<(String, u64)>,
    /// `[model, tokens]`, top six. Empty when the author left models out.
    pub models: Vec<(String, u64)>,
    /// Skills used this year, most sessions first. Names the page does not show are empty.
    /// Empty when the author left skills out.
    pub skills: Vec<Skill>,
    pub multi_agent: u64,
    pub child_sessions: u64,
    /// Median tokens of a multi-agent session and of any other session.
    pub median_tokens: (u64, u64),
    /// `[mechanism, sessions]`.
    pub mechanisms: Vec<(String, u64)>,
    pub subagents: Subagents,
    pub parallel: Parallel,
    pub records: Records,
    pub receipts: Receipts,
    /// `[agent, first day of its history on this machine]`, crew order.
    pub coverage: Vec<(String, String)>,
    /// Claude Code was used and its transcripts may have been deleted before the year ended.
    pub claude_pruned: bool,
    pub claude_keep_days: Option<u64>,
    /// None when the author did not name a GitHub account or left it out.
    pub github: Option<Github>,
    /// What the author left out of their page: parts (`prune::PARTS`, whose data is already
    /// gone) and `days`, `months`, `growth`, `records`, `crew` and `clubs`. Carts skip screens
    /// about them. Empty on the author's own computer.
    #[serde(default)]
    pub left_out: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Tokens {
    pub total: u64,
    pub input: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub output: u64,
    pub by_month: [u64; 12],
    /// One per day of the year, January 1 first.
    pub by_day: Vec<u64>,
    pub billion_days: u64,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Lines {
    pub added: u64,
    pub removed: u64,
    pub files: u64,
    /// `[format, lines added]`, top five.
    pub formats: Vec<(String, u64)>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Skill {
    pub name: String,
    pub sessions: u64,
    /// First used this year rather than before it.
    pub new: bool,
    /// Day of first use in all history, `YYYY-MM-DD`.
    pub first: String,
    /// Sessions per month since first use.
    pub pace: f64,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Subagents {
    /// Share of each month's sessions that handed work to another agent, 0 to 1.
    pub share_by_month: [f64; 12],
    pub delegations_by_month: [u64; 12],
    /// Day subagents were first used, `YYYY-MM-DD`.
    pub adopted: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Parallel {
    pub prompts: u64,
    /// Prompts sent while switching between sessions within 30 minutes.
    pub during: u64,
    pub days: u64,
    pub sessions: u64,
    /// Most sessions prompted within one 30-minute window, and that UTC day.
    pub peak: Option<(u64, String)>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Default)]
pub struct Records {
    pub longest_streak: u64,
    pub streak_end: Option<String>,
    /// Most sessions with a prompt on one day, and the day.
    pub most_sessions_day: Option<(u64, String)>,
    pub biggest_session: u64,
    /// Most tokens on one day, and the day.
    pub biggest_day: Option<(u64, String)>,
}

/// Each session counts once, at the strongest level that applies.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Receipts {
    /// Sessions matched to the author's own commits in local Git; None when not checked.
    pub commit: Option<u64>,
    /// Of those, matched only through commit IDs the session recorded.
    pub by_saved_id: u64,
    /// Other sessions on a day with GitHub activity; None without a GitHub account.
    pub github_day: Option<u64>,
    pub self_reported: u64,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Github {
    pub logins: Vec<String>,
    /// One per day of the year, January 1 first.
    pub by_day: Vec<u64>,
    pub total: u64,
    /// Public commits, pull requests and repositories with commits, when read.
    pub public_totals: Option<(u64, u64, u64)>,
}

fn days_in(year: i32) -> usize {
    if NaiveDate::from_ymd_opt(year, 2, 29).is_some() {
        366
    } else {
        365
    }
}

/// Day of the year from `YYYY-MM-DD...`, if it falls in `year`.
fn ordinal(year: i32, day: &str) -> Option<usize> {
    let d = NaiveDate::parse_from_str(day.get(..10)?, "%Y-%m-%d").ok()?;
    (d.year() == year).then(|| d.ordinal0() as usize)
}

fn month_index(year: i32, m: &str) -> Option<usize> {
    let (y, mm) = m.split_once('-')?;
    let mm: usize = mm.get(..2)?.parse().ok()?;
    (y.parse::<i32>().ok()? == year && (1..=12).contains(&mm)).then(|| mm - 1)
}

impl CartYear {
    /// The cart view of a published year. `author` names a page hosted on compacted.dev.
    pub fn new(p: &Published, author: Option<&str>) -> Self {
        let y = &p.year;
        let d = &p.derived;
        let year: i32 = y.year.parse().unwrap_or_default();
        let n = days_in(year);
        let mut by_day = vec![0; n];
        for (day, v) in &y.tokens_by_day {
            if let Some(i) = ordinal(year, day) {
                by_day[i] += v;
            }
        }
        let mut by_month = [0; 12];
        for (m, v) in &y.tokens_by_month {
            if let Some(i) = month_index(year, m) {
                by_month[i] += v;
            }
        }
        let sessions = y.sessions();
        let multi = |s: &u64| y.delegating.contains(s) || y.children.contains_key(s);
        let mut share_by_month = [0.; 12];
        for (m, active) in &y.active {
            if let Some(i) = month_index(year, m)
                && !active.is_empty()
            {
                share_by_month[i] =
                    active.iter().filter(|s| multi(s)).count() as f64 / active.len() as f64;
            }
        }
        let mut delegations_by_month = [0; 12];
        for (m, v) in &y.delegations_by_month {
            if let Some(i) = month_index(year, m) {
                delegations_by_month[i] += v;
            }
        }
        let (streak, end) = longest_run(&y.prompt_days);
        let mut per_day: HashMap<&str, u64> = HashMap::new();
        for day in y.session_days.values().flatten() {
            *per_day.entry(day).or_default() += 1;
        }
        let most_sessions_day = per_day
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
            .map(|(day, n)| (n, day.to_owned()));
        let biggest_day = y
            .tokens_by_day
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
            .filter(|(_, n)| **n > 0)
            .map(|(day, n)| (*n, day.clone()));
        let git = y.git.as_ref();
        let local = git.map_or(0, |g| g.sessions.len() as u64);
        let github_day = p.github.as_ref().map(|g| {
            sessions
                .iter()
                .filter(|s| !git.is_some_and(|m| m.sessions.contains(s)))
                .filter(|s| {
                    y.session_days.get(s).is_some_and(|days| {
                        days.iter().any(|day| {
                            NaiveDate::parse_from_str(day, "%Y-%m-%d")
                                .is_ok_and(|day| g.days.get(&day).is_some_and(|n| *n > 0))
                        })
                    })
                })
                .count() as u64
        });
        let prompts: u64 = y.hour_of_week.iter().sum();
        Self {
            schema: CART_SCHEMA.to_owned(),
            year,
            login: author
                .map(str::to_owned)
                .or_else(|| p.github.as_ref().map(|g| g.primary().to_owned()))
                .filter(|l| !l.is_empty()),
            made: p.made.format("%Y-%m-%d").to_string(),
            tokens: Tokens {
                total: y.token_parts.iter().sum(),
                input: y.token_parts[0],
                cache_read: y.token_parts[1],
                cache_write: y.token_parts[2],
                output: y.token_parts[3],
                by_month,
                by_day,
                billion_days: d.billion_days as u64,
            },
            sessions: d.sessions as u64,
            projects: d.projects as u64,
            prompt_days: y.prompt_days.len() as u64,
            prompts,
            hour_of_week: y.hour_of_week.clone(),
            placed_by_commit: y.placed_by_commit as f64 / prompts.max(1) as f64,
            lines: Lines {
                added: y.lines.0,
                removed: y.lines.1,
                files: d.files as u64,
                formats: d.formats.iter().map(|(n, f)| (f.clone(), *n)).collect(),
            },
            commits: y.commits,
            pushes: y.pushes,
            crew: d.crew.iter().map(|(n, a)| (a.clone(), *n as u64)).collect(),
            models: d.models.iter().map(|(n, m)| (m.clone(), *n)).collect(),
            skills: d
                .skills
                .iter()
                .map(|s| Skill {
                    name: s.name.clone(),
                    sessions: s.sessions as u64,
                    new: s.new,
                    first: s.first.get(..10).unwrap_or_default().to_owned(),
                    pace: s.pace,
                })
                .collect(),
            multi_agent: d.multi_agent as u64,
            child_sessions: d.child_sessions,
            median_tokens: d.median_tokens,
            mechanisms: d
                .mechanisms
                .iter()
                .map(|(n, m)| (m.clone(), *n as u64))
                .collect(),
            subagents: Subagents {
                share_by_month,
                delegations_by_month,
                adopted: d
                    .adopted
                    .as_ref()
                    .and_then(|a| a.get(..10))
                    .map(str::to_owned),
            },
            parallel: Parallel {
                prompts: d.parallel.prompts as u64,
                during: d.parallel.during as u64,
                days: d.parallel.days as u64,
                sessions: d.parallel.sessions as u64,
                peak: (d.parallel.peak.0 > 0)
                    .then(|| (d.parallel.peak.0 as u64, d.parallel.peak.1.clone())),
            },
            records: Records {
                longest_streak: streak,
                streak_end: end,
                most_sessions_day,
                biggest_session: y.session_tokens.values().copied().max().unwrap_or(0),
                biggest_day,
            },
            receipts: Receipts {
                commit: git.map(|_| local),
                by_saved_id: git.map_or(0, |g| g.by_saved_id as u64),
                github_day,
                self_reported: sessions.len() as u64 - local - github_day.unwrap_or(0),
            },
            coverage: d.coverage.clone(),
            claude_pruned: d.has_claude && y.claude_keep_days.is_none_or(|n| n < 365),
            claude_keep_days: y.claude_keep_days,
            github: p.github.as_ref().map(|g| github(year, n, g)),
            left_out: Vec::new(),
        }
    }

    /// The cart view of a year as a page shows it, with everything in `hidden` left out: parts
    /// and older titles that stood for parts lose their data in `p` itself (`prune`), so
    /// anything else built from `p` afterwards, such as the trust mark, is built without it;
    /// older titles of sections without data of their own are applied by `hide`.
    pub fn shown(
        p: &mut Published,
        hidden: &std::collections::BTreeSet<String>,
        author: Option<&str>,
    ) -> Self {
        crate::prune::prune(p, &crate::prune::parts(hidden));
        let mut y = Self::new(p, author);
        for key in hidden {
            y.hide(key);
        }
        y
    }

    /// Leave out what one left-out key named, as a page made before the cart player showed it:
    /// clear exactly the fields its section showed, and name it in `left_out`. Parts and their
    /// older titles are named only: `prune` has removed their data before `new`. Unknown keys
    /// are ignored.
    pub fn hide(&mut self, key: &str) {
        let named = match key {
            "Day by day" => {
                self.tokens.by_day.iter_mut().for_each(|v| *v = 0);
                if let Some(g) = &mut self.github {
                    g.by_day.iter_mut().for_each(|v| *v = 0);
                }
                self.records = Records::default();
                "days"
            }
            "Month by month" | "The billion-a-month club" => {
                self.tokens.by_month = [0; 12];
                "months"
            }
            "How far you came" => {
                self.tokens.by_month = [0; 12];
                "growth"
            }
            "Personal records" => {
                self.records = Records::default();
                "records"
            }
            "Your crew" => {
                self.crew.clear();
                self.coverage.clear();
                "crew"
            }
            // Clubs were tiers of totals shown elsewhere, and the count of billion-token days.
            "Clubs you’re in" => {
                self.tokens.billion_days = 0;
                "clubs"
            }
            k => match crate::prune::PARTS
                .iter()
                .copied()
                .find(|p| *p == k)
                .or_else(|| crate::prune::legacy_part(k))
            {
                Some(part) => part,
                None => return,
            },
        };
        if !self.left_out.iter().any(|l| l == named) {
            self.left_out.push(named.to_owned());
        }
    }
}

fn github(year: i32, n: usize, g: &Contributions) -> Github {
    let mut by_day = vec![0; n];
    for (day, v) in &g.days {
        if day.year() == year {
            by_day[day.ordinal0() as usize] += v;
        }
    }
    Github {
        logins: g.logins.clone(),
        total: by_day.iter().sum(),
        by_day,
        public_totals: g.public_totals,
    }
}

/// Longest run of consecutive days with a prompt, and the day it ended.
fn longest_run(days: &std::collections::BTreeSet<String>) -> (u64, Option<String>) {
    let (mut best, mut run, mut prev, mut end) = (0, 0, None::<NaiveDate>, None);
    for d in days
        .iter()
        .filter_map(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
    {
        run = if prev.and_then(|p| p.succ_opt()) == Some(d) {
            run + 1
        } else {
            1
        };
        if run > best {
            (best, end) = (run, Some(d.format("%Y-%m-%d").to_string()));
        }
        prev = Some(d);
    }
    (best, end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SCHEMA, Year};
    use serde_json::json;

    /// A year with something in every field a part or an older section showed.
    fn full() -> Published {
        let mut y = Year::new(2026);
        y.row(json!({"row":"symbol","id":1,"label":"claude-opus-5"}));
        for (s, harness) in [(7, "pi"), (8, "claude-code"), (9, "codex")] {
            y.row(json!({"row":"session","session":s,"harness":harness,"project":s,"child_sessions":u64::from(s == 7)}));
        }
        for (s, t, n) in [
            (7, "2026-03-01T10:00:00Z", 2_000_000_000u64),
            (7, "2026-03-02T10:00:00Z", 5),
            (8, "2026-03-02T10:10:00Z", 40_000),
            (9, "2026-03-02T10:20:00Z", 7),
            (8, "2026-11-20T23:00:00Z", 1_200_000_000),
        ] {
            y.row(json!({"row":"event","session":s,"utc":t,"role":"user"}));
            y.row(json!({"row":"event","session":s,"utc":t,"role":"assistant","model":1,
                "tokens":{"fresh_input":n,"cache_read":0,"cache_write":0,"output":0},
                "activity":["commit_command"],
                "artifacts":[{"operation":"edit","file":s,"format":"Rust","line_delta":{"added":3,"removed":1}}]}));
        }
        y.skills
            .insert("code-review".into(), ("2026-02-01T00:00:00Z".into(), 9));
        y.localize(&[]);
        let made = chrono::DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z")
            .unwrap()
            .to_utc();
        let mut derived = y.derive(made.date_naive());
        y.commits = 4;
        y.pushes = 2;
        y.placed_by_commit = 1;
        y.delegating.insert(8);
        y.delegations_by_month.insert("2026-03".into(), 6);
        derived.multi_agent = 2;
        derived.child_sessions = 3;
        derived.mechanisms = vec![(2, "Pi subagents".into())];
        derived.adopted = Some("2026-03-01".into());
        derived.median_tokens = (900, 30);
        derived.parallel = crate::Parallel {
            prompts: 10,
            during: 4,
            days: 2,
            sessions: 3,
            peak: (3, "2026-03-02".into()),
        };
        let days = (1..=30)
            .map(|d| (NaiveDate::from_ymd_opt(2026, 3, d).unwrap(), 2))
            .collect();
        Published {
            schema: SCHEMA,
            year: y,
            derived,
            github: Some(Contributions {
                logins: vec!["octocat".into()],
                days,
                public_totals: Some((5, 2, 1)),
            }),
            made,
        }
    }

    /// Empty, zero, false or null all the way down.
    fn empty(v: &serde_json::Value) -> bool {
        use serde_json::Value::*;
        match v {
            Null | Bool(false) => true,
            Number(n) => n.as_f64() == Some(0.0),
            String(s) => s.is_empty(),
            Array(a) => a.iter().all(empty),
            Object(o) => o.values().all(empty),
            Bool(true) => false,
        }
    }

    fn field<'a>(v: &'a serde_json::Value, path: &str) -> &'a serde_json::Value {
        path.split('.').fold(v, |v, k| &v[k])
    }

    /// For each part, and each older section title, every field of the cart year that only it
    /// showed. Leaving it out must leave each of them empty.
    const ONLY_IT_SHOWED: &[(&str, &[&str])] = &[
        ("skills", &["skills"]),
        ("models", &["models"]),
        ("parallel", &["parallel"]),
        ("lines", &["lines", "commits", "pushes"]),
        (
            "subagents",
            &[
                "multi_agent",
                "child_sessions",
                "mechanisms",
                "subagents",
                "median_tokens",
            ],
        ),
        ("hours", &["hour_of_week", "placed_by_commit"]),
        ("github", &["github", "receipts.github_day"]),
        ("Your skill set", &["skills"]),
        ("The models doing the lifting", &["models"]),
        ("Running in parallel", &["parallel"]),
        ("What got written", &["lines", "commits", "pushes"]),
        (
            "Your agents got agents",
            &[
                "multi_agent",
                "child_sessions",
                "mechanisms",
                "subagents",
                "median_tokens",
            ],
        ),
        ("When you work", &["hour_of_week", "placed_by_commit"]),
        (
            "Shipping alongside · GitHub @octocat",
            &["github", "receipts.github_day"],
        ),
        ("Day by day", &["tokens.by_day", "records"]),
        ("Month by month", &["tokens.by_month"]),
        ("The billion-a-month club", &["tokens.by_month"]),
        ("How far you came", &["tokens.by_month"]),
        ("Personal records", &["records"]),
        ("Your crew", &["crew", "coverage"]),
        ("Clubs you’re in", &["tokens.billion_days"]),
    ];

    #[test]
    fn leaving_out_a_part_or_an_older_section_empties_everything_only_it_showed() {
        let before = serde_json::to_value(CartYear::new(&full(), Some("me"))).unwrap();
        for (key, fields) in ONLY_IT_SHOWED {
            for f in *fields {
                assert!(!empty(field(&before, f)), "the fixture has no {f}");
            }
            let mut p = full();
            let shown = CartYear::shown(&mut p, &[key.to_string()].into(), Some("me"));
            let after = serde_json::to_value(&shown).unwrap();
            for f in *fields {
                assert!(
                    empty(field(&after, f)),
                    "{key} leaves {f}: {}",
                    field(&after, f)
                );
            }
            assert_eq!(shown.left_out.len(), 1, "{key} is named in left_out");
            assert_eq!(after["tokens"]["total"], before["tokens"]["total"], "{key}");
        }
        // Every older title without data of its own is one `hide` acts on.
        for title in crate::prune::LEGACY_SECTIONS {
            assert!(
                ONLY_IT_SHOWED.iter().any(|(k, _)| *k == title),
                "{title} is audited"
            );
        }
        // Day by day also clears the GitHub calendar's days, though not the account.
        let mut p = full();
        let y = CartYear::shown(&mut p, &["Day by day".to_owned()].into(), None);
        let g = y.github.unwrap();
        assert!(g.by_day.iter().all(|v| *v == 0) && g.logins == ["octocat"]);
    }

    #[test]
    fn a_year_becomes_totals_with_no_session_ids() {
        let mut y = Year::new(2026);
        y.row(json!({"row":"session","session":7,"harness":"pi","child_sessions":2}));
        for (t, n) in [
            ("2026-03-01T10:00:00Z", 2_000_000_000u64),
            ("2026-03-02T10:00:00Z", 5),
        ] {
            y.row(json!({"row":"event","session":7,"utc":t,"role":"user"}));
            y.row(json!({"row":"event","session":7,"utc":t,"role":"assistant","tokens":{"fresh_input":n,"cache_read":0,"cache_write":0,"output":0}}));
        }
        y.localize(&[]);
        let made = chrono::DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z")
            .unwrap()
            .to_utc();
        let derived = y.derive(made.date_naive());
        let p = Published {
            schema: SCHEMA,
            year: y,
            derived,
            github: None,
            made,
        };
        let c = CartYear::new(&p, Some("me"));
        assert_eq!(c.tokens.by_day.len(), 365);
        assert_eq!(c.tokens.by_day[59], 2_000_000_000, "March 1 is day 59");
        assert_eq!(c.tokens.by_month[2], 2_000_000_005);
        assert_eq!(
            (c.records.longest_streak, c.records.streak_end.as_deref()),
            (2, Some("2026-03-02"))
        );
        assert_eq!(
            c.records.biggest_day,
            Some((2_000_000_000, "2026-03-01".into()))
        );
        assert_eq!(
            c.subagents.share_by_month[2], 1.0,
            "a session with child sessions"
        );
        assert_eq!(
            c.receipts,
            Receipts {
                commit: None,
                by_saved_id: 0,
                github_day: None,
                self_reported: 1
            }
        );
        assert_eq!(c.login.as_deref(), Some("me"));
        let text = serde_json::to_string(&c).unwrap();
        assert!(
            text.starts_with(r#"{"schema":"compacted.year/1""#),
            "{text}"
        );
        assert!(!text.contains("T10:00"), "no timestamps: {text}");
        assert!(text.ends_with(r#","left_out":[]}"#));

        // Older pages left sections out by title: each clears what its section showed.
        let mut h = CartYear::new(&p, Some("me"));
        for key in [
            "Day by day",
            "Month by month",
            "Your crew",
            "Clubs you’re in",
            "How far you came",
            "Your skill set",
            "skills",
            "Day by day",
            "no such section",
        ] {
            h.hide(key);
        }
        assert!(h.tokens.by_day.iter().all(|v| *v == 0) && h.tokens.by_month == [0; 12]);
        assert_eq!(h.records, Records::default());
        assert!(h.crew.is_empty() && h.coverage.is_empty());
        assert_eq!(h.tokens.billion_days, 0);
        assert_eq!(h.tokens.total, c.tokens.total, "totals stay");
        assert_eq!(
            h.left_out,
            ["days", "months", "crew", "clubs", "growth", "skills"]
        );
        let mut r = CartYear::new(&p, None);
        r.hide("Personal records");
        assert_eq!(
            (r.records, r.left_out),
            (Records::default(), vec!["records".to_owned()])
        );
        // A year without the field still reads.
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v.as_object_mut().unwrap().remove("left_out");
        assert!(
            serde_json::from_value::<CartYear>(v)
                .unwrap()
                .left_out
                .is_empty()
        );
    }
}
