# compacted

`compacted` reads the session history your coding agents keep on your computer and makes one HTML page about your year with them. The page is a small game console that plays your year as a cart: token totals, records, the agents and models you used, skills, when you work, subagents and more. Beside it, **The real numbers** shows the same year as plain tables.

The page works offline and makes no network requests. You can keep it, or publish it on [compacted.dev](https://compacted.dev) to share a link.

## Install

```sh
npx compacted
```

Or download the binary for your computer:

```sh
curl -fsSL https://compacted.dev/install.sh | sh          # macOS and Linux
```

```powershell
irm https://compacted.dev/install.ps1 | iex               # Windows
```

Builds are for macOS, Linux and Windows on x64, and macOS and Linux on arm64. The binaries are also on the [releases page](https://github.com/Makers-and-Sense/compacted/releases), with a `SHA256SUMS` file.

## Remix the cart

Your page plays your year as a cart, a tiny game anyone can remix. Ask your coding agent to make one: give it the [compacted-cart skill](skills/compacted-cart/SKILL.md) (`npx skills add Makers-and-Sense/compacted@compacted-cart`). It uses three commands and hands you one file, a `.cart.png` with the code inside:

```sh
npx compacted cart new my.cart.js     # start from the default cart
npx compacted cart check my.cart.js   # try it on 25 years
npx compacted cart pack my.cart.js    # → my.cart.png
```

Drop the PNG on your page to play it on your year, or submit it at [compacted.dev/carts/new](https://compacted.dev/carts/new).

## What it reads

It reads only the stores below. A missing store is normal. It does not search the rest of your home folder.

| Agent | Where |
| --- | --- |
| Pi | `~/.pi/agent/sessions` (or `$PI_CODING_AGENT_DIR`) |
| Claude Code | `~/.claude/projects` and `~/.claude/history.jsonl` (or `$CLAUDE_CONFIG_DIR`), which Claude.app's Code tab writes too; Cowork's sessions in Claude.app's `local-agent-mode-sessions` folder; also `cleanupPeriodDays` from `settings.json` |
| Codex | `~/.codex/sessions`, `archived_sessions` and the Desktop thread databases (or `$CODEX_HOME`) |
| OpenCode | `$XDG_DATA_HOME/opencode` (default `~/.local/share/opencode`) |
| Cursor | Cursor's `User/globalStorage/state.vscdb` and `~/.cursor/projects` agent transcripts |
| Amp | `$XDG_DATA_HOME/amp/threads` (default `~/.local/share/amp/threads`) |
| Cline, Roo Code, Kilo Code | the extension's `tasks` folder in VS Code, VS Code Insiders, Cursor, Windsurf and VSCodium |
| Gemini CLI | `~/.gemini/tmp/<project>/chats` and `logs.json` |
| Copilot CLI | `$COPILOT_HOME/session-state` (default `~/.copilot/session-state`) |
| Droid | `~/.factory/sessions` |
| Grok CLI | `~/.grok/sessions` |
| Antigravity | `~/.gemini/antigravity-cli/brain` |

It also reads copies of Pi, Claude Code, Codex and OpenCode history in `~/.agent-session-backups/raw/<device>/`. A session and its backup count once.

App folders are `~/Library/Application Support` on macOS, `%APPDATA%` on Windows and `$XDG_CONFIG_HOME` (default `~/.config`) on Linux. Chats in Claude.app and ChatGPT.app are kept by their services, not on your computer, so they are not counted.


A session counts when it has at least two prompts from you. Subagent sessions, scripted sessions and repeated template prompts are left out.

It also reads, unless you turn it off:

- **Local Git.** For each session's recorded folder, it reads your configured `user.email` and the authors and times of commits, with hooks turned off. A session matches when one of your commits was made between its first turn and 15 minutes after its last, in that repository or as a commit ID the session's own `git commit` output recorded. `--no-git` skips this.
- **GitHub**, only when you name an account with `--github`. It reads that account's public contribution calendar. With `GITHUB_TOKEN` set, it also reads public commit, pull request and repository totals.

It does not read your code or project files, run your commands, or call an AI model.

## What it writes

- `compacted-YEAR.html` in the current folder (or the name you give). It is a new file, readable only by you (mode 0600 on macOS and Linux). It never replaces a file.
- `PAGE.edits.json` beside the page, when you use the editor, to keep your introduction and the parts you left out.

The page holds raw skill names, including private ones, and the names of your agents and models. Look at it before you send it to anyone. It holds no prompts, transcripts, file paths or project names.

## Commands

```sh
compacted                                   # explains each step, writes compacted-YEAR.html here, opens it
compacted --yolo                            # no questions: write it, publish it, open the share buttons
compacted my-year.html --year 2026          # write this file, for this calendar year (UTC)
compacted publish my-year.html              # edit it on this computer, then send it to compacted.dev
compacted register my-year.html             # register its sessions on compacted.dev
compacted --help
compacted --version
```

Without a file name, in a terminal, `compacted` explains each step, asks before it starts, asks for GitHub accounts, and after it writes the page asks whether to publish and whether to register. Each answer defaults to no except the first. You can stop at any step.

`--yolo` asks nothing. It writes the page, sends all of it to compacted.dev as a draft (nothing left out, no introduction) and opens the link. Once you are signed in with GitHub there, the page publishes with the default cart after a three-second countdown you can stop, and the share buttons appear. It still reads Git and takes the other options below; add `--github NAME` for your calendar. Signing in is the one step it cannot skip; if you are already signed in, there is nothing to click.

To make a page with less in it:

- `--year YYYY`: another calendar year. The default is the current UTC year.
- `--exclude-tool NAME`: skip an agent (`pi`, `claude`, `codex`, `opencode`, `cursor`, `amp`, `cline`, `roo`, `kilo`, `gemini`, `copilot`, `droid`, `grok`, `antigravity`). Repeat it for more.
- `--exclude-project DIR`: leave out sessions recorded in this folder or below it. Repeat it for more. When you exclude a project, sessions with no recorded folder are left out too.
- `--no-git`: do not read local Git.
- Leave out `--github` to read nothing from GitHub. Repeat `--github NAME` to add more accounts (say a personal and a work one); their days are added together.
- `SELECTION.json` as the first argument: a file with `exclude_tools`, `exclude_projects` and `exclude_dates` (`[{"start": "...", "end": "..."}]`, RFC 3339). Add `sources` to read only the stores listed there: `{"harness": "pi" | "claude" | "codex", "path": "..."}` or `{"harness": "opencode", "path": "...", "session_id": "..."}`. Paths are relative to the selection file.

`publish` (or `edit`) opens an editor served on `127.0.0.1` by `compacted` itself. It plays your year in the cart player. Write an introduction and choose parts to leave out: `skills`, `models`, `parallel` (when sessions overlapped), `lines` (lines written, by file type), `subagents`, `hours` (hours of the week) and `github`. A part you leave out is removed before the preview and before anything is sent. Nothing is sent until you press **Send**. Then sign in with GitHub on compacted.dev and press **Publish**; nothing is public until then. Without a terminal, `--yes` sends without the editor, and `--leave-out skills,github,models` removes parts first. `--no-open` prints links instead of opening a browser.

`register` prints exactly what it would send, asks, then sends it. Without a terminal, `--yes` is required.

Both take `--site URL` (or `COMPACTED_SITE`) to use another server than `https://compacted.dev`.

## Privacy

Nothing leaves your computer unless you run `publish` or `register` and agree, or run `compacted --yolo`, which publishes.

- **`publish`** sends the year as the page shows it, less the parts you left out: the numbers on the page, the names of your agents, and (unless left out) skill names, model names, the GitHub calendar, when sessions overlapped, prompts by hour of the week, lines by file type and subagent use. It goes to compacted.dev as a private draft that only you can open. It never sends prompts, transcripts, code, file paths or project names, and never the registration record.
- **`register`** sends the year's counts (sessions, prompts, tokens, active days, agents, counts by month and hour of the week, session-size and length histograms, line, commit and push counts) and one fingerprint per session: a SHA-256 of the agent, session ID and first timestamp, cut to 128 bits. It sends no skill, project, file or model names, prompts, transcripts, session IDs or times. compacted.dev records that your GitHub account registered these sessions first and adds your counts to aggregate statistics. It does not prove you did the work.

Every request says `User-Agent: compacted/VERSION`.

Every number is self-reported. It comes from logs on your computer. A commit match shows the session agrees with your local Git history; local Git dates and authors can be changed, so it is not proof.

## The cart player

The page is a cart player. Arrow keys, Z and X, taps and swipes page through the cart; **Play my year** pages through it on its own. The cart sees only the year as `compacted.year/1`: totals and short lists, with no session IDs, prompts, paths or project names. It runs in a sandboxed frame with no network.

**Remix this cart** opens the cart's code. Change it and press **Run**. **Save cart** saves it as a PNG with the code inside, and **Load cart** plays someone else's cart on your year. To make or check a cart, see [the cart README](crates/compacted/cart/README.md). [AGENTS.md](AGENTS.md) has notes for a coding agent that edits carts.

## Build from source

You need Rust (the version in `rust-toolchain.toml` installs itself through rustup) and, to check carts, Node.js.

```sh
cargo build --release                       # target/release/compacted
scripts/release.sh 0.1.5                    # maintainers: release from a Mac (see the script's header)
cargo test --workspace
node crates/compacted/cart/check.mjs
```

## License

MIT. See [LICENSE](LICENSE).
