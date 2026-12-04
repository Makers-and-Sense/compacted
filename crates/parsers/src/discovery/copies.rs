use super::*;
use sha2::{Digest, Sha256};
use std::io::{BufWriter, Read, Write};

#[derive(Default)]
pub(super) struct Scratch(Option<PathBuf>);
impl Scratch {
    fn create(&mut self) -> io::Result<(File, PathBuf)> {
        if self.0.is_none() {
            let dir = env::temp_dir().join(format!("compacted-discovery-{}", uuid::Uuid::new_v4()));
            #[cfg_attr(not(unix), allow(unused_mut))]
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(&dir)?;
            self.0 = Some(dir);
        }
        let path = self
            .0
            .as_ref()
            .unwrap()
            .join(format!("{}.jsonl", uuid::Uuid::new_v4()));
        let mut options = fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        Ok((options.open(&path)?, path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if let Some(dir) = self.0.take() {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

fn prefix(long: &Path, short: &Path, mut remaining: u64) -> io::Result<bool> {
    let (mut a, mut b) = (File::open(long)?, File::open(short)?);
    let (mut x, mut y) = ([0; 32768], [0; 32768]);
    while remaining > 0 {
        let n = remaining.min(x.len() as u64) as usize;
        a.read_exact(&mut x[..n])?;
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
        remaining -= n as u64;
    }
    Ok(true)
}

// Preserve the occurrence count of identical native events *within* a file.
// Only compare keys across copies. Prefer the longest source's version of a shared row.
fn keyed(tool: &str, path: &Path) -> Result<Vec<([u8; 32], u32, String)>, ParseError> {
    let mut ord = HashMap::new();
    let mut rows = vec![];
    for line in BufReader::new(File::open(path)?).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let row = object(&line)?;
        let key = match tool {
            "pi" => string(&row, "id").map(|id| {
                format!(
                    "{}\0{id}\0{}",
                    kind(&row),
                    string(&row, "timestamp").unwrap_or("")
                )
            }),
            "claude" => string(&row, "uuid").map(|id| format!("{}\0{id}", kind(&row))),
            _ if kind(&row) == "session_meta" => {
                string(&row["payload"], "id").map(|id| format!("session_meta\0{id}"))
            }
            _ => None,
        };
        let hash: [u8; 32] = Sha256::digest(key.as_deref().unwrap_or(&line).as_bytes()).into();
        let count = ord.entry(hash).or_insert(0);
        rows.push((hash, *count, line));
        *count += 1;
    }
    Ok(rows)
}

pub(super) fn reconcile(
    tool: &str,
    paths: Vec<PathBuf>,
    scratch: &mut Scratch,
) -> Result<PathBuf, ParseError> {
    if paths.len() == 1 {
        return Ok(paths.into_iter().next().unwrap());
    }
    let mut copies = paths
        .into_iter()
        .map(|p| Ok((fs::metadata(&p)?.len(), p)))
        .collect::<io::Result<Vec<_>>>()?;
    copies.sort_by_key(|(n, _)| std::cmp::Reverse(*n)); // stable: live wins ties
    let primary = &copies[0].1;
    let mut union = None;
    for (size, p) in &copies[1..] {
        if prefix(primary, p, *size)? {
            continue;
        }
        if union.is_none() {
            union = Some(keyed(tool, primary)?);
        }
        let rows = union.as_mut().unwrap();
        let indices: HashMap<_, _> = rows
            .iter()
            .enumerate()
            .map(|(i, (key, n, _))| ((*key, *n), i))
            .collect();
        let mut additions = BTreeMap::new();
        let mut pending = vec![];
        for row in keyed(tool, p)? {
            if let Some(i) = indices.get(&(row.0, row.1)) {
                if !pending.is_empty() {
                    additions
                        .entry(*i)
                        .or_insert_with(Vec::new)
                        .append(&mut pending);
                }
            } else {
                pending.push(row)
            }
        }
        if !additions.is_empty() {
            let mut merged = vec![];
            for (i, row) in rows.drain(..).enumerate() {
                if let Some(mut more) = additions.remove(&i) {
                    merged.append(&mut more)
                }
                merged.push(row);
            }
            *rows = merged;
        }
        rows.append(&mut pending);
    }
    let Some(rows) = union else {
        return Ok(primary.clone());
    };
    let (f, path) = scratch.create()?;
    let mut w = BufWriter::new(f);
    for (_, _, line) in rows {
        writeln!(w, "{line}")?;
    }
    w.flush()?;
    Ok(path)
}
