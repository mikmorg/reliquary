//! A look at the beginning of a file that is not a picture: the first lines of
//! a letter, the first rows of a table, the list of what a zip file holds.
//!
//! Made on this computer, only for the one item a person has opened, and not
//! kept. It never decides anything. Files can be damaged, enormous or made to
//! cause trouble, so every step reads a limited amount and gives up quietly.

use anyhow::{Result, bail};
use reliquary_common::kinds::{self, Kind, ext};
use serde_json::{Value, json};
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;

const CHARS: usize = 4_000;
const ROWS: usize = 30;
const COLS: usize = 8;
const CELL: usize = 60;
const NAMES: usize = 40;
/// The most that is unpacked from inside a file.
const INSIDE: u64 = 4 << 20;

/// Is the beginning shown as text, rather than as a picture?
pub fn is_text(name: &str) -> bool {
    matches!(
        ext(name).as_str(),
        "txt" | "md" | "csv" | "tsv" | "rtf" | "html" | "htm" | "tex" | "ics" | "vcf" | "ged" | "qif" | "eml" | "emlx" | "mbox" | "mbx" | "docx" | "docm" | "dotx"
            | "odt" | "ott" | "odp" | "pptx" | "ppsx" | "xlsx" | "xlsm" | "ods" | "zip" | "tar" | "tgz" | "gpx" | "kml" | "epub"
    ) || name.to_lowercase().ends_with(".tar.gz")
        // an unknown kind may well be text; its first bytes tell
        || (Kind::of(name) == Kind::Other && kinds::about(name).is_none())
}

/// What to show. `form` says how: text, table, list, mail or none.
pub fn at(p: &Path, name: &str) -> Value {
    if locked(p, name) {
        return json!({"form": "none", "locked": true});
    }
    let v = look(p, name).ok().filter(|v| ["text", "rows", "files"].iter().any(|k| v[k].as_str().is_some_and(|t| !t.trim().is_empty()) || v[k].as_array().is_some_and(|a| !a.is_empty())));
    v.unwrap_or_else(|| json!({"form": "none"}))
}

fn look(p: &Path, name: &str) -> Result<Value> {
    Ok(match ext(name).as_str() {
        "docx" | "docm" | "dotx" => text(office(p, &["word/document.xml"], "w:t", &["w:p", "w:br", "w:tr"], "w:tab")?),
        "pptx" | "ppsx" => text(office(p, &["ppt/slides/slide1.xml", "ppt/slides/slide2.xml", "ppt/slides/slide3.xml"], "a:t", &["a:p", "a:br"], "")?),
        "odt" | "ott" | "odp" => text(office(p, &["content.xml"], "office:body", &["text:p", "text:h", "text:line-break", "table:table-row"], "text:tab")?),
        "xlsx" | "xlsm" => table(xlsx(p)?),
        "ods" => table(ods(p)?),
        "csv" | "tsv" => table(csv(&start(File::open(p)?)?)),
        "eml" | "emlx" => mail(&raw(File::open(p)?, 512 << 10)?),
        "mbox" | "mbx" => mailbox(&raw(File::open(p)?, 2 << 20)?)?,
        "html" | "htm" => text(html(&start(File::open(p)?)?)),
        "rtf" => text(rtf(&start(File::open(p)?)?)),
        "zip" => zip_list(p)?,
        "epub" => epub(p)?,
        "tar" => tar_list(File::open(p)?)?,
        "tgz" => tar_list(flate2::read::GzDecoder::new(BufReader::new(File::open(p)?)))?,
        "gz" if name.to_lowercase().ends_with(".tar.gz") => tar_list(flate2::read::GzDecoder::new(BufReader::new(File::open(p)?)))?,
        _ if is_text(name) => text(start(File::open(p)?)?),
        _ => bail!("nothing to show"),
    })
}

/// Can it only be opened with a password? The archive keeps the file, but
/// nobody can keep the password for them, so it is worth saying.
fn locked(p: &Path, name: &str) -> bool {
    let e = ext(name);
    if e == "pdf" {
        return pdf(p, 64).is_err_and(|x| x == Pdf::Locked);
    }
    if ["docx", "docm", "xlsx", "xlsm", "pptx", "ppsx"].contains(&e.as_str()) {
        // these are zip files; with a password they are wrapped in the older format
        return File::open(p).and_then(|f| raw(f, 4)).is_ok_and(|b| b == [0xD0, 0xCF, 0x11, 0xE0]);
    }
    e == "zip" && File::open(p).ok().and_then(|f| zip::ZipArchive::new(BufReader::new(f)).ok()).is_some_and(|mut z| (0..z.len().min(20)).any(|i| z.by_index_raw(i).is_ok_and(|x| x.encrypted())))
}

fn text(t: String) -> Value {
    // no more than one empty line at a time, nothing trailing
    let mut out = String::new();
    let mut empty = 0;
    let mut more = false;
    for l in t.lines() {
        let l: String = l.trim_end().chars().filter(|c| !c.is_control() || *c == '\t').take(CHARS).collect();
        empty = if l.trim().is_empty() { empty + 1 } else { 0 };
        if empty > 1 || (out.is_empty() && empty > 0) {
            continue;
        }
        if out.len() + l.len() > CHARS {
            out.extend(l.chars().take(CHARS.saturating_sub(out.len())));
            more = true;
            break;
        }
        out.push_str(&l);
        out.push('\n');
    }
    json!({"form": "text", "text": out.trim_end(), "more": more})
}

fn table(mut rows: Vec<Vec<String>>) -> Value {
    let more = rows.len() > ROWS || rows.iter().any(|r| r.len() > COLS);
    rows.truncate(ROWS);
    for r in &mut rows {
        r.truncate(COLS);
        while r.last().is_some_and(|c| c.trim().is_empty()) {
            r.pop();
        }
        for c in r.iter_mut() {
            if c.chars().count() > CELL {
                *c = c.chars().take(CELL - 1).chain(['…']).collect();
            }
        }
    }
    while rows.last().is_some_and(|r| r.is_empty()) {
        rows.pop();
    }
    let wide = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    for r in &mut rows {
        r.resize(wide, String::new());
    }
    json!({"form": "table", "rows": rows, "more": more})
}

// ---------------------------------------------------------------- plain text

fn raw(r: impl Read, most: u64) -> std::io::Result<Vec<u8>> {
    let mut b = vec![];
    r.take(most).read_to_end(&mut b)?;
    Ok(b)
}
/// The beginning of a text file, in whichever of the usual encodings.
fn start(f: File) -> Result<String> {
    let b = raw(f, 64 << 10)?;
    if let Some(t) = decode16(&b) {
        return Ok(t);
    }
    if b.contains(&0) {
        bail!("not text");
    }
    Ok(decode(&b, ""))
}
fn decode16(b: &[u8]) -> Option<String> {
    let u = |f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>());
    match b {
        [0xFF, 0xFE, ..] => Some(u(u16::from_le_bytes)),
        [0xFE, 0xFF, ..] => Some(u(u16::from_be_bytes)),
        _ => None,
    }
}
/// UTF-8 if it is that, otherwise what Windows used before.
fn decode(b: &[u8], charset: &str) -> String {
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
    match std::str::from_utf8(b) {
        Ok(t) => return t.into(),
        // cut off in the middle of a letter
        Err(e) if e.valid_up_to() + 4 > b.len() => return String::from_utf8_lossy(&b[..e.valid_up_to()]).into(),
        Err(_) if charset.eq_ignore_ascii_case("utf-8") => return String::from_utf8_lossy(b).into(),
        Err(_) => {}
    }
    const HIGH: [char; 32] = [
        '€', ' ', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', ' ', 'Ž', ' ', ' ', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', ' ', 'ž', 'Ÿ',
    ];
    b.iter().map(|&c| if (0x80..0xA0).contains(&c) { HIGH[c as usize - 0x80] } else { c as char }).collect()
}

fn csv(t: &str) -> Vec<Vec<String>> {
    let head = t.lines().next().unwrap_or("");
    let sep = *[',', ';', '\t'].iter().max_by_key(|s| head.matches(**s).count()).unwrap();
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                cell.push('"');
                it.next();
            }
            '"' => quoted = !quoted,
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                if rows.len() > ROWS {
                    return rows;
                }
            }
            '\r' => {}
            c if c == sep && !quoted => row.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    row.push(cell);
    rows.push(row);
    rows
}

fn rtf(t: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    let mut skip: Option<usize> = None; // inside a group that is not text, such as the fonts
    let b: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            '{' => depth += 1,
            '}' => {
                if skip == Some(depth) {
                    skip = None;
                }
                depth = depth.saturating_sub(1);
            }
            '\\' => {
                i += 1;
                match b.get(i) {
                    Some('\'') => {
                        let h: String = b.iter().skip(i + 1).take(2).collect();
                        if let (Ok(v), None) = (u8::from_str_radix(&h, 16), skip) {
                            out.push_str(&decode(&[v], ""));
                        }
                        i += 2;
                    }
                    Some('*') => {
                        skip.get_or_insert(depth);
                    }
                    Some(c) if c.is_ascii_alphabetic() => {
                        let s = i;
                        while b.get(i).is_some_and(|c| c.is_ascii_alphabetic()) {
                            i += 1;
                        }
                        let word: String = b[s..i].iter().collect();
                        let n = i;
                        while b.get(i).is_some_and(|c| c.is_ascii_digit() || *c == '-') {
                            i += 1;
                        }
                        let arg: i32 = b[n..i].iter().collect::<String>().parse().unwrap_or(0);
                        match word.as_str() {
                            "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" | "header" | "footer" | "object" => {
                                skip.get_or_insert(depth);
                            }
                            "par" | "line" | "sect" | "page" | "row" if skip.is_none() => out.push('\n'),
                            "tab" | "cell" if skip.is_none() => out.push('\t'),
                            "u" if skip.is_none() => {
                                out.extend(char::from_u32((if arg < 0 { arg + 65536 } else { arg }) as u32));
                                i += 1; // the stand-in for programs that do not know the letter
                                if b.get(i - 1) == Some(&' ') { i += 1 }
                                if b.get(i - 1) == Some(&'\\') { i += 3 }
                                continue;
                            }
                            _ => {}
                        }
                        if b.get(i) != Some(&' ') {
                            continue;
                        }
                    }
                    Some(c) if skip.is_none() && "{}\\".contains(*c) => out.push(*c),
                    Some('~') if skip.is_none() => out.push(' '),
                    _ => {}
                }
            }
            '\r' | '\n' => {}
            c if skip.is_none() => out.push(c),
            _ => {}
        }
        i += 1;
    }
    out
}

// ---------------------------------------------------------------- markup

enum Bit<'a> {
    Open(&'a str, &'a str, bool),
    Close(&'a str),
    Text(&'a str),
}
/// Just enough reading of XML and HTML for a preview: tags, and what is between.
fn bits(t: &str) -> impl Iterator<Item = Bit<'_>> {
    let mut rest = t;
    std::iter::from_fn(move || {
        loop {
            if rest.is_empty() {
                return None;
            }
            let Some(r) = rest.strip_prefix('<') else {
                let n = rest.find('<').unwrap_or(rest.len());
                let (a, b) = rest.split_at(n);
                rest = b;
                return Some(Bit::Text(a));
            };
            if let Some(c) = r.strip_prefix("!--") {
                rest = c.find("-->").map(|n| &c[n + 3..]).unwrap_or("");
                continue;
            }
            let n = r.find('>')?;
            let tag = &r[..n];
            rest = &r[n + 1..];
            if tag.starts_with(['!', '?']) {
                continue;
            }
            if let Some(c) = tag.strip_prefix('/') {
                return Some(Bit::Close(c.trim()));
            }
            let alone = tag.ends_with('/');
            let tag = tag.trim_end_matches('/');
            let (name, more) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
            return Some(Bit::Open(name, more, alone));
        }
    })
}
fn attr<'a>(more: &'a str, name: &str) -> Option<&'a str> {
    let i = more.match_indices(name).find(|(i, _)| (*i == 0 || more.as_bytes()[i - 1].is_ascii_whitespace()) && more[i + name.len()..].starts_with("=\""))?.0;
    more[i + name.len() + 2..].split('"').next()
}
fn unescape(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|x| x.1 == ';').map(|x| x.0);
        let ch = end.and_then(|e| {
            let w = &rest[1..e];
            Some(match w {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                _ => {
                    let n = w.strip_prefix('#')?;
                    char::from_u32(n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?)?
                }
            })
        });
        match (ch, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

fn html(t: &str) -> String {
    let mut out = String::new();
    let mut skip = 0;
    for b in bits(t) {
        match b {
            Bit::Open(n, _, alone) => {
                let n = n.to_ascii_lowercase();
                if !alone && ["script", "style", "head", "svg"].contains(&n.as_str()) {
                    skip += 1;
                }
                if ["p", "br", "div", "tr", "li", "h1", "h2", "h3", "h4", "table"].contains(&n.as_str()) && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            Bit::Close(n) => {
                if ["script", "style", "head", "svg"].contains(&n.to_ascii_lowercase().as_str()) {
                    skip = (skip - 1).max(0);
                }
            }
            Bit::Text(t) if skip == 0 => {
                let t = unescape(t);
                if t.starts_with(char::is_whitespace) && !out.ends_with(char::is_whitespace) {
                    out.push(' ');
                }
                out.push_str(&t.split_whitespace().collect::<Vec<_>>().join(" "));
                if t.ends_with(char::is_whitespace) && !out.ends_with(char::is_whitespace) {
                    out.push(' ');
                }
            }
            _ => {}
        }
    }
    out
}

fn part<R: Read + Seek>(z: &mut zip::ZipArchive<R>, name: &str) -> Result<String> {
    let f = z.by_name(name)?;
    Ok(String::from_utf8_lossy(&raw(f, INSIDE)?).into_owned())
}
fn open_zip(p: &Path) -> Result<zip::ZipArchive<BufReader<File>>> {
    Ok(zip::ZipArchive::new(BufReader::new(File::open(p)?))?)
}

/// Text from the parts of an office file: what stands inside `within`, with a
/// new line at the end of each of `lines`.
fn office(p: &Path, parts: &[&str], within: &str, lines: &[&str], tab: &str) -> Result<String> {
    let mut z = open_zip(p)?;
    let mut out = String::new();
    for (i, name) in parts.iter().enumerate() {
        let Ok(x) = part(&mut z, name) else {
            if i == 0 { bail!("no text") } else { break }
        };
        let mut inside = false;
        for b in bits(&x) {
            match b {
                Bit::Open(n, more, alone) => {
                    if n == within && !alone {
                        inside = true;
                    } else if n == tab {
                        out.push('\t');
                    } else if n == "text:s" {
                        let k = attr(more, "text:c").and_then(|v| v.parse().ok()).unwrap_or(1usize);
                        out.extend(std::iter::repeat_n(' ', k.min(40)));
                    } else if alone && lines.contains(&n) {
                        out.push('\n');
                    }
                }
                Bit::Close(n) => {
                    if n == within {
                        inside = false;
                    } else if lines.contains(&n) {
                        out.push('\n');
                    }
                }
                Bit::Text(t) if inside => out.push_str(&unescape(t)),
                _ => {}
            }
            if out.len() > CHARS * 2 {
                return Ok(out);
            }
        }
        out.push('\n');
    }
    Ok(out)
}

/// The first sheet of a spreadsheet. Excel keeps dates as a number of days, so
/// the formats have to be read as well to tell them apart.
fn xlsx(p: &Path) -> Result<Vec<Vec<String>>> {
    let mut z = open_zip(p)?;
    let mut shared: Vec<String> = vec![];
    if let Ok(x) = part(&mut z, "xl/sharedStrings.xml") {
        let mut inside = false;
        for b in bits(&x) {
            match b {
                Bit::Open("si", _, alone) => {
                    shared.push(String::new());
                    inside = !alone && inside;
                }
                Bit::Open("t", _, false) => inside = true,
                Bit::Open("rPh", ..) => inside = false,
                Bit::Close("t") => inside = false,
                Bit::Text(t) if inside => {
                    if let Some(l) = shared.last_mut() {
                        l.push_str(&unescape(t));
                    }
                }
                _ => {}
            }
        }
    }
    let mut dates: Vec<bool> = vec![];
    if let Ok(x) = part(&mut z, "xl/styles.xml") {
        let mut own: Vec<u32> = vec![];
        let mut cells = false;
        for b in bits(&x) {
            match b {
                Bit::Open("numFmt", a, _) => {
                    let code = attr(a, "formatCode").unwrap_or("").to_lowercase();
                    if code.contains("yy") || code.contains("d/m") || code.contains("mmm") {
                        own.extend(attr(a, "numFmtId").and_then(|v| v.parse::<u32>().ok()));
                    }
                }
                Bit::Open("cellXfs", ..) => cells = true,
                Bit::Close("cellXfs") => cells = false,
                Bit::Open("xf", a, _) if cells => {
                    let id = attr(a, "numFmtId").and_then(|v| v.parse().ok()).unwrap_or(0);
                    dates.push((14..=17).contains(&id) || id == 22 || own.contains(&id));
                }
                _ => {}
            }
        }
    }
    let x = part(&mut z, "xl/worksheets/sheet1.xml")?;
    let mut rows: Vec<Vec<String>> = vec![];
    let (mut kind, mut date, mut inside) = ("", false, false);
    for b in bits(&x) {
        match b {
            Bit::Open("row", ..) => {
                if rows.len() > ROWS {
                    break;
                }
                rows.push(vec![]);
            }
            Bit::Open("c", a, _) => {
                let Some(r) = rows.last_mut() else { continue };
                // "C7" is the third column: empty cells are not written down
                let col = attr(a, "r").map(|r| r.bytes().take_while(u8::is_ascii_uppercase).fold(0usize, |n, c| n.saturating_mul(26) + (c - b'A') as usize + 1));
                let at = col.filter(|c| *c > 0).map_or(r.len(), |c| c - 1).min(COLS);
                r.resize((at + 1).max(r.len()), String::new());
                kind = attr(a, "t").unwrap_or("");
                date = attr(a, "s").and_then(|s| s.parse::<usize>().ok()).and_then(|s| dates.get(s).copied()).unwrap_or(false);
            }
            Bit::Open("v" | "t", _, false) => inside = true,
            Bit::Close("v" | "t") => inside = false,
            Bit::Text(t) if inside => {
                let v = match kind {
                    "s" => t.trim().parse::<usize>().ok().and_then(|i| shared.get(i).cloned()).unwrap_or_default(),
                    "b" => if t == "1" { "yes" } else { "no" }.into(),
                    "" | "n" => number(t, date),
                    _ => unescape(t),
                };
                if let Some(c) = rows.last_mut().and_then(|r| r.last_mut()) {
                    c.push_str(&v);
                }
            }
            _ => {}
        }
    }
    Ok(rows)
}
fn number(t: &str, date: bool) -> String {
    let Ok(n) = t.trim().parse::<f64>() else { return t.into() };
    if date && (1.0..2_958_466.0).contains(&n) {
        // counted from the end of 1899, with a leap day in 1900 that never was
        return crate::views::day((n as i64 - 25_569) * 86_400);
    }
    // 0.1 + 0.2 is stored with all its digits
    let s = format!("{n:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn ods(p: &Path) -> Result<Vec<Vec<String>>> {
    let x = part(&mut open_zip(p)?, "content.xml")?;
    let mut rows: Vec<Vec<String>> = vec![];
    let (mut inside, mut times) = (false, 1);
    for b in bits(&x) {
        match b {
            Bit::Close("table:table") => break,
            Bit::Open("table:table-row", ..) => {
                if rows.len() > ROWS {
                    break;
                }
                rows.push(vec![]);
            }
            Bit::Open("table:table-cell" | "table:covered-table-cell", a, alone) => {
                let Some(r) = rows.last_mut() else { continue };
                times = attr(a, "table:number-columns-repeated").and_then(|v| v.parse().ok()).unwrap_or(1usize).min(COLS + 1);
                r.push(String::new());
                if alone {
                    r.extend(std::iter::repeat_n(String::new(), times - 1));
                }
            }
            Bit::Close("table:table-cell") => {
                if let Some(r) = rows.last_mut() {
                    let v = r.last().cloned().unwrap_or_default();
                    r.extend(std::iter::repeat_n(v, times - 1));
                }
            }
            Bit::Open("text:p", _, false) => inside = true,
            Bit::Close("text:p") => inside = false,
            Bit::Text(t) if inside => {
                if let Some(c) = rows.last_mut().and_then(|r| r.last_mut()) {
                    c.push_str(&unescape(t));
                }
            }
            _ => {}
        }
    }
    Ok(rows)
}

fn epub(p: &Path) -> Result<Value> {
    let mut z = open_zip(p)?;
    let c = part(&mut z, "META-INF/container.xml")?;
    let opf = bits(&c).find_map(|b| if let Bit::Open("rootfile", a, _) = b { attr(a, "full-path").map(String::from) } else { None });
    let x = part(&mut z, &opf.unwrap_or_default())?;
    let mut on = "";
    let mut t = String::new();
    for b in bits(&x) {
        match b {
            Bit::Open(n @ ("dc:title" | "dc:creator" | "dc:description"), _, false) => on = n,
            Bit::Close(_) => on = "",
            Bit::Text(s) if !on.is_empty() => {
                t.push_str(&html(&unescape(s)));
                t.push('\n');
            }
            _ => {}
        }
    }
    Ok(text(t))
}

// ---------------------------------------------------------------- packed files

fn list(of: Option<usize>, files: Vec<(String, u64)>) -> Value {
    json!({"form": "list", "of": of, "files": files.iter().map(|(n, s)| json!({"name": n, "size": s})).collect::<Vec<_>>()})
}
fn zip_list(p: &Path) -> Result<Value> {
    let mut z = open_zip(p)?;
    let all: Vec<usize> = (0..z.len()).filter(|i| z.name_for_index(*i).is_some_and(|n| !n.ends_with('/'))).collect();
    let files = all.iter().take(NAMES).filter_map(|i| z.by_index_raw(*i).ok().map(|f| (f.name().to_string(), f.size()))).collect();
    Ok(list(Some(all.len()), files))
}
fn tar_list(r: impl Read) -> Result<Value> {
    // to find the next name everything before it has to be unpacked
    let mut t = tar::Archive::new(r.take(64 << 20));
    let mut v = vec![];
    for e in t.entries()? {
        let Ok(e) = e else { return Ok(list(None, v)) };
        if e.header().entry_type().is_file() {
            if v.len() == NAMES {
                return Ok(list(None, v));
            }
            v.push((e.path()?.to_string_lossy().into_owned(), e.size()));
        }
    }
    Ok(list(Some(v.len()), v))
}

// ---------------------------------------------------------------- email

type Heads = Vec<(String, String)>;
fn heads(t: &[u8]) -> (Heads, &[u8]) {
    let mut v: Heads = vec![];
    let mut at = 0;
    while at < t.len() {
        let n = t[at..].iter().position(|c| *c == b'\n').map_or(t.len(), |n| at + n + 1);
        let line = decode(&t[at..n], "");
        at = n;
        if line.trim().is_empty() {
            break;
        }
        if line.starts_with([' ', '\t']) {
            if let Some(l) = v.last_mut() {
                l.1.push(' ');
                l.1.push_str(line.trim());
            }
        } else if let Some((k, x)) = line.split_once(':') {
            v.push((k.to_ascii_lowercase(), x.trim().to_string()));
        }
    }
    (v, &t[at..])
}
fn head<'a>(h: &'a Heads, k: &str) -> &'a str {
    h.iter().find(|x| x.0 == k).map_or("", |x| x.1.as_str())
}
fn param(v: &str, name: &str) -> Option<String> {
    v.split(';').skip(1).find_map(|p| p.trim().split_once('=').filter(|x| x.0.trim().eq_ignore_ascii_case(name)).map(|x| x.1.trim().trim_matches('"').to_string()))
}
fn quoted(t: &[u8], word: bool) -> Vec<u8> {
    let mut out = vec![];
    let mut i = 0;
    while i < t.len() {
        match t[i] {
            b'=' if t[i + 1..].starts_with(b"\r\n") => i += 2,
            b'=' if t[i + 1..].starts_with(b"\n") => i += 1,
            b'=' => match t.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                Some(v) => {
                    out.push(v);
                    i += 2;
                }
                None => out.push(b'='),
            },
            b'_' if word => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    out
}
fn unbase(t: &[u8]) -> Vec<u8> {
    use base64::Engine;
    let mut b: Vec<u8> = t.iter().copied().filter(|c| c.is_ascii_alphanumeric() || *c == b'+' || *c == b'/').collect();
    b.truncate(b.len() / 4 * 4 + if b.len() % 4 > 1 { b.len() % 4 } else { 0 });
    base64::engine::general_purpose::GeneralPurpose::new(&base64::alphabet::STANDARD, base64::engine::general_purpose::NO_PAD.with_decode_allow_trailing_bits(true)).decode(b).unwrap_or_default()
}
/// `=?utf-8?Q?Caf=C3=A9?=` and the like.
fn words(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    let mut coded = false;
    while let Some(i) = rest.find("=?") {
        let (before, r) = rest.split_at(i);
        // a space between two coded words is not part of the text
        if !(coded && before.trim().is_empty()) {
            out.push_str(before);
        }
        let mut p = r[2..].splitn(4, '?');
        let (Some(cs), Some(how), Some(body), Some(end)) = (p.next(), p.next(), p.next(), p.next()) else {
            return out + r;
        };
        let Some(end) = end.strip_prefix('=') else {
            return out + r;
        };
        let b = if how.eq_ignore_ascii_case("b") { unbase(body.as_bytes()) } else { quoted(body.as_bytes(), true) };
        out.push_str(&decode(&b, cs));
        rest = end;
        coded = true;
    }
    out + rest
}
/// The readable part of a message, and the names of what is attached.
fn body(h: &Heads, b: &[u8], depth: usize, attached: &mut Vec<String>) -> Option<(bool, String)> {
    let ct = head(h, "content-type");
    let low = ct.to_ascii_lowercase();
    if low.starts_with("multipart/") && depth < 5 {
        let mark = format!("--{}", param(ct, "boundary")?).into_bytes();
        let mut best: Option<(bool, String)> = None;
        let mut at: Vec<usize> = b.windows(mark.len()).enumerate().filter(|(i, w)| *w == mark && (*i == 0 || b[i - 1] == b'\n')).map(|x| x.0).take(40).collect();
        at.push(b.len());
        for w in at.windows(2) {
            let p = &b[(w[0] + mark.len()).min(w[1])..w[1]];
            if p.starts_with(b"--") {
                break;
            }
            let p = p.iter().position(|c| *c == b'\n').map_or(&p[..0], |n| &p[n + 1..]);
            let (h, b) = heads(p);
            if let Some(x) = body(&h, b, depth + 1, attached)
                && best.as_ref().is_none_or(|b| !b.0 && x.0) {
                    best = Some(x);
                }
        }
        return best;
    }
    if let Some(n) = param(head(h, "content-disposition"), "filename").or_else(|| param(ct, "name")) {
        attached.push(words(&n));
        return None;
    }
    if !(low.is_empty() || low.starts_with("text/")) {
        return None;
    }
    let b = match head(h, "content-transfer-encoding").to_ascii_lowercase().as_str() {
        "base64" => unbase(b),
        "quoted-printable" => quoted(b, false),
        _ => b.to_vec(),
    };
    let t = decode(&b, &param(ct, "charset").unwrap_or_default());
    Some(if low.starts_with("text/html") { (false, html(&t)) } else { (true, t) })
}
fn mail(t: &[u8]) -> Value {
    // Apple's kind begins with a line that holds only the length
    let n = t.iter().position(|c| *c == b'\n').unwrap_or(0);
    let t = if n > 0 && t[..n].iter().all(|c| c.is_ascii_digit() || c.is_ascii_whitespace()) { &t[n + 1..] } else { t };
    let (h, b) = heads(t);
    let mut attached = vec![];
    let mut v = text(body(&h, b, 0, &mut attached).map(|x| x.1).unwrap_or_default());
    if v["text"] == "" {
        v["text"] = json!(if attached.is_empty() { "" } else { "(no text)" });
    }
    v["form"] = json!("mail");
    for k in ["from", "to", "subject", "date"] {
        v[k] = json!(words(head(&h, k)).chars().take(300).collect::<String>());
    }
    v["attached"] = json!(attached);
    if v["text"] == "" && v["subject"] != "" {
        v["text"] = json!("(no text)");
    }
    v
}
/// The first messages of a mailbox, one row each.
fn mailbox(t: &[u8]) -> Result<Value> {
    if !t.starts_with(b"From ") {
        bail!("not that kind");
    }
    let mut at: Vec<usize> = vec![0];
    at.extend(t.windows(6).enumerate().filter(|(_, w)| *w == b"\nFrom ").map(|x| x.0 + 1).take(ROWS));
    let rows = std::iter::once(["Date", "From", "Subject"].map(String::from).to_vec())
        .chain(at.iter().map(|i| {
            let from = t[*i..].iter().position(|c| *c == b'\n').map_or(t.len(), |n| i + n + 1);
            let h = heads(&t[from..]).0;
            ["date", "from", "subject"].map(|k| words(head(&h, k))).to_vec()
        }))
        .collect();
    Ok(table(rows))
}

// ---------------------------------------------------------------- PDF

#[derive(Debug, PartialEq, Eq)]
pub enum Pdf {
    Locked,
    No,
}
/// The first page as a picture. On a thread of its own, because a damaged or
/// very heavy file must not keep the window waiting.
pub fn pdf(p: &Path, side: u32) -> Result<image::RgbImage, Pdf> {
    if std::fs::metadata(p).map_err(|_| Pdf::No)?.len() > 200_000_000 {
        return Err(Pdf::No);
    }
    let data = std::fs::read(p).map_err(|_| Pdf::No)?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("pdf".into())
        .stack_size(16 << 20)
        .spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| first_page(data, side)));
            let _ = tx.send(r.unwrap_or(Err(Pdf::No)));
        })
        .map_err(|_| Pdf::No)?;
    rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap_or(Err(Pdf::No))
}
fn first_page(data: Vec<u8>, side: u32) -> Result<image::RgbImage, Pdf> {
    use hayro::hayro_syntax::{LoadPdfError, Pdf as Doc};
    let doc = Doc::new(data).map_err(|e| if matches!(e, LoadPdfError::Decryption(_)) { Pdf::Locked } else { Pdf::No })?;
    let page = doc.pages().first().ok_or(Pdf::No)?;
    let (w, h) = page.render_dimensions();
    if !(w >= 1.0 && h >= 1.0) {
        return Err(Pdf::No);
    }
    let k = side as f32 / w.max(h);
    let set = hayro::PixmapSettings { x_scale: k, y_scale: k, bg_color: hayro::vello_cpu::color::palette::css::WHITE };
    let px = hayro::render(page, &hayro::RenderCache::new(), &Default::default(), &hayro::RenderSettings::default(), &set);
    let (w, h) = (px.width() as u32, px.height() as u32);
    // on white there is nothing to see through, so the colours are as they are
    let rgb: Vec<u8> = px.data_as_u8_slice().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    image::RgbImage::from_raw(w, h, rgb).ok_or(Pdf::No)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn sample(n: &str) -> Value {
        at(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples").join(n), n)
    }
    fn made(n: &str, b: &[u8]) -> Value {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(n), b).unwrap();
        at(&d.path().join(n), n)
    }

    /// Written by LibreOffice, not by hand.
    #[test]
    fn letters() {
        for n in ["letter.docx", "letter.odt", "letter.rtf"] {
            let v = sample(n);
            let t = v["text"].as_str().unwrap();
            assert_eq!(v["form"], "text", "{n}");
            assert!(t.starts_with("Letter to Grandma\nDear Grandma,\n"), "{n}: {t:?}");
            assert!(t.contains("Café, naïve & “quoted” — 5 €.") && t.ends_with("With love"), "{n}: {t:?}");
        }
    }
    #[test]
    fn tables() {
        for n in ["people.csv", "people.xlsx", "people.ods"] {
            let v = sample(n);
            assert_eq!(v["form"], "table", "{n}");
            assert_eq!(v["rows"][0], json!(["Name", "Born", "Amount", "Note"]), "{n}");
            assert_eq!((v["rows"][1][0].as_str(), v["rows"][1][3].as_str()), (Some("Smith, Anna"), Some("said \"hello\"")), "{n}: {v}");
            assert_eq!(v["rows"][3][3], "third", "{n}: {v}");
        }
        // a date, not the number of days that Excel keeps
        assert_eq!(sample("people.xlsx")["rows"][1][1], "12 April 1931");
        assert_eq!(sample("people.xlsx")["rows"][3][2], "0.3");
    }
    #[test]
    fn pdf_pages_and_passwords() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples");
        let i = pdf(&d.join("letter.pdf"), 600).unwrap();
        assert_eq!(i.width().max(i.height()), 600);
        assert!(i.pixels().any(|p| p.0[0] < 100) && i.pixels().filter(|p| p.0 == [255; 3]).count() > 100_000, "ink on white paper");
        assert_eq!(sample("locked.pdf"), json!({"form": "none", "locked": true}));
        assert_eq!(made("x.docx", b"\xD0\xCF\x11\xE0 and so on")["locked"], true);
        assert_eq!(made("x.pdf", b"%PDF-1.4 nothing more"), json!({"form": "none"}));
    }
    #[test]
    fn emails() {
        let m = "From: =?utf-8?Q?Jos=C3=A9?= <j@example.org>\r\nTo: me@example.org\r\nSubject: =?UTF-8?B?Q2Fmw6k=?=\r\n =?UTF-8?Q?_at_noon?=\r\nDate: Mon, 1 Jan 2018 10:00:00 +0000\r\nContent-Type: multipart/mixed; boundary=\"b1\"\r\n\r\n--b1\r\nContent-Type: text/html\r\n\r\n<p>Hello &amp; <b>bye</b></p>\r\n--b1\r\nContent-Type: text/plain; charset=iso-8859-1\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nSee you at the caf=E9=\r\n!\r\n--b1\r\nContent-Type: image/jpeg; name=\"us.jpg\"\r\nContent-Disposition: attachment; filename=\"us.jpg\"\r\n\r\nxxxx\r\n--b1--\r\n";
        let v = made("a.eml", m.as_bytes());
        assert_eq!((v["form"].as_str(), v["from"].as_str(), v["subject"].as_str()), (Some("mail"), Some("José <j@example.org>"), Some("Café at noon")));
        assert_eq!((v["text"].as_str(), &v["attached"]), (Some("See you at the café!"), &json!(["us.jpg"])));
        let v = made("a.mbox", b"From x\nFrom: a@b\nSubject: One\n\nhi\n\nFrom y\nFrom: c@d\nSubject: Two\n\nho\n");
        assert_eq!(v["rows"], json!([["Date", "From", "Subject"], ["", "a@b", "One"], ["", "c@d", "Two"]]));
    }
    #[test]
    fn packed() {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for i in 0..50 {
            z.start_file(format!("letters/{i}.txt"), zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"hello").unwrap();
        }
        let v = made("a.zip", &z.finish().unwrap().into_inner());
        assert_eq!((v["of"].as_u64(), v["files"].as_array().unwrap().len()), (Some(50), NAMES));
        assert_eq!(v["files"][0], json!({"name": "letters/0.txt", "size": 5}));
    }
    #[test]
    fn text_old_and_new() {
        assert_eq!(made("a.txt", b"caf\xE9 \x80 5\r\n\r\n\r\n\r\nend\r\n")["text"], "café € 5\n\nend");
        assert_eq!(made("a.txt", b"\xFF\xFEh\0i\0")["text"], "hi");
        assert_eq!(made("a.txt", b"\0\x01\x02")["form"], "none", "not text at all");
        let v = made("a.html", b"<head><title>no</title></head><script>no()</script><p>One <b>two</b></p><p>three</p>");
        assert_eq!(v["text"], "One two\nthree");
        assert_eq!(made("long.txt", "line of text\n".repeat(9_000).as_bytes())["more"], true);
    }
    /// Whatever is in a file, the answer comes, and soon.
    #[test]
    fn nonsense_does_no_harm() {
        let t = std::time::Instant::now();
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples");
        let mut n = 7u64;
        for f in ["letter.docx", "letter.odt", "letter.rtf", "letter.pdf", "people.csv", "people.xlsx", "people.ods"] {
            let good = std::fs::read(d.join(f)).unwrap();
            for round in 0..12 {
                let mut b = good.clone();
                for _ in 0..(1 << round.min(8)) {
                    n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    let i = (n >> 33) as usize % b.len();
                    b[i] = (n >> 20) as u8;
                }
                b.truncate(b.len() - round * b.len() / 14);
                for e in ["", ".eml", ".html", ".rtf", ".csv", ".mbox", ".zip", ".tgz", ".epub"] {
                    made(&format!("x-{f}{e}"), &b);
                }
            }
        }
        let bomb = ["<a", "&", "{", "=?", "\\u", "\"", "From \n", "\r\n--"].map(|s| s.repeat(20_000));
        for b in &bomb {
            for e in ["txt", "html", "rtf", "csv", "eml", "mbox"] {
                made(&format!("x.{e}"), b.as_bytes());
            }
        }
        assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
    }
}
