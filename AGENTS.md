# Notes for coding agents

This repository is the `compacted` command-line tool and its cart player. Read [README.md](README.md) for what the tool does and what it sends. These notes cover how the code is laid out, how to check a change, and how to remix a cart.

## Repository map

| Path | What it is |
| --- | --- |
| `crates/cli` | The `compacted` binary (package `compacted-cli`): argument parsing, the guided run, the local editor (`editor.rs`, `editor.html`, `editor.js`), local Git matching (`git.rs`), GitHub calendars (`github.rs`), terminal art (`festive.rs`) and selection files (`selection.rs`). `tests/cli.rs` runs the binary on synthetic history in a private temporary home. |
| `crates/compacted` | The library (package `compacted`): counts a year from the facts stream (`lib.rs`), the cart's view of it, `compacted.year/1` (`cart.rs`), the registration record (`stats.rs`), the player page (`player.rs`), parts an author can leave out (`prune.rs`), editor choices (`edits.rs`) and the GitHub calendar parser (`github.rs`). |
| `crates/compacted/cart` | The player (`player.html`, `player.css`, `player.js`), the console runtime (`runtime.js`), the default cart, the escape-test cart, Night Shift (`night-shift.music.js`), fixtures and the cart harness `check.mjs`. See its [README](crates/compacted/cart/README.md). |
| `crates/measures` | Selects sessions (tools, projects, dates, explicit stores) and writes the private facts stream that `compacted` counts. Nothing from it leaves the computer. |
| `crates/parsers` | Reads each agent's native history into sessions and turns, and finds the stores (`discovery/`). Only synthetic fixtures live in `tests/fixtures`. |
| `npm/` | The `compacted` npm launcher and `build.mjs`, which packs release binaries into the npm packages. |
| `.github/workflows` | `ci.yml` (format, lint, test, carts) and `release.yml` (build and test on every platform, by hand; it publishes nothing). |
| `scripts/release.sh` | Releases from a Mac: checks, five binaries (zig for Linux and Windows), tag, GitHub release, npm with the token in `~/.npmrc`. Bump the workspace version in `Cargo.toml` first. |

Keep the public API of the `compacted` library and the `compacted.year/1` schema stable: fields are only ever added. compacted.dev renders published years with the same library and plays carts on the same schema.

## Checking a change

Run all four before you hand a change back:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
node crates/compacted/cart/check.mjs
```

`cargo test -p compacted` fails when `cart/fixtures/*.json` are out of date with `CartYear`; `UPDATE_CART_FIXTURE=1 cargo test -p compacted` writes them again. Tests use synthetic history only. Never add real session logs, names or paths to fixtures.

To try the binary without touching your own history, point `HOME` at an empty temporary folder with a synthetic store in it, as `crates/cli/tests/cli.rs` does, and pass `--no-git`.

## Remixing a cart

The cart guide is a skill: [`skills/compacted-cart/SKILL.md`](skills/compacted-cart/SKILL.md). Install it with `npx skills add Makers-and-Sense/compacted@compacted-cart`, or read it directly. Carts need only the `compacted` command (`cart new`, `check`, `pack`, `unpack`), never a checkout of this repository. Keep the skill in step with the player and runtime when either changes.

## Security of the player

A page plays carts written by strangers on someone's own year. These rules keep the year on the computer. Do not weaken any of them, and do not add a way around them:

- The cart runs in an `about:srcdoc` frame with `sandbox="allow-scripts"` only, so it has an opaque origin and cannot reach the player, cookies or storage, open popups, submit forms, download or navigate the top page.
- The screen's CSP is `default-src 'none'` with `connect-src 'none'`, `frame-src 'none'`, `form-action 'none'` and `base-uri 'none'`; scripts come only from `blob:` (or `/static/runtime.js` on compacted.dev) and images only from `data:` and `blob:`.
- The player page's own CSP has `connect-src 'none'` and `frame-src 'none'`, so the page makes no requests and the frame cannot be navigated. The only links are the footer's, which load nothing until clicked.
- The player accepts messages only from the screen's window, checks their shape and size, and never inserts cart or year data as HTML.
- Camera, microphone, location, clipboard and similar features are denied with the frame's `allow` attribute.
- A cart sees only `Y`. Never add session IDs, prompts, paths or project names to `CartYear`.
- The local editor listens on `127.0.0.1` only, under a random path, and accepts writes only with its own `X-Compacted` header and `Host`.

`escape-test.cart.js` is a hostile cart that tries each way out: paste it into **Remix this cart** and press Run. Run it after any change to the player or runtime; every attempt must fail.
