//! Leaving parts out of what is sent. Each part names data of its own; leaving it out removes
//! that data before the year leaves the computer, so the server never receives it.
use crate::{Parallel, Published};
use std::collections::BTreeSet;

/// Parts an author can leave out, in the order the editor lists them.
pub const PARTS: [&str; 7] = [
    "skills",
    "models",
    "parallel",
    "lines",
    "subagents",
    "hours",
    "github",
];

/// What a part holds, in a few words.
///
/// # Panics
/// If `part` is not one of [`PARTS`].
pub fn describe(part: &str) -> &'static str {
    match part {
        "skills" => "skill names",
        "models" => "model names",
        "parallel" => "when your sessions overlapped",
        "lines" => "lines written, by file type",
        "subagents" => "subagent use",
        "hours" => "hours of the week",
        "github" => "the GitHub calendar",
        _ => panic!("{part:?} is not a part"),
    }
}

/// The part an older page's section title stood for. Pages made before the cart player left
/// out sections by title; these titles had data of their own. Other titles ("Day by day" and
/// the like) are handled by `CartYear::hide`.
pub fn legacy_part(key: &str) -> Option<&'static str> {
    match key {
        "Your skill set" => Some("skills"),
        "The models doing the lifting" => Some("models"),
        "Running in parallel" => Some("parallel"),
        "What got written" => Some("lines"),
        "Your agents got agents" => Some("subagents"),
        "When you work" => Some("hours"),
        // "Shipping alongside · GitHub @login": the title named the accounts.
        k if k.starts_with("Shipping alongside") => Some("github"),
        _ => None,
    }
}

/// Titles of older pages' sections that had no data of their own. Left out, `CartYear::hide`
/// clears what each showed.
pub const LEGACY_SECTIONS: [&str; 7] = [
    "Day by day",
    "Month by month",
    "The billion-a-month club",
    "How far you came",
    "Personal records",
    "Your crew",
    "Clubs you’re in",
];

/// A section title that older pages left out: one that stood for a part, or one without data
/// of its own.
pub fn is_legacy_title(key: &str) -> bool {
    legacy_part(key).is_some() || LEGACY_SECTIONS.contains(&key)
}

/// The parts named by left-out keys: parts as they are, and older section titles through
/// `legacy_part`. Other keys are dropped.
pub fn parts(hidden: &BTreeSet<String>) -> BTreeSet<String> {
    hidden
        .iter()
        .filter_map(|k| {
            PARTS
                .iter()
                .copied()
                .find(|p| p == k)
                .or_else(|| legacy_part(k))
        })
        .map(str::to_owned)
        .collect()
}

/// Remove the data of each named part. Names that are not parts are ignored: pass older
/// section titles through `parts` first.
pub fn prune(p: &mut Published, parts: &BTreeSet<String>) {
    for part in parts {
        match part.as_str() {
            "skills" => p.derived.skills.clear(),
            "models" => p.derived.models.clear(),
            "parallel" => p.derived.parallel = Parallel::default(),
            // "What got written" also told the commit and push commands run along the way.
            "lines" => {
                p.year.lines = (0, 0);
                p.derived.formats.clear();
                p.derived.files = 0;
                p.year.commits = 0;
                p.year.pushes = 0;
            }
            // "Your agents got agents" also told when subagents were first used and how much
            // bigger a multi-agent session runs.
            "subagents" => {
                p.derived.multi_agent = 0;
                p.derived.child_sessions = 0;
                p.derived.mechanisms.clear();
                p.derived.adopted = None;
                p.derived.median_tokens = (0, 0);
                p.year.delegating.clear();
                p.year.delegations_by_month.clear();
                p.year.children.clear();
            }
            "hours" => {
                p.year.hour_of_week.iter_mut().for_each(|n| *n = 0);
                p.year.placed_by_commit = 0;
            }
            "github" => p.github = None,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SCHEMA, Year};

    #[test]
    fn left_out_parts_lose_their_data_and_unknown_names_are_ignored() {
        assert_eq!(PARTS.map(describe)[3], "lines written, by file type");
        let mut y = Year::new(2026);
        y.lines = (10, 2);
        y.hour_of_week = vec![1; 168];
        y.skills
            .insert("s".into(), ("2026-03-01T00:00:00Z".into(), 4));
        let derived = y.derive(chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        let mut p = Published {
            schema: SCHEMA,
            year: y,
            derived,
            github: None,
            made: chrono::Utc::now(),
        };
        assert!(!p.derived.skills.is_empty());
        p.derived.parallel.during = 3;
        p.derived.multi_agent = 2;
        p.year.delegating.insert(1);
        p.year.children.insert(1, 1);
        // An old saved section title is ignored by prune, and translated by parts.
        let only = ["Your skill set"].map(String::from).into();
        prune(&mut p, &only);
        assert!(!p.derived.skills.is_empty());
        let old = [
            "Your skill set",
            "Shipping alongside · GitHub @octocat + @work",
            "Day by day",
            "hours",
            "nonsense",
        ]
        .map(String::from)
        .into();
        assert_eq!(
            parts(&old),
            ["github", "hours", "skills"].map(String::from).into()
        );
        for (title, part) in [
            ("The models doing the lifting", "models"),
            ("Running in parallel", "parallel"),
            ("What got written", "lines"),
            ("Your agents got agents", "subagents"),
            ("When you work", "hours"),
        ] {
            assert_eq!(legacy_part(title), Some(part));
        }
        assert_eq!(legacy_part("Your crew"), None);
        assert!(is_legacy_title("Your crew") && is_legacy_title("When you work"));
        assert!(!is_legacy_title("skills") && !is_legacy_title("nonsense"));
        let parts = ["skills", "hours", "lines", "parallel", "subagents"]
            .map(String::from)
            .into();
        prune(&mut p, &parts);
        assert!(p.derived.skills.is_empty());
        assert_eq!(p.year.lines, (0, 0));
        assert!(p.year.hour_of_week.iter().all(|n| *n == 0));
        assert_eq!((p.derived.parallel.during, p.derived.multi_agent), (0, 0));
        assert!(p.year.delegating.is_empty() && p.year.children.is_empty());
    }
}
