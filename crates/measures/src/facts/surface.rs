//! Literal mentions, not labels for intent, skill, request, outcome, or attribution.
use super::symbols::Symbols;
use regex::{Regex, RegexSet};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::LazyLock};

const TOPICS: &[(&str, &str)] = &[
    (
        "understanding",
        r"explain|investigate|understand|trace|diagnose",
    ),
    ("planning", r"plan|design|architecture|requirements?"),
    (
        "comparison",
        r"compare|comparison|alternative[s]?|experiment[s]?|benchmark[s]?",
    ),
    (
        "verification",
        r"verify|validate|reproduce|reproduction|test[s]?|smoke[- ]test",
    ),
    ("revision", r"instead|revert|undo|reject|revise|retry"),
    ("acceptance", r"accept|approve|ship|publish|merge"),
    ("retirement", r"retire|deprecate|remove|drop"),
    ("reuse", r"reuse|handoff|carry[- ]forward|resume"),
    (
        "evaluation",
        r"eval[s]?|regression|calibrat(?:e|ion)|rubric",
    ),
    (
        "coordination",
        r"delegate|subagent[s]?|worktree[s]?|parallel",
    ),
    (
        "automation",
        r"automation[s]?|schedule[d]?|cron|trigger[s]?",
    ),
    (
        "customization",
        r"skill[s]?|hook[s]?|plugin[s]?|mcp|extension[s]?",
    ),
    (
        "user_interface",
        r"frontend|front[- ]end|accessibility|stylesheet|component[s]?|layout",
    ),
    (
        "service",
        r"backend|back[- ]end|endpoint[s]?|middleware|request handler",
    ),
    (
        "data",
        r"pipeline[s]?|dataset[s]?|dataframe[s]?|ingestion|analytics|etl|warehouse",
    ),
    (
        "library_surface",
        r"sdk|public api|library|backward compatibility",
    ),
];
static TOPIC_RE: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSet::new(TOPICS.iter().map(|(_, s)| format!(r"(?i)\b(?:{s})\b"))).unwrap()
});
static TOOL_REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\btools\.([[:alpha:]_][[:alnum:]_]*)\s*\(").unwrap());
pub(super) fn mentions(text: &str) -> Value {
    TOPIC_RE
        .matches(text)
        .iter()
        .map(|i| Value::from(TOPICS[i].0))
        .collect()
}
pub(super) fn tool_refs(input: &Value, sym: &mut Symbols) -> Value {
    let mut refs = BTreeMap::<usize, u64>::new();
    if let Some(src) = input
        .as_str()
        .or_else(|| input.get("code").and_then(Value::as_str))
    {
        for c in TOOL_REF.captures_iter(src) {
            *refs.entry(sym.id("tool", &c[1])).or_default() += 1;
        }
    }
    refs.into_iter()
        .map(|(id, n)| json!({"tool":id,"mentions":n}))
        .collect()
}
