//! A collection-level, private vocabulary; never part of a draft or an event row.
use super::*;
use regex::Regex;
use std::{collections::BTreeMap, sync::LazyLock};

const LIMIT: usize = 50;
const K1: f64 = 1.2;
const B: f64 = 0.75;
// Frozen English stopwords (Glasgow/sklearn) plus the conversational fillers used in the experiment.
const STOP: &str =
    "a about above across after afterwards again against all almost alone along already also
although always am among amongst amoungst amount an and another any anyhow anyone anything
anyway anywhere are around as at back be became because become becomes becoming been before
beforehand behind being below beside besides between beyond bill both bottom but by call can
cannot cant co con could couldnt cry de describe detail do don't done down due during each eg
eight either eleven else elsewhere empty enough etc even ever every everyone everything
everywhere except few fifteen fifty fill find fire first five for former formerly forty found
four from front full further get give go going had has hasnt have he hence her here hereafter
hereby herein hereupon hers herself him himself his how however hundred i i'll i'm ie if in inc
indeed interest into is it it's its itself just keep last latter latterly least less let's like
ltd made many may me meanwhile might mill mine more moreover most mostly move much must my
myself name namely need neither never nevertheless next nine no nobody none noone nor not
nothing now nowhere of off often ok okay on once one only onto or other others otherwise our
ours ourselves out over own part per perhaps please put rather re really same see seem seemed
seeming seems serious several she should show side since sincere six sixty so some somehow
someone something sometime sometimes somewhere still such sure system take ten than thank
thanks that that's the their them themselves then thence there thereafter thereby therefore
therein thereupon these they thick thin third this those though three through throughout thru
thus to together too top toward towards twelve twenty two un under until up upon us very via
want was we we've well were what what's whatever when whence whenever where whereafter whereas
whereby wherein whereupon wherever whether which while whither who whoever whole whom whose why
will with within without would yeah yep yes yet you you're your yours yourself yourselves";
static STOPS: LazyLock<Vec<&str>> = LazyLock::new(|| STOP.split_ascii_whitespace().collect());
static NOT_PROSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"[\r\n\x0b\x0c\x1c-\x1e\x{85}\x{2028}\x{2029}<>{}\[\]`|\\;/=]|(?:^|\s)(?:\$|\#|--\w|@\w)|\b\w+[._]\w+\b|\b[A-Za-z]+\(\)|\b(?:INFO|DEBUG|TRACE|WARN|ERROR)\b|^["!]|^(?i:(?:system(?: reminder)?|assistant|tool(?: result)?|user|developer)\s*:|(?:git|cargo|npm|npx|pnpm|bun|python3?|pip|uv|node|cd|ls|cat|sudo|gh|curl|brew|echo|export|chmod|mkdir|tmux)\s+(?:[-./]|\w+)(?:\s|$))"#).unwrap()
});
static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b[\pL\p{Nl}\p{No}]+(?:['’][\pL\p{Nl}\p{No}]+)*\b").unwrap());

#[derive(Default)]
struct Document {
    messages: usize,
    tokens: usize,
    length: usize,
    counts: BTreeMap<String, usize>,
}
impl Document {
    fn observe(&mut self, text: &str, times: usize) {
        let text = text.trim();
        if NOT_PROSE.is_match(text) {
            return;
        }
        let before = self.tokens;
        for m in WORD.find_iter(text) {
            self.tokens += times;
            let term = m.as_str().to_lowercase().replace('’', "'");
            if term.chars().nth(1).is_none() || STOPS.binary_search(&term.as_str()).is_ok() {
                continue;
            }
            self.length += times;
            *self.counts.entry(term).or_default() += times;
        }
        if self.tokens != before {
            self.messages += times;
        }
    }
}

#[derive(Default)]
struct Term {
    mentions: usize,
    sessions: usize,
    bm: f64,
    tf: f64,
    tf_rank: usize,
}

/// One all-time ranking, then one per UTC calendar year. A year row counts only
/// submissions dated in that year; a session qualifies there with two of them.
pub(super) fn collect(corpus: &Corpus) -> Vec<Value> {
    let year =
        |ms: i64| chrono::DateTime::from_timestamp_millis(ms).map(|t| chrono::Datelike::year(&t));
    let mut years = std::collections::BTreeSet::new();
    for s in corpus.sessions() {
        for (_, times) in &s.matched_typed_inputs {
            years.extend(times.iter().filter_map(|&t| year(t)));
        }
    }
    let mut rows = vec![rank(corpus, "all", |_| true)];
    for y in years {
        rows.push(rank(corpus, &y.to_string(), |t| year(t) == Some(y)));
    }
    rows
}

fn rank(corpus: &Corpus, period: &str, within: impl Fn(i64) -> bool) -> Value {
    let docs: Vec<_> = corpus
        .sessions()
        .iter()
        .filter_map(|session| {
            let mut d = Document::default();
            for (raw, times) in &session.matched_typed_inputs {
                let n = times.iter().filter(|&&t| within(t)).count();
                if n > 0 {
                    d.observe(raw, n);
                }
            }
            (d.messages >= 2).then_some(d)
        })
        .collect();
    let n = docs.len() as f64;
    let scored_tokens = docs.iter().map(|d| d.length).sum::<usize>();
    let mut vocab = BTreeMap::<&str, Term>::new();
    for d in &docs {
        for (w, count) in &d.counts {
            let term = vocab.entry(w).or_default();
            term.mentions += count;
            term.sessions += 1;
        }
    }
    for d in docs.iter().filter(|d| d.length > 0) {
        let relative_length = d.length as f64 * n / scored_tokens as f64;
        let mut weights = Vec::with_capacity(d.counts.len());
        let (mut bm_sq, mut tf_sq) = (0., 0.);
        for (w, &count) in &d.counts {
            let df = vocab[w.as_str()].sessions as f64;
            let f = count as f64;
            let bm = ((n - df + 0.5) / (df + 0.5)).ln_1p() * f * (K1 + 1.)
                / (f + K1 * (1. - B + B * relative_length));
            let tf = (1. + f.ln()) * (1. + ((n + 1.) / (df + 1.)).ln());
            weights.push((w, bm, tf));
            bm_sq += bm * bm;
            tf_sq += tf * tf;
        }
        let (bm_norm, tf_norm) = (bm_sq.sqrt(), tf_sq.sqrt());
        for (w, bm, tf) in weights {
            let t = vocab.get_mut(w.as_str()).unwrap();
            t.bm += bm / bm_norm;
            t.tf += tf / tf_norm;
        }
    }
    let mut ranked: Vec<_> = vocab.into_iter().collect();
    ranked.sort_unstable_by(|(a, x), (b, y)| y.tf.total_cmp(&x.tf).then(a.cmp(b)));
    for (i, (_, t)) in ranked.iter_mut().enumerate() {
        t.tf_rank = i + 1;
    }
    ranked.sort_unstable_by(|(a, x), (b, y)| y.bm.total_cmp(&x.bm).then(a.cmp(b)));
    let terms:Vec<_>=ranked.into_iter().take(LIMIT).enumerate().map(|(i,(word,t))|json!({"rank":i+1,"word":word,"mentions":t.mentions,"sessions":t.sessions,"bm25":t.bm,"tfidf":t.tf,"tfidf_rank":t.tf_rank})).collect();
    json!({"row":"prompt_words","period":period,"method":"bm25-session-l2-v1","source":"claude-code-typed-ledger","limit":LIMIT,"k1":K1,"b":B,"sessions":docs.len(),"messages":docs.iter().map(|d|d.messages).sum::<usize>(),"tokens":docs.iter().map(|d|d.tokens).sum::<usize>(),"scored_tokens":scored_tokens,"terms":terms})
}
