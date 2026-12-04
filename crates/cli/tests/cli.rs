use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};
use uuid::Uuid;

/// A private home for one test, deleted when it ends.
struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Home {
    fn new() -> Self {
        let dir = Self(std::env::temp_dir().join(format!("compacted-test-{}", Uuid::new_v4())));
        fs::create_dir(&dir.0).unwrap();
        dir
    }
}

#[test]
fn prints_its_version() {
    let out = Command::new(env!("CARGO_BIN_EXE_compacted"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("compacted {}\n", env!("CARGO_PKG_VERSION"))
    );
}

/// A `<script type="application/json">` block of a page, by id.
fn json_block(page: &str, id: &str) -> Value {
    let open = format!(r#"<script type="application/json" id="{id}">"#);
    let rest = &page[page.find(&open).unwrap_or_else(|| panic!("no {id}")) + open.len()..];
    serde_json::from_str(&rest[..rest.find("</script>").unwrap()]).unwrap()
}

/// The year a player file plays, as its cart sees it.
fn cart_year(page: &str) -> compacted::cart::CartYear {
    serde_json::from_value(json_block(page, "player-config")["year"].clone()).unwrap()
}

/// A light year carries its own scale: no billion-token months or days, and no records it lacks.
#[test]
fn compacted_fits_a_light_year() {
    let home = Home::new();
    let dir = home.0.join(".pi/agent/sessions/p");
    fs::create_dir_all(&dir).unwrap();
    let msg =
        |t: &str| json!({"type":"message","timestamp":t,"message":{"role":"user","content":"a"}});
    let used = json!({"type":"message","timestamp":"2026-11-03T00:02:00Z","message":{"role":"assistant","provider":"p","model":"m","usage":{"input":4_900_000,"cacheRead":0,"cacheWrite":0,"output":0},"content":[]}});
    let rows = [
        json!({"type":"session","id":"s","cwd":"/w"}),
        msg("2026-11-03T00:00:00Z"),
        msg("2026-11-03T00:01:00Z"),
        used,
    ];
    fs::write(
        dir.join("s.jsonl"),
        rows.iter().map(|v| format!("{v}\n")).collect::<String>(),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_compacted"))
        .current_dir(&home.0)
        .args(["w.html", "--year", "2026", "--no-git"])
        .env("HOME", &home.0)
        .env("USERPROFILE", &home.0)
        .env_remove("PI_CODING_AGENT_DIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("XDG_DATA_HOME")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // An unknown tool name fails before anything is read or written.
    let typo = Command::new(env!("CARGO_BIN_EXE_compacted"))
        .current_dir(&home.0)
        .args(["t.html", "--year", "2026", "--exclude-tool", "typo"])
        .env("HOME", &home.0)
        .env("USERPROFILE", &home.0)
        .output()
        .unwrap();
    assert!(!typo.status.success() && !home.0.join("t.html").exists());
    assert!(String::from_utf8_lossy(&typo.stderr).contains("Unknown tool 'typo'"));
    let page = fs::read_to_string(home.0.join("w.html")).unwrap();
    let y = cart_year(&page);
    // A million-token year, and a first day with agents; history here starts in November.
    assert_eq!(
        (y.year, y.tokens.total, y.prompt_days),
        (2026, 4_900_000, 1)
    );
    assert_eq!(y.coverage, [("Pi".to_owned(), "2026-11-03".to_owned())]);
    assert!(!y.claude_pruned);
    // Nothing billion-sized, so no billion club, billion-token days or typical-day multiple.
    assert_eq!(y.tokens.billion_days, 0);
    assert!(y.tokens.by_month.iter().all(|n| *n < 1_000_000_000));
    assert_eq!(
        y.records.biggest_day,
        Some((4_900_000, "2026-11-03".to_owned()))
    );
    // One session on one day: no "most sessions in a day" record, and no earned traits.
    assert_eq!(y.records.most_sessions_day.map(|d| d.0), Some(1));
    assert!(
        y.records.longest_streak < 14
            && y.parallel.during < 50
            && y.crew.len() < 3
            && y.multi_agent < 10
            && y.prompts < 50
    );
}

/// Claude Code history under its default 30-day cleanup is marked as possibly incomplete.
#[test]
fn compacted_marks_claude_code_history_that_may_be_pruned() {
    let home = Home::new();
    let dir = home.0.join(".claude/projects/p");
    fs::create_dir_all(&dir).unwrap();
    let rows: String = ["2026-11-03T10:00:00Z", "2026-11-03T10:05:00Z"]
        .iter()
        .map(|t| format!("{}\n", json!({"type":"user","sessionId":"c","cwd":"/w","timestamp":t,"uuid":t,"message":{"role":"user","content":format!("do {t}")}})))
        .collect();
    fs::write(dir.join("c.jsonl"), rows).unwrap();
    let run = |keep: Option<u64>| {
        if let Some(days) = keep {
            fs::write(
                home.0.join(".claude/settings.json"),
                json!({"cleanupPeriodDays":days}).to_string(),
            )
            .unwrap();
        }
        let _ = fs::remove_file(home.0.join("w.html"));
        let out = Command::new(env!("CARGO_BIN_EXE_compacted"))
            .current_dir(&home.0)
            .args(["w.html", "--year", "2026", "--no-git"])
            .env("HOME", &home.0)
            .env("USERPROFILE", &home.0)
            .env_remove("PI_CODING_AGENT_DIR")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .env_remove("XDG_DATA_HOME")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        cart_year(&fs::read_to_string(home.0.join("w.html")).unwrap())
    };
    // The default 30 days: the total and the Claude Code stocking carry the asterisk.
    let pruned = run(None);
    assert!(pruned.claude_pruned && pruned.claude_keep_days.is_none());
    assert_eq!(pruned.crew, [("Claude Code".to_owned(), 1)]);
    let kept = run(Some(3650));
    assert!(!kept.claude_pruned && kept.claude_keep_days == Some(3650));
}

#[test]
fn compacted_writes_one_private_offline_page_for_the_year_only() {
    let home = Home::new();
    let msg = |t: &str, text: &str| json!({"type":"message","timestamp":t,"message":{"role":"user","content":text}});
    let used = |t: &str, n: u64| json!({"type":"message","timestamp":t,"message":{"role":"assistant","provider":"p","model":"m","usage":{"input":n,"cacheRead":0,"cacheWrite":0,"output":1},"content":[{"type":"toolCall","name":"read","arguments":{"path":"/x/skills/my-private-skill/SKILL.md"}}]}});
    let dir = home.0.join(".pi/agent/sessions/p");
    fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, rows: &[Value]| {
        fs::write(
            dir.join(name),
            rows.iter().map(|v| format!("{v}\n")).collect::<String>(),
        )
        .unwrap()
    };
    write(
        "old.jsonl",
        &[
            json!({"type":"session","id":"old","cwd":"/w"}),
            msg("2025-06-01T00:00:00Z", "a"),
            msg("2025-06-01T00:01:00Z", "b"),
            used("2025-06-01T00:02:00Z", 7_000_000_000),
        ],
    );
    write(
        "new.jsonl",
        &[
            json!({"type":"session","id":"new","cwd":"/w"}),
            msg("2026-02-01T00:00:00Z", "a"),
            msg("2026-02-01T00:01:00Z", "b"),
            used("2026-02-01T00:02:00Z", 2_000_000_000),
        ],
    );
    // A second conversation prompted between the first one's prompts, with one edit:
    // "a\nb" -> "a\nc\nd" keeps a, adds two lines, removes one.
    let edit = json!({"type":"message","timestamp":"2026-02-01T00:00:50Z","message":{"role":"assistant","provider":"p","model":"m","content":[{"type":"toolCall","name":"edit","arguments":{"path":"/w/a.rs","oldText":"a\nb","newText":"a\nc\nd"}}]}});
    write(
        "par.jsonl",
        &[
            json!({"type":"session","id":"par","cwd":"/w"}),
            msg("2026-02-01T00:00:30Z", "a"),
            msg("2026-02-01T00:00:45Z", "b"),
            edit,
        ],
    );
    // A repository with one of "my" commits made while the third session ran.
    let repo = home.0.join("repo");
    fs::create_dir(&repo).unwrap();
    let git = |args: &[&str], date: &str| {
        let ok = Command::new("git")
            .current_dir(&repo)
            .args(args)
            .env("HOME", &home.0)
            .env("USERPROFILE", &home.0)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q"], "");
    git(&["config", "user.email", "me@example.com"], "");
    git(&["config", "user.name", "Me"], "");
    git(
        &["commit", "-q", "--allow-empty", "-m", "x"],
        "2026-03-01T00:01:30Z",
    );
    // A second commit, recorded only by the `git commit` output of a session whose folder is gone.
    git(
        &["commit", "-q", "--allow-empty", "-m", "y"],
        "2026-04-01T00:00:30Z",
    );
    let sha = String::from_utf8(
        Command::new("git")
            .current_dir(&repo)
            .args(["rev-parse", "--short", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let result = json!({"type":"message","timestamp":"2026-04-01T00:00:40Z","message":{"role":"toolResult","toolCallId":"c","toolName":"bash","isError":false,"content":[{"type":"text","text":format!("[main {}] y\n 0 files changed", sha.trim())}]}});
    write(
        "gone.jsonl",
        &[
            json!({"type":"session","id":"gone","cwd":"/deleted/worktree"}),
            msg("2026-04-01T00:00:00Z", "a"),
            result,
            msg("2026-04-01T00:01:00Z", "b"),
        ],
    );
    let cwd = repo.canonicalize().unwrap();
    write(
        "repo.jsonl",
        &[
            json!({"type":"session","id":"repo","cwd":cwd}),
            msg("2026-03-01T00:00:00Z", "a"),
            msg("2026-03-01T00:01:00Z", "b"),
        ],
    );
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_compacted"))
            .current_dir(&home.0)
            .args(args)
            .env("HOME", &home.0)
            .env("USERPROFILE", &home.0)
            .env("TZ", "Asia/Tokyo")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("PI_CODING_AGENT_DIR")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .env_remove("XDG_DATA_HOME")
            .env_remove("GITHUB_TOKEN")
            .output()
            .unwrap()
    };
    let out = run(&["w.html", "--year", "2026"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let page = fs::read_to_string(home.0.join("w.html")).unwrap();
    // The file is the cart player, closed to the network, playing the year as a cart sees it.
    assert!(page.contains("frame-src 'none'") && page.contains("connect-src 'none'"));
    let config = json_block(&page, "player-config");
    assert_eq!(config["screen"]["kind"], "srcdoc");
    assert!(config["cart"].is_null());
    let y = cart_year(&page);
    // Publishing sends exactly that year to the site, then prints the editor link.
    let site = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = site.local_addr().unwrap();
    let got = std::thread::spawn(move || {
        use std::io::{BufRead, BufReader, Read, Write};
        let (mut conn, _) = site.accept().unwrap();
        let mut reader = BufReader::new(conn.try_clone().unwrap());
        let (mut line, mut len, mut head) = (String::new(), 0, String::new());
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            head += &line;
            if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap();
            }
            if line == "\r\n" {
                break;
            }
        }
        let mut body = vec![0; len];
        reader.read_exact(&mut body).unwrap();
        let reply = r#"{"claim_url":"http://site.test/claim/abc"}"#;
        write!(conn, "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
        (head, body)
    });
    let site = format!("http://{addr}");
    // Without a terminal for the local editor, publishing needs --yes; nothing is sent otherwise.
    let refused = run(&["publish", "w.html", "--no-open", "--site", &site]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--yes"));
    let out = run(&[
        "publish",
        "w.html",
        "--no-open",
        "--yes",
        "--leave-out",
        "skills,github,models",
        "--site",
        &site,
    ]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("Not sent: transcripts, prompts, code"));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("http://site.test/claim/abc"));
    let (head, body) = got.join().unwrap();
    assert!(head.starts_with("POST /api/drafts "));
    // The saved year, minus what was left out: skills and models never leave the computer.
    let sent: Value = serde_json::from_slice(&body).unwrap();
    let mut saved: Value = serde_json::from_str(compacted::embedded(&page).unwrap()).unwrap();
    assert!(!saved["derived"]["skills"].as_array().unwrap().is_empty());
    assert!(!saved["derived"]["models"].as_array().unwrap().is_empty());
    saved["derived"]["skills"] = json!([]);
    saved["derived"]["models"] = json!([]);
    assert!(saved["github"].is_null() && sent["github"].is_null());
    assert_eq!(
        sent["edits"]["hidden"],
        json!(["github", "models", "skills"])
    );
    // Sets travel in any order.
    let mut sent_year = sent["year"].clone();
    for v in [&mut sent_year, &mut saved] {
        for ids in v["year"]["active"].as_object_mut().unwrap().values_mut() {
            ids.as_array_mut().unwrap().sort_by_key(|n| n.as_u64());
        }
        for path in ["/year/delegating", "/year/git/sessions"] {
            if let Some(ids) = v.pointer_mut(path).and_then(Value::as_array_mut) {
                ids.sort_by_key(|n| n.as_u64());
            }
        }
    }
    assert_eq!(sent_year, saved);
    assert!(!String::from_utf8_lossy(&body).contains("my-private-skill"));
    // The other parts: overlap, lines, subagents and hours leave nothing behind in the draft.
    let (site, got) = stub_site(
        "201 Created",
        r#"{"claim_url":"http://site.test/claim/abc"}"#,
    );
    let out = run(&[
        "publish",
        "w.html",
        "--yes",
        "--leave-out",
        "parallel,lines,subagents,hours",
        "--site",
        &site,
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("skill names")
            && !stdout.contains("when your sessions overlapped")
            && !stdout.contains("hours of the week")
            && !stdout.contains("lines your agents added")
    );
    let sent: Value = serde_json::from_slice(&got.join().unwrap().1).unwrap();
    let (yr, d) = (&sent["year"]["year"], &sent["year"]["derived"]);
    let saved: Value = serde_json::from_str(compacted::embedded(&page).unwrap()).unwrap();
    assert!(saved["derived"]["parallel"]["during"].as_u64() > Some(0));
    assert_eq!(
        d["parallel"],
        serde_json::to_value(compacted::Parallel::default()).unwrap()
    );
    assert_eq!(yr["lines"], json!([0, 0]));
    assert!(d["formats"].as_array().unwrap().is_empty() && d["files"] == 0);
    assert!(
        yr["hour_of_week"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| n == 0)
    );
    assert!(
        saved["year"]["hour_of_week"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n != 0)
    );
    assert!(d["multi_agent"] == 0 && d["child_sessions"] == 0);
    assert!(d["mechanisms"].as_array().unwrap().is_empty());
    assert!(yr["delegating"].as_array().unwrap().is_empty());
    assert!(yr["children"].as_object().unwrap().is_empty());
    assert!(!d["skills"].as_array().unwrap().is_empty());
    // 2026 tokens only: the 2025 session's 7B never counts.
    assert_eq!(format!("{:.1}", y.tokens.total as f64 / 1e9), "2.0");
    // Only the maker's two links, which load nothing until clicked; no other address.
    let rest = page
        .replace(r#"href="https://compacted.dev""#, "")
        .replace(r#"href="https://makersandsense.com""#, "");
    assert!(
        page.contains(r#"href="https://makersandsense.com""#)
            && !rest.contains("http://")
            && !rest.contains("https://")
    );
    // The private skill name stays in this local file only.
    assert!(y.skills.iter().any(|s| s.name == "my-private-skill"));
    // Records and clubs come from this history alone: a 2-billion-token year and day.
    assert_eq!(
        y.records.biggest_day.as_ref().map(|d| d.1.as_str()),
        Some("2026-02-01")
    );
    assert!(y.tokens.total >= 1_000_000_000 && y.tokens.billion_days == 1);
    assert!(y.github.is_none(), "no GitHub without --github");
    // Net lines from the edit, and the three prompts of the A, B, A switch out of eight.
    assert_eq!((y.lines.added, y.lines.removed, y.lines.files), (2, 1, 1));
    assert_eq!(
        (
            y.parallel.during,
            y.parallel.prompts,
            y.parallel.peak.as_ref().map(|p| p.0)
        ),
        (3, 8, Some(2))
    );
    // Local hours. The March and April sessions each have a commit of mine within 12 hours,
    // authored at +00:00, so they stay at 00:00 (Sunday slot 144, Wednesday slot 48). The four
    // February prompts have none and use the computer's zone, Tokyo here: Sunday 09:00.
    let slots = &y.hour_of_week;
    // Windows ignores TZ, so there the February prompts use the machine's own zone.
    let february = if cfg!(windows) {
        use chrono::{Datelike, Offset, TimeZone, Timelike};
        let utc = chrono::DateTime::parse_from_rfc3339("2026-02-01T00:00:00Z")
            .unwrap()
            .naive_utc();
        let local = utc
            + chrono::Duration::seconds(
                chrono::Local
                    .offset_from_utc_datetime(&utc)
                    .fix()
                    .local_minus_utc()
                    .into(),
            );
        local.weekday().num_days_from_monday() as usize * 24 + local.hour() as usize
    } else {
        153
    };
    assert_eq!(
        (slots.len(), slots[144], slots[48]),
        (168, 2 + 4 * usize::from(february == 144) as u64, 2)
    );
    assert_eq!(slots[february], if february == 144 { 6 } else { 4 });
    assert_eq!(y.placed_by_commit, 0.5);
    // Day grid: 365 days, three of them active (February 1, March 1, April 1).
    assert_eq!((y.tokens.by_day.len(), y.prompt_days), (365, 3));
    // No account named, so the page is unverified; Pi history starts in 2025, before the year.
    assert!(
        config["frame"]["trust"]
            .as_str()
            .unwrap()
            .starts_with("Trust mark: unverified.")
            && y.login.is_none()
    );
    assert_eq!(y.coverage, [("Pi".to_owned(), "2025-06-01".to_owned())]);
    assert!(!y.claude_pruned);
    // Receipts: one match by repository and time, one by a saved commit ID, two self-reported.
    assert_eq!(
        (
            y.receipts.commit,
            y.receipts.by_saved_id,
            y.receipts.github_day,
            y.receipts.self_reported
        ),
        (Some(2), 1, None, 2)
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(home.0.join("w.html"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    let again = run(&["w.html", "--year", "2026"]);
    assert!(
        !again.status.success()
            && String::from_utf8_lossy(&again.stderr).contains("already exists")
    );
    assert_eq!(fs::read_to_string(home.0.join("w.html")).unwrap(), page);
    let empty = run(&["none.html", "--year", "2024"]);
    assert!(!empty.status.success() && !home.0.join("none.html").exists());
}

/// A stub site that answers one request with `status` and `reply`, returning its head and body.
fn stub_site(
    status: &'static str,
    reply: &'static str,
) -> (String, std::thread::JoinHandle<(String, Vec<u8>)>) {
    let site = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = site.local_addr().unwrap();
    let got = std::thread::spawn(move || {
        use std::io::{BufRead, BufReader, Read, Write};
        let (mut conn, _) = site.accept().unwrap();
        let mut reader = BufReader::new(conn.try_clone().unwrap());
        let (mut line, mut len, mut head) = (String::new(), 0, String::new());
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            head += &line;
            if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap();
            }
            if line == "\r\n" {
                break;
            }
        }
        let mut body = vec![0; len];
        reader.read_exact(&mut body).unwrap();
        write!(
            conn,
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
            reply.len()
        )
        .unwrap();
        (head, body)
    });
    (format!("http://{addr}"), got)
}

#[test]
fn compacted_registers_sessions_only_on_request_and_never_with_a_draft() {
    let home = Home::new();
    let msg =
        |t: &str| json!({"type":"message","timestamp":t,"message":{"role":"user","content":"a"}});
    let used = |t: &str| json!({"type":"message","timestamp":t,"message":{"role":"assistant","provider":"p","model":"m","usage":{"input":5000,"cacheRead":0,"cacheWrite":0,"output":1},"content":[{"type":"toolCall","name":"read","arguments":{"path":"/x/skills/my-private-skill/SKILL.md"}}]}});
    let dir = home.0.join(".pi/agent/sessions/p");
    fs::create_dir_all(&dir).unwrap();
    let sessions = [
        (
            "sess-old-0001",
            "2025-06-01T00:00:00Z",
            "2025-06-01T00:01:00Z",
        ),
        (
            "sess-alpha-1234",
            "2026-02-01T00:00:00Z",
            "2026-02-01T00:01:00Z",
        ),
        (
            "sess-beta-5678",
            "2026-02-01T05:00:00Z",
            "2026-02-01T05:01:00Z",
        ),
    ];
    for (id, a, b) in sessions {
        let rows = [
            json!({"type":"session","id":id,"cwd":"/work/secret-project"}),
            msg(a),
            msg(b),
            used(b),
        ];
        fs::write(
            dir.join(format!("{id}.jsonl")),
            rows.iter().map(|v| format!("{v}\n")).collect::<String>(),
        )
        .unwrap();
    }
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_compacted"))
            .current_dir(&home.0)
            .args(args)
            .env("HOME", &home.0)
            .env("USERPROFILE", &home.0)
            .env_remove("PI_CODING_AGENT_DIR")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .env_remove("XDG_DATA_HOME")
            .env_remove("COMPACTED_SITE")
            .output()
            .unwrap()
    };
    let page = |name: &str| {
        let out = run(&[name, "--year", "2026", "--no-git"]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        fs::read_to_string(home.0.join(name)).unwrap()
    };
    let (a, b) = (page("a.html"), page("b.html"));
    // The record is deterministic, consistent, and has one fingerprint per session of the year,
    // each over the session's harness, ID and first timestamp.
    let block = compacted::stats::embedded(&a).unwrap();
    assert_eq!(block, compacted::stats::embedded(&b).unwrap());
    let stats: compacted::stats::Stats = serde_json::from_str(block).unwrap();
    assert_eq!(stats.check(), Ok(()));
    assert_eq!(stats.flags(), Vec::<&str>::new());
    assert_eq!((stats.year, stats.sessions), (2026, 2));
    let mut expected: Vec<String> = sessions[1..]
        .iter()
        .map(|(id, first, _)| compacted::stats::fingerprint("pi", id, first))
        .collect();
    expected.sort();
    assert_eq!(stats.fingerprints, expected);
    assert_eq!(stats.history.prompts, 6, "user turns across all history");
    // The published year never carries the record.
    let year = compacted::embedded(&a).unwrap();
    assert!(!year.contains("compacted-stats") && !year.contains("fingerprints"));

    // A publish draft carries no record either.
    let (site, got) = stub_site(
        "201 Created",
        r#"{"claim_url":"http://site.test/claim/abc"}"#,
    );
    let out = run(&["publish", "a.html", "--yes", "--no-open", "--site", &site]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (head, body) = got.join().unwrap();
    let body = String::from_utf8(body).unwrap();
    assert!(head.starts_with("POST /api/drafts "));
    assert!(!body.contains("compacted-stats") && !body.contains("fingerprints"));

    // --yolo asks nothing: it writes the page, sends it (without the record) and prints a link
    // that tells the claim page to publish. An empty PATH keeps it from opening a browser.
    let (site, got) = stub_site(
        "201 Created",
        r#"{"claim_url":"http://site.test/claim#abc"}"#,
    );
    let out = Command::new(env!("CARGO_BIN_EXE_compacted"))
        .current_dir(&home.0)
        .args(["y.html", "--year", "2026", "--no-git", "--yolo"])
        .env("HOME", &home.0)
        .env("USERPROFILE", &home.0)
        .env("PATH", "")
        .env("COMPACTED_SITE", &site)
        .env_remove("PI_CODING_AGENT_DIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("XDG_DATA_HOME")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(home.0.join("y.html").is_file());
    assert!(
        said.contains("http://site.test/claim#abc&publish"),
        "{said}"
    );
    let (head, body) = got.join().unwrap();
    let body = String::from_utf8(body).unwrap();
    assert!(head.starts_with("POST /api/drafts "));
    assert!(body.contains(r#""year":"2026""#) || body.contains(r#""year":2026"#));
    assert!(!body.contains("compacted-stats") && !body.contains("fingerprints"));

    // Without a terminal, register needs --yes and sends nothing otherwise.
    let quiet = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    quiet.set_nonblocking(true).unwrap();
    let quiet_site = format!("http://{}", quiet.local_addr().unwrap());
    let refused = run(&["register", "a.html", "--site", &quiet_site]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--yes"));
    assert_eq!(
        quiet.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );

    // With --yes it shows what it sends, then posts the record alone.
    let (site, got) = stub_site(
        "201 Created",
        r#"{"confirm_url":"http://site.test/confirm/xyz"}"#,
    );
    let out = run(&["register", "a.html", "--yes", "--site", &site]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("2 sessions, 4 prompts, 10,002 tokens, 1 active day\n")
            && stdout.contains("2 session fingerprints")
            && stdout.contains("Not sent: skill, project, file or model names")
            && stdout.contains("It does not prove you did the work.")
            && stdout.contains("Sign in with GitHub to confirm: http://site.test/confirm/xyz"),
        "{stdout}"
    );
    let (head, body) = got.join().unwrap();
    let lower = head.to_lowercase();
    assert!(head.starts_with("POST /api/registrations "), "{head}");
    assert!(
        lower.contains("content-type: application/json")
            && lower.contains("user-agent: compacted/"),
        "{head}"
    );
    let sent: compacted::stats::Stats = serde_json::from_slice(&body).unwrap();
    assert_eq!(sent, stats);
    let body = String::from_utf8(body).unwrap();
    for secret in [
        "my-private-skill",
        "sess-alpha",
        "sess-beta",
        "sess-old",
        "secret-project",
        "/work",
        "2026-02-01T",
    ] {
        assert!(!body.contains(secret), "{secret} in {body}");
    }

    // A refusal shows its status, not the site's page.
    let (site, got) = stub_site(
        "422 Unprocessable Entity",
        "<html><body>Too many sessions</body></html>",
    );
    let out = run(&["register", "a.html", "--yes", "--site", &site]);
    got.join().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        stderr.contains("compacted.dev refused the registration: 422")
            && !stderr.contains("<html>"),
        "{stderr}"
    );

    // A page without a record says how to get one.
    fs::write(home.0.join("old.html"), "<html><body></body></html>").unwrap();
    let out = run(&["register", "old.html", "--yes"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("This page has no registration data."));
}

/// One HTTP/1.1 request to the local editor; returns the status, the head and the body.
#[cfg(unix)]
fn ask_editor(
    host: &str,
    method: &str,
    path: &str,
    ours: bool,
    body: &str,
) -> (u16, String, String) {
    use std::io::{Read, Write};
    let mut conn = std::net::TcpStream::connect(host).unwrap();
    write!(
        conn,
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{}Connection: close\r\n\r\n{body}",
        body.len(),
        if ours { "X-Compacted: 1\r\n" } else { "" }
    )
    .unwrap();
    let mut reply = String::new();
    conn.read_to_string(&mut reply).unwrap();
    let (head, body) = reply.split_once("\r\n\r\n").unwrap();
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, head.to_owned(), body.to_owned())
}

/// The editor runs only with a terminal, so it runs here under `script`, which gives it one.
#[cfg(unix)]
#[test]
fn compacted_editor_previews_the_cart_and_sends_only_what_is_kept() {
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Stdio};
    struct Kill(Child);
    impl Drop for Kill {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let home = Home::new();
    let msg =
        |t: &str| json!({"type":"message","timestamp":t,"message":{"role":"user","content":"a"}});
    let used = |t: &str| json!({"type":"message","timestamp":t,"message":{"role":"assistant","provider":"p","model":"m","usage":{"input":5000,"cacheRead":0,"cacheWrite":0,"output":1},"content":[{"type":"toolCall","name":"read","arguments":{"path":"/x/skills/my-private-skill/SKILL.md"}}]}});
    let dir = home.0.join(".pi/agent/sessions/p");
    fs::create_dir_all(&dir).unwrap();
    let rows = [
        json!({"type":"session","id":"s","cwd":"/w"}),
        msg("2026-02-01T00:00:00Z"),
        msg("2026-02-01T00:01:00Z"),
        used("2026-02-01T00:02:00Z"),
    ];
    fs::write(
        dir.join("s.jsonl"),
        rows.iter().map(|v| format!("{v}\n")).collect::<String>(),
    )
    .unwrap();
    let env = |c: &mut Command| {
        c.current_dir(&home.0)
            .env("HOME", &home.0)
            .env("USERPROFILE", &home.0)
            .env_remove("PI_CODING_AGENT_DIR")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .env_remove("XDG_DATA_HOME")
            .env_remove("COMPACTED_SITE");
    };
    let mut make = Command::new(env!("CARGO_BIN_EXE_compacted"));
    env(&mut make);
    let out = make
        .args(["e.html", "--year", "2026", "--no-git"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (site, got) = stub_site(
        "201 Created",
        r#"{"claim_url":"http://site.test/claim/abc"}"#,
    );
    // Edits saved by an older version of compacted named sections by title.
    fs::write(
        home.0.join("e.edits.json"),
        r#"{"intro":"","hidden":["The models doing the lifting","Day by day","No such section"],"notes":{},"card":null}"#,
    )
    .unwrap();
    let bin = env!("CARGO_BIN_EXE_compacted");
    let args = ["publish", "e.html", "--no-open", "--site", &site];
    let mut script = Command::new("script");
    if cfg!(target_os = "macos") {
        script.args(["-q", "/dev/null", bin]).args(args);
    } else {
        let line = std::iter::once(bin)
            .chain(args)
            .map(|a| format!("'{a}'"))
            .collect::<Vec<_>>()
            .join(" ");
        script.args(["-qec", &line, "/dev/null"]);
    }
    env(&mut script);
    let mut child = Kill(
        script
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut lines = BufReader::new(child.0.stdout.take().unwrap()).lines();
    let url = lines
        .by_ref()
        .map(Result::unwrap)
        .find_map(|l| l.trim().strip_prefix("Editor: ").map(str::to_owned))
        .expect("the editor link");
    let rest = url.strip_prefix("http://").unwrap();
    let (host, root) = rest.split_at(rest.find('/').unwrap());
    let root = root.trim_end_matches('/');
    let get = |path: &str| ask_editor(host, "GET", &format!("{root}{path}"), false, "");

    // The page lists every part to leave out, and has no notes or link-preview picker.
    let (status, _, page) = get("/");
    assert_eq!(status, 200);
    let data = json_block(&page, "editor-data");
    let names: Vec<&str> = data["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, compacted::prune::PARTS);
    assert_eq!(data["parts"][3]["about"], "lines written, by file type");
    // A title that stood for a part became that part; one without data of its own stays, for
    // compacted.dev to leave out; an unknown key is dropped.
    assert_eq!(data["edits"]["hidden"], json!(["Day by day", "models"]));
    assert!(page.contains(r#"class="parts""#) && page.contains("Leave out"));
    assert_eq!(
        page.matches("<textarea").count(),
        1,
        "the introduction only"
    );
    assert!(!page.contains("Link preview") && !page.contains("card.js"));

    // The preview is the cart player on the year as it would be sent.
    let (status, head, preview) = get("/preview");
    assert_eq!(status, 200);
    assert!(preview.contains(r#"id="player-config""#) && preview.contains("my-private-skill"));
    assert!(head.contains(
        "Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline' blob:; style-src 'unsafe-inline'; img-src data: blob:; frame-src 'none'; connect-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors 'self'\r\n"
    ));

    // Writes need the editor's own header and Host.
    // An older title still keeps its part out of what is sent.
    let edits = r#"{"intro":"Hello from me","hidden":["Your skill set","Personal records","No such section"],"notes":{"Day by day":"n"}}"#;
    let path = format!("{root}/edits");
    assert_eq!(ask_editor(host, "PUT", &path, false, edits).0, 403);
    assert_eq!(get("/nowhere").0, 404);
    assert_eq!(ask_editor(host, "PUT", &path, true, edits).0, 204);

    let (_, _, preview) = get("/preview");
    assert!(preview.contains(r#"id="player-config""#) && !preview.contains("my-private-skill"));
    let (_, _, summary) = ask_editor(host, "POST", &format!("{root}/summary"), true, "");
    assert!(!summary.contains("skill names"));

    let (status, _, sent) = ask_editor(host, "POST", &format!("{root}/send"), true, "");
    assert_eq!(status, 200);
    assert_eq!(
        serde_json::from_str::<Value>(&sent).unwrap()["url"],
        "http://site.test/claim/abc"
    );
    let (head, body) = got.join().unwrap();
    assert!(head.starts_with("POST /api/drafts "));
    let draft: Value = serde_json::from_slice(&body).unwrap();
    assert!(
        draft["year"]["derived"]["skills"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(!String::from_utf8_lossy(&body).contains("my-private-skill"));
    assert_eq!(draft["edits"]["intro"], "Hello from me");
    assert_eq!(
        draft["edits"]["hidden"],
        json!(["Personal records", "skills"])
    );
    // Older notes are not part of Edits any more, so they never travel.
    assert!(draft["edits"].get("notes").is_none() && draft["edits"].get("card").is_none());
    assert!(lines.any(|l| l.unwrap().contains("Sent as a private draft")));
    assert!(child.0.wait().unwrap().success());
}

/// A selection file names the stores to read; a Pi fork's parent counts once under any alias.
#[cfg(unix)]
#[test]
fn compacted_reads_an_explicit_selection_and_keeps_pi_parent_aliases() {
    use std::os::unix::fs::symlink;

    let home = Home::new();
    fs::write(
        home.0.join("actual-parent.jsonl"),
        include_bytes!("../../measures/tests/fixtures/fork-parent.jsonl"),
    )
    .unwrap();
    symlink("actual-parent.jsonl", home.0.join("fork-parent.jsonl")).unwrap();
    fs::write(
        home.0.join("fork.jsonl"),
        include_bytes!("../../measures/tests/fixtures/fork-kept.jsonl"),
    )
    .unwrap();
    fs::create_dir(home.0.join("nested")).unwrap();
    symlink(".", home.0.join("via-directory")).unwrap();
    for (i, alias) in [
        "fork-parent.jsonl",
        "nested/../fork-parent.jsonl",
        "via-directory/fork-parent.jsonl",
    ]
    .into_iter()
    .enumerate()
    {
        fs::write(
            home.0.join("selection.json"),
            serde_json::to_vec(&json!({"sources":[
                {"harness":"pi","path":"fork.jsonl"},
                {"harness":"pi","path":alias},
                {"harness":"pi","path":"actual-parent.jsonl"}
            ]}))
            .unwrap(),
        )
        .unwrap();
        let page = format!("page-{i}.html");
        let out = Command::new(env!("CARGO_BIN_EXE_compacted"))
            .current_dir(&home.0)
            .args(["selection.json", &page, "--year", "2026", "--no-git"])
            .env("HOME", &home.0)
            .env("USERPROFILE", &home.0)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{alias}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let y = cart_year(&fs::read_to_string(home.0.join(page)).unwrap());
        // The prompt and reply the fork copied from its parent count once, which leaves one
        // session with two prompts; the other has one and is left out.
        assert_eq!(
            (y.sessions, y.prompts, y.tokens.total),
            (1, 2, 15),
            "{alias}"
        );
    }
}
