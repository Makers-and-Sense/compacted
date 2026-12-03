//! Discovery of every supported history under a private home. Discovery reads the home
//! directory from the environment, so this binary holds one test that sets it for each case.
mod common;

use common::facts;
use measures::{Corpus, Selection, Store};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::PathBuf};

/// A private home, deleted when the test ends.
struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Home {
    /// A new empty home, made the one discovery reads.
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("compacted-discovery-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        // SAFETY: this binary's only test runs these cases one after another; no other thread
        // reads the environment meanwhile.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("USERPROFILE", &dir);
            for name in [
                "PI_CODING_AGENT_DIR",
                "CLAUDE_CONFIG_DIR",
                "CODEX_HOME",
                "XDG_DATA_HOME",
                "XDG_CONFIG_HOME",
                "APPDATA",
            ] {
                std::env::remove_var(name);
            }
        }
        Self(dir)
    }
}

fn discover(skip: &[&str], projects: &[&str]) -> Corpus {
    let skip: BTreeSet<String> = skip.iter().map(|s| s.to_string()).collect();
    let selection = Selection {
        excluded_projects: projects.iter().map(|s| s.to_string()).collect(),
        ..Selection::default()
    };
    Corpus::discover_with(&skip, &selection, &mut |_| {}).unwrap()
}

#[test]
fn discovery() {
    every_tool_reconciles_backups_and_applies_opt_outs();
    claude_app_code_and_cowork_sessions_count();
    real_cli_input_survives_template_filtering_but_counts_once();
    prompt_words_rank_only_selected_and_corroborated_typed_prose();
}

fn every_tool_reconciles_backups_and_applies_opt_outs() {
    let home = Home::new("every");
    let home = &home.0;
    let write = |p: &str, rows: &[Value]| {
        let path = home.join(p);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            path,
            rows.iter().map(|v| format!("{v}\n")).collect::<String>(),
        )
        .unwrap();
    };
    let t = "2026-01-05T09:00:00Z";
    let pi = json!({"type":"session","id":"pi1","cwd":"/work/private/pkg"});
    let msg = |id: &str| json!({"type":"message","id":id,"timestamp":t,"message":{"role":"user","content":id}});
    write(
        ".pi/agent/sessions/p/a.jsonl",
        &[pi.clone(), msg("1"), msg("2")],
    );
    write(
        ".agent-session-backups/raw/device/pi/sessions/p/a.jsonl",
        &[pi, msg("1"), msg("3")],
    );
    write(
        ".pi/agent/sessions/p/subsessions/ignore.jsonl",
        &[
            json!({"type":"session","id":"child"}),
            msg("skip"),
            msg("again"),
        ],
    );
    write(
        ".pi/agent/sessions/p/arbitrary/child.jsonl",
        &[json!({"type":"session","id":"nested"}), msg("a"), msg("b")],
    );
    // Native child links: Pi run directories named after the parent file, Claude subagent
    // stores under the parent session directory, Codex parent thread IDs.
    write(
        ".pi/agent/sessions/p/2026-01-05_pi1/r/run-1/c1.jsonl",
        &[json!({"type":"session","id":"c1"}), msg("x")],
    );
    write(
        ".pi/agent/sessions/p/2026-01-05_pi1/r/run-2/c2.jsonl",
        &[json!({"type":"session","id":"c2"}), msg("x")],
    );
    write(
        ".agent-session-backups/raw/device/pi/sessions/p/2026-01-05_pi1/r/run-2/c2.jsonl",
        &[json!({"type":"session","id":"c2"}), msg("x")],
    );
    write(
        ".claude/projects/p/cc/subagents/agent-a1.jsonl",
        &[json!("child")],
    );
    write(
        ".codex/sessions/2026/01/05/child.jsonl",
        &[
            json!({"type":"session_meta","payload":{"id":"cx-child","source":"cli","parent_thread_id":"cx","cwd":"/work/x"}}),
            json!({"type":"event_msg","timestamp":t,"payload":{"type":"user_message","message":"child task"}}),
            json!({"type":"event_msg","timestamp":t,"payload":{"type":"user_message","message":"child again"}}),
        ],
    );
    write(
        ".pi/agent/sessions/p/one.jsonl",
        &[json!({"type":"session","id":"singleton"}), msg("only")],
    );
    write(
        ".claude/projects/p/arbitrary/ledger-child.jsonl",
        &[json!("not a transcript row")],
    );
    write(
        ".agent-session-backups/raw/device/claude/history/history.jsonl",
        &[
            json!({"sessionId":"cc","project":"/work/public","timestamp":1767603600000_i64,"display":"hi"}),
        ],
    );
    write(
        ".claude/history.jsonl",
        &[
            json!({"sessionId":"cc","project":"/work/public","timestamp":1767603600000_i64,"display":"hi"}),
            json!({"sessionId":"cc","project":"/work/public","timestamp":1767603600001_i64,"display":"again"}),
            json!({"sessionId":"one-and-status","project":"/work/public","timestamp":1767603600000_i64,"display":"one prompt"}),
            json!({"sessionId":"one-and-status","project":"/work/public","timestamp":1767603600001_i64,"display":"/status"}),
            json!({"sessionId":"ledger-child","project":"/work/public","timestamp":1767603600000_i64,"display":"skip"}),
            json!({"sessionId":"ledger-child","project":"/work/public","timestamp":1767603600001_i64,"display":"again"}),
        ],
    );
    write(
        ".codex/archived_sessions/r.jsonl",
        &[
            json!({"type":"session_meta","payload":{"id":"cx","source":"cli","cwd":"/work/private-other"}}),
            json!({"type":"event_msg","timestamp":t,"payload":{"type":"user_message","message":"hi"}}),
            json!({"type":"event_msg","timestamp":t,"payload":{"type":"user_message","message":"again"}}),
        ],
    );
    let tables = ".agent-session-backups/raw/device/opencode/database-extract/tables";
    write(
        &format!("{tables}/session.jsonl"),
        &[json!({"id":"op","directory":"/work/public"})],
    );
    write(
        &format!("{tables}/session_v2.jsonl"),
        &[json!({"id":"op","directory":"/work/public"})],
    );
    write(
        &format!("{tables}/session_message.jsonl"),
        &[
            json!({"id":"m","session_id":"op","seq":1,"type":"user","time_created":1767603600000_i64,"data":"{\"text\":\"hi\"}"}),
            json!({"id":"m2","session_id":"op","seq":2,"type":"user","time_created":1767603600001_i64,"data":"{\"text\":\"again\"}"}),
        ],
    );
    write(
        ".factory/sessions/p/d.jsonl",
        &[
            json!({"type":"session_start","id":"d","cwd":"/work/public"}),
            json!({"type":"message","timestamp":t,"message":{"role":"user","content":[{"type":"text","text":"hi"}]}}),
            json!({"type":"message","timestamp":t,"message":{"role":"user","content":[{"type":"text","text":"again"}]}}),
        ],
    );
    write(
        ".grok/sessions/p/g/summary.json",
        &[json!({"info":{"id":"g","cwd":"/work/public"}})],
    );
    write(
        ".grok/sessions/p/g-child/summary.json",
        &[json!({"info":{"id":"g-child","cwd":"/work/public"},"session_kind":"subagent"})],
    );
    write(
        ".grok/sessions/p/prompt_history.jsonl",
        &[
            json!({"session_id":"g","timestamp":t,"prompt":"hi"}),
            json!({"session_id":"g","timestamp":t,"prompt":"again"}),
            json!({"session_id":"g-child","timestamp":t,"prompt":"one"}),
            json!({"session_id":"g-child","timestamp":t,"prompt":"two"}),
        ],
    );
    write(
        ".gemini/antigravity-cli/brain/ag/.system_generated/logs/transcript_full.jsonl",
        &[
            json!({"type":"USER_INPUT","source":"USER_EXPLICIT","created_at":t,"content":"<USER_REQUEST>hi</USER_REQUEST>"}),
            json!({"type":"USER_INPUT","source":"USER_EXPLICIT","created_at":t,"content":"<USER_REQUEST>again</USER_REQUEST>"}),
        ],
    );
    write(
        ".cursor/projects/p/agent-transcripts/c/c.jsonl",
        &[
            json!({"role":"user","message":{"content":[{"type":"text",
        "text":"<timestamp>Monday, Jan 05, 2026, 09:00 AM (UTC+0)</timestamp><user_query>hi</user_query>"}]}}),
            json!({"role":"user","message":{"content":[{"type":"text","text":"<timestamp>Monday, Jan 05, 2026, 09:01 AM (UTC+0)</timestamp><user_query>again</user_query>"}]}}),
        ],
    );
    // Amp: one thread with two prompts, and the subagent thread it started.
    let ms = 1767603600000_i64;
    write(
        ".local/share/amp/threads/T-a.json",
        &[
            json!({"id":"T-a","created":ms,"env":{"initial":{"trees":[{"uri":"file:///work/public"}]}},"messages":[
            {"role":"user","meta":{"sentAt":ms},"content":[{"type":"text","text":"hi"}]},
            {"role":"assistant","usage":{"model":"m","inputTokens":7,"outputTokens":1,"cacheReadInputTokens":3,"cacheCreationInputTokens":0,"timestamp":t},"content":[{"type":"tool_use","id":"u","name":"Task","input":{"prompt":"go"}}]},
            {"role":"user","meta":{"sentAt":ms + 1},"content":[{"type":"text","text":"again"}]}]}),
        ],
    );
    write(
        ".local/share/amp/threads/T-b.json",
        &[
            json!({"id":"T-b","mainThreadID":"T-a","created":ms,"messages":[
            {"role":"user","meta":{"sentAt":ms},"content":[{"type":"text","text":"go"}]},
            {"role":"user","meta":{"sentAt":ms + 1},"content":[{"type":"text","text":"more"}]}]}),
        ],
    );
    // Gemini CLI: a message that is rewound away, then two that stay.
    fs::create_dir_all(home.join(".gemini/tmp/public/chats")).unwrap();
    fs::write(
        home.join(".gemini/tmp/public/.project_root"),
        "/work/public",
    )
    .unwrap();
    write(
        ".gemini/tmp/public/chats/session-2026-01-05T09-00-abc.jsonl",
        &[
            json!({"sessionId":"gem","projectHash":"h","startTime":t}),
            json!({"id":"m0","type":"user","timestamp":t,"content":"undone"}),
            json!({"$rewindTo":"m0"}),
            json!({"id":"m1","type":"user","timestamp":t,"content":[{"text":"hi"}]}),
            json!({"id":"m2","type":"gemini","timestamp":t,"model":"g","content":"ok","tokens":{"input":900,"cached":800,"output":10,"thoughts":5,"total":915}}),
            json!({"id":"m3","type":"user","timestamp":t,"content":"again"}),
        ],
    );
    // Copilot CLI: sub-agent events are skipped; tokens come from the shutdown record.
    write(
        ".copilot/session-state/cop/events.jsonl",
        &[
            json!({"type":"session.start","timestamp":t,"data":{"sessionId":"cop","context":{"cwd":"/work/public"}}}),
            json!({"type":"user.message","timestamp":t,"data":{"content":"hi"}}),
            json!({"type":"assistant.message","timestamp":t,"data":{"content":"ok","outputTokens":9}}),
            json!({"type":"user.message","timestamp":t,"agentId":"a1","data":{"content":"sub"}}),
            json!({"type":"user.message","timestamp":t,"data":{"content":"again"}}),
            json!({"type":"session.shutdown","timestamp":t,"data":{"modelMetrics":{"m":{"usage":{"inputTokens":70,"outputTokens":11,"cacheReadTokens":30,"cacheWriteTokens":0}}}}}),
        ],
    );
    // Roo Code: a task with two prompts that starts a subtask; the subtask is not a session.
    for base in ["Library/Application Support", ".config"] {
        let task = |id: &str| {
            format!(
                "{base}/Code/User/globalStorage/rooveterinaryinc.roo-cline/tasks/{id}/ui_messages.json"
            )
        };
        write(
            &task("r1"),
            &[json!([
                {"ts":ms,"type":"say","say":"text","text":"hi"},
                {"ts":ms + 1,"type":"say","say":"api_req_started","text":"{\"apiProtocol\":\"openai\",\"tokensIn\":100,\"tokensOut\":5,\"cacheWrites\":0,\"cacheReads\":40}"},
                {"ts":ms + 2,"type":"ask","ask":"tool","text":"{\"tool\":\"appliedDiff\",\"path\":\"a.rs\",\"diff\":\"<<<<<<< SEARCH\\na\\nb\\n=======\\na\\nc\\nd\\n>>>>>>> REPLACE\"}"},
                {"ts":ms + 3,"type":"ask","ask":"tool","text":"{\"tool\":\"newTask\",\"mode\":\"code\",\"content\":\"write the tests\"}"},
                {"ts":ms + 4,"type":"say","say":"user_feedback","text":"again"}
            ])],
        );
        write(
            &task("r2"),
            &[json!([
                {"ts":ms + 3,"type":"say","say":"text","text":"write the tests"},
                {"ts":ms + 5,"type":"say","say":"user_feedback","text":"ok"}
            ])],
        );
    }
    let corpus = discover(&[], &[]);
    let (rows, _) = facts(&corpus);
    assert_eq!(rows.last().unwrap()["sessions"], 12);
    assert_eq!(rows.iter().filter(|r| r["role"] == "user").count(), 25);
    let harnesses: BTreeSet<_> = corpus.sessions().iter().map(|s| s.harness).collect();
    assert_eq!(harnesses.len(), 12);
    // Gemini CLI: cached tokens come out of the prompt count; thoughts count as output.
    assert!(rows.iter().any(|r| r["tokens"]["fresh_input"] == 100
        && r["tokens"]["cache_read"] == 800
        && r["tokens"]["output"] == 15));
    // Copilot CLI: the shutdown totals, and not the reply's own output count as well.
    assert!(
        rows.iter()
            .any(|r| r["tokens"]["fresh_input"] == 70 && r["tokens"]["output"] == 11)
    );
    assert!(!rows.iter().any(|r| r["tokens"]["output"] == 9));
    // Roo Code: cached tokens come out of an OpenAI-style input count; the edit is diffed.
    assert!(
        rows.iter()
            .any(|r| r["tokens"]["fresh_input"] == 60 && r["tokens"]["cache_read"] == 40)
    );
    assert!(
        rows.iter()
            .any(|r| r["artifacts"][0]["line_delta"] == json!({"added":2,"removed":1}))
    );
    assert_eq!(
        rows.iter()
            .filter(|r| r["activity"]
                .as_array()
                .is_some_and(|a| a.contains(&json!("delegation"))))
            .count(),
        2
    );
    assert_eq!(rows[0]["excluded"]["single_prompt"], 2);
    let children = |harness: &str| {
        rows.iter()
            .find(|r| r["row"] == "session" && r["harness"] == harness)
            .unwrap()["child_sessions"]
            .clone()
    };
    assert_eq!(
        (
            children("pi"),
            children("claude-code"),
            children("codex"),
            children("Droid"),
            children("Amp"),
            children("Roo Code")
        ),
        (json!(2), json!(1), json!(1), json!(0), json!(1), json!(0))
    );
    // A transcript below a native partition is never a session, even when selected alone.
    let nested = home.join(".pi/agent/sessions/p/arbitrary/child.jsonl");
    let alone = Corpus::select([Store::Pi(&nested)], &Selection::default()).unwrap();
    assert!(alone.sessions().is_empty());
    assert!(
        Corpus::select([], &Selection::default())
            .unwrap()
            .sessions()
            .is_empty()
    );
    // Opting out of a tool skips even its unreadable files; unknown directories are left out
    // with an excluded project.
    write(
        ".pi/agent/sessions/p/invalid.jsonl",
        &[json!("not a session header")],
    );
    let filtered = discover(&["pi", "grok"], &["/work/private"]);
    // cc, Codex (sibling path), OpenCode, Droid, Amp, Gemini CLI, Copilot CLI; three unknown
    // directories omitted.
    assert_eq!(filtered.sessions().len(), 7);
    assert!(filtered.sessions().iter().any(|s| s.harness == "codex"));
    assert!(!filtered.sessions().iter().any(|s| s.harness == "pi"));
    fs::remove_file(home.join(".pi/agent/sessions/p/invalid.jsonl")).unwrap();
    let projects = discover(&[], &["/work/private"]);
    assert_eq!(projects.sessions().len(), 8);
    assert!(!projects.sessions().iter().any(|s| s.harness == "pi"));
}

/// Claude.app's Code tab writes Claude Code's own store with the entrypoint `claude-desktop`;
/// Cowork keeps one Claude Code store per session in the app's data folder, with the entrypoint
/// `local-agent`. Both are people at work, not scripts. A symlinked Cowork session is not
/// followed.
fn claude_app_code_and_cowork_sessions_count() {
    let home = Home::new("claude-app");
    let home = &home.0;
    let write = |p: &str, rows: &[Value]| {
        let path = home.join(p);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            path,
            rows.iter().map(|v| format!("{v}\n")).collect::<String>(),
        )
        .unwrap();
    };
    let user = |id: &str, entry: &str, n: u32, text: &str| {
        json!({"type":"user","sessionId":id,"uuid":format!("{id}-{n}"),"timestamp":format!("2026-01-05T09:0{n}:00Z"),
            "entrypoint":entry,"userType":"external","cwd":"/work/public","message":{"role":"user","content":text}})
    };
    write(
        ".claude/projects/p/desk.jsonl",
        &[
            user("desk", "claude-desktop", 1, "plan the release"),
            user("desk", "claude-desktop", 2, "ship it"),
        ],
    );
    // The app's data folder on macOS, Windows and Linux; discovery reads this platform's.
    for base in ["Library/Application Support", "AppData/Roaming", ".config"] {
        write(
            &format!(
                "{base}/Claude/local-agent-mode-sessions/org/user/local_a/.claude/projects/-sessions-x/cw.jsonl"
            ),
            &[
                user("cw", "local-agent", 1, "sort my inbox"),
                user("cw", "local-agent", 2, "and draft replies"),
            ],
        );
    }
    let corpus = discover(&[], &[]);
    let ids: BTreeSet<_> = corpus
        .sessions()
        .iter()
        .map(|s| (s.id.as_str(), s.harness))
        .collect();
    assert_eq!(
        ids,
        BTreeSet::from([("cw", "claude-code"), ("desk", "claude-code")])
    );
    assert!(
        corpus
            .sessions()
            .iter()
            .all(|s| s.turns.iter().filter(|t| t.text.is_some()).count() == 2)
    );
    // Skipping Claude Code skips Cowork too: they are one store format.
    assert!(discover(&["claude"], &[]).sessions().is_empty());
    #[cfg(unix)]
    {
        let outside = home.join("outside/.claude/projects/-sessions-y");
        fs::create_dir_all(&outside).unwrap();
        fs::write(
            outside.join("ln.jsonl"),
            [
                user("ln", "local-agent", 1, "one"),
                user("ln", "local-agent", 2, "two"),
            ]
            .iter()
            .map(|v| format!("{v}\n"))
            .collect::<String>(),
        )
        .unwrap();
        for base in ["Library/Application Support", ".config"] {
            std::os::unix::fs::symlink(
                home.join("outside"),
                home.join(format!(
                    "{base}/Claude/local-agent-mode-sessions/org/user/local_ln"
                )),
            )
            .unwrap();
        }
        assert!(!discover(&[], &[]).sessions().iter().any(|s| s.id == "ln"));
    }
}

fn real_cli_input_survives_template_filtering_but_counts_once() {
    let home = Home::new("cli-input");
    let home = &home.0;
    let dir = home.join(".claude/projects/p");
    fs::create_dir_all(&dir).unwrap();
    let mut history = String::new();
    for i in 0..5 {
        let text = if i == 4 {
            "different"
        } else {
            "this is the same long repeated template opening for every one of these sessions"
        };
        let id = format!("session-{i}");
        let user = json!({"type":"user","timestamp":"2026-01-05T09:00:00Z","sessionId":id,"cwd":"/public","message":{"role":"user","content":text}});
        let earlier = json!({"type":"user","timestamp":"2026-01-04T09:00:00Z","sessionId":id,"cwd":"/public","message":{"role":"user","content":"Start here"}});
        fs::write(
            dir.join(format!("{id}.jsonl")),
            format!("{earlier}\n{user}\n"),
        )
        .unwrap();
        history.push_str(&format!("{}\n",json!({"sessionId":id,"timestamp":1767603600000_i64,"display":text,"project":if i==4{"/private/work"}else{"/public"}})));
    }
    fs::write(home.join(".claude/history.jsonl"), history).unwrap();
    for (want, excluded) in [(5, &[][..]), (4, &["/private"][..])] {
        let corpus = discover(&[], excluded);
        let (rows, _) = facts(&corpus);
        assert_eq!(rows.last().unwrap()["sessions"], want);
        assert_eq!(
            rows.iter().filter(|r| r["role"] == "user").count(),
            2 * want
        );
        let text = rows.iter().map(Value::to_string).collect::<String>();
        assert_eq!(text.matches("cli_input_history").count(), 4);
    }
}

fn prompt_words_rank_only_selected_and_corroborated_typed_prose() {
    let home = Home::new("prose");
    let home = &home.0;
    let dir = home.join(".claude/projects/p");
    fs::create_dir_all(&dir).unwrap();
    let ms = 1767603600000_i64;
    let user = |id: &str, text: &str| json!({"type":"user","sessionId":"s","uuid":id,"timestamp":"2026-01-05T09:00:00Z","cwd":"/work","promptSource":"typed","origin":{"kind":"human"},"message":{"role":"user","content":text}});
    let ledger = |s: &str, text: &str, t: i64| json!({"sessionId":s,"timestamp":t,"display":text,"project":"/work","pastedContents":{}});
    let lines = |rs: &[Value]| rs.iter().map(|v| format!("{v}\n")).collect::<String>();
    let vocabulary = (0..55u8)
        .map(|i| {
            format!(
                "word{}{}",
                char::from(b'a' + i / 26),
                char::from(b'a' + i % 26)
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut unmarked = user("u", "unmarked");
    unmarked.as_object_mut().unwrap().remove("promptSource");
    let mut child = user("c", "sidechain");
    child["isSidechain"] = true.into();
    fs::write(
        dir.join("s.jsonl"),
        lines(&[
            user("a", &vocabulary),
            user("b", "encore encore"),
            user("duplicate-submit", "encore encore"),
            user("p", "pasted"),
            user("l", "timeout"),
            unmarked,
            child,
            user("x", "cargo test"),
            user("m", "multi\nline"),
        ]),
    )
    .unwrap();
    let mut log: Vec<_> = [
        vocabulary.as_str(),
        "encore encore",
        "pasted",
        "unmarked",
        "sidechain",
        "cargo test",
        "multi\nline",
    ]
    .into_iter()
    .map(|s| ledger("s", s, ms))
    .collect();
    log.push(ledger("s", "timeout", ms + 60_001));
    let mut second = user("only", "singleton");
    second["sessionId"] = "two".into();
    let mut no_ledger = user("other", "unmatched");
    no_ledger["sessionId"] = "two".into();
    fs::write(dir.join("two.jsonl"), lines(&[second, no_ledger])).unwrap();
    log.push(ledger("two", "singleton", ms));
    fs::write(home.join(".claude/history.jsonl"), lines(&log)).unwrap();
    let backup = home.join(".agent-session-backups/raw/device/claude/history");
    fs::create_dir_all(&backup).unwrap();
    let mut pasted = ledger("s", "pasted", ms);
    pasted["pastedContents"] = json!({"1":{"type":"text"}});
    fs::write(backup.join("history.jsonl"), lines(&[pasted])).unwrap();
    let rank = |projects: &[&str]| {
        facts(&discover(&[], projects))
            .0
            .into_iter()
            .filter(|r| r["row"] == "prompt_words")
            .collect::<Vec<_>>()
    };
    let periods = rank(&[]);
    let names: Vec<_> = periods.iter().map(|r| r["period"].clone()).collect();
    assert_eq!(names, [json!("all"), json!("2026")]);
    assert_eq!(periods[0]["terms"], periods[1]["terms"]);
    let r = &periods[0];
    assert_eq!(
        (&r["sessions"], &r["messages"], &r["tokens"]),
        (&json!(1), &json!(2), &json!(57))
    );
    let terms = r["terms"].as_array().unwrap();
    assert_eq!(terms.len(), 50);
    assert_eq!(terms[0]["word"], "encore");
    assert_eq!(terms[0]["tfidf_rank"], 1);
    assert_eq!(terms[0]["mentions"], 2);
    // Equal weights break alphabetically; normalization includes all 55 other terms, not just the top 50.
    let tf = 1. + 2_f64.ln();
    assert!((terms[0]["tfidf"].as_f64().unwrap() - tf / (55. + tf * tf).sqrt()).abs() < 1e-12);
    let bm = 2. * 2.2 / 3.2;
    assert!((terms[0]["bm25"].as_f64().unwrap() - bm / (55_f64 + bm * bm).sqrt()).abs() < 1e-12);
    assert_eq!(terms[1]["word"], "wordaa");
    assert_eq!(terms[49]["word"], "wordbw");
    let excluded = rank(&["/work"]);
    assert_eq!(excluded.len(), 1);
    assert_eq!(excluded[0]["terms"], json!([]));
}
