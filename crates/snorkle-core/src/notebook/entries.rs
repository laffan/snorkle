//! The notebook's items as words (2026-12-31): what a new tab's field
//! searches among pins, bookmarks and history. No pictures, no ink; every
//! string was checked when the notebook was stored ([`super::clean`]), and
//! is cut again here to what a row shows and a search reads.

use serde_json::Value;

use super::region::clip_box;
use super::web_url;
use crate::text::sanitize_page_text;

/// The most items listed (the newest), and the most of each one's words.
pub const MAX_ENTRIES: usize = 2000;
pub const MAX_ENTRY_TITLE: usize = 160;
pub const MAX_ENTRY_TEXT: usize = 1200;

/// One item: a clip, a quote, a typed note or a page's link.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Entry {
    pub id: String,
    /// `clip`, `quote`, `note` or `page`.
    pub kind: &'static str,
    /// What the row says: a clip's headline (else its page's title), a
    /// quote's or a note's first words, a page's title.
    pub title: String,
    /// The page it came from: its title, its address (absent for a note
    /// typed beside no page, and a picture dropped in) and its site.
    pub page: String,
    pub url: Option<String>,
    pub site: String,
    /// The rest of its words, for the search.
    pub text: String,
    /// A clip's box in its page (to go back to), the page it was clipped
    /// on when `url` is its own address, and whether its words were only
    /// read in its picture (2027-01-01; `None`: an older clip).
    pub at: Option<[f64; 4]>,
    pub from: Option<String>,
    pub drawn: Option<bool>,
}

fn words(v: Option<&Value>, max: usize) -> String {
    let one = v.and_then(Value::as_str).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    sanitize_page_text(&one, max)
}

fn entry(l: &Value) -> Option<Entry> {
    let id = super::id(l.get("id"))?;
    let t = l.get("target")?;
    let page = words(t.get("title"), MAX_ENTRY_TITLE);
    let url = t.get("url").and_then(Value::as_str).and_then(web_url);
    let site = url
        .as_deref()
        .and_then(|u| url::Url::parse(u).ok())
        .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()))
        .unwrap_or_default();
    let typed = words(l.get("text"), MAX_ENTRY_TEXT);
    let read = words(t.get("text"), MAX_ENTRY_TEXT);
    let (kind, title, text) = match t.get("kind").and_then(Value::as_str)? {
        // A typed note is a link whose words are its own.
        _ if l.get("text").is_some() => ("note", typed.clone(), typed),
        "clip" => {
            let headline = words(t.get("headline"), MAX_ENTRY_TITLE);
            let title = [&headline, &page, &read].into_iter().find(|s| !s.is_empty()).cloned();
            ("clip", title.unwrap_or_else(|| "Clip".to_string()), read)
        }
        "quote" => ("quote", read.clone(), read),
        "page" => ("page", if page.is_empty() { site.clone() } else { page.clone() }, String::new()),
        _ => return None,
    };
    let title: String = title.chars().take(MAX_ENTRY_TITLE).collect();
    let at = if kind == "clip" { clip_box(t.get("at")) } else { None };
    let from = t.get("from").and_then(Value::as_str).and_then(web_url);
    let drawn = t.get("drawn").and_then(Value::as_bool);
    (!title.is_empty()).then_some(Entry { id, kind, title, page, url, site, text, at, from, drawn })
}

/// The items of a stored notebook, newest first (they are stored in the
/// order they were added).
pub fn entries(json: &str) -> Vec<Entry> {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    v.get("links")
        .and_then(Value::as_array)
        .map(|a| a.iter().rev().filter_map(entry).take(MAX_ENTRIES).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_are_listed_as_words_newest_first() {
        let pad = serde_json::json!({ "strokes": [], "notes": [], "links": [
            { "id": "link-1", "x": 0, "y": 0, "target": { "kind": "page", "url": "https://www.example.com/a", "title": "A page" } },
            { "id": "link-2", "x": 0, "y": 0, "target": { "kind": "quote", "url": "https://example.com/b", "title": "B", "text": "Some  quoted\nwords" } },
            { "id": "link-3", "x": 0, "y": 0, "image": "data:image/jpeg;base64,/9j/4AAQ",
              "target": { "kind": "clip", "url": "https://example.com/c", "title": "C", "headline": "Big words", "text": "body", "at": [1, 2, 30, 40],
                "from": "https://example.com/feed", "drawn": false } },
            { "id": "text-4", "x": 0, "y": 0, "text": "typed here", "target": { "kind": "page" } },
        ] });
        let clean = super::super::clean(&pad.to_string()).unwrap();
        let e = entries(&clean);
        assert_eq!(e.iter().map(|e| e.kind).collect::<Vec<_>>(), ["note", "clip", "quote", "page"]);
        assert_eq!((e[0].title.as_str(), e[0].url.as_deref()), ("typed here", None));
        assert_eq!(
            (e[1].title.as_str(), e[1].text.as_str(), e[1].at),
            ("Big words", "body", Some([1.0, 2.0, 30.0, 40.0]))
        );
        assert_eq!((e[1].from.as_deref(), e[1].drawn), (Some("https://example.com/feed"), Some(false)));
        assert_eq!(e[2].title, "Some quoted words");
        assert_eq!((e[3].title.as_str(), e[3].site.as_str()), ("A page", "example.com"));
        // No picture leaves with them.
        assert!(!serde_json::to_string(&e).unwrap().contains("base64"));
    }

    #[test]
    fn long_and_broken_items_are_cut_or_left_out() {
        let long = "word ".repeat(2000);
        let pad = serde_json::json!({ "links": [
            { "id": "a", "target": { "kind": "quote", "text": long } },
            { "id": "bad id!", "target": { "kind": "page", "title": "x" } },
            { "id": "b", "target": { "kind": "page" } },
            { "id": "c" },
        ] });
        let e = entries(&pad.to_string());
        assert_eq!(e.len(), 1);
        assert!(e[0].title.chars().count() <= MAX_ENTRY_TITLE && e[0].text.chars().count() <= MAX_ENTRY_TEXT);
        assert!(entries("not json").is_empty());
    }
}
