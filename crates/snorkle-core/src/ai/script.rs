//! The help in Site Scripts' two boxes, CSS and JavaScript (2026-10-30; a
//! chat in each box since 2026-12-31): the user says what they want in one
//! box's chat and the model writes that box's new contents.
//!
//! Security assumptions (part of `ai`'s SECURITY-REVIEW):
//! - The request carries the site's domain, both boxes as they are, what
//!   the user typed and, so that "no, the other one" means something, the
//!   last few things they asked in that box with the notes that came back.
//!   Nothing of the page: the model does not see it.
//! - The reply changes only the box it was asked in, bounded as a saved
//!   script is, and is put there for the user to read; nothing runs until
//!   they save it. The note is cleaned, capped and shown as text.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{reply_text, text_request, validate_model, HttpRequest, Provider, MAX_PROMPT_CHARS};
use crate::text::sanitize_page_text;
use crate::userscripts::{MAX_CSS_BYTES, MAX_JS_BYTES};

/// How many earlier requests go along, and the most of a note.
pub const MAX_SCRIPT_TURNS: usize = 6;
pub const MAX_SCRIPT_NOTE: usize = 600;

/// Which of a site script's two boxes is asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptBox {
    Css,
    Js,
}

/// Something asked before in the same box, and the note it got.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ScriptTurn {
    pub request: String,
    pub note: String,
}

/// The site script as it is in the editor.
#[derive(Clone, Copy, Debug)]
pub struct ScriptNow<'a> {
    pub domain: &'a str,
    pub css: &'a str,
    pub js: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScriptDraft {
    /// The box's new contents; `None` leaves it as it is (an answer, or
    /// something the other box is for).
    pub code: Option<String>,
    /// One or two sentences on what was done, or why not.
    pub note: String,
}

const SCRIPT_SYSTEM: &str = "You help the user of Snorkle, a web browser, write site scripts. A site script is \
optional CSS (injected as a style element at document start) and optional JavaScript (run once at \
document end) for one domain and its subdomains. The JavaScript runs in an isolated world: it can \
read and change the DOM but cannot see the page's own JavaScript variables, and there are no special \
APIs. The user has one box for each and is writing to you from one of them, named in \"box\" (\"css\" or \
\"js\"): you can change only that one; the other is there so that the two fit together. You cannot see \
the page, so where you guess at its markup say so. Write small, robust code; in JavaScript, wait for \
elements that appear later (for example with a MutationObserver) and never throw. Keep the user's \
existing code unless they ask to change it. \"earlier\" is what they asked in this box before, oldest \
first, with your notes. Reply with only a JSON object, no Markdown, with exactly these fields: \"code\" \
(a string, the whole new contents of the box; or null to leave it as it is, when they only ask a \
question or the other box is the place for it) and \"note\" (one or two plain sentences: what the code \
does, the answer, or why nothing was changed).";

/// Asks the model to change one box of a site script.
pub fn script_request(
    p: Provider,
    key: &str,
    model: &str,
    now: ScriptNow<'_>,
    target: ScriptBox,
    prompt: &str,
    earlier: &[ScriptTurn],
) -> Result<HttpRequest, String> {
    let model = validate_model(model)?;
    let prompt: String = prompt.trim().chars().take(MAX_PROMPT_CHARS).collect();
    if prompt.is_empty() {
        return Err("Describe what the script should do.".into());
    }
    if now.css.len() > MAX_CSS_BYTES || now.js.len() > MAX_JS_BYTES {
        return Err("The current script is too large to send.".into());
    }
    let earlier: Vec<Value> = earlier[earlier.len().saturating_sub(MAX_SCRIPT_TURNS)..]
        .iter()
        .map(|t| {
            let request: String = t.request.trim().chars().take(MAX_PROMPT_CHARS).collect();
            json!({ "request": request, "note": sanitize_page_text(&t.note, MAX_SCRIPT_NOTE) })
        })
        .collect();
    let user = json!({
        "domain": now.domain,
        "box": match target { ScriptBox::Css => "css", ScriptBox::Js => "js" },
        "current_css": now.css,
        "current_js": now.js,
        "earlier": earlier,
        "request": prompt,
    })
    .to_string();
    Ok(text_request(p, key, &model, SCRIPT_SYSTEM, &user))
}

pub fn parse_script_reply(p: Provider, status: u16, body: &[u8], target: ScriptBox) -> Result<ScriptDraft, String> {
    parse_draft(&reply_text(p, status, body)?, target)
}

/// Extracts the `{code, note}` object from the model's text, tolerating a
/// Markdown code fence or text around it.
fn parse_draft(text: &str, target: ScriptBox) -> Result<ScriptDraft, String> {
    let bad = || "The model's reply wasn't a script. Try again or rephrase.".to_string();
    let start = text.find('{').ok_or_else(bad)?;
    let end = text.rfind('}').ok_or_else(bad)?;
    let v: Value = serde_json::from_str(text.get(start..=end).ok_or_else(bad)?).map_err(|_| bad())?;
    let code = match v.get("code") {
        Some(Value::String(code)) => Some(code.clone()),
        None | Some(Value::Null) => None,
        Some(_) => return Err(bad()),
    };
    let note = sanitize_page_text(v.get("note").and_then(Value::as_str).unwrap_or(""), MAX_SCRIPT_NOTE);
    let max = match target {
        ScriptBox::Css => MAX_CSS_BYTES,
        ScriptBox::Js => MAX_JS_BYTES,
    };
    if code.as_ref().is_some_and(|c| c.len() > max) {
        return Err("The generated script is too large.".into());
    }
    if code.is_none() && note.is_empty() {
        return Err(bad());
    }
    Ok(ScriptDraft { code, note })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: ScriptNow<'_> = ScriptNow { domain: "example.com", css: "a{}", js: "f()" };

    fn sent(target: ScriptBox, prompt: &str, earlier: &[ScriptTurn]) -> Value {
        let r = script_request(Provider::OpenAi, "k", "gpt-5.1", NOW, target, prompt, earlier).unwrap();
        let body: Value = serde_json::from_slice(r.body.as_ref().unwrap()).unwrap();
        serde_json::from_str(body["input"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn a_request_says_which_box_and_what_was_asked_before() {
        let turns: Vec<ScriptTurn> =
            (0..9).map(|i| ScriptTurn { request: format!(" r{i} "), note: format!("n{i}\u{202e}") }).collect();
        let v = sent(ScriptBox::Css, " hide the banner ", &turns);
        assert_eq!((v["box"].as_str(), v["request"].as_str()), (Some("css"), Some("hide the banner")));
        assert_eq!((v["current_css"].as_str(), v["current_js"].as_str()), (Some("a{}"), Some("f()")));
        let earlier = v["earlier"].as_array().unwrap();
        assert_eq!(earlier.len(), MAX_SCRIPT_TURNS);
        assert_eq!(earlier[0], json!({ "request": "r3", "note": "n3" }));
        assert_eq!(sent(ScriptBox::Js, "x", &[])["box"], "js");
        let long = "x".repeat(MAX_CSS_BYTES + 1);
        let big = ScriptNow { css: &long, ..NOW };
        assert!(script_request(Provider::OpenAi, "k", "gpt-5.1", big, ScriptBox::Js, "x", &[]).is_err());
    }

    #[test]
    fn a_reply_changes_its_box_or_leaves_it() {
        let css = |t: &str| parse_draft(t, ScriptBox::Css);
        let d = css("```json\n{\"code\":\".ad{display:none}\",\"note\":\"Hides ads.\"}\n```").unwrap();
        assert_eq!(d, ScriptDraft { code: Some(".ad{display:none}".into()), note: "Hides ads.".into() });
        // Nothing to change is not the same as an emptied box.
        assert_eq!(css(r#"{"code":null,"note":"That needs JavaScript."}"#).unwrap().code, None);
        assert_eq!(css(r#"{"note":"It hides ads."}"#).unwrap().code, None);
        assert_eq!(css(r#"{"code":"","note":"Emptied."}"#).unwrap().code.as_deref(), Some(""));
        for bad in ["", "no", r#"{"code":null,"note":""}"#, r#"{"code":1,"note":"x"}"#, r#"{"css":"a{}"}"#] {
            assert!(css(bad).is_err(), "{bad:?}");
        }
        let long = json!({ "code": "x".repeat(MAX_CSS_BYTES + 1), "note": "" }).to_string();
        assert!(css(&long).is_err());
        assert!(parse_draft(&long, ScriptBox::Js).is_ok(), "JavaScript may be longer");
    }
}
