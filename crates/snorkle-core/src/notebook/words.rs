//! Where the words are in a clip's picture (2026-12-31), so the notebook's
//! search can mark them in it, and the notebook's columns: the two kinds of
//! stored fields that came with them, checked as [`super::clean`] checks
//! the rest.

use serde_json::{Map, Value};

use super::{num, MAX_IMAGE_CHARS};
use crate::text::sanitize_page_text;

/// The most words kept with a clip, and the most of each.
pub const MAX_WORDS: usize = 800;
pub const MAX_WORD_CHARS: usize = 40;
/// A picture's width and height in a word's box.
const WHOLE: f64 = 10_000.0;
/// The most columns kept, and the longest name (as `ai::sort_request`).
const MAX_COLUMNS: usize = 60;
const MAX_NAME_CHARS: usize = 40;

/// A word and its box: left, top, width and height in ten-thousandths of
/// the picture, from its top left.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Word(pub u16, pub u16, pub u16, pub u16, pub String);

impl Word {
    /// From text recognition's box: fractions of the picture, `y` from its
    /// foot up (Vision's coordinates). `None` when there is nothing of it
    /// in the picture, or no word.
    pub fn from_fractions(x: f64, y: f64, w: f64, h: f64, word: &str) -> Option<Word> {
        if ![x, y, w, h].iter().all(|n| n.is_finite()) {
            return None;
        }
        let (left, right) = (x.clamp(0.0, 1.0), (x + w).clamp(0.0, 1.0));
        let (top, foot) = ((1.0 - y - h).clamp(0.0, 1.0), (1.0 - y).clamp(0.0, 1.0));
        Word::new(left * WHOLE, top * WHOLE, (right - left) * WHOLE, (foot - top) * WHOLE, word)
    }

    fn new(x: f64, y: f64, w: f64, h: f64, word: &str) -> Option<Word> {
        let ok = |n: f64| (0.0..=WHOLE).contains(&n);
        let word = sanitize_page_text(word, MAX_WORD_CHARS);
        if !(ok(x) && ok(y) && ok(w) && ok(h)) || w < 1.0 || h < 1.0 || word.is_empty() {
            return None;
        }
        let n = |v: f64| v.round() as u16;
        Some(Word(n(x), n(y), n(w), n(h), word))
    }
}

/// A clip's stored words; `None` when it has no such field (its picture
/// has not been read for them), an empty list when it has none.
pub(super) fn clip_words(v: Option<&Value>) -> Option<Vec<Word>> {
    let word = |w: &Value| {
        let a = w.as_array().filter(|a| a.len() == 5)?;
        Word::new(a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?, a[3].as_f64()?, a[4].as_str()?)
    };
    Some(v?.as_array()?.iter().take(MAX_WORDS).filter_map(word).collect())
}

/// The notebook's columns: a name, a place and a width each.
pub(super) fn columns(v: Option<&Value>) -> Vec<Value> {
    let column = |c: &Value| {
        let o = c.as_object()?;
        let name = sanitize_page_text(o.get("name")?.as_str()?, MAX_NAME_CHARS);
        let w = num(o.get("w"), 10_000.0).filter(|w| *w > 0.0)?;
        let mut out = Map::new();
        out.insert("x".into(), Value::from(num(o.get("x"), 1e7)?));
        out.insert("y".into(), Value::from(num(o.get("y"), 1e7)?));
        out.insert("w".into(), Value::from(w));
        (!name.is_empty()).then(|| {
            out.insert("name".into(), Value::String(name));
            Value::Object(out)
        })
    };
    v.and_then(Value::as_array).map(|a| a.iter().take(MAX_COLUMNS).filter_map(column).collect()).unwrap_or_default()
}

/// The picture of clip `id` in a stored notebook, for text recognition:
/// the JPEG the app made when it was clipped. `None` for anything else.
pub fn stored_picture(json: &str, id: &str) -> Option<Vec<u8>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let clip = v.get("links")?.as_array()?.iter().find(|l| l.get("id").and_then(Value::as_str) == Some(id))?;
    let data = clip.get("image")?.as_str()?.strip_prefix("data:image/jpeg;base64,")?;
    if data.len() > MAX_IMAGE_CHARS {
        return None;
    }
    crate::later::base64_decode(data).filter(|b| b.starts_with(&[0xFF, 0xD8, 0xFF]))
}

#[cfg(test)]
mod tests {
    use super::super::clean;
    use super::*;
    use serde_json::json;

    #[test]
    fn a_word_is_turned_to_the_pictures_top_left() {
        assert_eq!(
            Word::from_fractions(0.1, 0.7, 0.2, 0.1, " reef "),
            Some(Word(1000, 2000, 2000, 1000, "reef".into()))
        );
        // Cut to the picture; nothing left, nothing kept.
        assert_eq!(Word::from_fractions(-0.1, 0.9, 0.2, 0.2, "a"), Some(Word(0, 0, 1000, 1000, "a".into())));
        assert_eq!(Word::from_fractions(1.2, 0.0, 0.2, 0.1, "a"), None);
        assert_eq!(Word::from_fractions(f64::NAN, 0.0, 0.2, 0.1, "a"), None);
        assert_eq!(Word::from_fractions(0.0, 0.0, 0.2, 0.1, " \u{7} "), None);
    }

    #[test]
    fn words_and_columns_are_stored_checked() {
        let clip = |words: Value| json!({ "id": "link-1", "x": 0, "y": 0, "image": "data:image/jpeg;base64,/9j/4AAQ", "target": { "kind": "clip", "words": words } });
        let pad = json!({
            "strokes": [], "notes": [],
            "links": [clip(json!([[1, 2, 30, 40, "reef"], [1, 2, 30, 40], [-1, 2, 3, 4, "x"], [1, 2, 3, 4, 5], [1, 2, 20000, 4, "x"]]))],
            "columns": [{ "name": "Reefs\u{202e}", "x": 392, "y": 8, "w": 340, "html": "<b>" }, { "name": "", "x": 0, "y": 0, "w": 1 }, { "name": "No width", "x": 0, "y": 0 }, "x"],
        });
        let v: Value = serde_json::from_str(&clean(&pad.to_string()).unwrap()).unwrap();
        assert_eq!(v["links"][0]["target"]["words"], json!([[1, 2, 30, 40, "reef"]]));
        assert_eq!(v["columns"], json!([{ "name": "Reefs", "x": 392.0, "y": 8.0, "w": 340.0 }]));
        // Read, without any: kept as such, so it is not read again.
        let v: Value =
            serde_json::from_str(&clean(&json!({ "links": [clip(json!([]))] }).to_string()).unwrap()).unwrap();
        assert_eq!(v["links"][0]["target"]["words"], json!([]));
        assert_eq!(v["columns"], json!([]));
        let v: Value =
            serde_json::from_str(&clean(&json!({ "links": [clip(Value::Null)] }).to_string()).unwrap()).unwrap();
        assert!(v["links"][0]["target"].get("words").is_none());
    }

    #[test]
    fn only_a_clips_own_jpeg_is_read_again() {
        let pad = json!({ "links": [
            { "id": "a", "image": "data:image/jpeg;base64,/9j/4AAQ" },
            { "id": "b", "image": "data:image/png;base64,iVBORw0KGgo=" },
            { "id": "c", "image": "data:image/jpeg;base64,aGVsbG8=" },
            { "id": "d" },
        ] })
        .to_string();
        assert_eq!(stored_picture(&pad, "a"), Some(vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]));
        for id in ["b", "c", "d", "e"] {
            assert_eq!(stored_picture(&pad, id), None, "{id}");
        }
    }
}
