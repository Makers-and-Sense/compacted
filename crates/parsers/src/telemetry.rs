//! Extra structured facts carried alongside a retained turn. Never store output or reasoning text.
use super::{Turn, Value, blocks, kind};

impl Turn {
    pub(crate) fn numeric(&mut self, key: &'static str, value: &Value) {
        if value.is_number() {
            self.telemetry.insert(key, value.clone());
        }
    }

    pub(crate) fn state(&mut self, key: &'static str, value: Option<&str>) {
        if let Some(raw) = value {
            let known = [
                "off",
                "none",
                "minimal",
                "low",
                "medium",
                "high",
                "xhigh",
                "max",
                "adaptive",
                "auto",
                "default",
                "standard",
                "priority",
                "flex",
                "end_turn",
                "tool_use",
                "max_tokens",
                "stop_sequence",
                "stop",
                "length",
                "toolUse",
                "tool_calls",
                "error",
                "aborted",
                "cancelled",
                "pause_turn",
                "refusal",
                "completed",
                "interrupted",
                "text",
                "keyboard",
                "typed",
                "voice",
                "dictation",
                "mixed",
            ];
            self.telemetry.insert(
                key,
                Value::from(known.into_iter().find(|s| *s == raw).unwrap_or("other")),
            );
        }
    }

    pub(crate) fn block_counts(&mut self, content: &Value) {
        if !content.is_array() {
            return;
        }
        let mut counts = std::collections::BTreeMap::<&str, u64>::new();
        for b in blocks(content) {
            let field = match kind(b) {
                "text" | "input_text" | "output_text" => "text_blocks",
                "thinking" | "reasoning" | "redacted_thinking" => "reasoning_blocks",
                "toolCall" | "tool_use" => "call_blocks",
                "tool_result" => "result_blocks",
                "document" => "document_blocks",
                "image" | "input_image" => "image_blocks",
                "input_audio" | "audio" => "audio_blocks",
                _ => "other_blocks",
            };
            *counts.entry(field).or_default() += 1;
        }
        for (key, n) in counts {
            self.telemetry.insert(key, n.into());
        }
    }

    pub(crate) fn output_size(&mut self, value: &Value) {
        let texts: Vec<&str> = match value.as_str() {
            Some(s) => vec![s],
            None => value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.get("text")?.as_str())
                .collect(),
        };
        if value.is_string() || value.is_array() {
            let n: usize = texts.iter().map(|s| s.len()).sum();
            self.telemetry.insert("output_text_bytes", n.into());
        }
        for text in texts {
            commit_ids(text, &mut self.commits);
        }
    }
}

/// Commit IDs from `git commit` summary lines in tool output, e.g.
/// `[main 1a2b3c4] message`, `[feat/x (root-commit) 1a2b3c4] …`, `[detached HEAD 1a2b3c4] …`.
/// Only the ID is kept; the message and the rest of the output are not.
pub(crate) fn commit_ids(text: &str, out: &mut Vec<String>) {
    for line in text.lines() {
        let Some(inner) = line
            .trim_start()
            .strip_prefix('[')
            .and_then(|l| Some(&l[..l.find(']')?]))
        else {
            continue;
        };
        let mut words = inner.split_ascii_whitespace();
        let (Some(_branch), Some(id)) = (words.next(), words.next_back()) else {
            continue;
        };
        if (7..=40).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && !out.iter().any(|c| c == id)
        {
            out.push(id.to_owned());
        }
    }
}
