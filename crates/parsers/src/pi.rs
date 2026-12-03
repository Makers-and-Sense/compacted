use super::*;
use std::{fs, path::PathBuf};

struct Source {
    path: PathBuf,
    id: String,
    account: Option<String>,
    directory: Option<String>,
    parent: Option<PathBuf>,
}

fn header(path: &Path) -> Result<Value, ParseError> {
    let header = records(path)?
        .next()
        .transpose()?
        .ok_or(ParseError::Schema("missing Pi session header"))?;
    if kind(&header) != "session" {
        return Err(ParseError::Schema(
            "first Pi entry must be a session header",
        ));
    }
    Ok(header)
}

fn entry_key(entry: &Value) -> Option<(&str, &str)> {
    Some((string(entry, "id")?, string(entry, "timestamp")?))
}

// Resolve only the selected ancestors. Siblings can still share the same
// boundary path when their parent is not part of the selection.
fn lineage<'a>(
    sources: &'a [Source],
    selected: &HashMap<PathBuf, Option<usize>>,
    mut index: usize,
) -> Result<(&'a Path, usize), ParseError> {
    for depth in 0..sources.len() {
        let source = &sources[index];
        let Some(parent) = source.parent.as_deref() else {
            return Ok((&source.path, depth));
        };
        let Some(next) = selected.get(parent).copied().flatten() else {
            return Ok((parent, depth));
        };
        index = next;
    }
    Err(ParseError::Schema("cyclic Pi parentSession links"))
}

#[derive(Default)]
struct EntryOwners {
    by_key: HashMap<String, usize>,
    key: String,
}

impl EntryOwners {
    fn is_copy(&mut self, index: usize, id: &str, timestamp: &str) -> bool {
        self.key.clear();
        self.key.push_str(id);
        self.key.push('\0');
        self.key.push_str(timestamp);
        if let Some(&owner) = self.by_key.get(self.key.as_str()) {
            return owner != index;
        }
        self.by_key.insert(self.key.clone(), index);
        false
    }
}

/// Parse one explicitly selected JSONL file. Parent links are not opened implicitly.
pub fn parse_pi(path: impl AsRef<Path>) -> Result<ParseOutput, ParseError> {
    parse_pi_store([path])
}

/// Parse selected Pi JSONL files. Within a known fork lineage, a copied entry
/// with the same ID and timestamp is counted once, even without the parent file.
pub fn parse_pi_store(
    paths: impl IntoIterator<Item = impl AsRef<Path>>,
) -> Result<ParseOutput, ParseError> {
    parse_pi_store_with_aliases(
        paths,
        None,
        |_, _| Ok::<_, ParseError>(true),
        &mut |_, _| {},
    )
}

/// Select paths before resolving copies: `keep` gets each explicitly supplied root file and its
/// recorded directory, once. Discovery can associate a recorded parent path with a recovered backup without opening the parent.
pub fn parse_pi_store_with_aliases<E: From<ParseError>>(
    paths: impl IntoIterator<Item = impl AsRef<Path>>,
    aliases: Option<&HashMap<PathBuf, PathBuf>>,
    mut keep: impl FnMut(&Path, Option<&str>) -> Result<bool, E>,
    read: &mut dyn FnMut(usize, usize),
) -> Result<ParseOutput, E> {
    let mut out = ParseOutput::default();
    let mut sources = Vec::new();
    let mut selected = HashMap::new();
    for path in paths {
        let alias = std::path::absolute(path.as_ref()).map_err(ParseError::from)?;
        let path = fs::canonicalize(&alias).map_err(ParseError::from)?;
        let index = if let Some(&index) = selected.get(&path) {
            index
        } else if discovery::nested(&path, "pi") || discovery::nested(&alias, "pi") {
            out.exclusions.subagent += 1;
            None
        } else {
            let root = header(&path)?;
            if flag(&root, "isSubagent") || string(&root, "kind") == Some("subagent") {
                out.exclusions.subagent += 1;
                None
            } else {
                let id = string(&root, "id").ok_or(ParseError::Schema("missing Pi session ID"))?;
                let directory = string(&root, "cwd");
                if keep(&path, directory)? {
                    let index = sources.len();
                    sources.push(Source {
                        path: path.clone(),
                        id: id.to_owned(),
                        account: account(&root).map(str::to_owned),
                        directory: directory.map(str::to_owned),
                        parent: string(&root, "parentSession").map(|p| {
                            let parent = path.with_file_name(p);
                            aliases
                                .and_then(|a| a.get(&parent))
                                .unwrap_or(&parent)
                                .clone()
                        }),
                    });
                    Some(index)
                } else {
                    None
                }
            }
        };
        if alias != path {
            // Parent links are relative to the canonical fork directory. Register the selected
            // alias there without following its final symlink or opening any unselected parent.
            if let (Some(directory), Some(name)) = (alias.parent(), alias.file_name()) {
                let normalized = fs::canonicalize(directory)
                    .map_err(ParseError::from)?
                    .join(name);
                if normalized != alias && normalized != path {
                    selected.insert(normalized, index);
                }
            }
            selected.insert(alias, index);
        }
        selected.insert(path, index);
    }

    let mut ordered = (0..sources.len())
        .map(|i| lineage(&sources, &selected, i).map(|(root, depth)| (root, depth, i)))
        .collect::<Result<Vec<_>, _>>()?;
    // Ancestors own their entries first. If no ancestor is selected, pick a
    // stable representative for shared entries regardless of selection order.
    ordered.sort_unstable_by(|a, b| {
        (a.0, a.1, &sources[a.2].path).cmp(&(b.0, b.1, &sources[b.2].path))
    });
    let mut seen = EntryOwners::default();
    let mut done = 0;
    for family in ordered.chunk_by(|a, b| a.0 == b.0) {
        seen.by_key.clear();
        for &(_, _, index) in family {
            let copies = (family.len() > 1).then_some((&mut seen, index));
            read_source(&sources[index], copies, &mut out, aliases.is_some())?;
            done += 1;
            read(done, sources.len());
        }
    }
    out.sessions.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

// Pi writes the skill closer on its own line, followed by a blank line
// and the user's arguments. The body may quote the delimiter in prose.
fn strip_recorded_skill(text: &mut String) -> Option<String> {
    const CLOSE: &str = "\n</skill>";
    let start = text.trim_start().strip_prefix("<skill name=\"")?;
    let (name, tail) = start.split_once('"')?;
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return None;
    }
    let (_, body) = tail.strip_prefix(" location=\"")?.split_once("\">\n")?;
    let end = body.match_indices(CLOSE).find_map(|(index, _)| {
        let after = &body[index + CLOSE.len()..];
        (after.is_empty() || after.starts_with('\n')).then_some(text.len() - after.len())
    })?;
    let name = name.to_owned();
    text.drain(..end);
    Some(name)
}

fn read_source(
    source: &Source,
    mut copies: Option<(&mut EntryOwners, usize)>,
    out: &mut ParseOutput,
    discover: bool,
) -> Result<(), ParseError> {
    let mut session = Session::new(
        &source.id,
        "pi",
        source.account.as_deref(),
        source.directory.as_deref(),
    );
    let mut active_model = None;
    let mut effort = None;
    for entry in records(&source.path)?.skip(1) {
        let Some(entry) = out.native_row(entry, discover)? else {
            continue;
        };
        let timestamp = string(&entry, "timestamp");
        let entry_type = kind(&entry);
        if matches!(entry_type, "message" | "compaction")
            && let Some((id, time)) = entry_key(&entry)
            && copies
                .as_mut()
                .is_some_and(|(seen, index)| seen.is_copy(*index, id, time))
        {
            out.exclusions.fork_copy += 1;
            continue;
        }
        match entry_type {
            "thinking_level_change" => effort = string(&entry, "thinkingLevel").map(str::to_owned),
            "model_change" => {
                active_model = model(string(&entry, "provider"), string(&entry, "modelId"))
            }
            "compaction" => {
                let mut turn = Turn::new(Role::Event, timestamp);
                turn.compacted = true;
                turn.numeric("tokens_before_compaction", &entry["tokensBefore"]);
                session.turns.push(turn);
            }
            "message" => {
                let msg = entry
                    .get("message")
                    .filter(|msg| msg.is_object())
                    .ok_or(ParseError::Schema("missing Pi message object"))?;
                let content = &msg["content"];
                match string(msg, "role") {
                    Some("user") => {
                        let mut turn = Turn::new(Role::User, timestamp);
                        let mut text = content_text(content, &["text"]);
                        turn.skills
                            .extend(text.as_mut().and_then(strip_recorded_skill));
                        let injected_before = out.exclusions.injected;
                        turn.text = human_text(
                            text,
                            &["skill", "skill-modes"],
                            &["New intercom message above."],
                            &mut out.exclusions,
                        );
                        if !turn.skills.is_empty() && out.exclusions.injected == injected_before {
                            out.exclusions.injected += 1;
                        }
                        turn.block_counts(content);
                        turn.state("input_modality", string(msg, "inputModality"));
                        turn.has_attachment = blocks(content).any(|part| kind(part) == "image");
                        if turn.text.is_some() || turn.has_attachment {
                            session.turns.push(turn);
                        } else if !turn.skills.is_empty() {
                            turn.role = Role::Event;
                            session.turns.push(turn);
                        }
                    }
                    Some("assistant") => {
                        let mut turn = Turn::new(Role::Assistant, timestamp);
                        turn.text = content_text(content, &["text"]);
                        turn.model = model(string(msg, "provider"), string(msg, "model"))
                            .or_else(|| active_model.clone());
                        let usage = &msg["usage"];
                        turn.block_counts(content);
                        turn.state("stop_reason", string(msg, "stopReason"));
                        turn.state("reasoning_effort", effort.as_deref());
                        turn.numeric("total_tokens", &usage["totalTokens"]);
                        for (field, key) in [
                            ("total", "cost_total"),
                            ("input", "cost_input"),
                            ("output", "cost_output"),
                            ("cacheRead", "cost_cache_read"),
                            ("cacheWrite", "cost_cache_write"),
                        ] {
                            turn.numeric(key, &usage["cost"][field]);
                        }
                        turn.input_tokens = number(usage, "input");
                        turn.cached_tokens = number(usage, "cacheRead");
                        turn.cache_write_tokens = number(usage, "cacheWrite");
                        turn.output_tokens = number(usage, "output");
                        turn.interrupted = string(msg, "stopReason") == Some("aborted");
                        session.turns.push(turn);
                        session.turns.extend(
                            blocks(content)
                                .filter(|part| kind(part) == "toolCall")
                                .map(|part| {
                                    tool_event(
                                        Role::Tool,
                                        timestamp,
                                        string(part, "name"),
                                        string(part, "id"),
                                        part.get("arguments"),
                                    )
                                }),
                        );
                    }
                    Some("toolResult") => {
                        let mut turn = tool_event(
                            Role::ToolResult,
                            timestamp,
                            string(msg, "toolName"),
                            string(msg, "toolCallId"),
                            None,
                        );
                        turn.block_counts(content);
                        turn.output_size(content);
                        turn.result = tool_status(msg.get("isError").and_then(Value::as_bool));
                        turn.exit_code = msg.pointer("/details/exitCode").and_then(Value::as_i64);
                        session.turns.push(turn);
                    }
                    Some("bashExecution") => {
                        let mut turn = tool_event(
                            Role::UserShell,
                            timestamp,
                            Some("bash"),
                            None,
                            msg.get("command"),
                        );
                        turn.exit_code = msg.get("exitCode").and_then(Value::as_i64);
                        turn.interrupted = flag(msg, "cancelled");
                        turn.result = if turn.interrupted {
                            Some("cancelled".to_owned())
                        } else {
                            tool_status(turn.exit_code.map(|code| code != 0))
                        };
                        session.turns.push(turn);
                    }
                    Some(_) => {}
                    None => return Err(ParseError::Schema("missing Pi message role")),
                }
            }
            _ => {}
        }
    }
    out.include(session);
    Ok(())
}
