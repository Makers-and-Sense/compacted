//! Public GitHub contribution calendar. Missing or mismatched cells are an error, never zero.
use chrono::{Datelike, NaiveDate};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, error::Error, sync::LazyLock};

/// Public contribution calendars of one or more GitHub accounts (say a personal and a work
/// account), summed day by day.
#[derive(Serialize, Deserialize)]
pub struct Contributions {
    /// The accounts, in the order given; the first names the page.
    pub logins: Vec<String>,
    pub days: BTreeMap<NaiveDate, u64>,
    /// commits, pull requests, repositories with commits; public totals, only with GITHUB_TOKEN.
    pub public_totals: Option<(u64, u64, u64)>,
}

impl Contributions {
    /// The first account, which names the page.
    pub fn primary(&self) -> &str {
        self.logins.first().map_or("", String::as_str)
    }

    /// "@a", "@a and @b", "@a, @b and @c".
    pub fn named(&self) -> String {
        let at: Vec<String> = self.logins.iter().map(|l| format!("@{l}")).collect();
        match at.split_last() {
            None => String::new(),
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        }
    }

    /// Sum several accounts' calendars and totals into one.
    pub fn combine(all: Vec<Contributions>) -> Contributions {
        let mut out = Contributions {
            logins: Vec::new(),
            days: BTreeMap::new(),
            public_totals: None,
        };
        let totals = all.iter().all(|c| c.public_totals.is_some());
        for c in all {
            out.logins.extend(c.logins);
            for (day, n) in c.days {
                *out.days.entry(day).or_default() += n;
            }
            if totals && let Some((a, b, r)) = c.public_totals {
                let (x, y, z) = out.public_totals.get_or_insert((0, 0, 0));
                (*x, *y, *z) = (*x + a, *y + b, *z + r);
            }
        }
        out
    }
}

static CELL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<td\b[^>]*\bdata-date=[^>]*>").unwrap());
static ATTR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\b(data-date|id|data-level)="([^"]*)""#).unwrap());
static TIP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<tool-tip\b[^>]*\bfor="([^"]+)"[^>]*>\s*(No|[0-9][0-9,]*) contributions? on (\w+) (\d+)(?:st|nd|rd|th)?\.?\s*</tool-tip>"#).unwrap()
});

pub fn parse(
    html: &str,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<BTreeMap<NaiveDate, u64>, Box<dyn Error + Send + Sync>> {
    let tips: BTreeMap<&str, (u64, &str, u32)> = TIP
        .captures_iter(html)
        .map(|c| {
            let count = if &c[2] == "No" {
                0
            } else {
                c[2].replace(',', "").parse().unwrap_or(u64::MAX)
            };
            let day = c[4].parse().unwrap_or(0);
            (
                c.get(1).unwrap().as_str(),
                (count, c.get(3).unwrap().as_str(), day),
            )
        })
        .collect();
    let mut days = BTreeMap::new();
    for cell in CELL.find_iter(html) {
        let attrs: BTreeMap<_, _> = ATTR
            .captures_iter(cell.as_str())
            .map(|c| (c.get(1).unwrap().as_str(), c.get(2).unwrap().as_str()))
            .collect();
        let (Some(date), Some(id), Some(level)) = (
            attrs.get("data-date"),
            attrs.get("id"),
            attrs.get("data-level"),
        ) else {
            return Err("GitHub calendar cell is missing its date, id or level.".into());
        };
        let date = NaiveDate::parse_from_str(date, "%Y-%m-%d")?;
        if date < from || date > to {
            continue;
        }
        let &(count, month, day) = tips
            .get(id)
            .ok_or("GitHub calendar count is missing; no counts assumed.")?;
        let level: u8 = level.parse()?;
        if month != date.format("%B").to_string()
            || day != date.day()
            || level > 4
            || (level == 0) != (count == 0)
            || count == u64::MAX
        {
            return Err(format!(
                "GitHub calendar data for {date} is inconsistent; no counts assumed."
            )
            .into());
        }
        if days.insert(date, count).is_some() {
            return Err(format!("GitHub calendar repeats {date}.").into());
        }
    }
    if days.len() as i64 != (to - from).num_days() + 1 {
        return Err("GitHub returned an incomplete calendar; missing days are not zero.".into());
    }
    Ok(days)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cell(date: &str, id: &str, level: u8, tip: &str) -> String {
        format!(
            r#"<td data-date="{date}" id="{id}" data-level="{level}"></td><tool-tip for="{id}">{tip}</tool-tip>"#
        )
    }
    #[test]
    fn several_accounts_add_up_day_by_day() {
        let d = |s| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let one = |login: &str, n: u64, totals| Contributions {
            logins: vec![login.into()],
            days: [(d("2026-01-01"), n), (d("2026-01-02"), 1)].into(),
            public_totals: totals,
        };
        let both =
            Contributions::combine(vec![one("me", 2, Some((1, 2, 3))), one("work", 5, None)]);
        assert_eq!(both.named(), "@me and @work");
        assert_eq!(both.primary(), "me");
        assert_eq!(both.days.values().copied().collect::<Vec<_>>(), [7, 2]);
        assert_eq!(
            both.public_totals, None,
            "totals only when every account has them"
        );
        let three = Contributions::combine(vec![
            one("a", 1, None),
            one("b", 1, None),
            one("c", 1, None),
        ]);
        assert_eq!(three.named(), "@a, @b and @c");
    }

    #[test]
    fn calendar_requires_every_day_and_consistent_levels() {
        let d = |s| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let html = cell("2026-01-01", "a", 0, "No contributions on January 1st.")
            + &cell("2026-01-02", "b", 2, "1,204 contributions on January 2nd.");
        let days = parse(&html, d("2026-01-01"), d("2026-01-02")).unwrap();
        assert_eq!(days.values().copied().collect::<Vec<_>>(), [0, 1204]);
        assert!(
            parse(&html, d("2026-01-01"), d("2026-01-03")).is_err(),
            "missing day is not zero"
        );
        let bad = cell("2026-01-01", "a", 1, "No contributions on January 1st.");
        assert!(parse(&bad, d("2026-01-01"), d("2026-01-01")).is_err());
    }
}
