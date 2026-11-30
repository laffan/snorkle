//! SECURITY-REVIEW: JavaScript dialogs (`alert`, `confirm`, `prompt`;
//! owner request 2026-11-30, channel C26). Until then they were suppressed
//! and the chrome showed a note.
//!
//! WebKit hands the UI delegate (`delegates.rs`) the dialog's text, the
//! asking frame (its security origin comes from WebKit) and a completion
//! handler, and the page's script waits until the handler is called. The
//! handler is held here under a request id while the chrome asks the user
//! (`ContentEvents::page_dialog`); the chrome draws the dialog itself, in
//! its confirmation, a hole the page cannot draw over or under (§5f), and
//! names the frame's site. The answer comes back through
//! `ContentHost::answer_page_dialog`.
//!
//! Security assumptions:
//! - The text is page-controlled: the app cleans it
//!   (`snorkle_core::text::sanitize_dialog_text`) and the chrome inserts it
//!   with `textContent`. What goes back to the page is the user's choice
//!   and, for a prompt, what they typed (at most `MAX_PROMPT_ANSWER_CHARS`).
//! - Every held handler is called exactly once: by the answer, by
//!   [`dismiss_tab`] (the tab navigates from the chrome, its web view is
//!   destroyed, or its web process ends), or at once when the tab already
//!   has `MAX_PENDING_DIALOGS` waiting. WebKit raises an exception if a
//!   handler is released without being called.
//! - Main thread only (`thread_local`), as the delegate callbacks are.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use snorkle_core::tabs::TabId;

use crate::{ContentEvents, PageDialog, MAX_PENDING_DIALOGS, MAX_PROMPT_ANSWER_CHARS};

/// Calls WebKit's completion handler: OK (`true`) or Cancel, and a
/// prompt's text.
pub type Reply = Box<dyn FnOnce(bool, Option<String>)>;

struct Pending {
    tab: TabId,
    reply: Reply,
    events: Rc<dyn ContentEvents>,
}

thread_local! {
    static PENDING: RefCell<HashMap<u64, Pending>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u64> = const { Cell::new(1) };
}

/// Holds `reply` and asks the user through the app. A tab with too many
/// dialogs waiting gets Cancel at once.
pub fn ask(tab: TabId, events: &Rc<dyn ContentEvents>, dialog: PageDialog, reply: Reply) {
    let waiting = PENDING.with(|p| p.borrow().values().filter(|x| x.tab == tab).count());
    if waiting >= MAX_PENDING_DIALOGS {
        reply(false, None);
        return;
    }
    let id = NEXT.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    });
    PENDING.with(|p| p.borrow_mut().insert(id, Pending { tab, reply, events: events.clone() }));
    events.page_dialog(tab, id, dialog);
}

/// The user's answer (OK or Cancel, and a prompt's text). Unknown or
/// already answered ids are ignored.
pub fn answer(id: u64, ok: bool, text: Option<String>) {
    let Some(p) = PENDING.with(|p| p.borrow_mut().remove(&id)) else { return };
    let text = text.map(|t| t.chars().take(MAX_PROMPT_ANSWER_CHARS).collect());
    (p.reply)(ok, text);
}

/// Dismisses (Cancel) every dialog `tab` has waiting, and tells the app.
pub fn dismiss_tab(tab: TabId) {
    let gone: Vec<(u64, Pending)> = PENDING.with(|p| {
        let mut p = p.borrow_mut();
        let ids: Vec<u64> = p.iter().filter(|(_, x)| x.tab == tab).map(|(id, _)| *id).collect();
        ids.into_iter().filter_map(|id| p.remove(&id).map(|x| (id, x))).collect()
    });
    for (id, p) in gone {
        (p.reply)(false, None);
        p.events.page_dialog_closed(id);
    }
}
