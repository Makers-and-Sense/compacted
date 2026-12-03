//! Fetch the public GitHub contribution calendars for one or more accounts and a year.
use super::Result;
use chrono::NaiveDate;
use compacted::github::{Contributions, parse};
use std::time::Duration;

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into()
}

/// All the named accounts' calendars, summed.
pub(crate) fn years(logins: &[String], year: i32, today: NaiveDate) -> Result<Contributions> {
    let all = logins
        .iter()
        .map(|l| self::year(l, year, today))
        .collect::<Result<Vec<_>>>()?;
    Ok(Contributions::combine(all))
}

fn year(login: &str, year: i32, today: NaiveDate) -> Result<Contributions> {
    let login = login.strip_prefix('@').unwrap_or(login);
    if login.is_empty()
        || !login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err("Supply a GitHub username, not a URL or repository.".into());
    }
    let from = NaiveDate::from_ymd_opt(year, 1, 1).ok_or("invalid year")?;
    let to = NaiveDate::from_ymd_opt(year, 12, 31)
        .ok_or("invalid year")?
        .min(today);
    if to < from {
        return Err(format!("{year} has not started.").into());
    }
    let url = format!("https://github.com/users/{login}/contributions?from={from}&to={to}");
    let html = agent()
        .get(&url)
        .header("User-Agent", crate::CLIENT)
        .header("Accept-Language", "en-US")
        .header("Accept", "text/html")
        .call()
        .map_err(|e| format!("Public GitHub calendar unavailable ({e}); no counts assumed."))?
        .body_mut()
        .read_to_string()?;
    let days = parse(&html, from, to).map_err(|e| e.to_string())?;
    let public_totals = match std::env::var("GITHUB_TOKEN") {
        Ok(token) if !token.is_empty() => Some(totals(&token, login, from, to)?),
        _ => None,
    };
    Ok(Contributions {
        logins: vec![login.to_owned()],
        days,
        public_totals,
    })
}

fn totals(token: &str, login: &str, from: NaiveDate, to: NaiveDate) -> Result<(u64, u64, u64)> {
    let query = serde_json::json!({
        "query": "query($login:String!,$from:DateTime!,$to:DateTime!){user(login:$login){contributionsCollection(from:$from,to:$to){totalCommitContributions totalPullRequestContributions totalRepositoriesWithContributedCommits}}}",
        "variables": {"login": login, "from": format!("{from}T00:00:00Z"), "to": format!("{to}T23:59:59Z")},
    });
    let body: serde_json::Value = serde_json::from_str(
        &agent()
            .post("https://api.github.com/graphql")
            .header("User-Agent", crate::CLIENT)
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .send(&serde_json::to_vec(&query)?[..])
            .map_err(|e| {
                format!("GitHub API request failed ({e}); unset GITHUB_TOKEN to skip totals.")
            })?
            .body_mut()
            .read_to_string()?,
    )?;
    let c = &body["data"]["user"]["contributionsCollection"];
    let n = |k: &str| {
        c[k].as_u64()
            .ok_or_else(|| format!("GitHub API did not return {k}."))
    };
    Ok((
        n("totalCommitContributions")?,
        n("totalPullRequestContributions")?,
        n("totalRepositoriesWithContributedCommits")?,
    ))
}
