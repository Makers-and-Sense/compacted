use regex::Regex;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::LazyLock};

#[derive(Default)]
pub(super) struct Symbols {
    keys: HashMap<&'static str, HashMap<String, usize>>,
    labels: Vec<(&'static str, Option<String>)>,
}
impl Symbols {
    pub fn id(&mut self, kind: &'static str, value: &str) -> usize {
        let group = self.keys.entry(kind).or_default();
        if let Some(&id) = group.get(value) {
            return id;
        }
        let id = self.labels.len() + 1;
        group.insert(value.to_owned(), id);
        self.labels.push((kind, display(kind, value)));
        id
    }
    pub fn len(&self) -> usize {
        self.labels.len()
    }
    pub fn rows(self) -> impl Iterator<Item = Value> {
        self.labels
            .into_iter()
            .enumerate()
            .map(|(i, (kind, label))| json!({"row":"symbol","id":i+1,"kind":kind,"label":label}))
    }
}

const OPS: &str = "add apply audit bench build bundle check checkout cherry-pick clean clippy clone commit config cp create deploy describe diff down exec fetch fmt generate get init install lint list log merge migrate mv nextest patch pip pr pull push rebase release restore rm run serve show start status stop sync test typecheck uninstall up update version worktree";
pub fn operation(s: &str) -> Option<&'static str> {
    OPS.split_ascii_whitespace().find(|v| *v == s)
}

// No private identifier (even one resembling a credential) becomes a display label.
// Unknown identifiers still get a distinct join key: these lists control spelling, not admission.
static MODEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(?:openai-codex|openai|anthropic|google|openrouter|github-copilot|azure|google-gemini-cli|amazon-bedrock)[/:]){0,2}(?:gpt|claude|gemini|o1|o3|o4|deepseek|grok|qwen)(?:[-.:/](?:[0-9]{1,4}|[0-9]{8}|sonnet|opus|haiku|codex|sol|terra|luna|flash|pro|preview|latest|mini|nano|max|high|medium|low|chat|thinking|exp|fast|r1|v3))*$").unwrap()
});
fn display(kind: &str, s: &str) -> Option<String> {
    if kind == "model" && MODEL.is_match(s) {
        return Some(s.to_owned());
    }
    let known = match kind {
        "tool" => {
            "read write edit multiedit bash shell exec execute exec_command local_shell local_shell_call run_terminal_cmd write_file create_file str_replace apply_patch applypatch grep glob find ls cat webfetch websearch web_fetch web_search fetch_content get_search_content source_check codemode skill agent subagent task delegate delegate_ctl spawn_agent wait_agent close_agent send_input todowrite todoread todo todolist update_plan askuserquestion question gather_input intercom spur browser_click browser_fill browser_new_page browser_navigate_page browser_evaluate_script browser_take_snapshot browser_take_screenshot browser_list_pages browser_list_console_messages browser_list_network_requests browser_wait_for browser_press_key browser_select_page browser_close_page context_tree_query image_gen generate_image read_file list_files search_files notebookedit"
        }
        "program" => {
            "git gh cargo rustc rustup rustfmt clippy-driver python python3 pip pip3 uv pytest ruff mypy pyright jupyter node npm npx pnpm yarn bun bunx deno tsc eslint vitest jest biome prettier playwright bash zsh sh fish make cmake ninja go gofmt swift swiftc xcodebuild java javac gradle mvn dotnet ruby bundle rspec php composer dart flutter docker podman kubectl helm terraform tofu ansible sqlite3 psql mysql duckdb dbt spark-submit curl wget http jq sed awk grep rg fd find ls pwd cd echo printf test true false cat head tail sort uniq wc xargs cp mv rm mkdir chmod env timeout time open osascript defaults tmux pi claude codex opencode compacted"
        }
        "library" => {
            "react react-dom next vue svelte @angular/core @sveltejs/kit @vue/runtime-core redux react-redux solid-js astro vite vitest jest typescript zod lodash express hono fastify koa pg better-sqlite3 drizzle-orm prisma @prisma/client three d3 electron playwright @playwright/test puppeteer commander chalk vitest numpy pandas polars pyarrow pyspark duckdb scipy sklearn scikit-learn torch tensorflow transformers matplotlib seaborn fastapi flask django sqlalchemy pydantic requests httpx uvicorn pytest boto3 click typer rich std core alloc libc serde serde_json tokio axum hyper tower tower-http actix-web reqwest sqlx rusqlite diesel clap anyhow thiserror regex chrono tracing rayon egui tauri bevy wgpu swiftui foundation appkit uikit combine swiftdata coredata xctest swift-testing net/http database/sql encoding/json testing context fmt os io errors github.com/gin-gonic/gin github.com/spf13/cobra"
        }
        "extension" => {
            "rs py pyi ipynb js jsx ts tsx mjs mts cjs cts go swift c h cpp cc cxx hpp m mm cs fs java kt kts scala rb php lua sh zsh bash fish ps1 r jl dart ex exs erl hs clj cljs sql graphql gql html htm css scss sass less vue svelte astro xml xib storyboard md mdx rst txt yaml yml toml json jsonc jsonl ini cfg conf csv tsv parquet proto tf tfvars hcl gradle lock wasm glsl wgsl svg png jpg webp kt kts sol zig nim jl ml mli vy"
        }
        "argument" => {
            "path file_path filePath paths filename content file_text edits oldText newText old_string new_string oldString newString replace_all command cmd cwd workdir offset limit query pattern include glob regex caseSensitive recursive args action role backend model thinking context mode subagent_type agent runtime task tasks description prompt name skill input patch patchText url timeout timeoutMs output filePath sessionId runId tool_uses parameters recipient_name sourcePath function script"
        }
        "status" => {
            "ok error success failed completed running pending cancelled aborted interrupted timeout"
        }
        _ => return None,
    };
    known
        .split_ascii_whitespace()
        .find(|k| k.eq_ignore_ascii_case(s))
        .map(str::to_owned)
}
