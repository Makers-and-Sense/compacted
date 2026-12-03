//! An author's choices for a published page: an introduction, the parts left out (their data
//! is removed before sending, see `prune`), and the cart the page plays. Older drafts may also
//! carry section notes or a share-card pick; those fields are ignored.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Longest introduction, in characters.
pub const MAX_TEXT: usize = 4000;
/// Most keys left out, and the longest key, in characters.
pub const MAX_HIDDEN: usize = 64;
pub const MAX_KEY: usize = 64;

#[derive(Default, Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Edits {
    #[serde(default)]
    pub intro: String,
    /// Parts left out (`prune::PARTS`).
    #[serde(default)]
    pub hidden: BTreeSet<String>,
    /// Cart the published page plays: the hash of a cart stored on compacted.dev, or the
    /// built-in default when absent.
    #[serde(default)]
    pub cart: Option<String>,
}

impl Edits {
    pub fn check(&self) -> Result<(), &'static str> {
        if self.intro.chars().count() > MAX_TEXT {
            return Err("Keep the introduction under 4,000 characters.");
        }
        if self.hidden.len() > MAX_HIDDEN {
            return Err("Too many parts left out.");
        }
        if self.hidden.iter().any(|k| k.chars().count() > MAX_KEY) {
            return Err("A part left out has too long a name.");
        }
        if self.cart.as_ref().is_some_and(|h| {
            h.len() != 64
                || !h
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        }) {
            return Err("That cart link is not right.");
        }
        Ok(())
    }
}

/// Escape text for HTML.
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_drafts_still_parse_and_checks_hold() {
        let e: Edits = serde_json::from_str(
            r#"{"intro":"hi","notes":{"Day by day":"n"},"hidden":["skills"],"card":"tokens"}"#,
        )
        .unwrap();
        assert_eq!(e.intro, "hi");
        assert!(e.check().is_ok());
        let bad = Edits {
            cart: Some("ABC".into()),
            ..Edits::default()
        };
        assert!(bad.check().is_err());
        // Keys are part names or older section titles: short.
        let long = |n: usize| Edits {
            hidden: ["x".repeat(n)].into(),
            ..Edits::default()
        };
        assert!(long(64).check().is_ok() && long(65).check().is_err());
        let many = Edits {
            hidden: (0..65).map(|i| i.to_string()).collect(),
            ..Edits::default()
        };
        assert!(many.check().is_err());
        let intro = |n: usize| Edits {
            intro: "é".repeat(n),
            ..Edits::default()
        };
        assert!(intro(MAX_TEXT).check().is_ok() && intro(MAX_TEXT + 1).check().is_err());
        assert_eq!(esc("<a href='x'>&"), "&lt;a href=&#39;x&#39;&gt;&amp;");
    }
}
