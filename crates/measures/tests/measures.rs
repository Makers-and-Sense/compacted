mod common;

use common::facts;
use measures::{Corpus, MeasureError, Selection, Store, timestamp};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn corpus(selection: &Selection) -> Corpus {
    Corpus::select(
        [
            Store::Pi(&fixture("pi.jsonl")),
            Store::Codex(&fixture("codex.jsonl")),
        ],
        selection,
    )
    .unwrap()
}

fn session_events(rows: &[Value], session: u64) -> Vec<&Value> {
    rows.iter()
        .filter(|r| r["row"] == "event" && r["session"] == session)
        .collect()
}

fn activity(events: &[&Value], flag: &str) -> usize {
    events
        .iter()
        .filter(|e| {
            e["activity"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v == flag))
        })
        .count()
}

#[test]
fn selected_native_corpus_writes_hand_computed_facts() {
    let select = Selection {
        excluded_projects: ["/fixture/secret-project".to_owned()].into(),
        ..Selection::default()
    };
    let corpus = corpus(&select);
    let ids: Vec<_> = corpus.sessions().iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["beta", "alpha"]);
    assert_eq!(
        corpus.parser_exclusions().templated,
        0,
        "the excluded project must not trigger a template exclusion"
    );
    let (rows, labels) = facts(&corpus);
    let collection = &rows[0];
    assert_eq!(collection["schema"], "compacted.local-facts/1");
    assert_eq!(collection["sessions"], 2);
    assert_eq!(collection["excluded"]["project"], 1);
    assert_eq!(collection["excluded"]["templated"], 0);
    let harness: Vec<_> = rows
        .iter()
        .filter(|r| r["row"] == "session")
        .map(|r| r["harness"].as_str().unwrap())
        .collect();
    assert_eq!(harness, ["codex", "pi"]);

    // Codex: an empty patch is an edit; echoed, commented and here-doc words are not commands.
    let codex = session_events(&rows, 1);
    assert_eq!(codex.iter().filter(|e| e["role"] == "user").count(), 2);
    assert_eq!(activity(&codex, "edit_call"), 1);
    for flag in ["test_command", "check_command", "commit_command"] {
        assert_eq!(activity(&codex, flag), 0, "{flag}");
    }
    let tokens: Vec<_> = codex.iter().filter_map(|e| e.get("tokens")).collect();
    assert_eq!(
        tokens,
        [&serde_json::json!({"fresh_input":6,"cache_read":0,"output":2})]
    );

    // Pi: each tool call counts on its own turn.
    let pi = session_events(&rows, 2);
    assert_eq!(pi.iter().filter(|e| e["role"] == "user").count(), 2);
    for (flag, calls) in [
        ("edit_call", 1),
        ("check_command", 2),
        ("test_command", 1),
        ("commit_command", 1),
        ("push_command", 1),
        ("delegation", 1),
    ] {
        assert_eq!(activity(&pi, flag), calls, "{flag}");
    }
    assert_eq!(pi.iter().filter(|e| e["compaction"] == true).count(), 1);
    assert_eq!(pi.iter().filter(|e| e["interruption"] == true).count(), 1);
    let usage: Vec<_> = pi.iter().filter_map(|e| e.get("tokens")).collect();
    assert_eq!(
        usage,
        [
            &serde_json::json!({"fresh_input":10,"cache_read":4,"cache_write":2,"output":3}),
            &serde_json::json!({"fresh_input":20,"output":5}),
        ]
    );
    // The edit target's format, never its path.
    let edits: Vec<_> = pi
        .iter()
        .flat_map(|e| e["artifacts"].as_array().into_iter().flatten())
        .filter(|a| a["operation"] == "edit")
        .collect();
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0]["format"], "Rust");
    assert!(!String::from_utf8_lossy(&serde_json::to_vec(&rows).unwrap()).contains("sample.rs"));
    // Setup in use, each by how it showed.
    let setup: Vec<_> = pi
        .iter()
        .flat_map(|e| e["setup"].as_array().into_iter().flatten())
        .map(|s| {
            (
                s["kind"].as_str().unwrap(),
                s["basis"].as_str().unwrap(),
                s["item"].as_u64().unwrap(),
            )
        })
        .collect();
    let kinds: Vec<_> = setup.iter().map(|(k, b, _)| (*k, *b)).collect();
    assert_eq!(
        kinds,
        [
            ("skill", "skill_envelope"),
            ("skill", "definition_read"),
            ("skill", "skill_tool"),
            ("agent_role", "delegate_role"),
            ("tool_server", "server_tool"),
        ]
    );
    // Private names get a join key, not a label.
    assert!(setup.iter().all(|(_, _, id)| labels[id].is_null()));
}

#[test]
fn skills_used_names_each_way_a_skill_shows() {
    let corpus = corpus(&Selection {
        excluded_projects: ["/fixture/secret-project".to_owned()].into(),
        ..Selection::default()
    });
    let mut names = Vec::new();
    for turn in corpus.sessions().iter().flat_map(|s| &s.turns) {
        measures::skills_used(turn, |name| names.push(name.to_owned()));
    }
    assert_eq!(names, ["skill-one", "skill-two", "skill-three"]);
}

#[test]
fn date_exclusion_removes_a_cross_month_session_whole() {
    let selection = Selection {
        excluded_projects: ["/fixture/secret-project".to_owned()].into(),
        excluded_dates: std::iter::once(
            timestamp("2026-03-01T00:00:00Z").unwrap()..timestamp("2026-03-02T00:00:00Z").unwrap(),
        )
        .collect(),
    };
    let corpus = corpus(&selection);
    let ids: Vec<_> = corpus.sessions().iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["beta"]);
    let (rows, _) = facts(&corpus);
    assert_eq!(rows[0]["excluded"]["date"], 1);
    assert_eq!(rows[0]["excluded"]["project"], 1);
    assert_eq!(activity(&session_events(&rows, 1), "delegation"), 0);

    let backwards = Selection {
        excluded_dates: std::iter::once(
            timestamp("2026-03-02T00:00:00Z").unwrap()..timestamp("2026-03-01T00:00:00Z").unwrap(),
        )
        .collect(),
        ..Selection::default()
    };
    assert!(matches!(
        Corpus::select([Store::Pi(&fixture("pi.jsonl"))], &backwards),
        Err(MeasureError::InvalidDateRange)
    ));
}

#[test]
fn excluded_pi_parent_cannot_own_entries_in_selected_fork() {
    let parent = fixture("fork-parent.jsonl");
    let fork = fixture("fork-kept.jsonl");
    let selection = Selection {
        excluded_projects: ["/fixture/excluded-parent".to_owned()].into(),
        ..Selection::default()
    };
    let picked = Corpus::select([Store::Pi(&parent), Store::Pi(&fork)], &selection).unwrap();
    let fork_only = Corpus::select([Store::Pi(&fork)], &selection).unwrap();
    assert_eq!(picked.sessions(), fork_only.sessions());
    let (rows, _) = facts(&picked);
    assert_eq!(rows[0]["excluded"]["project"], 1);
    let events = session_events(&rows, 1);
    assert_eq!(events.iter().filter(|e| e["role"] == "user").count(), 2);
    let usage: Vec<_> = events.iter().filter_map(|e| e.get("tokens")).collect();
    assert_eq!(usage, [&serde_json::json!({"fresh_input":12,"output":3})]);

    let date_only = Selection {
        excluded_dates: std::iter::once(
            timestamp("2026-02-06T00:00:00Z").unwrap()..timestamp("2026-02-07T00:00:00Z").unwrap(),
        )
        .collect(),
        ..Selection::default()
    };
    let picked_by_date =
        Corpus::select([Store::Pi(&parent), Store::Pi(&fork)], &date_only).unwrap();
    assert_eq!(picked_by_date.sessions(), fork_only.sessions());
    assert_eq!(facts(&picked_by_date).0[0]["excluded"]["date"], 1);
}

#[test]
fn timestamps_read_rfc3339_and_milliseconds_within_four_digit_years() {
    assert_eq!(
        timestamp("2026-01-31T23:59:00-01:00").unwrap().to_rfc3339(),
        "2026-02-01T00:59:00+00:00"
    );
    assert_eq!(
        timestamp("1767603600000").unwrap().to_rfc3339(),
        "2026-01-05T09:00:00+00:00"
    );
    assert!(timestamp("yesterday").is_err());
    assert!(timestamp("253402300800000").is_err(), "year 10000");
}

#[test]
fn edit_targets_count_by_format_without_naming_files() {
    let dir = std::env::temp_dir().join(format!("compacted-formats-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    let mut pi = std::fs::read_to_string(fixture("pi.jsonl")).unwrap();
    let patch = "*** Begin Patch\n*** Update File: x.RS\n@@\n+*** Add File: ignored.js\n*** Add File: y.rs\n*** Delete File: hidden.private_extension\n*** End Patch";
    let extra = serde_json::json!({"type":"message","timestamp":"2026-03-01T00:12:00Z","message":{"role":"assistant","content":[
        {"type":"toolCall","name":"apply_patch","arguments":{"patchText":patch}},
        {"type":"toolCall","name":"read","arguments":{"path":"not-edited.js"}}
    ]}});
    pi.push_str(&extra.to_string());
    let file = dir.join("pi.jsonl");
    std::fs::write(&file, pi).unwrap();
    let corpus = Corpus::select([Store::Pi(&file)], &Selection::default()).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let (rows, _) = facts(&corpus);
    let mut edits: Vec<_> = rows
        .iter()
        .flat_map(|e| e["artifacts"].as_array().into_iter().flatten())
        .filter(|a| a["operation"] != "read")
        .map(|a| {
            (
                a["operation"].as_str().unwrap(),
                a["format"].as_str().unwrap(),
            )
        })
        .collect();
    edits.sort();
    assert_eq!(
        edits,
        [
            ("add", "Rust"),
            ("delete", "Other file formats"),
            ("edit", "Rust"),
            ("update", "Rust"),
        ]
    );
    let text = rows.iter().map(Value::to_string).collect::<String>();
    for name in [
        "private_extension",
        "sample.rs",
        "not-edited.js",
        "ignored.js",
    ] {
        assert!(!text.contains(name), "{name}");
    }
}
