use crate::tools::{argument, delegation};
use parsers::{Role, Turn};

/// A kind of agent setup a turn can show in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SetupKind {
    Skill,
    ToolServer,
    CustomAgent,
}

pub(crate) fn observations<'a>(
    turn: &'a Turn,
    mut visit: impl FnMut(SetupKind, &'a str, &'static str),
) {
    for name in &turn.skills {
        visit(SetupKind::Skill, name, "skill_envelope");
    }
    if turn.role != Role::Tool {
        return;
    }
    let Some(name) = turn.tool.as_deref() else {
        return;
    };
    if name.eq_ignore_ascii_case("read")
        && let Some(path) = argument(turn, &["path", "file_path", "filePath"])
    {
        let mut parts = path.rsplit(['/', '\\']);
        if let (Some("SKILL.md"), Some(owner), Some("skills")) =
            (parts.next(), parts.next(), parts.next())
        {
            visit(SetupKind::Skill, owner, "definition_read");
        }
    }
    if name.eq_ignore_ascii_case("skill")
        && let Some(skill) = argument(turn, &["skill", "name", "command"])
    {
        visit(
            SetupKind::Skill,
            skill.trim_start_matches('/'),
            "skill_tool",
        );
    }
    if let Some((server, _)) = name
        .strip_prefix("mcp__")
        .and_then(|name| name.split_once("__"))
    {
        visit(SetupKind::ToolServer, server, "server_tool");
    }
    if delegation(turn, name)
        && let Some(agent) = argument(turn, &["subagent_type", "agent", "role"])
    {
        visit(SetupKind::CustomAgent, agent, "delegate_role");
    }
}
