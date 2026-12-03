//! Match sessions to the user's own commits in local Git history. Reads commit metadata
//! (author email and times) only; never file contents. Local evidence, not proof: a local
//! commit's author and date can be set to anything.
use compacted::Matched;
use measures::Corpus;
use std::{
    collections::{HashMap, HashSet},
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

/// Commits after a session's last recorded turn still count for this long (commit, then exit).
const GRACE_SECS: i64 = 15 * 60;

fn git(dir: &Path, args: &[&str], input: Option<&str>) -> Option<String> {
    // Never run repository-configured programs (fsmonitor, pagers) or take optional locks.
    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "core.fsmonitor=false",
            "--no-optional-locks",
            "--no-pager",
        ])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(text) = input {
        // Dropping the handle closes stdin so git can finish.
        child.stdin.take()?.write_all(text.as_bytes()).ok()?;
    }
    let out = child.wait_with_output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn lower_lines(s: &str) -> impl Iterator<Item = String> + '_ {
    s.lines()
        .map(|e| e.trim().to_lowercase())
        .filter(|e| !e.is_empty())
}

struct Repos {
    top: HashMap<String, Option<String>>,
    emails: HashMap<String, HashSet<String>>,
    /// Repository root -> sorted author times of the user's commits in the window.
    mine: HashMap<String, Vec<i64>>,
    global: HashSet<String>,
    /// (author time, UTC offset in seconds) of the user's commits, from every repository read.
    zones: Vec<(i64, i32)>,
    window: [String; 2],
}

impl Repos {
    fn root(&mut self, dir: &str) -> Option<String> {
        if let Some(t) = self.top.get(dir) {
            return t.clone();
        }
        let p = Path::new(dir);
        let top = (p.is_absolute() && p.is_dir())
            .then(|| git(p, &["rev-parse", "--show-toplevel"], None))
            .flatten()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        self.top.insert(dir.to_owned(), top.clone());
        top
    }

    fn emails(&mut self, root: &str) -> &HashSet<String> {
        if !self.emails.contains_key(root) {
            let mut set = self.global.clone();
            if let Some(local) = git(
                Path::new(root),
                &["config", "--get-all", "user.email"],
                None,
            ) {
                set.extend(lower_lines(&local));
            }
            self.emails.insert(root.to_owned(), set);
        }
        &self.emails[root]
    }

    fn commits(&mut self, root: &str) -> &[i64] {
        if !self.mine.contains_key(root) {
            let emails = self.emails(root).clone();
            let [since, until] = &self.window;
            let log = git(
                Path::new(root),
                &[
                    "log",
                    "--all",
                    "--no-merges",
                    "--format=%ae%x09%at%x09%ad",
                    "--date=format:%z",
                    since,
                    until,
                ],
                None,
            );
            let mut times = Vec::new();
            for l in log.unwrap_or_default().lines() {
                let mut f = l.split('\t');
                let (Some(email), Some(Ok(at))) = (f.next(), f.next().map(str::parse::<i64>))
                else {
                    continue;
                };
                if !emails.contains(&email.trim().to_lowercase()) {
                    continue;
                }
                times.push(at);
                // "+0530" -> seconds east of UTC: where the author's clock was set.
                if let Some(z) = f.next().filter(|z| z.len() == 5)
                    && let (Ok(h), Ok(m)) = (z[1..3].parse::<i32>(), z[3..].parse::<i32>())
                {
                    let secs = h * 3600 + m * 60;
                    self.zones
                        .push((at, if z.starts_with('-') { -secs } else { secs }));
                }
            }
            times.sort_unstable();
            self.mine.insert(root.to_owned(), times);
        }
        &self.mine[root]
    }

    /// Resolve commit IDs (possibly abbreviated) to (author time) for the user's own commits.
    /// Commits from a deleted worktree live on in the repository it was created from.
    fn resolve(&mut self, root: &str, ids: &[&String]) -> HashMap<String, i64> {
        let p = Path::new(root);
        let query: String = ids.iter().map(|id| format!("{id}\n")).collect();
        let Some(found) = git(
            p,
            &["cat-file", "--batch-check=%(objectname) %(objecttype)"],
            Some(&query),
        ) else {
            return HashMap::new();
        };
        // cat-file answers in input order: "<full> commit", "<id> missing" or "<id> ambiguous".
        let mut full_to_id = HashMap::new();
        for (id, line) in ids.iter().zip(found.lines()) {
            if let Some(full) = line.strip_suffix(" commit") {
                full_to_id.insert(full.to_owned(), (*id).clone());
            }
        }
        if full_to_id.is_empty() {
            return HashMap::new();
        }
        let input: String = full_to_id.keys().map(|f| format!("{f}\n")).collect();
        let emails = self.emails(root).clone();
        git(
            p,
            &["log", "--no-walk", "--stdin", "--format=%H%x09%ae%x09%at"],
            Some(&input),
        )
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let (full, email, at) = (f.next()?, f.next()?, f.next()?.parse().ok()?);
            emails
                .contains(&email.trim().to_lowercase())
                .then(|| Some((full_to_id.get(full)?.clone(), at)))?
        })
        .collect()
    }
}

/// Collection-local session numbers (1-based corpus order, as in the facts stream) tied to one
/// of the user's commits made while the session ran: either in the repository at the session's
/// recorded directory, or by a commit ID the session's own `git commit` output recorded.
/// `tick` gets the number of sessions looked at so far and the total.
pub(super) fn matched(
    corpus: &Corpus,
    wanted: &HashSet<u64>,
    year: i32,
    tick: &mut dyn FnMut(usize, usize),
) -> Matched {
    let mut repos = Repos {
        top: HashMap::new(),
        emails: HashMap::new(),
        mine: HashMap::new(),
        zones: Vec::new(),
        global: git(
            Path::new("."),
            &["config", "--global", "--get-all", "user.email"],
            None,
        )
        .map(|g| lower_lines(&g).collect())
        .unwrap_or_default(),
        window: [
            format!("--since={}-12-31T00:00:00Z", year - 1),
            format!("--until={}-01-02T00:00:00Z", year + 1),
        ],
    };
    let mut out = Matched {
        sessions: HashSet::new(),
        by_saved_id: 0,
        in_repo: 0,
        zones: Vec::new(),
    };
    // Sessions still to resolve by saved ID: (sid, start, end, ids).
    let mut pending = Vec::new();
    let mut every_root = HashSet::new();
    let total = corpus.sessions().len();
    for (i, session) in corpus.sessions().iter().enumerate() {
        tick(i + 1, total);
        let sid = i as u64 + 1;
        let roots: HashSet<String> = session
            .working_directory
            .iter()
            .chain(&session.other_directories)
            .filter_map(|d| repos.root(d))
            .collect();
        every_root.extend(roots.iter().cloned());
        if !wanted.contains(&sid) {
            continue;
        }
        let times: Vec<i64> = session
            .turns
            .iter()
            .filter_map(|t| measures::timestamp(t.timestamp.as_deref()?).ok())
            .map(|t| t.timestamp())
            .collect();
        let (Some(&start), Some(&end)) = (times.iter().min(), times.iter().max()) else {
            continue;
        };
        if !roots.is_empty() {
            out.in_repo += 1;
        }
        let in_window = |c: &[i64]| {
            let at = c.partition_point(|t| *t < start);
            c.get(at).is_some_and(|t| *t <= end + GRACE_SECS)
        };
        if roots.iter().any(|r| in_window(repos.commits(r))) {
            out.sessions.insert(sid);
            continue;
        }
        let ids: Vec<String> = session
            .turns
            .iter()
            .flat_map(|t| t.commits.iter().cloned())
            .collect();
        if !ids.is_empty() {
            pending.push((sid, start, end, ids));
        }
    }
    let mut roots: Vec<_> = every_root.into_iter().collect();
    roots.sort_unstable();
    for root in &roots {
        repos.commits(root);
    }
    repos.zones.sort_unstable();
    out.zones = std::mem::take(&mut repos.zones);
    if pending.is_empty() {
        return out;
    }
    let all: Vec<&String> = pending
        .iter()
        .flat_map(|(_, _, _, ids)| ids)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    // An abbreviated ID can collide across repositories; any repository's own commit at a
    // matching time is enough.
    let mut known: HashMap<String, Vec<i64>> = HashMap::new();
    for root in roots {
        // A repository with none of your commits this year cannot match; skip the lookup.
        if repos.commits(&root).is_empty() {
            continue;
        }
        for (id, at) in repos.resolve(&root, &all) {
            known.entry(id).or_default().push(at);
        }
    }
    for (sid, start, end, ids) in pending {
        let hit = ids
            .iter()
            .filter_map(|id| known.get(id))
            .flatten()
            .any(|t| *t >= start - GRACE_SECS && *t <= end + GRACE_SECS);
        if hit {
            out.sessions.insert(sid);
            out.by_saved_id += 1;
        }
    }
    out
}
