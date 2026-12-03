# Compacted carts

`compacted` writes your year as a cart on a little fantasy console: one offline HTML file, `compacted-YEAR.html`. The page is a cart, and anyone (or their agent) can remix it.

In the player, **Play my year** pages through the cart every six seconds until you press anything. **The real numbers** shows the same year as plain tables. **Remix this cart** opens the code: edit it and press Run. **Save cart** saves a `.cart.png`, and **Load cart** (or dropping a PNG) plays someone else's cart on your year. **Load year** takes another player file or a `compacted.year/1` JSON file. Press **Sound** to hear the cart's music and effects. A page made by an older version of compacted has no cart year in it; make it again with the latest compacted.

## Making a cart

Ask your coding agent, or do it yourself with the `compacted` command alone; no checkout needed:

```sh
npx compacted cart new my.cart.js --name "Night Shift" --author "@you"   # start from the default cart
npx compacted cart check my.cart.js    # run it on 25 years, empty and extreme ones included
npx compacted cart pack my.cart.js     # writes my.cart.png, the cart with its code inside
```

Drop `my.cart.png` on any Compacted player to play it on your year, or submit it at [compacted.dev/carts/new](https://compacted.dev/carts/new). `npx compacted cart unpack their.cart.png` gets a cart's code back out to remix it. The [compacted-cart skill](../../../skills/compacted-cart/SKILL.md) is the full guide for agents.

A cart is one JavaScript file defining `_init()`, `_update()` (30 times a second) and `_draw()`, after its tags (`// name:`, `// author:`, `// remix-of: NAME by AUTHOR`). It runs on a 256×144 screen with 16 colours (0–15) and a 3×5 font.

| Call | Does |
|---|---|
| `cls(c)` `pset(x,y,c)` `pget(x,y)` | clear, set, read a pixel |
| `line` `rect` `rectfill(x0,y0,x1,y1,c)` | lines and boxes (inclusive corners) |
| `circ` `circfill(x,y,r,c)` | circles |
| `print(s,x,y,c,scale)` `textw(s,scale)` | text, its width in pixels |
| `btn(i)` `btnp(i)` | held, pressed this frame: 0 ← 1 → 2 ↑ 3 ↓ 4 Z 5 X |
| `beep(n,len,wave)` `play([n…],step,wave)` | play a note or phrase once; `null` rests |
| `music(tracks,step)` `music()` | play a score on a seamless loop, or stop it |
| `t()` `frame` `rnd(n)` `flr` `mid(a,b,c)` | time in seconds, frame count, helpers |

Keys work on the screen and on the page around it. On touch, a tap on the left third is ←, on the right third →, in the middle Z; a swipe left is →, a swipe right ←.

The font is uppercase ASCII plus `· × → ← … — ★ ♥`. Anything else prints `?`, so drop accents first (the default cart's `up()` does) and keep names short (`fit()`).

## Adding music

Put the score in the cart's JavaScript. **Remix this cart** edits it, and **Save cart** keeps it in the PNG. No audio files are needed.

```js
music([
  { wave: 'square', notes: [0, 3, 7, null, [10, 2], null, 7, null] },
  { wave: 'triangle', volume: 0.08, notes: [-12, null, -12, null, -10, null, -10, null] },
], 0.125);
```

`step` is the number of seconds between notes (default 0.12). A number is the pitch in semitones above middle C. Use a negative number for a lower pitch, `null` for a rest, or `[pitch, steps]` to change how long a note rings. The longest track sets the loop length; shorter tracks rest until the loop comes around. Each track defaults to `wave: 'square'` and `volume: 0.05`. Other waves are `triangle`, `sawtooth`, `sine`, and `noise` (which ignores pitch).

Call `music` at the top of the cart or in `_init()`. Call it again to replace the score, not on each frame. A loop can be up to 60 seconds and a `beep` or `play` up to 5; longer ones stop the cart with an error. Sound plays only after the viewer presses **Sound**, so a cart must also work silent. For a complete example, paste [Night Shift](night-shift.music.js) below an existing cart's code.

The default cart has five 80s-rock soundtracks in `SOUNDTRACKS`; two are holiday ones, built on public-domain carols with sleigh bells. Each time the page opens, the cart picks one at random. Each soundtrack has two themes made by `band()`: `open` for the opening and the end, and `year` for the year's screens.

| Soundtrack | `open` | `year` |
|---|---|---|
| Arena rock | an anthem in E at 128 BPM | a road song in A at 152 BPM |
| Metal | a half-time anthem in E minor at 112 BPM | a galloping riff with a double kick at 168 BPM |
| Synth rock | a keyboard-stab anthem in A at 120 BPM | a driving riff in D at 144 BPM |
| Holiday rock | God Rest Ye Merry Gentlemen as an anthem in E minor at 120 BPM | Jingle Bells in D at 160 BPM |
| Carol metal | the Carol of the Bells ostinato over a falling bass at 132 BPM | Deck the Halls in G at 150 BPM |

The `SOUND` table names the theme and the arrival effect for each screen:

| Screens | Music | Effect on arriving |
|---|---|---|
| The title | `open` | none |
| The year: months to models | `year` | a page-turn blip |
| Clubs, What stood out | `year` | a fanfare instead of the blip |
| Receipts, Coverage | none: the music drops out for the fine print | a page-turn blip |
| The end | `open` again | a closing chord |

To always use one soundtrack, make `pickTrack` return it. The cart calls `music` only when the theme changes, so a page turn within a phase keeps the loop going. Pressing **Sound** starts the current screen's theme; pressing it again silences the music and effects.

## `Y`, the year

`Y` is the year, frozen. It is the only data a cart ever sees: totals and short lists, no session IDs, prompts, paths or project names. Its schema is `compacted.year/1`, defined by `CartYear` in [`../src/cart.rs`](../src/cart.rs); fields are only ever added. [`fixtures/year.json`](fixtures/year.json) is a real example.

| Field | Is |
|---|---|
| `year`, `made` | the calendar year, and the UTC day it was counted (`YYYY-MM-DD`); later days have no data yet |
| `login` | whose page this is (`null` when no account was named) |
| `tokens.{total,input,cache_read,cache_write,output}` | logged tokens this year |
| `tokens.by_month[12]`, `tokens.by_day[365 or 366]`, `tokens.billion_days` | tokens by month and by UTC day, January 1 first |
| `sessions`, `projects`, `prompt_days`, `prompts` | counts |
| `hour_of_week[168]`, `placed_by_commit` | prompts by local hour, Monday 00:00 first; the share placed by a nearby commit's time zone |
| `lines.{added,removed,files,formats}` | edits agents requested; `formats` is `[format, lines added]` |
| `commits`, `pushes` | commit and push commands run |
| `crew`, `models`, `mechanisms` | `[name, sessions or tokens]`, biggest first; `models` is empty when left out |
| `skills[]` | `{name, sessions, new, first, pace}`; a name the page does not show is `""`; empty when left out |
| `multi_agent`, `child_sessions`, `median_tokens` | sessions that handed work to agents; `[multi-agent, other]` median session tokens |
| `subagents.{share_by_month[12],delegations_by_month[12],adopted}` | share of each month's sessions with subagents, 0 to 1 |
| `parallel.{prompts,during,days,sessions,peak}` | prompts sent while switching sessions; `peak` is `[sessions, day]` or `null` |
| `records.{longest_streak,streak_end,most_sessions_day,biggest_session,biggest_day}` | personal records; pairs are `[n, day]` or `null` |
| `receipts.{commit,by_saved_id,github_day,self_reported}` | sessions by strongest evidence; `null` when not checked |
| `coverage` | `[agent, first day of its history here]` |
| `claude_pruned`, `claude_keep_days` | Claude Code may have deleted older transcripts |
| `github` | `{logins, by_day, total, public_totals}` or `null` |
| `left_out` | what the author left out of their page: parts (`skills`, `models`, `parallel`, `lines`, `subagents`, `hours`, `github`, whose data is already gone) and `days`, `months`, `growth`, `records`, `crew`, `clubs`, whose data is cleared; skip screens about them. Empty on the author's own computer |

Any list can be empty and any count can be zero. Divide with care.

## Checking a cart

```sh
node crates/compacted/cart/check.mjs
```

The harness runs the runtime and the default cart without a browser on 25 years: a heavy year, one session on one day, all-zero tokens, leap years, a year in progress, no GitHub, empty lists, huge numbers, unicode names, no prompts and more, plus the real `CartYear` in `fixtures/year.json`, the same year with every section an older page could leave out (`fixtures/hidden-year.json`, as compacted.dev builds it), years with `left_out` set or days and months cleared, and compacted.dev's invented sample year, [`sample-year.json`](sample-year.json). Those with something left out must skip its screens. It visits every scene for 200 frames and fails on an exception, a blank scene, text off the screen, or `NaN`, `undefined` or `[object Object]` on screen. `cargo test -p compacted` fails when the fixtures are out of date; `UPDATE_CART_FIXTURE=1 cargo test -p compacted` writes them again.

## Why a stranger's cart is safe to run on your year

- The cart runs in an `about:srcdoc` frame with `sandbox="allow-scripts"`, from a `blob:` script, so no page needs inline scripts for it. It has an opaque origin, so it cannot read the player, cookies or storage, and it cannot open popups, submit forms, download files or navigate the top page.
- The CSP is `default-src 'none'` with `connect-src 'none'` in the frame. Fetch, WebSocket, beacons and images from elsewhere are all refused, so nothing a cart sees can leave the computer.
- The player's own CSP has `frame-src 'none'`, so the frame itself cannot be navigated anywhere, not even to the page's own site with data in the address; the request is never sent. If the frame ever loads a second document, the player stops the cart.
- The player accepts messages only from the screen's window, checks them, and never puts cart or year data into the page as HTML.
- Camera, microphone, location, clipboard and similar features are denied with `allow`.
- [`escape-test.cart.js`](escape-test.cart.js) is a hostile cart that tries each way out and shows the result: paste it into **Remix this cart** and press Run. It tries everything, including calling compacted.dev's API and sending the top page to `/me`. Last it navigates its own screen away with your token count in the address (on compacted.dev to `/screen?leak=…`, from a file on disk to another site), and the player stops it.

On compacted.dev the screen is the same `about:srcdoc` frame. It loads the runtime from `/static/runtime.js` and its own policy names only that file and `blob:` as scripts, with `connect-src 'none'` and images only from `data:` and `blob:`, so it reaches neither the site nor anywhere else. The page around it, whose policy the screen inherits, allows no frames.

A cart can still draw anything, including numbers that are not in `Y`. Treat what a cart shows as art; the data is self-reported, and **The real numbers** shows what `Y` holds.

## Credits

The player, not the cart, shows who made the cart and what it was remixed from. A saved cart is a 320×420 PNG: a label with the screen, the name, the author and "remix of …", plus the code and the credit chain, deflated and hidden in the low two bits of each pixel's red, green and blue. Remixing a loaded cart adds the previous cart to the chain. The chain is self-reported too: anyone can rewrite it, but the default path keeps it.

## How the file is put together

`player::local_player` in [`../src/player.rs`](../src/player.rs) fills [`player.html`](player.html) with [`player.css`](player.css), [`player.js`](player.js), [`runtime.js`](runtime.js) and both carts, and two JSON blocks: `player-config` (the screen mode, the `CartYear`, the cart, and the title and trust line around the screen) and `compacted-data` (the published year that `compacted publish` sends). compacted.dev serves the same `player.js`, `player.css` and `runtime.js` as static files, with `"screen": {"kind": "srcdoc", "runtime": "/static/runtime.js"}` (`player::hosted_player`, `player::RUNTIME_SRC`). A saved page from compacted.dev is `player::offline_player`: srcdoc mode, the page's cart in `config.cart`, no `compacted-data`. `player::local_player_with` adds the author's introduction above the screen, for the local editor's preview.

A page without `player-config` mounts the player itself: `window.compactedPlayer.mount(config)` takes a config of the same shape and returns `{snap, cart, isDefault, play, playDefault}`: `snap()` resolves to the screen's 256×144 palette indices, `cart()` is a copy of the running cart, and `play(cart)` checks and plays one. With a config block, the player mounts at once and `mount()` returns the same object. Each time a cart starts, the player fires `compacted-cart` on `document`. Before answering a snapshot the runtime draws once, so an off-screen screen (which the browser does not animate) still gives its current picture.
