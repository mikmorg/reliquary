//! The page on which the organiser looks a batch over: every thing in its
//! place, a box to tick, and the command that follows from the ticks. It is a
//! file on a disk, asks nobody for anything, and decides nothing by itself.

use reliquary_common::items;
use reliquary_common::kinds::{Kind, ext};
use std::fmt::Write as _;

pub struct Thing {
    /// Its place in the batch, counted from 1.
    pub place: usize,
    pub path: String,
    pub day: String,
    pub remark: Option<String>,
    /// Decided already, by itself or under another number: may the family see it?
    pub settled: Option<bool>,
    /// The copy and the small picture, as paths from the page.
    pub file: Option<String>,
    pub small: Option<String>,
}

/// What a tick means.
#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    /// To be kept, and the rest shown.
    Keep,
    /// To be shown after all.
    Show,
    /// Decided before: either, for what is ticked.
    Either,
}

fn esc(s: &str) -> String {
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
fn link(path: &str) -> String {
    let mut o = String::new();
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) { o.push(b as char) } else { let _ = write!(o, "%{b:02X}"); }
    }
    o
}

/// What a browser shows without running anything that is in it.
fn harmless(path: &str) -> bool {
    match Kind::of(path) {
        Kind::Picture => ext(path) != "svg",
        Kind::Video | Kind::Sound => true,
        _ => ext(path) == "pdf",
    }
}

/// `whole` when the page shows all of the batch: only then may it
/// offer to settle the rest without naming it.
pub fn html(n: i64, who: &str, folder: &str, things: &[Thing], act: Act, whole: bool) -> String {
    let who = esc(who);
    let nonce = format!("{:032x}", rand::random::<u128>());
    let what = match act {
        Act::Keep => format!("Tick what should stay between {who} and you. The rest is for the family."),
        Act::Show => "Tick what the family may see after all.".into(),
        Act::Either => "This was decided before. Tick what should change.".into(),
    };
    let mut s = format!(
        r#"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' file:; style-src 'nonce-{nonce}'; script-src 'nonce-{nonce}'">
<meta name="referrer" content="no-referrer"><title>Number {n}: {who}, {folder}</title>
<style nonce="{nonce}">
body {{ font: 16px/1.4 system-ui, sans-serif; margin: 0; padding: 16px 16px 180px; color: #14232b; background: #fff; }}
h1 {{ font-size: 24px; margin: 0 0 4px; }} p {{ margin: 0 0 16px; }}
ul {{ list-style: none; margin: 0; padding: 0; display: grid; gap: 12px; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); }}
li {{ border: 2px solid #cfdae1; border-radius: 10px; padding: 8px; overflow-wrap: anywhere; }}
li:has(input:checked) {{ border-color: #a33b00; background: #fff1e6; }}
.pic {{ display: flex; height: 210px; align-items: center; justify-content: center; background: #eef3f5; border-radius: 6px; margin-bottom: 6px; color: #47606d; }}
.pic img {{ max-width: 100%; max-height: 210px; }}
label {{ display: block; font-weight: 600; cursor: pointer; padding: 4px 0; }} input {{ width: 20px; height: 20px; vertical-align: -4px; }}
small {{ display: block; color: #47606d; font-size: 14px; }} .remark {{ color: #8a3200; }}
footer {{ position: fixed; inset: auto 0 0; background: #14232b; color: #fff; padding: 12px 16px; max-height: 150px; overflow: auto; }}
pre {{ margin: 4px 0 0; font-size: 16px; white-space: pre-wrap; overflow-wrap: anywhere; user-select: all; }}
</style></head><body><h1>Number {n}: {who}, {folder}</h1><p>{count}. {what} Nothing is decided on this page: copy the command at the bottom to where the archive runs.</p><ul>
"#,
        folder = esc(folder), count = items(things.len() as u64));
    for t in things {
        let inside = match &t.small {
            Some(p) => format!("<img src=\"{}\" alt=\"\" loading=\"lazy\">", link(p)),
            None => "No preview".into(),
        };
        let pic = match t.file.as_ref().filter(|f| harmless(f)) {
            Some(f) => format!("<a class=\"pic\" href=\"{}\" target=\"_blank\" rel=\"noopener\" aria-label=\"Open number {} in full\">{inside}</a>", link(f), t.place),
            None => format!("<div class=\"pic\">{inside}</div>"),
        };
        let _ = write!(s, "<li>{pic}<label><input type=\"checkbox\" value=\"{0}\"{1}> {0}. {2}</label><small>{3}</small>", t.place, if t.settled.is_some() { " data-settled" } else { "" }, esc(&t.path), esc(&t.day));
        if let Some(r) = &t.remark {
            let _ = write!(s, "<small class=\"remark\">{}</small>", esc(r));
        }
        if let Some(seen) = t.settled {
            let _ = write!(s, "<small><b>Decided already: {}</b></small>", if seen { "the family may see it" } else { "it is kept" });
        }
        s.push_str("</li>\n");
    }
    let act = match act {
        Act::Keep => "keep",
        Act::Show => "show",
        Act::Either => "either",
    };
    let _ = write!(
        s,
        r#"</ul><footer><span id="say"></span><pre id="do" aria-live="polite"></pre></footer><script nonce="{nonce}">
const N = {n}, ACT = '{act}', WHOLE = {whole};
const boxes = [...document.querySelectorAll('input')];
const short = (v) => {{
  const out = [];
  for (let i = 0; i < v.length; i++) {{
    let j = i;
    while (v[j + 1] === v[j] + 1) j++;
    out.push(i === j ? v[i] : `${{v[i]}}-${{v[j]}}`);
    i = j;
  }}
  return out.join(',');
}};
function tell() {{
  const places = (f) => boxes.filter(f).map((b) => +b.value);
  const on = places((b) => b.checked);
  const rest = places((b) => !b.checked && !('settled' in b.dataset));
  const c = (what, v) => `reliquary review ${{what}} ${{N}}${{v ? ` --only ${{short(v)}}` : ''}}`;
  const lines = [];
  if (ACT === 'either') {{ if (on.length) lines.push(c('keep', on), c('show', on)); }}
  else if (on.length) lines.push(c(ACT, on));
  if (ACT === 'keep' && rest.length) lines.push(c('show', WHOLE ? null : rest) + (WHOLE ? '' : ' --undecided'));
  document.getElementById('say').textContent = ACT === 'either' && on.length ? `${{on.length}} ticked. One of these:` : `${{on.length}} ticked.${{lines.length ? ' When you have looked at all of them:' : ''}}`;
  document.getElementById('do').textContent = lines.join('\n');
}}
document.addEventListener('change', tell);
// coming back to the page, the browser ticks the boxes again without a word
addEventListener('pageshow', tell);
tell();
</script></body></html>
"#
    );
    s
}
