use super::*;
use rusqlite::{Connection, params_from_iter, types::Value as Sql};

// Native primary keys and revision times allow live and backed-up projections to be
// reconciled before parsing. Only these fixed tables and columns are ever copied.
const TABLES: &[(&str, &[&str])] = &[
    ("session", &["id", "directory", "parent_id", "time_updated"]),
    (
        "session_v2",
        &[
            "id",
            "directory",
            "parent_id",
            "fork_session_id",
            "time_updated",
        ],
    ),
    (
        "message",
        &["id", "session_id", "time_created", "data", "time_updated"],
    ),
    (
        "part",
        &[
            "id",
            "message_id",
            "session_id",
            "time_created",
            "data",
            "time_updated",
        ],
    ),
    (
        "session_message",
        &[
            "id",
            "session_id",
            "type",
            "seq",
            "time_created",
            "data",
            "time_updated",
        ],
    ),
];

pub(super) fn locations(
    home: &Path,
    backups: &[PathBuf],
) -> Result<(Vec<PathBuf>, Vec<PathBuf>), ParseError> {
    let base = configured("XDG_DATA_HOME", home.join(".local/share")).join("opencode");
    let mut dbs = vec![];
    for entry in children(&base)? {
        let p = entry.path();
        if entry.file_type()?.is_file()
            && p.extension().is_some_and(|e| e == "db")
            && p.file_stem()
                .and_then(|n| n.to_str())
                .is_some_and(|s| s == "opencode" || s.starts_with("opencode-"))
        {
            dbs.push(p)
        }
    }
    let mut extracts = vec![];
    for b in backups {
        for name in ["database-extract", "local-database-extract"] {
            let tables = b.join("opencode").join(name).join("tables");
            if regular(&tables.join("session.jsonl"))? || regular(&tables.join("session_v2.jsonl"))?
            {
                extracts.push(tables);
            }
        }
    }
    Ok((dbs, extracts))
}

pub(super) fn read(home: &Path, backups: &[PathBuf]) -> Result<Vec<ParseOutput>, ParseError> {
    let (dbs, extracts) = locations(home, backups)?;
    if extracts.is_empty() {
        match dbs.as_slice() {
            [] => return Ok(vec![]),
            [p] => return parse(&mut sqlite(p)?),
            _ => {}
        }
    }
    // An unnamed temporary SQLite database is private and SQLite removes it on close.
    let mut merged = Connection::open("")?;
    let tx = merged.transaction()?;
    let mut live = Vec::new();
    for p in dbs {
        let c = sqlite(&p)?;
        c.execute_batch("BEGIN")?;
        live.push(c);
    }
    for &(name, cols) in TABLES {
        let schema = cols
            .iter()
            .map(|c| match *c {
                "id" => "id TEXT PRIMARY KEY".to_owned(),
                "time_updated" | "time_created" | "seq" => format!("{c} INTEGER"),
                _ => format!("{c} TEXT"),
            })
            .collect::<Vec<_>>()
            .join(",");
        tx.execute(&format!("CREATE TABLE {name}({schema})"), [])?;
        let values = vec!["?"; cols.len()].join(",");
        let updates = cols[1..]
            .iter()
            .map(|c| format!("{c}=excluded.{c}"))
            .collect::<Vec<_>>()
            .join(",");
        let mut insert=tx.prepare(&format!("INSERT INTO {name} VALUES({values}) ON CONFLICT(id) DO UPDATE SET {updates} WHERE coalesce(excluded.time_updated,0)>coalesce(time_updated,0)"))?;
        for db in &live {
            if !table(db, name)? {
                continue;
            }
            let available = db
                .prepare(&format!("PRAGMA table_info({name})"))?
                .query_map([], |r| r.get::<_, String>(1))?
                .collect::<rusqlite::Result<BTreeSet<_>>>()?;
            let select = cols
                .iter()
                .map(|c| if available.contains(*c) { *c } else { "NULL" })
                .collect::<Vec<_>>()
                .join(",");
            let mut stmt = db.prepare(&format!("SELECT {select} FROM {name}"))?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let vals = (0..cols.len())
                    .map(|i| row.get_ref(i).map(rusqlite::types::ToSqlOutput::Borrowed))
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                insert.execute(params_from_iter(vals))?;
            }
        }
        for dir in &extracts {
            let p = dir.join(format!("{name}.jsonl"));
            if !regular(&p)? {
                continue;
            }
            for rec in records(&p)? {
                let r = rec?;
                if string(&r, "id").is_none() {
                    return Err(ParseError::Schema("backup database row has no ID"));
                }
                let vals = cols
                    .iter()
                    .map(|c| match &r[*c] {
                        Value::String(s) => Ok(Sql::Text(s.clone())),
                        Value::Number(n) => n
                            .as_i64()
                            .map(Sql::Integer)
                            .ok_or(ParseError::Schema("invalid database integer")),
                        Value::Null => Ok(Sql::Null),
                        _ if *c == "data" => Ok(Sql::Text(r[*c].to_string())),
                        _ => Err(ParseError::Schema("invalid database column")),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                insert.execute(params_from_iter(vals))?;
            }
        }
    }
    tx.execute_batch("CREATE INDEX msgs ON message(session_id,time_created,id);CREATE INDEX parts ON part(session_id,message_id,time_created,id);CREATE INDEX v2 ON session_message(session_id,seq);")?;
    tx.commit()?;
    drop(live);
    parse(&mut merged)
}

fn parse(db: &mut Connection) -> Result<Vec<ParseOutput>, ParseError> {
    let tx = db.transaction()?;
    let mut out = vec![];
    let mut ids = BTreeSet::new();
    if table(&tx, "session_v2")? && table(&tx, "session_message")? {
        let mut v2=tx.prepare("SELECT id FROM session_v2 WHERE EXISTS(SELECT 1 FROM session_message WHERE session_id=session_v2.id) ORDER BY id")?;
        for r in v2.query_map([], |r| r.get::<_, String>(0))? {
            let id = r?;
            if let Some(p) = opencode::v2::parse(&tx, &id)? {
                ids.insert(id);
                out.push(p);
            }
        }
    }
    if table(&tx, "session")? {
        let mut v1 = tx.prepare("SELECT id FROM session ORDER BY id")?;
        for r in v1.query_map([], |r| r.get::<_, String>(0))? {
            let id = r?;
            if !ids.contains(&id) {
                out.push(opencode::parse_v1(&tx, &id)?);
            }
        }
    }
    Ok(out)
}
