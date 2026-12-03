use super::symbols::Symbols;
use crate::file_mix;
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::LazyLock,
};

// Capture names from import-shaped source lines; not an AST claim about runtime use.
static JS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\s*(?:(?:import|export)\s+(?:.*?\sfrom\s*)?|(?:const|let|var)\s+[^;=]+\s*=\s*require\(\s*)[\"']([^\"']+)[\"']"#).unwrap()
});
static PY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:from|import)\s+([A-Za-z_][A-Za-z0-9_.]*)").unwrap());
static RS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:use|extern crate)\s+([A-Za-z_][A-Za-z0-9_]*)")
        .unwrap()
});
static SW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:@testable\s+)?import\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap()
});
static JVM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*import\s+(?:static\s+)?([a-zA-Z_][\w.]*)").unwrap());
static GO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\s*import\s+(?:[a-zA-Z_.]+\s+)?\"([^\"]+)\""#).unwrap());

#[derive(Default)]
struct Details {
    refs: BTreeMap<(&'static str, usize), u64>,
    markers: BTreeMap<(&'static str, &'static str), u64>,
    lines: BTreeMap<&'static str, u64>,
}
impl Details {
    fn named(&mut self, basis: &'static str, name: &str, s: &mut Symbols) {
        if !name.is_empty() {
            *self.refs.entry((basis, s.id("library", name))).or_default() += 1;
        }
    }
    fn line(&mut self, ext: &str, basis: &'static str, line: &str, sym: &mut Symbols) {
        *self.lines.entry(basis).or_default() += 1;
        let pattern = match ext {
            "js" | "jsx" | "ts" | "tsx" | "mts" | "cts" | "mjs" | "cjs" | "svelte" | "vue" => {
                Some(&*JS)
            }
            "py" | "pyi" => Some(&*PY),
            "rs" => Some(&*RS),
            "swift" => Some(&*SW),
            "go" => Some(&*GO),
            "java" | "kt" | "kts" => Some(&*JVM),
            _ => None,
        };
        if let Some(c) = pattern.and_then(|p| p.captures(line)) {
            let raw = &c[1];
            let name = match ext {
                "py" | "pyi" => raw.split('.').next().unwrap_or(raw),
                "js" | "jsx" | "ts" | "tsx" | "mts" | "cts" | "mjs" | "cjs" | "svelte" | "vue"
                    if !raw.starts_with(['.', '/', '#']) =>
                {
                    let mut ends = raw.match_indices('/');
                    if raw.starts_with('@') {
                        ends.next();
                    }
                    ends.next().map_or(raw, |(i, _)| &raw[..i])
                }
                _ => raw,
            };
            self.named(basis, name, sym);
        }
        let l = line.trim_start();
        let marker = match ext {
            "swift" if l.contains("struct ") && l.contains(": View {") => {
                "swiftui_view_declaration"
            }
            "py" if l.starts_with('@')
                && [".get(", ".route(", ".post(", ".put(", ".delete(", ".patch("]
                    .iter()
                    .any(|p| l.contains(p)) =>
            {
                "http_decorator_shape"
            }
            "js" | "ts" | "rs" | "go"
                if [
                    "app.get(",
                    "app.post(",
                    "router.get(",
                    "router.post(",
                    ".route(",
                    "http.HandleFunc(",
                ]
                .iter()
                .any(|p| l.starts_with(p)) =>
            {
                "route_registration_shape"
            }
            "sql"
                if ["CREATE TABLE ", "ALTER TABLE ", "DROP TABLE "]
                    .iter()
                    .any(|p| l.get(..p.len()).is_some_and(|s| s.eq_ignore_ascii_case(p))) =>
            {
                "sql_schema_statement"
            }
            "py" | "rs"
                if [
                    ".read_parquet(",
                    ".scan_parquet(",
                    ".read_csv(",
                    ".DataFrame(",
                ]
                .iter()
                .any(|p| l.contains(p)) =>
            {
                "tabular_data_call_shape"
            }
            _ => return,
        };
        *self.markers.entry((basis, marker)).or_default() += 1;
    }
    fn manifest(&mut self, file: &str, body: &str, sym: &mut Symbols) -> bool {
        match file {
            "package.json" => {
                let Ok(Value::Object(m)) = serde_json::from_str(body) else {
                    return false;
                };
                for (key, basis) in [
                    ("dependencies", "dependency"),
                    ("devDependencies", "dev_dependency"),
                    ("peerDependencies", "peer_dependency"),
                    ("optionalDependencies", "optional_dependency"),
                ] {
                    if let Some(deps) = m.get(key).and_then(Value::as_object) {
                        for k in deps.keys() {
                            self.named(basis, k, sym);
                        }
                    }
                }
            }
            "Cargo.toml" | "pyproject.toml" => {
                let Ok(m) = body.parse::<toml::Value>() else {
                    return false;
                };
                if file == "Cargo.toml" {
                    let mut tables = vec![&m];
                    tables.extend(
                        m.get("target")
                            .and_then(|t| t.as_table())
                            .into_iter()
                            .flat_map(|t| t.values()),
                    );
                    for t in tables {
                        for (key, basis) in [
                            ("dependencies", "dependency"),
                            ("dev-dependencies", "dev_dependency"),
                            ("build-dependencies", "build_dependency"),
                        ] {
                            if let Some(d) = t.get(key).and_then(|v| v.as_table()) {
                                for (k, spec) in d {
                                    self.named(
                                        basis,
                                        spec.get("package").and_then(|v| v.as_str()).unwrap_or(k),
                                        sym,
                                    );
                                }
                            }
                        }
                    }
                    if let Some(d) = m
                        .get("workspace")
                        .and_then(|v| v.get("dependencies"))
                        .and_then(|v| v.as_table())
                    {
                        for (k, v) in d {
                            self.named(
                                "workspace_dependency",
                                v.get("package").and_then(|v| v.as_str()).unwrap_or(k),
                                sym,
                            );
                        }
                    }
                } else if let Some(project) = m.get("project") {
                    let mut lists = Vec::new();
                    if let Some(v) = project.get("dependencies") {
                        lists.push(("dependency", v));
                    }
                    if let Some(g) = project
                        .get("optional-dependencies")
                        .and_then(|v| v.as_table())
                    {
                        lists.extend(g.values().map(|v| ("optional_dependency", v)));
                    }
                    for (basis, list) in lists {
                        if let Some(a) = list.as_array() {
                            for req in a.iter().filter_map(|v| v.as_str()) {
                                let name = req
                                    .trim()
                                    .split(|c: char| {
                                        !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_' | '.')
                                    })
                                    .next()
                                    .unwrap_or("");
                                self.named(
                                    basis,
                                    &name.to_ascii_lowercase().replace(['_', '.'], "-"),
                                    sym,
                                );
                            }
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }
}
fn hints(path: &str, file: &str, ext: &str) -> Vec<&'static str> {
    let mut flags = Vec::new();
    let kind = match file {
        "package.json" | "Cargo.toml" | "pyproject.toml" | "go.mod" | "Gemfile" | "pom.xml"
        | "Package.swift" | "requirements.txt" => "manifest",
        "Cargo.lock" | "package-lock.json" | "yarn.lock" | "pnpm-lock.yaml" | "uv.lock"
        | "poetry.lock" | "go.sum" => "lockfile",
        "SKILL.md" => "skill_definition",
        "AGENTS.md" | "CLAUDE.md" | "GEMINI.md" => "agent_instructions",
        "Dockerfile" | "Containerfile" => "container_build",
        "Makefile" => "build_recipe",
        _ => match ext {
            "svelte" | "vue" => "web_component",
            "css" | "scss" | "sass" | "less" => "stylesheet",
            "html" | "htm" => "web_markup",
            "xib" | "storyboard" => "native_ui_layout",
            "ipynb" => "notebook",
            "sql" => "sql_file",
            "parquet" | "csv" | "tsv" => "tabular_file",
            "graphql" | "gql" | "proto" => "interface_definition",
            "tf" | "tfvars" => "infrastructure_config",
            _ => "",
        },
    };
    if !kind.is_empty() {
        flags.push(kind);
    }
    let p = Path::new(path);
    if p.ends_with("src/lib.rs") {
        flags.push("rust_library_root");
    }
    for (folder, label) in [
        ("migrations", "migration_directory"),
        ("routes", "routes_directory"),
        ("api", "api_directory"),
        ("frontend", "frontend_directory"),
        ("backend", "backend_directory"),
        ("tests", "test_directory"),
        ("__tests__", "test_directory"),
        ("pipelines", "pipelines_directory"),
        ("workflows", "workflows_directory"),
        ("hooks", "hooks_directory"),
    ] {
        if !flags.contains(&label) && p.iter().any(|v| v == folder) {
            flags.push(label);
        }
    }
    flags
}

/// Lines only in `new` (added) and only in `old` (removed), matching equal lines once each.
fn line_delta(old: &str, new: &str) -> (u64, u64) {
    let mut left = std::collections::HashMap::<&str, i64>::new();
    for line in old.lines() {
        *left.entry(line).or_default() += 1;
    }
    let mut added = 0;
    for line in new.lines() {
        match left.get_mut(line) {
            Some(n) if *n > 0 => *n -= 1,
            _ => added += 1,
        }
    }
    (added, left.values().sum::<i64>() as u64)
}

/// Line counts the Cline family (Cline, Roo Code, Kilo Code) recorded with the call itself:
/// explicit stats, SEARCH/REPLACE blocks, or a unified diff. Their records carry `tool`.
fn recorded_delta(op: &str, input: &Value) -> Option<(u64, u64)> {
    input.get("tool")?;
    let stats = &input["diffStats"];
    if let (Some(a), Some(r)) = (stats["added"].as_u64(), stats["removed"].as_u64()) {
        return Some((a, r));
    }
    if op != "edit" {
        return None;
    }
    let text = ["diff", "content"]
        .iter()
        .find_map(|k| input.get(*k)?.as_str())?;
    let (mut added, mut removed, mut blocks, mut side) = (0, 0, false, 0u8);
    let (mut old, mut new) = (String::new(), String::new());
    for line in text.lines() {
        let mark = line.trim_end();
        if mark.ends_with(" SEARCH") && mark.starts_with(['-', '<']) {
            (side, blocks) = (1, true);
            old.clear();
            new.clear();
        } else if side == 1 && mark.starts_with("=======") {
            side = 2;
        } else if side == 2 && mark.ends_with(" REPLACE") && mark.starts_with(['+', '>']) {
            let (a, r) = line_delta(&old, &new);
            added += a;
            removed += r;
            side = 0;
        } else if side > 0 {
            let to = if side == 1 { &mut old } else { &mut new };
            to.push_str(line);
            to.push('\n');
        }
    }
    if blocks {
        return Some((added, removed));
    }
    let count = |sign: char, header: &str| {
        text.lines()
            .filter(|l| l.starts_with(sign) && !l.starts_with(header))
            .count() as u64
    };
    text.lines()
        .any(|l| l.starts_with("@@ "))
        .then(|| (count('+', "+++"), count('-', "---")))
}

pub(super) fn collect(
    tool: &str,
    input: &Value,
    sym: &mut Symbols,
    cwd: Option<&str>,
    session: usize,
) -> Vec<Value> {
    let mut rows = Vec::new();
    file_mix::targets(tool, input, |op, path, patch| {
        let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let ext = file
            .rsplit_once('.')
            .filter(|(stem, _)| !stem.is_empty())
            .map_or(String::new(), |(_, s)| s.to_ascii_lowercase());
        let p = Path::new(path);
        let local = if p.is_absolute() {
            PathBuf::from(p)
        } else if let Some(cwd) = cwd {
            Path::new(cwd).join(p)
        } else {
            PathBuf::from(format!("\0session:{session}")).join(p)
        };
        let mut r = json!({"operation":op,"file":sym.id("file",&local.to_string_lossy()),"format":file_mix::format(path),"extension":(!ext.is_empty()).then(||sym.id("extension",&ext)),"markers":hints(path,file,&ext)});
        let mut d = Details::default();
        // Net lines per call: a write adds its lines; an edit is a line-multiset diff of the
        // replaced and replacement text, so an unchanged line inside an edit counts as neither.
        let (mut added, mut removed) = (0u64, 0u64);
        if op == "write"
            && let Some(body) = ["content", "file_text"]
                .iter()
                .find_map(|k| input.get(k)?.as_str())
        {
            for line in body.lines() {
                d.line(&ext, "write_text", line, sym);
            }
            added += body.lines().count() as u64;
            if d.manifest(file, body, sym) {
                r["complete_manifest"] = true.into();
            }
        }
        if op == "edit" {
            for edit in
                std::iter::once(input).chain(input["edits"].as_array().into_iter().flatten())
            {
                let side = |keys: [&str; 4]| keys.iter().find_map(|k| edit.get(k)?.as_str());
                if let (Some(old), Some(new)) = (
                    side(["oldText", "old_string", "oldString", "old_str"]),
                    side(["newText", "new_string", "newString", "new_str"]),
                ) {
                    let (a, r) = line_delta(old, new);
                    added += a;
                    removed += r;
                }
                for (keys, basis) in [
                    (
                        ["newText", "new_string", "newString", "new_str"],
                        "replacement_text",
                    ),
                    (
                        ["oldText", "old_string", "oldString", "old_str"],
                        "replaced_text",
                    ),
                ] {
                    if let Some(s) = keys.iter().find_map(|k| edit.get(k)?.as_str()) {
                        for line in s.lines() {
                            d.line(&ext, basis, line, sym);
                        }
                    }
                }
            }
        }
        if !patch.is_empty() {
            let mut manifest_text = String::new();
            let manifest =
                op == "add" && matches!(file, "package.json" | "Cargo.toml" | "pyproject.toml");
            for line in patch.lines() {
                if let Some(s) = line.strip_prefix('+') {
                    d.line(&ext, "patch_added", s, sym);
                    added += u64::from(!line.starts_with("+++"));
                    if manifest {
                        manifest_text.push_str(s);
                        manifest_text.push('\n');
                    }
                } else if let Some(s) = line.strip_prefix('-') {
                    d.line(&ext, "patch_removed", s, sym);
                    removed += u64::from(!line.starts_with("---"));
                }
            }
            if manifest && d.manifest(file, &manifest_text, sym) {
                r["complete_manifest"] = true.into();
            }
        }
        if !d.lines.is_empty() {
            r["line_counts"] = json!(d.lines);
        }
        if let Some(recorded) = recorded_delta(op, input) {
            (added, removed) = recorded;
        }
        if added + removed > 0 {
            r["line_delta"] = json!({"added":added,"removed":removed});
        }
        if !d.refs.is_empty() {
            let ecosystem = match file {
                "package.json" => "javascript",
                "Cargo.toml" => "rust",
                "pyproject.toml" => "python",
                _ => match ext.as_str() {
                    "py" | "pyi" => "python",
                    "rs" => "rust",
                    "swift" => "swift",
                    "java" | "kt" | "kts" => "jvm",
                    "go" => "go",
                    _ => "javascript",
                },
            };
            r["library_ecosystem"] = ecosystem.into();
            r["library_refs"] = d
                .refs
                .into_iter()
                .map(|((basis, id), n)| json!({"basis":basis,"library":id,"count":n}))
                .collect();
        }
        if !d.markers.is_empty() {
            r["code_markers"] = d
                .markers
                .into_iter()
                .map(|((basis, marker), n)| json!({"basis":basis,"marker":marker,"count":n}))
                .collect();
        }
        rows.push(r);
    });
    rows
}
