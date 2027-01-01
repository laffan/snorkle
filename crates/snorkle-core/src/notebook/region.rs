//! A clip's region of its page (C23 read-back; see the module docs): the
//! text shown there, the links laid out there and its box in the page's
//! document (2026-11-25), checked; and the constant code that goes back to
//! that box.

use serde_json::{Map, Value};

use super::{web_url, words, MAX_CLIP_LINKS, MAX_LINK_TITLE_CHARS, MAX_REGION_BYTES, MAX_REGION_CHARS};
use crate::text::sanitize_page_text;

/// What a region of the page holds (visual-viewport CSS pixels, as the
/// clip's report gave it), read back as `{"t": text, "l": links, "at":
/// box}` ([`parse_region`]): the text shown there, for the notebook's
/// search (text nodes laid out in the region and images' `alt`); the
/// http(s) links laid out there (2026-11-25: at most 20, in page order,
/// each `[address, its text]`, links within the page itself left out),
/// shown under the clip; the region's box in the page's document (CSS
/// pixels from its top left), so going back to the clip scrolls there
/// ([`back_js`]); and the page's address, the clip's own and whether it
/// holds pictures (`"p"`, `"u"`, `"m"`; 2027-01-01, `place.rs`).
pub fn region_text_js(x: f64, y: f64, w: f64, h: f64) -> String {
    let n = |v: f64| if v.is_finite() { v.clamp(-100_000.0, 100_000.0) } else { 0.0 };
    format!(
        "(function(){{var n=window.__snorkleNb;return n&&n.regionText?n.regionText({:.1},{:.1},{:.1},{:.1}):'';}})()",
        n(x),
        n(y),
        n(w).max(0.0),
        n(h).max(0.0)
    )
}

/// A link laid out in a clip's region (2026-11-25): its address (http(s),
/// [`web_url`]) and its text (cleaned; may be empty).
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct ClipLink {
    pub url: String,
    pub title: String,
}

/// What [`region_text_js`] read in a clip's region, checked: its text
/// (cleaned and capped; may be empty), its headline (2026-12-09: the
/// words set largest in it, headings and bold weighted up, for the
/// notebook's list; one line, cleaned, may be empty), its links (at most
/// [`MAX_CLIP_LINKS`], no address twice) and its box in the page's
/// document ([`clip_box`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Region {
    pub text: String,
    pub headline: String,
    pub links: Vec<ClipLink>,
    pub at: Option<[f64; 4]>,
    /// The page's address as it says it is now, and the address of the
    /// post, comment or story clipped (2027-01-01); neither is checked
    /// yet: [`super::clip_place`].
    pub page: Option<String>,
    pub own: Option<String>,
    /// Words and no picture (2027-01-01): its text is shown under it.
    pub only_text: bool,
}

/// [`region_text_js`]'s answer, checked ([`Region`]); `None` if it is
/// malformed or too large.
pub fn parse_region(text: &str) -> Option<Region> {
    if text.len() > MAX_REGION_BYTES {
        return None;
    }
    let v: Value = serde_json::from_str(text).ok()?;
    let o = v.as_object()?;
    let t = crate::ai::clean_multiline(o.get("t")?.as_str()?, MAX_REGION_CHARS);
    let headline = headline(o.get("h").and_then(Value::as_str).unwrap_or(""));
    let address = |k: &str| o.get(k).and_then(Value::as_str).filter(|u| !u.is_empty()).map(str::to_string);
    Some(Region {
        only_text: !t.is_empty() && o.get("m").and_then(Value::as_u64) == Some(0),
        text: t,
        headline,
        links: clip_links(o.get("l")),
        at: clip_box(o.get("at")),
        page: address("p"),
        own: address("u"),
    })
}

/// A clip's headline, as the page reports it or the notebook stores it:
/// one line of page text, cleaned, at most [`MAX_LINK_TITLE_CHARS`].
pub(super) fn headline(h: &str) -> String {
    sanitize_page_text(&h.replace(['\n', '\r', '\t'], " "), MAX_LINK_TITLE_CHARS)
}

/// What a stored clip's target (`t`) holds besides its address, title and
/// text, checked, into `out`: its links and its box in its page
/// (2026-11-25), its headline for the list (2026-12-09), where the words
/// are in its picture, for search (2026-12-31); and since 2027-01-01 the
/// page it was clipped on (`from`) when `url` is its own address, whether
/// its text is shown under it (`showText`), and whether that text was only
/// read in its picture (`drawn`; absent in older clips, where it is not
/// known).
pub(super) fn stored(t: &Map<String, Value>, out: &mut Map<String, Value>) {
    let links = clip_links(t.get("links"));
    if let (false, Ok(l)) = (links.is_empty(), serde_json::to_value(links)) {
        out.insert("links".into(), l);
    }
    if let Some(b) = clip_box(t.get("at")) {
        out.insert("at".into(), serde_json::json!(b));
    }
    if let Some(Ok(w)) = words::clip_words(t.get("words")).map(serde_json::to_value) {
        out.insert("words".into(), w);
    }
    let h = headline(t.get("headline").and_then(Value::as_str).unwrap_or(""));
    if !h.is_empty() {
        out.insert("headline".into(), Value::String(h));
    }
    if let Some(from) = t.get("from").and_then(Value::as_str).and_then(web_url) {
        if out.get("url").and_then(Value::as_str).is_some_and(|u| u != from) {
            out.insert("from".into(), Value::String(from));
        }
    }
    for k in ["showText", "drawn"] {
        if let Some(b) = t.get(k).and_then(Value::as_bool) {
            out.insert(k.into(), Value::Bool(b));
        }
    }
}

/// A clip's links, as the page reports them (`[[address, text], ...]`) or
/// as the notebook stores them (`[{"url", "title"}, ...]`): valid http(s)
/// addresses only, each once, at most [`MAX_CLIP_LINKS`]; texts cleaned.
pub(super) fn clip_links(v: Option<&Value>) -> Vec<ClipLink> {
    let mut out: Vec<ClipLink> = Vec::new();
    for item in v.and_then(Value::as_array).into_iter().flatten().take(4 * MAX_CLIP_LINKS) {
        let (url, title) = match item {
            Value::Array(a) => (a.first().and_then(Value::as_str), a.get(1).and_then(Value::as_str)),
            Value::Object(m) => (m.get("url").and_then(Value::as_str), m.get("title").and_then(Value::as_str)),
            _ => continue,
        };
        let Some(url) = url.and_then(web_url) else { continue };
        if out.iter().any(|l| l.url == url) {
            continue;
        }
        out.push(ClipLink { url, title: sanitize_page_text(title.unwrap_or(""), MAX_LINK_TITLE_CHARS) });
        if out.len() == MAX_CLIP_LINKS {
            break;
        }
    }
    out
}

/// A clip's box in its page's document (`[x, y, width, height]`, CSS
/// pixels): four finite numbers, the corner at most 10,000,000 from the
/// top left (and not before it), the size at most 100,000.
pub(super) fn clip_box(v: Option<&Value>) -> Option<[f64; 4]> {
    let a = v?.as_array()?;
    if a.len() != 4 {
        return None;
    }
    let n = |i: usize, max: f64| a[i].as_f64().filter(|n| n.is_finite()).map(|n| n.clamp(0.0, max).round());
    Some([n(0, 1e7)?, n(1, 1e7)?, n(2, 1e5)?, n(3, 1e5)?])
}

/// Going back to a clip in its page (2026-11-25): scrolls the page to the
/// clip's box ([`Region::at`]) and outlines it there for a moment, with
/// the clip stage's dashed border. Constant code taking four numbers.
pub fn back_js(x: f64, y: f64, w: f64, h: f64) -> String {
    let n = |v: f64, max: f64| if v.is_finite() { v.clamp(0.0, max) } else { 0.0 };
    format!(
        "window.__snorkleNb&&window.__snorkleNb.back({:.0},{:.0},{:.0},{:.0});",
        n(x, 1e7),
        n(y, 1e7),
        n(w, 1e5),
        n(h, 1e5)
    )
}
