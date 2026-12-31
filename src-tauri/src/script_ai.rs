//! SECURITY-REVIEW: the AI help in Site Scripts' two boxes (channel C27,
//! 2026-12-31). A request takes two steps, so that a page never goes to the
//! provider before the user has been told what that means and agreed:
//!
//! 1. [`ai_ask_script`] reads the page on screen, if it is of the script's
//!    site, and answers with how many tokens the request would be and what it
//!    would cost, both worked out here. Nothing is sent, and the chrome does
//!    not get the page.
//! 2. [`ai_write_script`] sends what was counted, with or without the page,
//!    as the user chose. [`ai_drop_script`] forgets it instead.
//!
//! In between the request is kept here, in memory only: one for each box,
//! gone once answered, replaced by the next, and dropped with the private
//! session if its page was private.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use snorkle_core::ai::{self, Estimate, Provider, ScriptAsk, ScriptBox, ScriptTurn};
use snorkle_core::tabs::TabId;
use snorkle_core::userscripts;

use crate::ai::{key, send, S};

/// A request that waits for the user's answer.
struct Held {
    id: u64,
    provider: Provider,
    model: String,
    /// The tab its page was read in, and whether that is a private one.
    tab: Option<(TabId, bool)>,
    ask: ScriptAsk,
}

#[derive(Default)]
struct Asks {
    last: u64,
    held: Vec<Held>,
}

/// The requests that wait, at most one for each box.
#[derive(Default)]
pub struct ScriptAsks(Mutex<Asks>);

impl ScriptAsks {
    fn lock(&self) -> std::sync::MutexGuard<'_, Asks> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn hold(&self, provider: Provider, model: String, tab: Option<(TabId, bool)>, ask: ScriptAsk) -> u64 {
        let mut asks = self.lock();
        asks.last += 1;
        let id = asks.last;
        asks.held.retain(|h| h.ask.target != ask.target);
        asks.held.push(Held { id, provider, model, tab, ask });
        id
    }

    fn take(&self, id: u64) -> Option<Held> {
        let mut asks = self.lock();
        let at = asks.held.iter().position(|h| h.id == id)?;
        Some(asks.held.swap_remove(at))
    }

    /// The private session ended: nothing read in it is kept.
    pub fn drop_private(&self) {
        self.lock().held.retain(|h| !h.tab.is_some_and(|(_, private)| private));
    }
}

/// The page a request can take along.
#[derive(Serialize)]
pub struct PageRead {
    site: String,
    /// Too long: only its start would go.
    cut: bool,
    /// The whole request with the page.
    estimate: Estimate,
}

/// What the user is asked before anything is sent.
#[derive(Serialize)]
pub struct ScriptQuestion {
    id: u64,
    page: Option<PageRead>,
    /// Why there is no page: `"elsewhere"` (the page on screen is not of
    /// this site, or there is none) or `"silent"` (it didn't answer).
    without: Option<&'static str>,
    /// The request without a page.
    estimate: Estimate,
}

/// First step: reads the page in `tab` if it is of `domain` (or a subdomain,
/// as the script would run there), and says what sending the request would
/// come to. Works in private tabs, like the page chat; nothing is stored.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn ai_ask_script(
    s: S<'_>,
    tab: Option<u64>,
    provider: Provider,
    model: String,
    domain: String,
    css: String,
    js: String,
    target: ScriptBox,
    prompt: String,
    earlier: Vec<ScriptTurn>,
) -> Result<ScriptQuestion, String> {
    key(provider)?;
    let domain = userscripts::normalise_domain(&domain).map_err(|e| e.to_string())?;
    let mut ask = ScriptAsk { domain, css, js, target, prompt, earlier, page: None };
    // First without the page: an empty request needs no page read.
    let estimate = ai::estimate_script(provider, &model, &ask, false)?;
    let shown = tab.map(TabId).and_then(|id| {
        let b = s.browser();
        let t = b.tab(id)?;
        let url = t.committed_url.clone().filter(|u| matches!(u.scheme(), "http" | "https"))?;
        userscripts::covers(&ask.domain, url.host_str()?).then(|| (id, t.is_private(), url))
    });
    let mut without = Some("elsewhere");
    let mut page = None;
    if let Some((id, _, url)) = &shown {
        without = Some("silent");
        let id = *id;
        let read = tauri::async_runtime::spawn_blocking(move || {
            let body = ai::SCRIPT_PAGE_JS.to_string();
            crate::saved::run_js(id, body, ai::MAX_SCRIPT_PAGE_REPORT, Duration::from_secs(15))
        })
        .await
        .map_err(|_| "Request failed.".to_string())?;
        if s.browser().tab(id).and_then(|t| t.committed_url.as_ref()) != Some(url) {
            return Err("The page changed while it was being read. Try again.".into());
        }
        if let Some(read) = read.and_then(|r| ai::parse_script_page(&r)) {
            let (site, cut) = (url.host_str().unwrap_or_default().to_string(), read.cut);
            ask.page = Some((url.clone(), read));
            page = Some(PageRead { site, cut, estimate: ai::estimate_script(provider, &model, &ask, true)? });
            without = None;
        }
    }
    let id = s.script_asks.hold(provider, model, shown.map(|(id, private, _)| (id, private)), ask);
    Ok(ScriptQuestion { id, page, without, estimate })
}

/// What a request in a box came to.
#[derive(Serialize)]
pub struct ScriptReply {
    /// The box's new contents, if they change.
    code: Option<String>,
    note: String,
    /// The code sends, loads or reads something it did not before
    /// ([`ai::reaches_out`]): the chrome says so.
    reaches_out: bool,
    input: u64,
    output: u64,
    /// Estimated cost in millionths of a dollar; `None` for a model without
    /// a known price.
    cost_micros: Option<u64>,
}

/// Second step: sends the request `id` stands for, with its page if `page`
/// (the user agreed to that). The draft is shown in the editor; it runs only
/// if the user saves it.
#[tauri::command]
pub async fn ai_write_script(s: S<'_>, id: u64, page: bool) -> Result<ScriptReply, String> {
    let Held { provider, model, tab, ask, .. } = s.script_asks.take(id).ok_or("That request is gone. Ask again.")?;
    if page {
        let (url, _) = ask.page.as_ref().ok_or("There is no page to send. Ask again.")?;
        // "This page", in the question, is the one still in its tab.
        let shown =
            tab.is_some_and(|(id, _)| s.browser().tab(id).is_some_and(|t| t.committed_url.as_ref() == Some(url)));
        if !shown {
            return Err("The page has changed since. Ask again.".into());
        }
    }
    let req = ai::script_request(provider, &key(provider)?, &model, &ask, page)?;
    let with = if page { ", with its page" } else { "" };
    let what = format!("write script for {}{with} ({model})", ask.domain);
    let (status, body) = send(&s, provider, Some(&model), &what, req).await?;
    let draft = ai::parse_script_reply(provider, status, &body, ask.target)?;
    let before = match ask.target {
        ScriptBox::Css => &ask.css,
        ScriptBox::Js => &ask.js,
    };
    let reaches_out = draft.code.as_ref().is_some_and(|code| ai::reaches_out(ask.target, before, code));
    let usage = ai::parse_usage(provider, &body).unwrap_or(ai::Usage { input: 0, output: 0 });
    Ok(ScriptReply {
        code: draft.code,
        note: draft.note,
        reaches_out,
        input: usage.input,
        output: usage.output,
        cost_micros: ai::estimate_cost_micros(provider, &model, usage),
    })
}

/// The user decided against it: the request and its page are forgotten.
#[tauri::command]
pub fn ai_drop_script(s: S<'_>, id: u64) {
    s.script_asks.take(id);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(target: ScriptBox) -> ScriptAsk {
        let (css, js, prompt) = (String::new(), String::new(), "x".into());
        ScriptAsk { domain: "example.com".into(), css, js, target, prompt, earlier: vec![], page: None }
    }

    #[test]
    fn a_request_waits_once_for_each_box() {
        let asks = ScriptAsks::default();
        let hold = |target, tab| asks.hold(Provider::OpenAi, "m".into(), tab, ask(target));
        let first = hold(ScriptBox::Css, None);
        let js = hold(ScriptBox::Js, None);
        let css = hold(ScriptBox::Css, Some((TabId(1), false)));
        assert!(asks.take(first).is_none(), "replaced by the next in its box");
        assert!(asks.take(css).is_some());
        assert!(asks.take(css).is_none(), "an answer counts once");
        let private = hold(ScriptBox::Css, Some((TabId(2), true)));
        asks.drop_private();
        assert!(asks.take(private).is_none());
        assert!(asks.take(js).is_some(), "the others stay");
    }
}
