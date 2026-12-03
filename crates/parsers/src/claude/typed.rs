//! Private corroboration, independent of the CLI-history fallback used for activity counts.
use super::*;

#[derive(Default)]
pub(super) struct TypedInputs(BTreeMap<String, Occurrences>);

#[derive(Default)]
struct Occurrences {
    transcript: Vec<i64>,
    ledger: BTreeMap<i64, bool>, // true only if every copy records an empty paste map
}

impl TypedInputs {
    // Called only for accepted, UUID-deduplicated human rows, before any rendering.
    pub fn transcript(&mut self, row: &Value) {
        if string(row, "uuid").is_none()
            || string(row, "promptSource") != Some("typed")
            || row.pointer("/origin/kind").and_then(Value::as_str) != Some("human")
            || !(row["turnOrigin"].is_null() || row["turnOrigin"] == "human")
            || !row["sourceToolAssistantUUID"].is_null()
            || !row["sourceToolUseID"].is_null()
            || !(row["imagePasteIds"].is_null()
                || row["imagePasteIds"].as_array().is_some_and(Vec::is_empty))
            || row["message"]["role"] != "user"
        {
            return;
        }
        let Some(ms) = string(row, "timestamp")
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
            .map(|t| t.timestamp_millis())
        else {
            return;
        };
        let text = match &row["message"]["content"] {
            Value::String(s) => s,
            Value::Array(a) => match a.as_slice() {
                [one] if kind(one) == "text" => match one["text"].as_str() {
                    Some(s) => s,
                    None => return,
                },
                _ => return,
            },
            _ => return,
        };
        if let Some(found) = self.0.get_mut(text) {
            found.transcript.push(ms);
        } else {
            self.0.insert(
                text.to_owned(),
                Occurrences {
                    transcript: vec![ms],
                    ledger: BTreeMap::new(),
                },
            );
        }
    }

    pub fn ledger(&mut self, text: &str, ms: i64, pastes: &Value) {
        if let Some(occ) = self.0.get_mut(text) {
            let clean = pastes.as_object().is_some_and(|o| o.is_empty());
            *occ.ledger.entry(ms).or_insert(true) &= clean;
        }
    }

    /// Each text with the transcript times (UTC ms) of its corroborated, paste-free submissions.
    pub fn matched(self) -> Vec<(String, Vec<i64>)> {
        self.0
            .into_iter()
            .filter_map(|(text, mut occ)| {
                let mut pairs = Vec::new();
                for (i, &ts) in occ.transcript.iter().enumerate() {
                    for (&ms, _) in occ
                        .ledger
                        .range(ts.saturating_sub(60_000)..=ts.saturating_add(60_000))
                    {
                        pairs.push((ts.abs_diff(ms), i, ms));
                    }
                }
                pairs.sort_unstable();
                let mut used = vec![false; occ.transcript.len()];
                let mut times = Vec::new();
                for (_, i, ms) in pairs {
                    if !used[i]
                        && let Some(clean) = occ.ledger.remove(&ms)
                    {
                        used[i] = true;
                        if clean {
                            times.push(occ.transcript[i]);
                        }
                    }
                }
                times.sort_unstable();
                (!times.is_empty()).then_some((text, times))
            })
            .collect()
    }
}
