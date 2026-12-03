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
| `.github/workflows` | `ci.yml` (format, lint, test, carts) and `release.yml` (binaries, GitHub release, npm on a `vX.Y.Z` tag). |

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

You need only the `compacted` command: `npx compacted …` works anywhere Node.js is installed. Do not clone this repository to make a cart.

1. `npx compacted cart new my.cart.js --name "Night Shift" --author "@you"` writes the default cart's code to start from. To remix someone else's cart, `npx compacted cart unpack their.cart.png my.cart.js` instead.
2. Edit `my.cart.js`. Keep its first lines, the tags: `// name: …`, `// author: …`, and one `// remix-of: NAME by AUTHOR` per cart it came from. Add yours as the newest `remix-of` when you remix someone's cart.
3. `npx compacted cart check my.cart.js` runs it on 25 years, empty and extreme ones included, and fails on errors, blank screens, `NaN` or `undefined`, and text off the screen. Fix everything it reports.
4. `npx compacted cart pack my.cart.js` writes `my.cart.png`: the cart, code and all, inside a cartridge image. That PNG is the deliverable. Hand it to the person; they drop it on any Compacted player to play it on their year, or submit it at https://compacted.dev/carts/new. Do not hand over the `.js` file.

A cart is one JavaScript file that defines `_init()` (once), `_update()` (30 times a second) and `_draw()` (after each update).

The screen is 256×144 pixels with 16 colours (0–15). A cart has no DOM, canvas, network, storage or imports; it has only these calls:

| Call | Does |
|---|---|
| `cls(c)` `pset(x,y,c)` `pget(x,y)` | clear, set, read a pixel |
| `line` `rect` `rectfill(x0,y0,x1,y1,c)` | lines and boxes, inclusive corners |
| `circ` `circfill(x,y,r,c)` | circles |
| `print(s,x,y,c,scale)` `textw(s,scale)` | 3×5 uppercase text; its width in pixels |
| `btn(i)` `btnp(i)` | held, pressed this frame: 0 ← 1 → 2 ↑ 3 ↓ 4 Z 5 X |
| `beep` `play` `music` | sound; see below |
| `t()` `frame` `rnd(n)` `flr` `mid(a,b,c)` | seconds, frame count, random, floor, clamp |

The font is uppercase ASCII plus `· × → ← … — ★ ♥`; anything else prints `?`. Drop accents and keep names short.

### The year, `Y`

`Y` is a frozen global: the year as `compacted.year/1`, defined by `CartYear` in `crates/compacted/src/cart.rs`. The cart README has a table of every field. The ones carts use most:

- `Y.year`, `Y.made` (the UTC day it was counted), `Y.login` (or `null`)
- `Y.tokens.total`, `.input`, `.cache_read`, `.cache_write`, `.output`, `.by_month[12]`, `.by_day[365 or 366]`, `.billion_days`
- `Y.sessions`, `Y.projects`, `Y.prompts`, `Y.prompt_days`, `Y.hour_of_week[168]` (Monday 00:00 first)
- `Y.lines.{added,removed,files,formats}`, `Y.commits`, `Y.pushes`
- `Y.crew`, `Y.models`, `Y.mechanisms`: `[name, count]` pairs, biggest first
- `Y.skills[]`: `{name, sessions, new, first, pace}`; `name` is `""` when the page does not show it
- `Y.subagents`, `Y.parallel`, `Y.records`, `Y.receipts`, `Y.coverage`, `Y.github` (or `null`)
- `Y.left_out`: parts the author left out; skip the screens about them

Any list can be empty, any count can be zero, and fields marked "or null" can be `null`. A cart must work on a light year; `compacted cart check` tries it on light, empty and extreme years.

Draw only numbers that are in `Y`. Keep the line "MAKE YOURS AT COMPACTED.DEV" on a title or end screen if there is room.

compacted.dev takes carts of up to 64 KiB of code; `cart pack` refuses bigger ones. A cart jam may ask for less, say 4 KB.

### Sound

- `beep(n, len, wave)` plays one note once. `n` is semitones above middle C; `len` is seconds.
- `play([n, …], step, wave)` plays a phrase once; `null` is a rest; `step` is seconds per note.
- `music(tracks, step)` loops a score; `music()` stops it. Call it at the top of the cart or in `_init()`, not on each frame.

A score is a list of tracks: `{ wave, volume, notes }`. A note is a pitch in semitones from middle C (negative is lower), `null` for a rest, or `[pitch, steps]` for a longer note. Waves are `square` (the default), `triangle`, `sawtooth`, `sine` and `noise`. The default volume is `0.05`. The longest track sets the loop; shorter tracks rest until it comes round.

```js
music([
  { wave: 'square', notes: [0, 3, 7, null, [10, 2], null, 7, null] },
  { wave: 'triangle', volume: 0.08, notes: [-12, null, -12, null, -10, null, -10, null] },
], 0.125);
```

[`night-shift.music.js`](https://github.com/Makers-and-Sense/compacted/blob/main/crates/compacted/cart/night-shift.music.js) is a complete example: an eight-bar loop to paste below a cart's code.

The default cart (what `cart new` writes) plays music too: `SOUNDTRACKS` holds five soundtracks and each page load picks one (`pickTrack`); the `SOUND` table gives each screen its theme and arrival effect. Call `music` only when the theme changes: one call makes the whole loop, and the loop restarts each time `music` is called.

Limits: a music loop can be up to 60 seconds, and a `beep` or `play` up to 5 seconds; longer ones stop the cart with an error. The player also drops more than eight effects in one second. Sound plays only after the viewer presses **Sound**: effects before then are dropped, and the music waits. Many viewers never press it, so a cart must work silent.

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
