use parsers::{
    Exclusions, ParseOutput, Role, Session, parse_claude, parse_codex, parse_opencode, parse_pi,
    parse_pi_store,
};
use rusqlite::Connection;
use std::path::Path;

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}
fn human(session: &Session) -> Vec<Option<&str>> {
    session
        .turns
        .iter()
        .filter(|t| t.role == Role::User)
        .map(|t| t.text.as_deref())
        .collect()
}

#[test]
fn pi_nested_message_and_skills_preserve_human_text_and_run_metadata() {
    let parsed = parse_pi(fixture("pi.jsonl")).unwrap();
    let [session] = &parsed.sessions[..] else {
        panic!("expected one Pi session")
    };
    assert_eq!(session.id, "pi-root");
    assert_eq!(session.account_id.as_deref(), Some("pi-fixture"));
    assert_eq!(
        session.working_directory.as_deref(),
        Some("/fixture/project")
    );
    assert_eq!(session.turns[0].skills, ["example"]);
    assert_eq!(human(session), [Some("hi")]);
    assert_eq!(
        parsed.exclusions,
        Exclusions {
            injected: 1,
            ..Exclusions::default()
        }
    );
    assert_eq!(
        session.turns[0].timestamp.as_deref(),
        Some("2026-01-01T00:00:01.000Z")
    );
    let assistant = &session.turns[1];
    assert_eq!(assistant.role, Role::Assistant);
    assert_eq!(assistant.model.as_deref(), Some("example/test-model"));
    assert_eq!(
        (
            assistant.input_tokens,
            assistant.cached_tokens,
            assistant.output_tokens
        ),
        (Some(12), Some(7), Some(3))
    );
    assert!(assistant.interrupted);
    assert_eq!(session.turns[2].tool.as_deref(), Some("shell"));
    assert_eq!(session.turns[3].result.as_deref(), Some("ok"));
    assert!(session.turns[4].compacted);
    assert!(session.turns[4].text.is_none());
    let shell = &session.turns[5];
    assert_eq!(shell.role, Role::UserShell);
    assert_eq!(shell.tool.as_deref(), Some("bash"));
    assert_eq!(
        shell.tool_input.as_ref().and_then(|value| value.as_str()),
        Some("false")
    );
    assert_eq!(shell.exit_code, Some(1));
    assert!(!shell.interrupted);
}

#[test]
fn pi_fork_copies_are_removed_only_when_the_parent_is_selected() {
    let root = fixture("pi.jsonl");
    let fork = fixture("pi-fork.jsonl");
    let child = fixture("subsessions/child.jsonl");
    let parsed = parse_pi_store([&fork, &child, &root, &root]).unwrap();
    assert_eq!(parsed, parse_pi_store([&root, &fork, &child]).unwrap());
    assert_eq!(
        parsed.exclusions,
        Exclusions {
            subagent: 1,
            fork_copy: 2,
            injected: 2,
            ..Exclusions::default()
        }
    );
    let [fork_session, root_session] = &parsed.sessions[..] else {
        panic!("expected root and fork only")
    };
    assert_eq!(
        (fork_session.id.as_str(), root_session.id.as_str()),
        ("pi-fork", "pi-root")
    );
    assert_eq!(human(root_session), [Some("hi")]);
    assert_eq!(human(fork_session), [Some("tell me a joke")]);
    assert_eq!(fork_session.turns.len(), 1);
    assert_eq!(fork_session.account_id, None);
    let isolated = parse_pi(fork).unwrap();
    assert_eq!(isolated.exclusions.fork_copy, 0);
    assert_eq!(
        human(&isolated.sessions[0]),
        [Some("hi"), Some("tell me a joke")]
    );
}

#[test]
fn pi_deduplicates_selected_siblings_without_reading_the_parent() {
    let left = fixture("pi-fork.jsonl");
    let right = fixture("pi-sibling.jsonl");
    let parsed = parse_pi_store([&right, &left]).unwrap();
    assert_eq!(parsed, parse_pi_store([&left, &right]).unwrap());
    assert_eq!(
        parsed.exclusions,
        Exclusions {
            fork_copy: 2,
            injected: 2,
            ..Exclusions::default()
        }
    );
    let [left, right] = &parsed.sessions[..] else {
        panic!("expected both selected forks")
    };
    assert_eq!(human(left), [Some("hi"), Some("tell me a joke")]);
    assert_eq!(human(right), [Some("sibling follow-up")]);
    assert_eq!(
        left.turns
            .iter()
            .chain(&right.turns)
            .filter(|turn| turn.role == Role::Assistant)
            .count(),
        1
    );
}

#[test]
fn assembler_excludes_template_turns_and_keeps_repeated_short_prompts() {
    let pi = parse_pi(fixture("pi.jsonl")).unwrap();
    let codex = parse_codex(fixture("templates.jsonl")).unwrap();
    let template_only = parse_codex(fixture("template-only.jsonl")).unwrap();
    let parsed = ParseOutput::assemble([pi, codex, template_only]);
    assert_eq!(
        parsed.exclusions,
        Exclusions {
            templated: 5,
            single_prompt: 1,
            injected: 1,
            ..Exclusions::default()
        }
    );
    let [codex] = &parsed.sessions[..] else {
        panic!("only sessions with retained human turns survive")
    };
    assert_eq!(codex.id, "templates");
    assert_eq!(human(codex), [Some("hi"); 4]);
    assert_eq!(
        codex.turns.len(),
        4,
        "template-derived work must not contribute evidence"
    );
}

#[test]
fn claude_excludes_sdk_subagent_and_tool_wrappers_and_counts_usage_once() {
    let parsed = parse_claude(fixture("claude.jsonl")).unwrap();
    let [session] = &parsed.sessions[..] else {
        panic!("expected one human-led Claude session")
    };
    assert_eq!(session.id, "human");
    assert_eq!(session.account_id.as_deref(), Some("cc-fixture"));
    assert_eq!(
        session.working_directory.as_deref(),
        Some("/fixture/claude-project")
    );
    assert_eq!(human(session), [Some("hi")]);
    assert_eq!(
        parsed.exclusions,
        Exclusions {
            subagent: 1,
            scripted: 1,
            injected: 2,
            non_human: 2,
            ..Exclusions::default()
        }
    );
    let assistant: Vec<_> = session
        .turns
        .iter()
        .filter(|t| t.role == Role::Assistant)
        .collect();
    let [a] = &assistant[..] else {
        panic!("expected one logical assistant response")
    };
    assert_eq!(a.text.as_deref(), Some("First fragment"));
    assert_eq!(a.model.as_deref(), Some("example-model"));
    assert_eq!(
        (a.input_tokens, a.cached_tokens, a.output_tokens),
        (Some(5), Some(3), Some(8))
    );
    assert_eq!(
        session
            .turns
            .iter()
            .filter(|t| t.tool.as_deref() == Some("Bash"))
            .count(),
        1
    );
    assert!(
        session
            .turns
            .iter()
            .any(|t| t.result.as_deref() == Some("error"))
    );
    assert!(session.turns.iter().any(|t| t.compacted));
    assert!(session.turns.iter().any(|t| t.interrupted));
}

#[test]
fn codex_scopes_provenance_and_takes_one_user_representation_without_merging_repeats() {
    let parsed = parse_codex(fixture("codex.jsonl")).unwrap();
    assert_eq!(
        parsed.exclusions,
        Exclusions {
            subagent: 1,
            scripted: 2,
            injected: 3,
            ..Exclusions::default()
        }
    );
    let [session, fallback, attachment] = &parsed.sessions[..] else {
        panic!("expected three human-led Codex sessions")
    };
    assert_eq!(attachment.id, "attachment");
    assert_eq!(human(attachment), [None]);
    assert!(attachment.turns[0].has_attachment);
    assert_eq!(
        (session.id.as_str(), fallback.id.as_str()),
        ("cx", "fallback")
    );
    assert_eq!(session.account_id.as_deref(), Some("cx-fixture"));
    assert_eq!(
        session.working_directory.as_deref(),
        Some("/fixture/codex-project")
    );
    assert_eq!(fallback.account_id, None);
    assert_eq!(human(session), [Some("hi"), Some("hi")]);
    assert_eq!(human(fallback), [Some("tell me a joke")]);
    let [usage] = &session
        .turns
        .iter()
        .filter(|t| t.output_tokens.is_some())
        .collect::<Vec<_>>()[..]
    else {
        panic!("expected one usage record")
    };
    assert_eq!(
        (usage.input_tokens, usage.cached_tokens, usage.output_tokens),
        (Some(7), Some(13), Some(6))
    );
    assert_eq!(usage.model.as_deref(), Some("fixture-model"));
    assert!(
        session
            .turns
            .iter()
            .any(|t| t.tool.as_deref() == Some("exec_command"))
    );
    assert!(
        session
            .turns
            .iter()
            .any(|t| t.result.as_deref() == Some("ok"))
    );
    assert!(session.turns.iter().any(|t| t.interrupted));
}

#[test]
fn codex_does_not_count_context_only_rollouts_as_human() {
    let parsed = parse_codex(fixture("codex-context.jsonl")).unwrap();
    assert_eq!(
        parsed.exclusions,
        Exclusions {
            injected: 4,
            ..Exclusions::default()
        }
    );
    let [mixed, typed] = &parsed.sessions[..] else {
        panic!("only the mixed and native-user sessions qualify")
    };
    assert_eq!(
        (mixed.id.as_str(), typed.id.as_str()),
        ("mixed", "actual-user")
    );
    assert_eq!(human(mixed), [Some("tell me a joke")]);
    assert_eq!(
        human(typed),
        [Some("<turn_aborted>\nExplain this tag.\n</turn_aborted>")]
    );
}

#[test]
fn opencode_uses_real_sqlite_schema_and_does_not_read_other_sessions() {
    let db = std::env::temp_dir().join(format!("compacted-opencode-{}.db", std::process::id()));
    // Cleanup even when an assertion fails; never touch a real OpenCode database.
    struct Db(std::path::PathBuf);
    impl Drop for Db {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let db = Db(db);
    let c = Connection::open(&db.0).unwrap();
    c.execute_batch(include_str!("fixtures/opencode.sql"))
        .unwrap();
    let bytes = std::fs::read(&db.0).unwrap();
    let parsed = parse_opencode(&db.0, "s").unwrap();
    assert_eq!(std::fs::read(&db.0).unwrap(), bytes);
    let [session] = &parsed.sessions[..] else {
        panic!("expected only the selected session")
    };
    assert_eq!(session.id, "s");
    assert_eq!(session.account_id, None);
    assert_eq!(session.working_directory.as_deref(), Some("/fixture/repo"));
    assert_eq!(
        parsed.exclusions,
        Exclusions {
            injected: 2,
            ..Exclusions::default()
        }
    );
    assert_eq!(human(session), [Some("hello\nworld")]);
    assert_eq!(session.turns[0].model.as_deref(), Some("example/selected"));
    let a = &session.turns[1];
    assert_eq!(a.text.as_deref(), Some("Assistant reply"));
    assert_eq!(a.model.as_deref(), Some("example/used"));
    assert_eq!(
        (a.input_tokens, a.cached_tokens, a.output_tokens),
        (Some(8), Some(7), Some(3))
    );
    assert!(a.interrupted);
    assert_eq!(session.turns[2].tool.as_deref(), Some("bash"));
    assert_eq!(session.turns[2].result.as_deref(), Some("completed"));
    assert!(session.turns[3].compacted);
    assert!(session.turns[4].interrupted);
    assert_eq!(session.turns[4].input_tokens, None);
    assert_eq!(session.turns[4].output_tokens, None);
    assert_eq!(session.turns[4].cached_tokens, None);
    assert_eq!(session.turns[5].input_tokens, Some(0));
    assert_eq!(session.turns[5].output_tokens, Some(1));
    c.execute(
        "UPDATE part SET data='malformed in an unrelated session' WHERE session_id='other'",
        [],
    )
    .unwrap();
    assert_eq!(parsed, parse_opencode(&db.0, "s").unwrap());
    let child = parse_opencode(&db.0, "child").unwrap();
    assert!(child.sessions.is_empty());
    assert_eq!(
        child.exclusions,
        Exclusions {
            subagent: 1,
            ..Exclusions::default()
        }
    );
    assert!(parse_opencode(&db.0, "absent").is_err());
    c.execute(
        "UPDATE part SET data='malformed in selected session' WHERE id='part_z'",
        [],
    )
    .unwrap();
    assert!(parse_opencode(&db.0, "s").is_err());
}
