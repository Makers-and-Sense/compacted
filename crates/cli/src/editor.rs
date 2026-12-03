//! The local editor: a page served from this computer only, on 127.0.0.1, where the author
//! writes an introduction and chooses parts to leave out, beside the year playing in the cart
//! player. Nothing reaches compacted.dev until they press Send, and then only the year with
//! left-out parts removed (see `compacted::prune`).
use super::{carried, open, upload};
use crate::Result;
use compacted::{Published, edits::Edits, player, prune};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
};

const PAGE: &str = include_str!("editor.html");
const SCRIPT: &str = include_str!("editor.js");
/// Largest request body: edits are at most a few dozen kilobytes.
const MAX_BODY: usize = 1 << 20;

/// How an editing session ended.
pub(super) enum Ended {
    /// Sent as a draft; the link where it is claimed and published.
    Sent(String),
    Closed,
}

struct Session {
    year: Published,
    edits: Edits,
    saved: PathBuf,
    site: String,
    host: String,
    root: String,
}

/// Serve the editor for the year saved in `page` until the author sends or closes it.
pub(super) fn run(page: &Path, year: Published, site: &str, browse: bool) -> Result<Ended> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    // A secret path, a fixed Host and a custom header keep other pages and programs out.
    let root = format!("/{}", uuid::Uuid::new_v4().simple());
    let saved = page.with_extension("edits.json");
    let edits = std::fs::read(&saved)
        .ok()
        .and_then(|b| serde_json::from_slice::<Edits>(&b).ok())
        .filter(|e| e.check().is_ok())
        .map(own)
        .unwrap_or_default();
    let mut s = Session {
        year,
        edits,
        saved,
        site: site.to_owned(),
        host: format!("127.0.0.1:{port}"),
        root,
    };
    let url = format!("http://{}{}/", s.host, s.root);
    println!(
        "Editor: {url}\nIt runs on this computer only. Close it there, or press Ctrl-C here, to stop without sending."
    );
    if browse && open(std::ffi::OsStr::new(&url)).is_err() {
        println!("Open that link in your browser.");
    }
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        match serve(&mut s, &mut stream) {
            Ok(Some(ended)) => return Ok(ended),
            Ok(None) => {}
            Err(e) => {
                let _ = reply(&mut stream, 500, "text/plain", e.to_string().as_bytes());
            }
        }
    }
    Ok(Ended::Closed)
}

struct Request {
    method: String,
    path: String,
    host: String,
    ours: bool,
    body: Vec<u8>,
}

fn read(stream: &mut TcpStream) -> Result<Request> {
    let mut r = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, path) = (
        parts.next().unwrap_or_default().to_owned(),
        parts.next().unwrap_or_default().to_owned(),
    );
    let (mut host, mut ours, mut length) = (String::new(), false, 0usize);
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            let value = value.trim();
            match name.trim().to_ascii_lowercase().as_str() {
                "host" => value.clone_into(&mut host),
                "x-compacted" => ours = value == "1",
                "content-length" => length = value.parse().unwrap_or(usize::MAX),
                _ => {}
            }
        }
    }
    if length > MAX_BODY {
        return Err("request too large".into());
    }
    let mut body = vec![0; length];
    r.read_exact(&mut body)?;
    Ok(Request {
        method,
        path,
        host,
        ours,
        body,
    })
}

fn reply(stream: &mut TcpStream, status: u16, kind: &str, body: &[u8]) -> std::io::Result<()> {
    reply_with(stream, status, kind, body, "")
}

fn reply_with(
    stream: &mut TcpStream,
    status: u16,
    kind: &str,
    body: &[u8],
    extra: &str,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        403 => "Forbidden",
        404 => "Not Found",
        422 => "Unprocessable Content",
        _ => "Error",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}

/// The year as it would be sent with these edits: left-out parts are removed.
fn trimmed(year: &Published, edits: &Edits) -> Result<Published> {
    let mut p: Published = serde_json::from_value(serde_json::to_value(year)?)?;
    prune::prune(&mut p, &edits.hidden);
    Ok(p)
}

fn serve(s: &mut Session, stream: &mut TcpStream) -> Result<Option<Ended>> {
    let req = read(stream)?;
    let Some(rest) = req.path.strip_prefix(&s.root) else {
        reply(stream, 404, "text/plain", b"Not found")?;
        return Ok(None);
    };
    let route = rest.split('?').next().unwrap_or_default();
    if req.host != s.host || (req.method != "GET" && !req.ours) {
        reply(stream, 403, "text/plain", b"Forbidden")?;
        return Ok(None);
    }
    match (req.method.as_str(), route) {
        ("GET", "/") => {
            let parts: Vec<Value> = prune::PARTS
                .iter()
                .map(|&p| json!({"name": p, "about": prune::describe(p)}))
                .collect();
            let data = json!({
                "year": s.year.year.year,
                "site": s.site,
                "parts": parts,
                "max": compacted::edits::MAX_TEXT,
                "edits": s.edits,
            });
            let page = PAGE
                .replace("{{DATA}}", &data.to_string().replace('<', "\\u003c"))
                .replace("{{ROOT}}", &s.root);
            reply_with(
                stream,
                200,
                "text/html; charset=utf-8",
                page.as_bytes(),
                "Content-Security-Policy: default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'unsafe-inline'; frame-ancestors 'none'; form-action 'none'\r\n",
            )?;
        }
        ("GET", "/preview") => {
            let intro = Some(s.edits.intro.as_str()).filter(|t| !t.trim().is_empty());
            let html =
                player::local_player_with(&trimmed(&s.year, &s.edits)?, intro, &s.edits.hidden)?;
            let csp = meta_csp(&html).ok_or("The player has no Content-Security-Policy.")?;
            reply_with(
                stream,
                200,
                "text/html; charset=utf-8",
                html.as_bytes(),
                &format!("Content-Security-Policy: {csp}; frame-ancestors 'self'\r\n"),
            )?;
        }
        ("GET", "/editor.js") => reply(stream, 200, "text/javascript", SCRIPT.as_bytes())?,
        ("PUT", "/edits") => {
            let edits: Edits = serde_json::from_slice(&req.body)?;
            if let Err(why) = edits.check() {
                reply(stream, 422, "text/plain", why.as_bytes())?;
                return Ok(None);
            }
            let edits = own(edits);
            save(&s.saved, &edits)?;
            s.edits = edits;
            reply(stream, 204, "text/plain", b"")?;
        }
        ("POST", "/summary") => {
            let p = trimmed(&s.year, &s.edits)?;
            let body = json!({"site": s.site, "sent": carried(&p)}).to_string();
            reply(stream, 200, "application/json", body.as_bytes())?;
        }
        ("POST", "/send") => {
            let p = trimmed(&s.year, &s.edits)?;
            match upload(&p, &s.edits, &s.site) {
                Ok(url) => {
                    reply(
                        stream,
                        200,
                        "application/json",
                        json!({"url": url}).to_string().as_bytes(),
                    )?;
                    return Ok(Some(Ended::Sent(url)));
                }
                Err(e) => reply(stream, 502, "text/plain", e.to_string().as_bytes())?,
            }
        }
        ("POST", "/close") => {
            reply(stream, 204, "text/plain", b"")?;
            return Ok(Some(Ended::Closed));
        }
        _ => reply(stream, 404, "text/plain", b"Not found")?,
    }
    Ok(None)
}

/// Keep the author's choices next to the page, so editing again starts where they left off.
fn save(path: &Path, edits: &Edits) -> Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(&serde_json::to_vec(edits)?)?;
    Ok(())
}

/// The edits this editor makes: an introduction and parts left out. Older saved edits named
/// sections by title: titles that stood for a part become that part (`prune::legacy_part`),
/// and titles of sections without data of their own stay as they are, so compacted.dev still
/// leaves them out (`CartYear::hide`). Only keys nobody recognizes are dropped. Older notes and
/// share-card picks no longer exist in `Edits`.
fn own(mut e: Edits) -> Edits {
    let mut keep = prune::parts(&e.hidden);
    keep.extend(
        e.hidden
            .iter()
            // A title that became its part above stays only as the part, so unticking the part
            // in the editor brings it back.
            .filter(|k| prune::is_legacy_title(k) && prune::legacy_part(k).is_none())
            .cloned(),
    );
    e.hidden = keep;
    e
}

/// The policy a page sets in its Content-Security-Policy meta tag.
fn meta_csp(html: &str) -> Option<&str> {
    const OPEN: &str = r#"<meta http-equiv="Content-Security-Policy" content=""#;
    let rest = &html[html.find(OPEN)? + OPEN.len()..];
    Some(&rest[..rest.find('"')?])
}
