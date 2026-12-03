use parsers::Turn;
use serde_json::Value;

#[derive(Default)]
pub(crate) struct Activity {
    pub edited: bool,
    pub tested: bool,
    pub checked: bool,
    pub committed: bool,
    pub pushed: bool,
    pub delegations: u64,
}

pub(crate) fn argument<'a>(turn: &'a Turn, keys: &[&str]) -> Option<&'a str> {
    let value = turn.tool_input.as_ref()?;
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
}

/// A call that hands a task to another agent. Known harness tools match exactly; extension
/// and MCP tools match by name shape (`mcp__x__run_subagent`, `delegate_task`) but never a
/// control call (`delegate_ctl`, `wait_agent`). The task payload is required either way.
pub(crate) fn delegation(turn: &Turn, name: &str) -> bool {
    let base = name.rsplit("__").next().unwrap_or(name);
    let known = matches!(
        base,
        "subagent" | "delegate" | "spawn_agent" | "agent" | "task" | "newtask"
    );
    let shaped = [
        "subagent",
        "delegate",
        "spawn_agent",
        "run_agent",
        "launch_agent",
    ]
    .iter()
    .any(|s| base.contains(s))
        && ![
            "ctl", "wait", "list", "status", "cancel", "result", "close", "steer",
        ]
        .iter()
        .any(|s| base.contains(s));
    (known || shaped)
        && turn.tool_input.as_ref().is_some_and(|args| {
            ["task", "tasks", "prompt", "message", "description"]
            .iter()
            .any(|key| args.get(*key).is_some())
            && args
                .get("action")
                .and_then(Value::as_str)
                .is_none_or(|action| matches!(action, "spawn" | "start"))
            // A plain OS command launched through a delegate tool is not an agent.
            && args.get("backend").and_then(Value::as_str) != Some("process")
        })
}

impl Activity {
    pub(crate) fn observe(&mut self, turn: &Turn) {
        let Some(name) = &turn.tool else {
            return;
        };
        let name = name.to_ascii_lowercase();
        if [
            "edit",
            "write",
            "patch",
            "str_replace",
            "create_file",
            "newfilecreated",
            "applieddiff",
            "insertcontent",
            "searchandreplace",
        ]
        .iter()
        .any(|label| name.contains(label))
            || matches!(name.as_str(), "create" | "replace")
        {
            self.edited = true;
            self.checked = false;
        }
        if delegation(turn, &name) {
            self.delegations += 1;
        }
        shell_programs(turn, &name, |words| self.program(words));
    }

    fn program(&mut self, words: &[&str]) {
        let mut args = words.iter().copied().peekable();
        let Some(program) = args.find(|word| {
            !matches!(
                *word,
                "env" | "command" | "sudo" | "time" | "exec" | "then" | "do"
            ) && !word.split_once('=').is_some_and(|(key, _)| {
                !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
        }) else {
            return;
        };
        let program = program.rsplit(['/', '\\']).next().unwrap_or(program);
        let first = args.next().unwrap_or_default();
        let second = args.next().unwrap_or_default();
        let cmd = if first == "run" || program == "cargo" && first.starts_with('+') {
            second
        } else {
            first
        };
        let test = match program {
            "pytest" | "jest" | "vitest" | "mocha" | "rspec" | "phpunit" | "tox" => true,
            "cargo" => matches!(cmd, "test" | "nextest"),
            "npm" | "pnpm" | "yarn" | "bun" => cmd == "test" || cmd.starts_with("test:"),
            "go" | "swift" | "dotnet" | "mvn" | "deno" | "gradle" | "gradlew" | "playwright" => {
                first == "test"
            }
            "python" | "python3" => first == "-m" && matches!(second, "unittest" | "pytest"),
            "make" => matches!(first, "test" | "check"),
            "node" => first == "--test",
            "cypress" => first == "run",
            "xcodebuild" => first == "test" || second == "test" || args.any(|arg| arg == "test"),
            _ => false,
        };
        let check = test
            || match program {
                "tsc" | "eslint" | "ruff" | "mypy" | "pyright" | "biome" | "golangci-lint"
                | "xcodebuild" => true,
                "cargo" => {
                    matches!(cmd, "check" | "clippy" | "build")
                        || cmd == "fmt" && args.any(|arg| arg == "--check")
                }
                "go" => matches!(first, "build" | "vet"),
                "swift" | "make" | "gradle" | "gradlew" => matches!(first, "build" | "lint"),
                "prettier" => {
                    first == "--check" || second == "--check" || args.any(|arg| arg == "--check")
                }
                "npm" | "pnpm" | "yarn" | "bun" => {
                    matches!(cmd, "build" | "lint" | "typecheck" | "check")
                }
                _ => false,
            };
        self.tested |= test;
        self.checked |= check;
        if program == "git" {
            let mut args = words
                .iter()
                .skip_while(|word| **word != "git" && !word.ends_with("/git"))
                .skip(1);
            while let Some(arg) = args.next() {
                match *arg {
                    "-C" | "-c" | "--git-dir" | "--work-tree" => {
                        args.next();
                    }
                    "commit" => {
                        self.committed = true;
                        break;
                    }
                    "push" => {
                        self.pushed = true;
                        break;
                    }
                    flag if flag.starts_with('-') => (),
                    _ => break,
                }
            }
        }
    }
}

pub(crate) fn shell_programs(turn: &Turn, name: &str, mut visit: impl FnMut(&[&str])) {
    if matches!(
        name,
        "bash"
            | "shell"
            | "exec"
            | "exec_command"
            | "local_shell"
            | "local_shell_call"
            | "run_terminal_cmd"
            | "execute_command"
            | "run_shell_command"
    ) {
        if let Some(raw) =
            argument(turn, &["command", "cmd"]).or_else(|| turn.tool_input.as_ref()?.as_str())
        {
            command(raw, &mut visit);
        } else if let Some(args) = turn
            .tool_input
            .as_ref()
            .and_then(|v| v.get("command"))
            .and_then(Value::as_array)
        {
            let words: Option<Vec<_>> = args.iter().map(Value::as_str).collect();
            if let Some(words) = words {
                visit(&words);
            }
        }
    }
}

fn command(raw: &str, visit: &mut impl FnMut(&[&str])) {
    // Interpret command words, not arbitrary substrings in echoed text,
    // comments or here-doc bodies. This never executes a shell.
    let bytes = raw.as_bytes();
    let mut quote = 0;
    let mut i = 0;
    let mut start = 0;
    let mut heredoc = None;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'\\' && quote != b'\'' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if matches!(c, b'\'' | b'"' | b'`') {
            quote = c;
        } else if c == b'#' && (i == start || bytes[i - 1].is_ascii_whitespace()) {
            segment(&raw[start..i], visit);
            i += raw[i..].find('\n').map_or(bytes.len() - i, |n| n + 1);
            start = i;
            continue;
        } else if c == b'<' && bytes.get(i + 1) == Some(&b'<') && bytes.get(i + 2) != Some(&b'<') {
            let marker = raw[i + 2..].trim_start_matches([' ', '\t', '-']);
            let delimiter = marker
                .trim_start_matches(['\'', '"'])
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
                .next();
            heredoc = delimiter.filter(|d| !d.is_empty());
            i += 1;
        } else if matches!(c, b';' | b'&' | b'|' | b'\n') {
            segment(&raw[start..i], visit);
            if c == b'\n'
                && let Some(delimiter) = heredoc.take()
            {
                let mut end = i + 1;
                for line in raw[end..].split_inclusive('\n') {
                    end += line.len();
                    if line.trim_matches(['\t', '\r', '\n']) == delimiter {
                        break;
                    }
                }
                i = end;
                start = end;
                continue;
            }
            start = i + 1;
        }
        i += 1;
    }
    segment(&raw[start..], visit);
}

fn segment(raw: &str, visit: &mut impl FnMut(&[&str])) {
    if let Some(words) = shlex::split(raw) {
        visit(&words.iter().map(String::as_str).collect::<Vec<_>>());
    }
}
