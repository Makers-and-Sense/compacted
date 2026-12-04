//! `compacted`: a private, self-contained year-in-review page built from local history,
//! `compacted publish` to send that year to compacted.dev for editing and sharing, and
//! `compacted register` to register its sessions there, and `compacted cart` to start, pack and
//! unpack cart PNGs.
mod cartpng;
mod editor;
mod festive;
mod git;
mod github;
mod selection;

use compacted::{
    Lines, Published, SCHEMA, Year, prune,
    stats::{self, Stats},
};
use festive::{Art, Show, art};
use selection::tool_title;
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashSet},
    ffi::{OsStr, OsString},
    fs::{self, OpenOptions},
    io::{self, BufRead, IsTerminal, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// What every request to compacted.dev says it comes from.
const CLIENT: &str = concat!("compacted/", env!("CARGO_PKG_VERSION"));

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [arg] = args.as_slice()
        && arg == "--version"
    {
        println!("compacted {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn label(value: &OsStr) -> Result<&str> {
    value
        .to_str()
        .ok_or_else(|| "text arguments must be UTF-8".into())
}

/// A new file only this user can read; fails if anything is already at `path`.
fn new_private_file(path: &OsStr) -> io::Result<fs::File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// `cleanupPeriodDays` from Claude Code's user settings; None when unset or unreadable.
fn claude_keep_days() -> Option<u64> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| Some(std::env::home_dir()?.join(".claude")))?;
    let text = std::fs::read(dir.join("settings.json")).ok()?;
    serde_json::from_slice::<Value>(&text).ok()?["cleanupPeriodDays"].as_u64()
}

const USAGE: &str = "Usage: compacted [SELECTION.json] [NEW-COMPACTED.html] [--year YYYY] [--github USERNAME]... [--no-git] [--exclude-tool NAME] [--exclude-project DIR] [--yolo]
       compacted publish|edit COMPACTED.html [--site URL] [--no-open] [--yes] [--leave-out PARTS]
       compacted register COMPACTED.html [--site URL] [--yes] [--no-open]
       compacted cart new NEW.cart.js [--name NAME] [--author AUTHOR]
       compacted cart check CART.cart.js
       compacted cart pack CART.cart.js [NEW.cart.png] [--name NAME] [--author AUTHOR]
       compacted cart unpack CART.cart.png [NEW.cart.js]
       compacted --version
  Writes one private, self-contained HTML page for a calendar year (default: the current UTC year):
  your year as a cart on a little game console, playable offline, with the real numbers beside it.
  Without a file name, in a terminal, it explains each step first, writes compacted-YEAR.html
  here, opens it, and offers to share it; you can stop at any step.
  --yolo skips every question: it writes the page, sends all of it to compacted.dev (or
  COMPACTED_SITE) as a draft and opens the link, which publishes it once you are signed in with
  GitHub, after a three-second countdown you can stop, and shows the share buttons.
  --github reads the public contribution calendar for that account; repeat it for more accounts
  (say a personal and a work one), whose days are added together. With GITHUB_TOKEN set, it also
  reads public commit, pull request and repository totals.
  By default each session's recorded directory is checked for your commits in local Git
  history (author email and time only). --no-git skips that check.
  publish (or edit) opens an editor on this computer only (127.0.0.1) that plays your year in
  the cart player: write an introduction and choose parts to leave out. Nothing is sent until
  you press Send there; parts you leave out are removed first. The draft goes to compacted.dev
  (or --site, or COMPACTED_SITE); sign in there and publish it. compacted.dev makes the preview
  image from your cart.
  --no-open prints the editor link instead of opening a browser. Without a terminal, --yes
  sends without the editor; --leave-out removes parts first, from skills, models, parallel,
  lines, subagents, hours, github (for example --leave-out skills,github,models).
  register shows exactly what it would send, asks, then sends the page's registration record
  (counts and one fingerprint per session, no names) to compacted.dev, which records your GitHub
  account as the first to register those sessions. Sign in at the link it prints to confirm.
  Without a terminal, --yes is required. --no-open prints the link instead of opening it.
  cart new writes the default cart's code to start a remix from. cart check runs a cart on 25
  years, empty and extreme ones included, and fails on errors, blank screens or bad text; it needs
  Node.js (which npx already has). cart pack turns a cart's code
  into a .cart.png, the file you drop on a player or submit at compacted.dev/carts/new; cart
  unpack writes a .cart.png's code back out to remix it. A cart file starts with its tags:
  // name: …, // author: … and one // remix-of: NAME by AUTHOR per cart it came from;
  --name and --author set them.";

const SITE: &str = "https://compacted.dev";

fn run(args: &[OsString]) -> Result<()> {
    if let [command, rest @ ..] = args {
        if command == "publish" || command == "edit" {
            return publish(rest);
        }
        if command == "register" {
            return register(rest);
        }
        if command == "cart" {
            return cart(rest);
        }
    }
    let (mut tools, mut projects) = (BTreeSet::new(), BTreeSet::new());
    let (mut year, mut github, mut use_git, mut yolo) = (None, Vec::<String>::new(), true, false);
    let mut positional = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.to_str() {
            Some("--no-git") => use_git = false,
            Some("--yolo") => yolo = true,
            Some("--help") => {
                println!("{USAGE}");
                return Ok(());
            }
            Some(flag @ ("--year" | "--github" | "--exclude-tool" | "--exclude-project")) => {
                let value = it
                    .next()
                    .filter(|v| !v.is_empty() && !v.to_string_lossy().starts_with("--"))
                    .ok_or(USAGE)?;
                let text = label(value)?;
                match flag {
                    "--year" => {
                        let y: i32 = text
                            .parse()
                            .map_err(|_| "--year needs a year such as 2026.")?;
                        if !(1970..=9999).contains(&y) || year.replace(y).is_some() {
                            return Err(USAGE.into());
                        }
                    }
                    "--github" => github.push(text.to_owned()),
                    "--exclude-tool" => {
                        tools.insert(text.to_owned());
                    }
                    _ => {
                        projects.insert(label(std::path::absolute(value)?.as_os_str())?.to_owned());
                    }
                }
            }
            Some(s) if s.starts_with('-') => return Err(USAGE.into()),
            _ => positional.push(arg.as_os_str()),
        }
    }
    let since_epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    let now = chrono::DateTime::from_timestamp(since_epoch.as_secs() as i64, 0)
        .ok_or("system clock out of range")?;
    let year = year.unwrap_or_else(|| chrono::Datelike::year(&now));
    let named;
    let (selection, output, chosen) = match positional.as_slice() {
        [] => {
            named = free_name(year);
            (None, named.as_os_str(), false)
        }
        [out] => (None, *out, true),
        [input, out] => (Some(Path::new(input)), *out, true),
        _ => return Err(USAGE.into()),
    };
    // Checked again atomically on write; this only avoids a long scan for a doomed run.
    if Path::new(output).symlink_metadata().is_ok() {
        return Err(format!(
            "{} already exists. Choose a new file; nothing written.",
            output.to_string_lossy()
        )
        .into());
    }
    let interactive = io::stdin().is_terminal() && io::stdout().is_terminal();
    let guided = !chosen && interactive && !yolo;
    if guided {
        print!("{}", intro(year, &output.to_string_lossy()));
        if !ask("Start? [Y/n] ", true)? {
            print!("{}", art(Art::Snowman));
            println!("Stopped. Nothing was read or written.");
            return Ok(());
        }
        if github.is_empty() {
            print!(
                "GitHub accounts to add their public contribution calendars (optional; separate several with spaces; Enter to skip): "
            );
            io::stdout().flush()?;
            let mut line = String::new();
            io::stdin().lock().read_line(&mut line)?;
            github = line.split_whitespace().map(str::to_owned).collect();
        }
    }
    // Fail before the long local scan if an account or the network is unusable.
    let mut seen = HashSet::new();
    github.retain(|l| seen.insert(l.trim_start_matches('@').to_lowercase()));
    // Progress is weighted by roughly how long each step takes on a large history.
    // Measured on a history of about 2,000 sessions: seconds per step.
    let read = |tool: &str| match tool {
        "claude" => 4.5,
        "opencode" => 2.5,
        "pi" => 2.,
        "codex" => 1.,
        _ => 0.3,
    };
    let (github_w, sessions_w, count_w, skills_w, git_w) = (1., 12., 25., 0.5, 14.);
    let readers: f64 = measures::DISCOVERY_TOOLS
        .iter()
        .filter(|t| !tools.contains(**t))
        .map(|t| read(t))
        .sum();
    let show = Show::start(
        if github.is_empty() { 0. } else { github_w }
            + readers
            + sessions_w
            + count_w
            + skills_w
            + if use_git { git_w } else { 0. },
    );
    let contributions = if github.is_empty() {
        None
    } else {
        show.phase(
            format!("Reading public GitHub calendars for {}", github.join(", ")),
            github_w,
        );
        Some(github::years(&github, year, now.date_naive())?)
    };
    if show.quiet() {
        eprintln!("Reading the session history on this computer…");
    }
    let corpus = selection::corpus(selection, tools, projects, &mut |step| match step {
        measures::Step::Tool(tool) => {
            show.step(format!("Reading {} history", tool_title(tool)), read(tool))
        }
        measures::Step::Sessions { total: 0, .. } => {
            show.step("Putting sessions together", sessions_w)
        }
        measures::Step::Sessions { done, total } => show.within(
            done as f64 / total as f64,
            format!(
                "Putting sessions together · {} of {} Pi sessions",
                commas(done as u64),
                commas(total as u64)
            ),
        ),
    })?;
    let agents: HashSet<&str> = corpus.sessions().iter().map(|s| s.harness).collect();
    let found = format!(
        "Found {} sessions from {} coding agent{}.",
        commas(corpus.sessions().len() as u64),
        agents.len(),
        if agents.len() == 1 { "" } else { "s" }
    );
    show.phase(format!("{found} Counting your {year}"), count_w);
    let mut data = Year::new(year);
    data.claude_keep_days = claude_keep_days();
    {
        let total = corpus.sessions().len().max(1) as f64;
        let mut sink = Lines {
            pending: Vec::new(),
            year: &mut data,
            session: &mut |n| {
                if n % 25 == 0 {
                    show.within(
                        n as f64 / total,
                        format!(
                            "Counting your {year} · session {} of {}",
                            commas(n),
                            commas(total as u64)
                        ),
                    );
                }
            },
        };
        measures::facts::write(&corpus, &mut sink)?;
        if !sink.pending.is_empty() {
            return Err("Incomplete local facts stream.".into());
        }
    }
    if data.active.is_empty() {
        return Err(
            format!("No eligible sessions with prompts dated in {year}. Nothing written.").into(),
        );
    }
    show.step("Gathering the skills you used", skills_w);
    // Skill names come straight from the local corpus (raw, possibly private) for this local page.
    for session in corpus.sessions() {
        let mut seen = HashSet::new();
        for turn in &session.turns {
            let Some(t) = turn
                .timestamp
                .as_deref()
                .and_then(|t| measures::timestamp(t).ok())
            else {
                continue;
            };
            let utc = t.to_rfc3339();
            let here = utc.starts_with(&data.year);
            measures::skills_used(turn, |name| {
                let entry = data
                    .skills
                    .entry(name.to_owned())
                    .or_insert_with(|| (utc.clone(), 0));
                if utc < entry.0 {
                    entry.0 = utc.clone();
                }
                if here && seen.insert(name) {
                    entry.1 += 1;
                }
            });
        }
    }
    if use_git {
        show.phase(
            "Matching sessions to your own commits in local Git history",
            git_w,
        );
        // Looking up each session's repositories is most of this step; resolving saved commit
        // IDs afterwards is the rest.
        data.git = Some(git::matched(
            &corpus,
            &data.sessions(),
            year,
            &mut |done, total| {
                if done % 25 == 0 {
                    show.within(
                        0.8 * done as f64 / total as f64,
                        format!(
                            "Matching sessions to your own commits · {} of {}",
                            commas(done as u64),
                            commas(total as u64)
                        ),
                    );
                }
            },
        ));
    }
    drop(show);
    eprintln!("{found}");
    if corpus.malformed_records() > 0 {
        eprintln!(
            "Skipped {} malformed transcript records; totals cover readable records only.",
            corpus.malformed_records()
        );
    }
    let zones = data.git.as_mut().map(|g| std::mem::take(&mut g.zones));
    data.localize(zones.as_deref().unwrap_or_default());
    let derived = data.derive(now.date_naive());
    let stats = registration(&corpus, &data, &derived);
    let published = Published {
        schema: SCHEMA,
        year: data,
        derived,
        github: contributions,
        made: now,
    };
    let html = stats::embed(&compacted::player::local_player(&published)?, &stats)?;
    let mut file = new_private_file(output)?;
    file.write_all(html.as_bytes())?;
    if guided {
        print!("{}", art(Art::Present));
    }
    println!(
        "Saved your Compacted {year} to {}. It stays on this computer unless you share it.",
        output.to_string_lossy()
    );
    if yolo {
        let site = site(None);
        print!("{}", summary(&published, &site));
        // The marker after the token tells the claim page to publish without asking.
        let url = upload(&published, &compacted::edits::Edits::default(), &site)? + "&publish";
        println!(
            "Sent. Sign in with GitHub and it publishes (you can stop it during a short countdown): {url}"
        );
        let _ = open(OsStr::new(&url));
        return Ok(());
    }
    if !guided {
        println!(
            "To edit and share it on compacted.dev: compacted publish {}",
            output.to_string_lossy()
        );
        return Ok(());
    }
    if open(output).is_err() {
        println!("Open it in your browser to have a look.");
    }
    print!("{}", art(Art::Sleigh));
    print!(
        "Share it on compacted.dev? Here is how that works, and you can stop at any step:
  1. An editor opens in your browser, still on this computer, playing your year in the cart
     player: write an introduction and choose parts to leave out. Nothing is sent while you edit.
  2. Press Send there when it looks right. Only what you kept goes to compacted.dev, as a
     private draft; parts you leave out are removed first.
  3. Sign in with GitHub on compacted.dev and press Publish. Nothing is public until then.
     compacted.dev makes the preview image from your cart.
"
    );
    let site = site(None);
    if ask("Open the editor? [y/N] ", false)? {
        edit(output, published, &site, true)?;
    } else {
        print!("{}", art(Art::Snowman));
        println!(
            "Kept it here. Share it later with: compacted publish {}",
            output.to_string_lossy()
        );
    }
    print!("{}", registering(&stats, &site));
    if ask(
        "Also register these sessions on compacted.dev? It records your account as their first registrant and adds your counts to aggregate statistics. [y/N] ",
        false,
    )? {
        enrol(&stats, &site, true)?;
    } else {
        println!(
            "Not registered. Register later with: compacted register {}",
            output.to_string_lossy()
        );
    }
    Ok(())
}

/// The registration record for a counted year: its numbers, the corpus's parser counts, and one
/// fingerprint per session. Session `n` in the facts stream is `corpus.sessions()[n - 1]`.
fn registration(corpus: &measures::Corpus, y: &Year, d: &compacted::Derived) -> Stats {
    let x = corpus.parser_exclusions();
    let history = stats::History {
        prompts: corpus
            .sessions()
            .iter()
            .flat_map(|s| &s.turns)
            .filter(|t| t.role == measures::Role::User)
            .count() as u64,
        templated: x.templated,
        scripted: x.scripted,
        non_human: x.non_human,
    };
    Stats::new(y, d, history, |n| {
        let s = corpus
            .sessions()
            .get(usize::try_from(n).ok()?.checked_sub(1)?)?;
        let first = s.turns.iter().find_map(|t| t.timestamp.as_deref())?;
        Some(stats::fingerprint(s.harness, &s.id, first))
    })
}

/// What a guided run will do, before it reads anything.
fn intro(year: i32, file: &str) -> String {
    format!(
        "{}Compacted · your {year} with coding agents

compacted is open source. Read the code, or have your coding agent review it first:
https://github.com/Makers-and-Sense/compacted

Here is what happens. You can stop at any step: answer no, or press Ctrl-C.
  1. Read the session history your coding agents keep on this computer: Claude Code, Codex,
     Pi, OpenCode, Cursor, Amp, Cline, Roo Code, Kilo Code, Gemini CLI, Copilot CLI, Droid,
     Grok CLI and Antigravity. It also checks the dates of your own commits in local Git
     repositories (author and time only) and, if you name GitHub accounts next, their public
     contribution calendars.
  2. Write {file} in this folder and open it in your browser.
  3. Ask whether you want to share it on compacted.dev, and separately whether to register its
     sessions there. Saying no keeps everything here.

It does not read your code or project files, run your commands, call an AI model, or send
anything to compacted.dev unless you agree in step 3.

Options for another run: --github NAME (repeat for more accounts), --no-git, --year YYYY,
--exclude-tool NAME, --exclude-project DIR, and --yolo to skip every question and publish
straight away. See compacted --help.

",
        art(Art::Mug)
    )
}

/// A yes-or-no question on the terminal; Enter takes the default.
fn ask(question: &str, default: bool) -> Result<bool> {
    print!("{question}");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    Ok(match answer.trim().to_lowercase().as_str() {
        "" => default,
        a => a == "y" || a == "yes",
    })
}

/// `compacted-YEAR.html` in the current directory, numbered when that name is taken.
fn free_name(year: i32) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => PathBuf::from(format!("compacted-{year}.html")),
            n => PathBuf::from(format!("compacted-{year}-{n}.html")),
        })
        .find(|p| p.symlink_metadata().is_err())
        .expect("a free file name")
}

fn site(flag: Option<&str>) -> String {
    flag.map(str::to_owned)
        .or_else(|| {
            std::env::var("COMPACTED_SITE")
                .ok()
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| SITE.to_owned())
        .trim_end_matches('/')
        .to_owned()
}

fn publish(args: &[OsString]) -> Result<()> {
    let (mut page, mut flag, mut browse, mut yes) = (None, None, true, false);
    let mut leave = BTreeSet::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.to_str() {
            Some("--help") => {
                println!("{USAGE}");
                return Ok(());
            }
            Some("--no-open") => browse = false,
            Some("--yes") => yes = true,
            Some("--leave-out") => {
                for part in label(it.next().ok_or(USAGE)?)?.split(',') {
                    let part = part.trim();
                    if !prune::PARTS.contains(&part) {
                        return Err(format!(
                            "--leave-out takes {}; got {part:?}.",
                            prune::PARTS.join(", ")
                        )
                        .into());
                    }
                    leave.insert(part.to_owned());
                }
            }
            Some("--site") => flag = Some(label(it.next().ok_or(USAGE)?)?.to_owned()),
            Some(s) if s.starts_with('-') => return Err(USAGE.into()),
            _ if page.is_none() => page = Some(arg.as_os_str()),
            _ => return Err(USAGE.into()),
        }
    }
    let terminal = io::stdin().is_terminal() && io::stdout().is_terminal();
    let page = page.ok_or(USAGE)?;
    let year = saved_year(page)?;
    let site = site(flag.as_deref());
    if yes {
        return send(year, &site, leave);
    }
    if !terminal {
        return Err("publish opens an editor on this computer first; add --yes (and --leave-out) to send without one.".into());
    }
    edit(page, year, &site, browse)
}

/// The year a local page saved, ready to send.
fn saved_year(page: &OsStr) -> Result<Published> {
    let html = std::fs::read_to_string(page)?;
    let data = compacted::embedded(&html).ok_or(
        "This page has no saved year to publish. Make it again with this version of compacted.",
    )?;
    let year: Published = serde_json::from_str(data)
        .map_err(|_| "This page's saved year is unreadable; make it again.")?;
    if year.schema != SCHEMA {
        return Err("This page was made by a different version; make it again.".into());
    }
    Ok(year)
}

fn register(args: &[OsString]) -> Result<()> {
    let (mut page, mut flag, mut browse, mut yes) = (None, None, true, false);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.to_str() {
            Some("--help") => {
                println!("{USAGE}");
                return Ok(());
            }
            Some("--no-open") => browse = false,
            Some("--yes") => yes = true,
            Some("--site") => flag = Some(label(it.next().ok_or(USAGE)?)?.to_owned()),
            Some(s) if s.starts_with('-') => return Err(USAGE.into()),
            _ if page.is_none() => page = Some(arg.as_os_str()),
            _ => return Err(USAGE.into()),
        }
    }
    let terminal = io::stdin().is_terminal() && io::stdout().is_terminal();
    let html = std::fs::read_to_string(page.ok_or(USAGE)?)?;
    let data = stats::embedded(&html).ok_or(
        "This page has no registration data. Make it again with this version of compacted.",
    )?;
    let record: Stats = serde_json::from_str(data).map_err(|_| {
        "This page's registration data is unreadable. Make it again with this version of compacted."
    })?;
    record.check()?;
    let site = site(flag.as_deref());
    print!("{}", registering(&record, &site));
    if !yes {
        if !terminal {
            return Err(
                "register asks before sending; add --yes to send without asking. Nothing was sent."
                    .into(),
            );
        }
        if !ask("Register these sessions on compacted.dev? [y/N] ", false)? {
            println!("Nothing was sent.");
            return Ok(());
        }
    }
    enrol(&record, &site, browse && terminal)
}

/// Exactly what a registration carries, in words.
fn registering(s: &Stats, site: &str) -> String {
    let agents: Vec<&str> = s.agents.iter().map(|(a, _)| a.as_str()).collect();
    let n = |v: u64, what: &str| format!("{} {what}{}", commas(v), if v == 1 { "" } else { "s" });
    format!(
        "
Registering your {} sessions with {site}:
  - {}, {}, {}, {}
  - coding agents: {}
  - {}
Also sent: counts by month and hour of the week, session-size and length histograms, line, commit and push counts.
Not sent: skill, project, file or model names, prompts, transcripts, session IDs or times.
compacted.dev records that your GitHub account registered these sessions first. It does not prove you did the work.

",
        s.year,
        n(s.sessions, "session"),
        n(s.prompts, "prompt"),
        n(s.tokens, "token"),
        n(s.active_days, "active day"),
        agents.join(", "),
        n(s.fingerprints.len() as u64, "session fingerprint"),
    )
}

/// Send a registration record and point the author at where to confirm it.
fn enrol(s: &Stats, site: &str, browse: bool) -> Result<()> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into();
    let body = serde_json::to_string(s)?;
    let mut reply = match agent
        .post(&format!("{site}/api/registrations"))
        .header("User-Agent", CLIENT)
        .header("Content-Type", "application/json")
        .send(body.as_bytes())
    {
        Ok(reply) => reply,
        Err(ureq::Error::StatusCode(code)) => {
            return Err(format!("compacted.dev refused the registration: {code}").into());
        }
        Err(e) => {
            return Err(format!("Could not reach {site} ({e}). Nothing was sent.").into());
        }
    };
    let reply: Value = serde_json::from_str(&reply.body_mut().read_to_string()?)?;
    let url = reply["confirm_url"]
        .as_str()
        .ok_or("compacted.dev did not return a link to confirm the registration.")?;
    println!("Sign in with GitHub to confirm: {url}");
    if browse {
        let _ = open(OsStr::new(url));
    }
    Ok(())
}

/// Open the local editor and report how it ended.
fn edit(page: &OsStr, year: Published, site: &str, browse: bool) -> Result<()> {
    print!("{}", art(Art::Envelope));
    match editor::run(Path::new(page), year, site, browse)? {
        editor::Ended::Sent(url) => {
            print!("{}", art(Art::Cane));
            println!(
                "Sent as a private draft. Nothing is public until you publish it.\nSign in and publish: {url}\nTo stop here, leave it: the draft is deleted after a day unless you sign in, and you can discard it there."
            );
        }
        editor::Ended::Closed => {
            print!("{}", art(Art::Snowman));
            println!(
                "Nothing was sent. Edit and share it later with: compacted publish {}",
                page.to_string_lossy()
            );
        }
    }
    Ok(())
}

/// Send without the editor (`--yes`), leaving out the parts named by `--leave-out`.
fn send(mut year: Published, site: &str, leave: BTreeSet<String>) -> Result<()> {
    prune::prune(&mut year, &leave);
    print!("{}", summary(&year, site));
    let edits = compacted::edits::Edits {
        hidden: leave,
        ..Default::default()
    };
    let url = upload(&year, &edits, site)?;
    println!(
        "Sent as a private draft. Nothing is public until you publish it.\nSign in and publish: {url}"
    );
    Ok(())
}

/// Upload a year and the author's edits as a private draft; returns where to claim it.
pub(crate) fn upload(
    year: &Published,
    edits: &compacted::edits::Edits,
    site: &str,
) -> Result<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into();
    let body = serde_json::json!({"year": year, "edits": edits}).to_string();
    let reply: Value = serde_json::from_str(
        &agent
            .post(&format!("{site}/api/drafts"))
            .header("User-Agent", CLIENT)
            .header("Content-Type", "application/json")
            .send(body.as_bytes())
            .map_err(|e| format!("Could not reach {site} ({e}). Nothing was sent; your page and choices are still saved here."))?
            .body_mut()
            .read_to_string()?,
    )?;
    Ok(reply["claim_url"]
        .as_str()
        .ok_or("compacted.dev did not return a link to publish from. Nothing was published.")?
        .to_owned())
}

fn commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Exactly what a draft would carry, in words.
fn summary(p: &Published, site: &str) -> String {
    format!(
        "
Sending to {site}, as a private draft that only you can open:
{}
Not sent: transcripts, prompts, code, file paths or project names.

",
        carried(p)
            .iter()
            .map(|c| format!("  - {c}"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

/// What a draft of this year carries, in plain words.
pub(crate) fn carried(p: &Published) -> Vec<String> {
    let tokens: u64 = p.year.tokens_by_month.values().sum();
    let mut carried = vec![format!(
        "the numbers on your page ({} sessions, {} coding agents, {} tokens)",
        commas(p.derived.sessions as u64),
        p.derived.crew.len(),
        commas(tokens)
    )];
    let named = p
        .derived
        .skills
        .iter()
        .filter(|s| !s.name.is_empty())
        .count();
    if named > 0 {
        carried.push(format!("the {named} skill names shown on your page"));
    }
    carried.push("the names of your coding agents".into());
    if !p.derived.models.is_empty() {
        carried.push("the names of the models you used".into());
    }
    if let Some(g) = &p.github {
        carried.push(format!("the GitHub calendar for {}", g.named()));
    }
    if p.derived.parallel.during > 0 {
        carried.push("when your sessions overlapped".into());
    }
    if p.year.hour_of_week.iter().any(|n| *n > 0) {
        carried.push("how your prompts fall across the hours of the week".into());
    }
    if p.year.lines.0 + p.year.lines.1 > 0 || !p.derived.formats.is_empty() {
        carried.push("lines your agents added and removed, by file type".into());
    }
    if p.derived.multi_agent > 0
        || p.derived.child_sessions > 0
        || !p.year.delegating.is_empty()
        || !p.year.children.is_empty()
    {
        carried.push("how your sessions used subagents".into());
    }
    carried
}

/// Open a file or link with the system's default handler.
fn open(target: &OsStr) -> io::Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    let status = command
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("no default handler"))
    }
}

/// `compacted cart new|pack|unpack`.
fn cart(args: &[OsString]) -> Result<()> {
    let (mut name, mut author, mut files) = (None, None, Vec::new());
    let verb = args.first().and_then(|a| a.to_str()).ok_or(USAGE)?;
    let mut it = args[1..].iter();
    while let Some(arg) = it.next() {
        match arg.to_str() {
            Some("--name") => name = Some(label(it.next().ok_or(USAGE)?)?.to_owned()),
            Some("--author") => author = Some(label(it.next().ok_or(USAGE)?)?.to_owned()),
            Some(s) if s.starts_with('-') => return Err(USAGE.into()),
            _ => files.push(PathBuf::from(arg)),
        }
    }
    let write = |path: &Path, bytes: &[u8]| -> Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
        f.write_all(bytes)?;
        Ok(())
    };
    let beside = |from: &Path, ext: &str| {
        let stem = from.file_name().and_then(OsStr::to_str).unwrap_or("cart");
        let stem = stem
            .strip_suffix(".cart.js")
            .or_else(|| stem.strip_suffix(".cart.png"))
            .or_else(|| stem.strip_suffix(".js"))
            .or_else(|| stem.strip_suffix(".png"))
            .unwrap_or(stem);
        from.with_file_name(format!("{stem}{ext}"))
    };
    match (verb, files.as_slice()) {
        ("new", [out]) => {
            let name = name.unwrap_or_else(|| "My remix".into());
            let author = author.unwrap_or_else(|| "you".into());
            let credits = [compacted::player::Credit {
                name: "Compacted".into(),
                author: "compacted.dev".into(),
            }];
            let code =
                cartpng::tagged(&name, &author, &credits, compacted::player::DEFAULT_CART_JS);
            write(out, code.as_bytes())?;
            println!(
                "Wrote {}: the default cart, ready to remix. Change it, then: compacted cart pack {}",
                out.display(),
                out.display()
            );
        }
        ("check", [src]) => return check_cart(src),
        ("pack", [src, rest @ ..]) if rest.len() <= 1 => {
            let text = fs::read_to_string(src)
                .map_err(|e| format!("Cannot read {}: {e}", src.display()))?;
            let (tags, _) = cartpng::tags(&text);
            let name = name.or(tags.name).ok_or(
                "Give the cart a name: a // name: line at the top of the file, or --name.",
            )?;
            let author = author.or(tags.author).ok_or(
                "Give the cart an author: a // author: line at the top of the file, or --author.",
            )?;
            let c = cartpng::Cart {
                code: cartpng::tagged(&name, &author, &tags.remix_of, &text),
                name,
                author,
                forked_from: tags.remix_of,
            };
            let png = cartpng::encode(&c)?;
            let out = rest
                .first()
                .cloned()
                .unwrap_or_else(|| beside(src, ".cart.png"));
            write(&out, &png)?;
            println!(
                "Wrote {}: \"{}\" by {}. Drop it on any Compacted player to play it, or submit it at {SITE}/carts/new.",
                out.display(),
                c.name,
                c.author
            );
        }
        ("unpack", [src, rest @ ..]) if rest.len() <= 1 => {
            let bytes = fs::read(src).map_err(|e| format!("Cannot read {}: {e}", src.display()))?;
            let c = cartpng::decode(&bytes)?;
            let out = rest
                .first()
                .cloned()
                .unwrap_or_else(|| beside(src, ".cart.js"));
            write(
                &out,
                cartpng::tagged(&c.name, &c.author, &c.forked_from, &c.code).as_bytes(),
            )?;
            println!("Wrote {}: \"{}\" by {}.", out.display(), c.name, c.author);
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

/// The cart check harness and what it reads, as shipped in this binary.
const CHECK_FILES: &[(&str, &str)] = &[
    ("check.mjs", include_str!("../../compacted/cart/check.mjs")),
    (
        "runtime.js",
        include_str!("../../compacted/cart/runtime.js"),
    ),
    (
        "default.cart.js",
        include_str!("../../compacted/cart/default.cart.js"),
    ),
    (
        "night-shift.music.js",
        include_str!("../../compacted/cart/night-shift.music.js"),
    ),
    (
        "sample-year.json",
        include_str!("../../compacted/cart/sample-year.json"),
    ),
    (
        "fixtures/year.json",
        include_str!("../../compacted/cart/fixtures/year.json"),
    ),
    (
        "fixtures/hidden-year.json",
        include_str!("../../compacted/cart/fixtures/hidden-year.json"),
    ),
];

/// `compacted cart check`: run the cart on every test year with Node.js.
fn check_cart(src: &Path) -> Result<()> {
    let code =
        fs::read_to_string(src).map_err(|e| format!("Cannot read {}: {e}", src.display()))?;
    let (tags, _) = cartpng::tags(&code);
    let c = cartpng::Cart {
        name: tags.name.clone().unwrap_or_else(|| "unnamed".into()),
        author: tags.author.clone().unwrap_or_else(|| "unknown".into()),
        forked_from: tags.remix_of,
        code: code.clone(),
    };
    cartpng::check(&c)?;
    let dir = std::env::temp_dir().join(format!("compacted-check-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(dir.join("fixtures"))?;
    for (name, text) in CHECK_FILES {
        fs::write(dir.join(name), text)?;
    }
    let cart = dir.join("own.cart.js");
    fs::write(&cart, &code)?;
    let status = std::process::Command::new("node")
        .arg(dir.join("check.mjs"))
        .arg(&cart)
        .status();
    let _ = fs::remove_dir_all(&dir);
    match status {
        Ok(s) if s.success() => {
            if tags.name.is_none() || tags.author.is_none() {
                println!("Add // name: and // author: lines at the top before packing it.");
            }
            Ok(())
        }
        Ok(_) => Err(format!("{} failed the check; see above.", src.display()).into()),
        Err(_) => Err("cart check needs Node.js (node on PATH). Install it from nodejs.org, or drop the packed cart on a player to try it.".into()),
    }
}
