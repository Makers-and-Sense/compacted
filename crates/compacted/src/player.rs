//! The cart player: the year as a fantasy-console cartridge. The local file is one offline page
//! with the player, the console runtime, the default cart and the year as `compacted.year/1`.
//! compacted.dev serves the same player script, style and runtime as static files. The screen is
//! an `about:srcdoc` frame in both: on compacted.dev it loads `/static/runtime.js` (`RUNTIME_SRC`).
use super::{Published, cart::CartYear, github::Contributions};
use serde::{Deserialize, Serialize};

/// The console runtime. It runs inside the sandboxed screen frame, never in the player.
pub const RUNTIME_JS: &str = include_str!("../cart/runtime.js");
/// The trusted player around the screen. Reads `#player-config`, `#cart-default`,
/// `#cart-escape` and, in the local file, `#cart-runtime`.
pub const PLAYER_JS: &str = include_str!("../cart/player.js");
pub const PLAYER_CSS: &str = include_str!("../cart/player.css");
/// The cart a year plays when no other cart is chosen.
pub const DEFAULT_CART_JS: &str = include_str!("../cart/default.cart.js");
/// A hostile cart that tries every way out of the console and reports what was blocked.
pub const ESCAPE_TEST_CART_JS: &str = include_str!("../cart/escape-test.cart.js");

/// An invented `compacted.year/1` for `@sample`: what compacted.dev plays carts on.
pub const SAMPLE_YEAR_JSON: &str = include_str!("../cart/sample-year.json");

const TEMPLATE: &str = include_str!("../cart/player.html");

/// Where compacted.dev serves `RUNTIME_JS`; its screens load it from there.
pub const RUNTIME_SRC: &str = "/static/runtime.js";

/// A cart as the player plays and saves it. Serialized compactly in this field order, it is the
/// canonical form compacted.dev hashes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Cart {
    pub name: String,
    pub author: String,
    /// The carts this one was remixed from, oldest first.
    pub forked_from: Vec<Credit>,
    pub code: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Credit {
    pub name: String,
    pub author: String,
}

/// `<script type="application/json" id="player-config">`.
#[derive(Serialize)]
struct Config<'a> {
    screen: Screen,
    year: &'a CartYear,
    /// None: the default cart.
    cart: Option<&'a Cart>,
    frame: &'a Frame,
}

/// The screen is always an `about:srcdoc` frame. `runtime` is where its runtime is loaded from;
/// without it, the runtime is inline (`#cart-runtime`).
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Screen {
    Srcdoc {
        #[serde(skip_serializing_if = "Option::is_none")]
        runtime: Option<&'static str>,
    },
}

/// The words around the screen, shown as text.
#[derive(Serialize, Default, Debug)]
pub struct Frame {
    pub title: Option<String>,
    pub intro: Option<String>,
    pub trust: Option<String>,
}

/// JSON that is safe inside a `<script>` block.
fn script_json<T: Serialize>(v: &T) -> serde_json::Result<String> {
    Ok(serde_json::to_string(v)?.replace('<', "\\u003c"))
}

fn accounts(g: &Contributions) -> String {
    if g.logins.len() == 1 {
        format!("the GitHub account {}", g.named())
    } else {
        format!("the GitHub accounts {}", g.named())
    }
}

/// The trust line of a page published on compacted.dev by `author`, the GitHub account that
/// signed in to publish it. The activity itself is always self-reported.
pub fn hosted_trust(p: &Published, author: &str) -> String {
    match &p.github {
        Some(g) if g.logins.iter().any(|l| l.eq_ignore_ascii_case(author)) => {
            let others = if g.logins.len() > 1 {
                format!(
                    " The page also names {}; only @{author} is confirmed.",
                    accounts(g)
                )
            } else {
                String::new()
            };
            format!(
                "Trust mark: account confirmed. @{author} signed in with GitHub to publish this page.{others} The activity comes from their own logs and is not independently verified."
            )
        }
        Some(g) => format!(
            "Trust mark: claimed. This page names {}; it was published by @{author}.",
            accounts(g)
        ),
        None => format!(
            "Trust mark: unverified. Published by @{author}, who signed in with GitHub; the activity comes from their own logs."
        ),
    }
}

/// The local player: one self-contained, offline HTML file playing the default cart on this year.
/// It also carries the published year in `#compacted-data`, so `compacted publish` can send
/// it (see `embedded`).
pub fn local_player(p: &Published) -> serde_json::Result<String> {
    local_player_with(p, None, &std::collections::BTreeSet::new())
}

/// The local player as the local editor previews a draft: the author's introduction above the
/// screen (a blank one shows none), and the year as compacted.dev will show it with `hidden`
/// left out (see `CartYear::shown`). The embedded published year is the one given.
pub fn local_player_with(
    p: &Published,
    intro: Option<&str>,
    hidden: &std::collections::BTreeSet<String>,
) -> serde_json::Result<String> {
    let year = if hidden.is_empty() {
        CartYear::new(p, None)
    } else {
        let mut copy: Published = serde_json::from_value(serde_json::to_value(p)?)?;
        CartYear::shown(&mut copy, hidden, None)
    };
    let title = match &year.login {
        Some(login) => format!("@{login} · {}", year.year),
        None => format!("Your {}", year.year),
    };
    // Nothing here is checked by anyone but the person who ran it.
    let trust = match &p.github {
        Some(g) => format!(
            "Trust mark: claimed. This page names {}; nobody has confirmed it is yours. Publishing at compacted.dev confirms the account you sign in with. Made on your computer from your local history; nothing was uploaded.",
            accounts(g)
        ),
        None => "Trust mark: unverified. No account is attached to this page. Made on your computer from your local history; nothing was uploaded.".to_owned(),
    };
    let frame = Frame {
        title: Some(title),
        intro: intro
            .map(str::trim)
            .filter(|i| !i.is_empty())
            .map(str::to_owned),
        trust: Some(trust),
    };
    let data = format!(
        r#"<script type="application/json" id="compacted-data">{}</script>"#,
        script_json(p)?
    );
    offline(&year, None, &frame, &data)
}

/// A published page as a file to keep: one self-contained, offline HTML file playing `cart`, or
/// the default cart, on this year. Unlike the local file it carries no published year.
pub fn offline_player(
    year: &CartYear,
    cart: Option<&Cart>,
    frame: &Frame,
) -> serde_json::Result<String> {
    offline(year, cart, frame, "")
}

fn offline(
    year: &CartYear,
    cart: Option<&Cart>,
    frame: &Frame,
    data: &str,
) -> serde_json::Result<String> {
    let config = script_json(&Config {
        screen: Screen::Srcdoc { runtime: None },
        year,
        cart,
        frame,
    })?;
    let slots = [
        ("%%PLAYER_CSS%%", PLAYER_CSS),
        ("%%PLAYER_CONFIG%%", &config),
        ("%%RUNTIME_JS%%", RUNTIME_JS),
        ("%%DEFAULT_CART_JS%%", DEFAULT_CART_JS),
        ("%%ESCAPE_TEST_CART_JS%%", ESCAPE_TEST_CART_JS),
        ("%%PLAYER_JS%%", PLAYER_JS),
        ("%%COMPACTED_DATA%%", data),
    ];
    let mut out =
        String::with_capacity(TEMPLATE.len() + slots.iter().map(|(_, v)| v.len()).sum::<usize>());
    let mut rest = TEMPLATE;
    // Fill each slot once, in template order; filled text is never scanned again.
    for (slot, value) in slots {
        let (head, tail) = rest
            .split_once(slot)
            .expect("player.html has every slot, in order");
        out.push_str(head);
        out.push_str(value);
        rest = tail;
    }
    out.push_str(rest);
    Ok(out)
}

/// What a hosted player plays: the year, the cart (None: the default) and the words around it.
pub struct Play<'a> {
    pub year: &'a CartYear,
    pub cart: Option<&'a Cart>,
    pub frame: &'a Frame,
}

/// The player for a compacted.dev page: the player's own markup with `lead` at the start of its
/// `<main>` and `extra` at the end, and the blocks `player.js` reads. The screen loads
/// `RUNTIME_SRC`.
/// The page links `/static/player.css` and runs `/static/player.js` itself. Without `play`, the
/// page's script mounts the player later with a config of the same shape.
pub fn hosted_player(
    play: Option<&Play<'_>>,
    lead: &str,
    extra: &str,
) -> serde_json::Result<String> {
    let body = TEMPLATE
        .split_once("<body>\n")
        .and_then(|(_, b)| b.split_once(r#"<script type="application/json" id="player-config">"#))
        .expect("player.html has a body before its config")
        .0;
    let (top, rest) = body.split_once("<main>").expect("player.html has a main");
    let (main, footer) = rest
        .split_once("</main>")
        .expect("player.html closes its main");
    let mut out = String::with_capacity(
        body.len()
            + lead.len()
            + extra.len()
            + DEFAULT_CART_JS.len()
            + ESCAPE_TEST_CART_JS.len()
            + 32_768,
    );
    out.push_str(top);
    out.push_str("<main>");
    out.push_str(lead);
    out.push_str(main);
    out.push_str(extra);
    out.push_str("</main>");
    out.push_str(footer);
    if let Some(p) = play {
        out.push_str(r#"<script type="application/json" id="player-config">"#);
        out.push_str(&script_json(&Config {
            screen: Screen::Srcdoc {
                runtime: Some(RUNTIME_SRC),
            },
            year: p.year,
            cart: p.cart,
            frame: p.frame,
        })?);
        out.push_str("</script>\n");
    }
    for (id, src) in [
        ("cart-default", DEFAULT_CART_JS),
        ("cart-escape", ESCAPE_TEST_CART_JS),
    ] {
        out.push_str(&format!(r#"<script type="text/plain" id="{id}">"#));
        out.push_str(src);
        out.push_str("</script>\n");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SCHEMA, Year, embedded, github::Contributions};
    use serde_json::{Value, json};

    /// A small year with a bit of everything, for the player test and the cart harness fixture.
    fn fixture() -> Published {
        let mut y = Year::new(2026);
        y.row(json!({"row":"symbol","id":1,"label":"claude-opus-5"}));
        for (s, harness) in [(7, "pi"), (8, "claude-code"), (9, "codex")] {
            y.row(json!({"row":"session","session":s,"harness":harness,"project":s,"child_sessions":u64::from(s == 7)}));
        }
        for (s, t, n) in [
            (7, "2026-03-01T10:00:00Z", 2_000_000_000u64),
            (7, "2026-03-02T10:00:00Z", 5),
            (8, "2026-03-02T10:10:00Z", 40_000),
            (9, "2026-03-02T10:20:00Z", 7),
            (8, "2026-11-20T23:00:00Z", 1_200_000_000),
        ] {
            y.row(json!({"row":"event","session":s,"utc":t,"role":"user"}));
            y.row(json!({"row":"event","session":s,"utc":t,"role":"assistant","model":1,
                "tokens":{"fresh_input":n,"cache_read":0,"cache_write":0,"output":0},
                "activity":["commit_command"],
                "artifacts":[{"operation":"edit","file":s,"format":"Rust","line_delta":{"added":3,"removed":1}}]}));
        }
        for (name, first, n) in [
            ("code-review", "2025-05-01T00:00:00Z", 9),
            ("plan", "2026-04-02T00:00:00Z", 6),
            ("débogage", "2026-08-09T00:00:00Z", 5),
            ("tdd", "2026-02-01T00:00:00Z", 1),
        ] {
            y.skills.insert(name.into(), (first.into(), n));
        }
        // A commit at UTC beside each prompt places it at UTC, so the fixture is the same in
        // every time zone the tests run in.
        let mut zones: Vec<(i64, i32)> = [
            "2026-03-01T10:00:00Z",
            "2026-03-02T10:00:00Z",
            "2026-11-20T23:00:00Z",
        ]
        .iter()
        .map(|t| {
            (
                chrono::DateTime::parse_from_rfc3339(t).unwrap().timestamp(),
                0,
            )
        })
        .collect();
        zones.sort_unstable();
        y.localize(&zones);
        let made = chrono::DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z")
            .unwrap()
            .to_utc();
        let derived = y.derive(made.date_naive());
        let days = (1..=30)
            .map(|d| {
                (
                    chrono::NaiveDate::from_ymd_opt(2026, 3, d).unwrap(),
                    d as u64 % 4,
                )
            })
            .collect();
        Published {
            schema: SCHEMA,
            year: y,
            derived,
            github: Some(Contributions {
                logins: vec!["octocat".into()],
                days,
                public_totals: None,
            }),
            made,
        }
    }

    fn block<'a>(html: &'a str, id: &str) -> &'a str {
        let open = format!(r#"<script type="application/json" id="{id}">"#);
        let rest = &html[html.find(&open).unwrap() + open.len()..];
        &rest[..rest.find("</script>").unwrap()]
    }

    #[test]
    fn the_player_carries_its_config_the_saved_year_and_a_closed_csp() {
        let p = fixture();
        let html = local_player(&p).unwrap();
        let config: Value = serde_json::from_str(block(&html, "player-config")).unwrap();
        assert_eq!(config["screen"], json!({"kind":"srcdoc"}));
        assert!(config["cart"].is_null());
        assert_eq!(config["frame"]["title"], "@octocat · 2026");
        assert!(
            config["frame"]["trust"]
                .as_str()
                .unwrap()
                .starts_with("Trust mark: claimed.")
        );
        let year: CartYear = serde_json::from_value(config["year"].clone()).unwrap();
        assert_eq!(year, CartYear::new(&p, None));
        // The saved year reads back exactly as `compacted publish` reads it.
        let saved = embedded(&html).unwrap();
        assert_eq!(saved, script_json(&p).unwrap());
        assert!(serde_json::from_str::<Published>(saved).is_ok());
        assert!(html.ends_with("</script></body>\n</html>\n"));
        assert!(html.contains(
            r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline' blob:; style-src 'unsafe-inline'; img-src data: blob:; frame-src 'none'; connect-src 'none'; form-action 'none'; base-uri 'none'">"#
        ));
        assert!(!html.contains("%%"), "every slot is filled");

        let with = local_player_with(&p, Some("  Hello </script>\n"), &Default::default()).unwrap();
        let config: Value = serde_json::from_str(block(&with, "player-config")).unwrap();
        assert_eq!(config["frame"]["intro"], "Hello </script>");
        assert_eq!(embedded(&with), embedded(&html));
        let blank = local_player_with(&p, Some(" "), &Default::default()).unwrap();
        assert!(serde_json::from_str::<Value>(block(&blank, "player-config")).unwrap()["frame"]["intro"].is_null());
        // A title with no part of its own is applied to the preview, not to the year sent.
        let hidden = ["Day by day".to_owned()].into();
        let days = local_player_with(&p, None, &hidden).unwrap();
        let config: Value = serde_json::from_str(block(&days, "player-config")).unwrap();
        assert!(
            config["year"]["tokens"]["by_day"]
                .as_array()
                .unwrap()
                .iter()
                .all(|v| v == 0)
        );
        assert_eq!(embedded(&days), embedded(&html));
    }

    /// Sources sit inside `<script>` blocks as they are, so none may close or confuse one, and
    /// none may contain the saved-year marker that `embedded` looks for.
    #[test]
    fn sources_are_safe_to_inline() {
        for (name, src) in [
            ("runtime.js", RUNTIME_JS),
            ("player.js", PLAYER_JS),
            ("default.cart.js", DEFAULT_CART_JS),
            ("escape-test.cart.js", ESCAPE_TEST_CART_JS),
        ] {
            let lower = src.to_lowercase();
            assert!(
                !lower.contains("</script") && !lower.contains("<!--"),
                "{name}"
            );
            assert!(!src.contains(r#"id="compacted-data">"#), "{name}");
            assert!(
                !src.contains("http://") && !src.contains("https://"),
                "{name}"
            );
        }
    }

    #[test]
    fn the_sample_year_is_a_cart_year_for_sample() {
        let y: CartYear = serde_json::from_str(SAMPLE_YEAR_JSON).unwrap();
        assert_eq!(
            (y.schema.as_str(), y.login.as_deref()),
            (crate::cart::CART_SCHEMA, Some("sample"))
        );
        assert_eq!(y.tokens.by_day.len(), 365);
    }

    #[test]
    fn hosted_players_read_the_screen_from_the_site_and_offline_ones_carry_everything() {
        let p = fixture();
        let year = CartYear::new(&p, Some("octocat"));
        let cart = Cart {
            name: "Mine".into(),
            author: "me".into(),
            forked_from: vec![],
            code: "function _draw(){cls(1)} // </script><b>".into(),
        };
        let frame = Frame {
            title: Some("@octocat · 2026".into()),
            intro: Some("<hi>".into()),
            trust: Some(hosted_trust(&p, "OctoCat")),
        };
        let play = Play {
            year: &year,
            cart: Some(&cart),
            frame: &frame,
        };
        let html = hosted_player(Some(&play), "<p>lead</p>", "<p>extra</p>").unwrap();
        assert!(html.contains("<main><p>lead</p>"));
        let config: Value = serde_json::from_str(block(&html, "player-config")).unwrap();
        assert_eq!(
            config["screen"],
            json!({"kind":"srcdoc","runtime":"/static/runtime.js"})
        );
        assert_eq!(config["cart"]["code"], cart.code.as_str());
        assert!(!html.contains("</script><b>") && !html.contains("<hi>"));
        assert!(html.contains("<p>extra</p></main>") && html.contains(r#"id="cart-escape""#));
        assert!(
            !html.contains("<script>")
                && !html.contains("<style>")
                && !html.contains("cart-runtime")
        );
        assert!(
            frame
                .trust
                .as_deref()
                .unwrap()
                .starts_with("Trust mark: account confirmed. @OctoCat")
        );
        assert!(
            hosted_trust(&p, "other")
                .starts_with("Trust mark: claimed. This page names the GitHub account")
        );
        // Without a year, the page mounts the player itself.
        assert!(
            !hosted_player(None, "", "")
                .unwrap()
                .contains("player-config")
        );

        let file = offline_player(&year, Some(&cart), &frame).unwrap();
        let config: Value = serde_json::from_str(block(&file, "player-config")).unwrap();
        assert_eq!(config["screen"], json!({"kind":"srcdoc"}));
        assert_eq!(config["cart"]["name"], "Mine");
        assert!(embedded(&file).is_none() && !file.contains("%%"));
    }

    /// Every section title a page made before the cart player could leave out.
    pub(crate) const LEGACY_TITLES: [&str; 14] = [
        "Your skill set",
        "The models doing the lifting",
        "Running in parallel",
        "What got written",
        "Your agents got agents",
        "When you work",
        "Shipping alongside · GitHub @octocat",
        "Day by day",
        "Month by month",
        "Personal records",
        "Your crew",
        "Clubs you’re in",
        "How far you came",
        "The billion-a-month club",
    ];

    /// `cart/fixtures/year.json` is real `CartYear` output, for `node cart/check.mjs`, and
    /// `cart/fixtures/hidden-year.json` the same year with every older section title left out,
    /// as compacted.dev builds it. Run with `UPDATE_CART_FIXTURE=1` to write them again after
    /// the schema grows.
    #[test]
    fn the_cart_fixtures_are_current() {
        let mut hidden = fixture();
        let keys = LEGACY_TITLES.map(String::from).into();
        crate::prune::prune(&mut hidden, &crate::prune::parts(&keys));
        let mut left = CartYear::new(&hidden, None);
        for k in &keys {
            left.hide(k);
        }
        for (file, year) in [
            ("year.json", CartYear::new(&fixture(), None)),
            ("hidden-year.json", left),
        ] {
            let path = format!("{}/cart/fixtures/{file}", env!("CARGO_MANIFEST_DIR"));
            let json = serde_json::to_string(&year).unwrap() + "\n";
            if std::env::var_os("UPDATE_CART_FIXTURE").is_some() {
                std::fs::write(&path, &json).unwrap();
            }
            assert_eq!(
                std::fs::read_to_string(&path).unwrap_or_default(),
                json,
                "run UPDATE_CART_FIXTURE=1 cargo test -p compacted"
            );
        }
    }
}
