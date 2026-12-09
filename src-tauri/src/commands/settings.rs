//! Settings → Blocked, the page behind new tabs, tab favicons, passkeys.

use super::*;

// ---- Settings → General → New tab ------------------------------------------

/// The page behind new tabs (2026-12-06, `snorkle_core::browser::backdrop`):
/// on or off, its address (as typed in the bar; `None` or blank: the
/// default page, `DEFAULT_BACKDROP_URL`, kept here since the chrome holds
/// no remote addresses) and whether its images are darkened until pointed
/// at. Sent at launch and when changed. Refused unless the address is an
/// http(s) page. Returns the address in effect, for Settings to show.
#[tauri::command]
pub fn set_backdrop(s: S<'_>, on: bool, url: Option<String>, dim: bool) -> Result<String, String> {
    use snorkle_core::browser::{Backdrop, DEFAULT_BACKDROP_URL};
    use snorkle_core::input::{interpret, Interpretation, DEFAULT_SEARCH};
    let raw = url.as_deref().map(str::trim).filter(|u| !u.is_empty()).unwrap_or(DEFAULT_BACKDROP_URL);
    let page = match interpret(raw, &DEFAULT_SEARCH) {
        Ok(Interpretation::Url(u)) if matches!(u.scheme(), "http" | "https") => u,
        _ => return Err("Enter a web address (https://…) for the page behind new tabs.".into()),
    };
    let shown = page.to_string();
    let backdrop = on.then_some(Backdrop { url: page, dim });
    // The backdrop's view modes are installed before its page is made, so
    // its first load already has them (both run on the main thread, in
    // order).
    let effects = s.browser().set_backdrop(backdrop);
    crate::scripts::apply(&s, true);
    s.run(effects);
    Ok(shown)
}

// ---- Settings → Blocked ----------------------------------------------------

use snorkle_core::blocklist::{BlockError, BlockList};

/// The block lists for Settings → Blocked, with the passage the chrome
/// asks for before a pattern is changed or removed (kept in the core so
/// there is one copy), and focus mode (2026-12-08): its list, and when it
/// ends while it is on.
#[derive(Serialize)]
pub struct BlockedState {
    patterns: Vec<String>,
    message: String,
    default_message: &'static str,
    passage: &'static str,
    focus_patterns: Vec<String>,
    /// Ms since the Unix epoch; absent while focus mode is off.
    focus_until_ms: Option<u64>,
    max_focus_ms: u64,
}

pub(super) fn blocked_state(list: &BlockList) -> BlockedState {
    BlockedState {
        patterns: list.patterns().to_vec(),
        message: list.settings().message.clone(),
        default_message: snorkle_core::blocklist::DEFAULT_MESSAGE,
        passage: snorkle_core::blocklist::UNBLOCK_PASSAGE,
        focus_patterns: list.focus_patterns().to_vec(),
        focus_until_ms: list.focus_until_ms(),
        max_focus_ms: snorkle_core::blocklist::MAX_FOCUS_MS,
    }
}

/// Applies `f` to a copy of the block list (given the time first), stores
/// it and makes it the browser's (which hides open pages that are now
/// blocked, and lifts focus mode's notices once it is off). The browser
/// stays locked throughout, so two changes cannot interleave. Watches for
/// the end of focus mode when it is on.
pub(crate) fn change_blocked<T>(
    s: &Arc<Shared>,
    f: impl FnOnce(&mut BlockList, u64) -> Result<T, BlockError>,
) -> Result<(T, BlockedState), String> {
    let Some(store) = s.store.clone() else { return Err("Storage unavailable".into()) };
    let (value, state, effects, focus) = {
        let mut b = s.browser();
        let mut list = b.blocklist().clone();
        let now = wall_ms();
        list.set_clock(now);
        let value = f(&mut list, now).map_err(|e| e.to_string())?;
        store.set_blocked(list.settings()).map_err(|e| format!("Not saved: {e}"))?;
        let state = blocked_state(&list);
        let focus = list.focus_active();
        let effects = b.set_blocklist(list);
        (value, state, effects, focus)
    };
    s.run(effects);
    if focus {
        watch_focus(s.clone());
    }
    Ok((value, state))
}

/// Which watcher is current: a newer one (focus mode started again or
/// extended) makes the older ones stop.
static FOCUS_WATCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The longest a watcher sleeps at once, so a clock change or an app that
/// was suspended past the end is noticed soon after.
const FOCUS_POLL_MS: u64 = 15_000;

/// Ends focus mode when its time comes: the list is given the time then,
/// and open tabs blocked by it show their pages again. Also started at
/// launch when focus mode was on.
pub(crate) fn watch_focus(s: Arc<Shared>) {
    use std::sync::atomic::Ordering;
    let id = FOCUS_WATCH.fetch_add(1, Ordering::SeqCst) + 1;
    let spawned = std::thread::Builder::new().name("focus-mode".into()).spawn(move || loop {
        if FOCUS_WATCH.load(Ordering::SeqCst) != id {
            return;
        }
        let Some(until) = s.browser().blocklist().focus_until_ms() else { return };
        let now = wall_ms();
        if now >= until {
            if let Err(e) = change_blocked(&s, |l, now| {
                l.set_clock(now);
                Ok(())
            }) {
                s.toast(&format!("Focus mode ended, but the block list was not saved: {e}"));
            }
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis((until - now).min(FOCUS_POLL_MS)));
    });
    if spawned.is_err() {
        eprintln!("[snorkle] focus mode: could not start its timer");
    }
}

/// The list as loaded at launch, given the time (focus mode may have ended
/// while the app was closed), with focus mode watched if it is still on.
pub(crate) fn load_blocklist(s: &Arc<Shared>, stored: snorkle_core::blocklist::BlockSettings) {
    let mut list = BlockList::from_settings(stored);
    list.set_clock(wall_ms());
    let focus = list.focus_active();
    let _ = s.browser().set_blocklist(list);
    if focus {
        watch_focus(s.clone());
    }
}

#[tauri::command]
pub fn get_blocked(s: S<'_>) -> BlockedState {
    let mut list = s.browser().blocklist().clone();
    list.set_clock(wall_ms());
    blocked_state(&list)
}

/// Which of `urls` (pins' and bookmarks' saved addresses) focus mode
/// blocks now (owner request 2026-12-09: they show greyed out and cannot be
/// opened while it lasts). In the same order; false for what does not parse
/// and past the first 500. Reveals nothing the chrome does not already hold
/// (it has the lists and the addresses); the matching stays in Rust.
#[tauri::command]
pub fn focus_blocked(s: S<'_>, urls: Vec<String>) -> Vec<bool> {
    use snorkle_core::blocklist::BlockedBy;
    let mut list = s.browser().blocklist().clone();
    list.set_clock(wall_ms());
    urls.iter()
        .enumerate()
        .map(|(i, u)| {
            i < 500
                && u.len() <= 8192
                && Url::parse(u).is_ok_and(|url| list.blocked_by(&url) == Some(BlockedBy::Focus))
        })
        .collect()
}

fn pattern_arg(p: &str) -> Result<(), String> {
    if p.len() > 4 * snorkle_core::blocklist::MAX_PATTERN_LEN {
        return Err("That pattern is too long.".into());
    }
    Ok(())
}

/// Adds an address pattern (a regular expression; see
/// `snorkle_core::blocklist`). Adding needs nothing else.
#[tauri::command]
pub async fn add_blocked(s: S<'_>, pattern: String) -> Result<BlockedState, String> {
    pattern_arg(&pattern)?;
    change_blocked(s.inner(), |l, _| l.add(&pattern)).map(|(_, st)| st)
}

/// Adds a pattern to Focus Blocked (focus mode, 2026-12-08); free, as
/// above.
#[tauri::command]
pub async fn add_focus_blocked(s: S<'_>, pattern: String) -> Result<BlockedState, String> {
    pattern_arg(&pattern)?;
    change_blocked(s.inner(), |l, _| l.add_focus(&pattern)).map(|(_, st)| st)
}

/// The tab's site and its subdomains as a pattern, from the core's
/// committed URL (not from the caller).
fn tab_site_pattern(s: &S<'_>, tab: u64) -> Result<String, String> {
    let url = s.browser().tab(TabId(tab)).and_then(|t| t.committed_url.clone()).ok_or("No page to block")?;
    snorkle_core::blocklist::site_pattern(&url).ok_or_else(|| "This address cannot be blocked by site.".into())
}

/// "Block This Site" (⋯ menu): blocks the tab's site and its subdomains.
/// Returns the pattern added.
#[tauri::command]
pub async fn block_site(s: S<'_>, tab: u64) -> Result<String, String> {
    let pattern = tab_site_pattern(&s, tab)?;
    change_blocked(s.inner(), |l, _| l.add(&pattern)).map(|(p, _)| p)
}

/// "Focus Block This Site" (⋯ menu): the same, into Focus Blocked.
#[tauri::command]
pub async fn focus_block_site(s: S<'_>, tab: u64) -> Result<String, String> {
    let pattern = tab_site_pattern(&s, tab)?;
    change_blocked(s.inner(), |l, _| l.add_focus(&pattern)).map(|(p, _)| p)
}

/// Changes (`replacement`) or removes (`None`) a pattern. Refused unless
/// `passage` is the unblock passage, typed out in full.
#[tauri::command]
pub async fn edit_blocked(
    s: S<'_>,
    pattern: String,
    replacement: Option<String>,
    passage: String,
) -> Result<BlockedState, String> {
    if let Some(r) = &replacement {
        pattern_arg(r)?;
    }
    change_blocked(s.inner(), |l, _| l.edit(&pattern, replacement.as_deref(), &passage)).map(|(_, st)| st)
}

/// The same for Focus Blocked: the passage is needed only while focus mode
/// is on (empty otherwise).
#[tauri::command]
pub async fn edit_focus_blocked(
    s: S<'_>,
    pattern: String,
    replacement: Option<String>,
    passage: String,
) -> Result<BlockedState, String> {
    if let Some(r) = &replacement {
        pattern_arg(r)?;
    }
    change_blocked(s.inner(), |l, _| l.edit_focus(&pattern, replacement.as_deref(), &passage)).map(|(_, st)| st)
}

/// Starts focus mode until `until_ms` (ms since the Unix epoch; the chrome
/// turns a duration or a time of day into it), or extends it: at least a
/// minute and at most 12 hours from now, never earlier than an end already
/// set (`BlockList::start_focus`).
#[tauri::command]
pub async fn start_focus(s: S<'_>, until_ms: u64) -> Result<BlockedState, String> {
    change_blocked(s.inner(), |l, now| l.start_focus(until_ms, now)).map(|(_, st)| st)
}

/// Ends focus mode early: refused unless `passage` is the unblock passage.
#[tauri::command]
pub async fn end_focus(s: S<'_>, passage: String) -> Result<BlockedState, String> {
    change_blocked(s.inner(), |l, _| l.end_focus(&passage)).map(|(_, st)| st)
}

/// The message shown in a blocked tab (empty: the default).
#[tauri::command]
pub async fn set_blocked_message(s: S<'_>, message: String) -> Result<BlockedState, String> {
    let message: String = message.chars().take(4 * snorkle_core::blocklist::MAX_MESSAGE_CHARS).collect();
    change_blocked(s.inner(), |l, _| {
        l.set_message(&message);
        Ok(())
    })
    .map(|(_, st)| st)
}

// ---- tab favicons ----------------------------------------------------------

/// Favicons for the tab list and the bookmarks: which host each tab's page
/// and each bookmark is on, and the stored icons of those hosts the chrome
/// does not have yet (`have`).
#[derive(Serialize)]
pub struct TabIcons {
    /// Tab id → favicon host (tabs on an https page only).
    tabs: std::collections::HashMap<u64, String>,
    /// Bookmark URL → favicon host (https bookmarks only).
    bookmarks: std::collections::HashMap<String, String>,
    /// Host → `data:image/png;base64,…`.
    icons: std::collections::HashMap<String, String>,
    /// Host → the icon's copy for the dark appearance (2026-11-24), for
    /// icons too dark to see there (sent with the icon).
    dark: std::collections::HashMap<String, String>,
}

/// Hosts come from the core's committed URLs, not from the caller. Missing
/// icons are fetched (once per session) for non-private tabs only, so a
/// private visit is never fetched or written to disk; a private tab still
/// shows an icon already stored for its host.
#[tauri::command]
pub async fn tab_icons(s: S<'_>, have: Vec<String>) -> Result<TabIcons, String> {
    let have: std::collections::HashSet<String> = have.into_iter().take(1000).collect();
    let pages: Vec<(u64, String, bool)> = {
        let b = s.browser();
        b.tab_ids()
            .into_iter()
            .filter_map(|id| {
                let t = b.tab(id)?;
                let host = snorkle_core::storage::favicon_host(t.committed_url.as_ref()?.as_str())?;
                Some((id.0, host, t.is_private()))
            })
            .collect()
    };
    let mut out = TabIcons {
        tabs: Default::default(),
        bookmarks: Default::default(),
        icons: Default::default(),
        dark: Default::default(),
    };
    let Some(store) = s.store.clone() else { return Ok(out) };
    let want = |host: &String, private: bool, out: &mut TabIcons| {
        if have.contains(host) || out.icons.contains_key(host) {
            return;
        }
        match store.icon(host).and_then(|png| snorkle_core::storage::png_data_url(&png)) {
            Some(url) => {
                out.icons.insert(host.clone(), url);
                if let Some(dark) = store.icon_dark(host).and_then(|png| snorkle_core::storage::png_data_url(&png)) {
                    out.dark.insert(host.clone(), dark);
                }
            }
            None if !private => crate::pins::fetch_icon(&s, host.clone()),
            None => {}
        }
    };
    for (id, host, private) in pages {
        want(&host, private, &mut out);
        out.tabs.insert(id, host);
    }
    // Bookmarks are never private (private tabs cannot be bookmarked).
    for b in store.bookmarks() {
        if let Some(host) = snorkle_core::storage::favicon_host(&b.url) {
            want(&host, false, &mut out);
            out.bookmarks.insert(b.url, host);
        }
    }
    Ok(out)
}

/// Passkeys (Settings → General; owner request 2026-11-23): whether this
/// build is signed with Apple's passkey entitlement for browsers (macOS;
/// `None` on iPadOS, where the default-browser entitlement counts) and the
/// person's permission for Snorkle to use their passkeys.
#[derive(Serialize)]
pub struct PasskeyStatus {
    entitled: Option<bool>,
    permission: &'static str,
}

#[tauri::command]
pub async fn passkey_status() -> Result<PasskeyStatus, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    snorkle_content::dispatch_main(move || {
        use snorkle_content::passkeys;
        let _ = tx.send(PasskeyStatus { entitled: passkeys::entitled(), permission: passkeys::permission().name() });
    });
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(5)).ok())
        .await
        .ok()
        .flatten()
        .ok_or_else(|| "Passkey status unavailable.".to_string())
}

/// Asks the person, with the system's prompt, whether Snorkle may use their
/// passkeys; returns their answer (`PasskeyPermission::name`). Refused on
/// macOS in a build without the entitlement, where pages cannot use
/// passkeys whatever the answer.
#[tauri::command]
pub async fn request_passkeys() -> Result<&'static str, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    snorkle_content::dispatch_main(move || {
        use snorkle_content::passkeys;
        if passkeys::entitled() == Some(false) {
            let _ = tx.send(None);
            return;
        }
        passkeys::request_permission(Box::new(move |p| {
            let _ = tx.send(Some(p.name()));
        }));
    });
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(600)).ok())
        .await
        .ok()
        .flatten()
        .ok_or_else(|| "No answer.".to_string())?
        .ok_or_else(|| "This build is not signed with Apple's passkey entitlement.".to_string())
}
