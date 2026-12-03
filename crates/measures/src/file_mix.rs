//! File formats from edit tool targets. Paths and unknown extensions stay local.

const FORMATS: &[(&str, &[&str])] = &[
    ("Rust", &["rs"]),
    ("Python", &["py", "pyi"]),
    ("JavaScript", &["js", "jsx", "cjs", "mjs"]),
    ("TypeScript", &["ts", "tsx", "mts", "cts"]),
    ("Go", &["go"]),
    ("Swift", &["swift"]),
    ("C and C++", &["c", "h", "cc", "cpp", "cxx", "hpp"]),
    ("Java and Kotlin", &["java", "kt", "kts"]),
    ("Shell", &["sh", "bash", "zsh", "fish", "ps1"]),
    ("SQL", &["sql"]),
    ("HTML and CSS", &["html", "htm", "css", "scss"]),
    ("Markdown", &["md", "mdx", "markdown"]),
    (
        "JSON, TOML and YAML",
        &["json", "jsonl", "toml", "yaml", "yml"],
    ),
];
const OTHER: &str = "Other file formats";

pub(crate) fn format(path: &str) -> &'static str {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    if let Some((stem, ext)) = file.rsplit_once('.')
        && !stem.is_empty()
        && let Some((label, _)) = FORMATS
            .iter()
            .find(|(_, exts)| exts.iter().any(|known| ext.eq_ignore_ascii_case(known)))
    {
        label
    } else {
        OTHER
    }
}

/// Visits named targets only. Patch body lines (including added lines beginning with +***)
/// are never parsed as headers. The body is a borrowed slice; nothing opens the named file.
pub(crate) fn targets<'a>(
    name: &str,
    input: &'a serde_json::Value,
    mut visit: impl FnMut(&'static str, &'a str, &'a str),
) {
    let arg = |keys: &[&str]| keys.iter().find_map(|k| input.get(*k)?.as_str());
    let action = match name {
        "read" | "read_file" | "readfile" | "view" => "read",
        "write" | "write_file" | "create_file" | "newfilecreated" | "create" => "write",
        "edit" | "multiedit" | "str_replace" | "replace" | "edit_file" | "editedexistingfile"
        | "applieddiff" | "insertcontent" | "searchandreplace" => "edit",
        "apply_patch" | "applypatch" => {
            let Some(patch) = input
                .as_str()
                .or_else(|| arg(&["patchText", "input", "patch"]))
            else {
                return;
            };
            let mut pending = None;
            let mut offset = 0;
            for line in patch.split_inclusive('\n') {
                let header = [
                    ("*** Add File: ", "add"),
                    ("*** Update File: ", "update"),
                    ("*** Delete File: ", "delete"),
                    ("*** Move to: ", "move_to"),
                ]
                .into_iter()
                .find_map(|(p, op)| line.strip_prefix(p).map(|path| (op, path.trim())));
                if header.is_some() || line.trim_end() == "*** End Patch" {
                    if let Some((op, path, start)) = pending.take() {
                        visit(op, path, &patch[start..offset]);
                    }
                    if let Some((op, path)) = header
                        && !path.is_empty()
                    {
                        pending = Some((op, path, offset + line.len()));
                    }
                }
                offset += line.len();
            }
            if let Some((op, path, start)) = pending {
                visit(op, path, &patch[start..]);
            }
            return;
        }
        _ => return,
    };
    if let Some(path) = arg(&["path", "file_path", "filePath"])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        visit(action, path, "");
    }
}
