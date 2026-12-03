//! Helpers shared by the measures integration tests.
use measures::Corpus;
use serde_json::Value;
use std::collections::HashMap;

/// The facts stream as rows, and each symbol's label by id.
pub fn facts(corpus: &Corpus) -> (Vec<Value>, HashMap<u64, Value>) {
    let mut out = Vec::new();
    let events = measures::facts::write(corpus, &mut out).unwrap();
    let rows: Vec<Value> = std::str::from_utf8(&out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let end = rows.last().unwrap();
    assert_eq!(end["row"], "end");
    assert_eq!(end["events"], events);
    let labels = rows
        .iter()
        .filter(|r| r["row"] == "symbol")
        .map(|r| (r["id"].as_u64().unwrap(), r["label"].clone()))
        .collect();
    (rows, labels)
}
