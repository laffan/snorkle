//! SECURITY-REVIEW: Save for Later's archives (owner request 2026-11-09;
//! the method of laffan/thedailyprophet, as WebKit web archives).
//!
//! Capture (channel C22): when the user saves a page, or adds pages to a
//! saved one, the tab's page is read three ways, all from the app's own
//! web view: WebKit's own archive of it (`createWebArchiveData`: the
//! resources WebKit holds, cross-origin ones included, and the live
//! document as a fallback), then the constant capture script in the
//! page's client world (`snorkle_core::later`): the page's HTML as the
//! server sends it and the URLs it loaded, then those resources WebKit did
//! not have, fetched with the page's session and handed over by index.
//! Everything is checked and bounded in `snorkle_core::later` before it is
//! written. Nothing from the page decides a file name or reaches the
//! chrome other than as text.
//!
//! Reading: the archive of one page is loaded with `loadData:` as a web
//! archive under the page's own URL; WebKit answers the page's requests
//! from it, so the page works offline. Links to other pages of the archive
//! open from the archive (`Browser::show_saved_copy`,
//! `Effect::OpenSavedPage`).

use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use snorkle_core::conversation::{self, Site};
use snorkle_core::later::{self, PageCapture};
use snorkle_core::tabs::{Profile, SavedCopy, TabId};
use snorkle_core::webarchive;
use snorkle_core::Url;

use crate::state::{now_ms, with_host, ChromeEvent, Shared};

/// Largest WebKit archive read (its subresources and the live document).
const MAX_WEBKIT_ARCHIVE: usize = 96 * 1024 * 1024;
/// Resources fetched per round of the capture script.
const FETCH_BATCH: usize = 8;
/// The longest a whole capture runs; resources not fetched by then are
/// left out.
const CAPTURE_BUDGET: Duration = Duration::from_secs(90);

/// Waits on the main thread's answer, at most `limit`.
fn wait<T>(rx: mpsc::Receiver<T>, limit: Duration) -> Option<T> {
    rx.recv_timeout(limit).ok()
}

/// Runs constant code in `tab`'s page (client world, main frame) and waits
/// for the string it returns, at most `max` bytes (blocking: call it off the
/// main thread).
pub(crate) fn run_js(tab: TabId, body: String, max: usize, limit: Duration) -> Option<String> {
    let (tx, rx) = mpsc::channel();
    snorkle_content::dispatch_main(move || {
        let tx2 = tx.clone();
        let mut ran = false;
        with_host(|h| {
            ran = true;
            h.run_capture(tab, &body, max, Box::new(move |r| drop(tx.send(r))));
        });
        if !ran {
            let _ = tx2.send(None);
        }
    });
    wait(rx, limit).flatten()
}

fn webkit_archive(tab: TabId) -> Option<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    snorkle_content::dispatch_main(move || {
        let tx2 = tx.clone();
        let mut ran = false;
        with_host(|h| {
            ran = true;
            h.web_archive(tab, MAX_WEBKIT_ARCHIVE, Box::new(move |r| drop(tx.send(r))));
        });
        if !ran {
            let _ = tx2.send(None);
        }
    });
    wait(rx, Duration::from_secs(30)).flatten()
}

/// Captures the page `tab` shows, as page `page_url` (blocking: call it
/// off the main thread). `None` when the tab has no live page to read.
/// `progress` gets how far it is, 0–100.
pub fn capture(tab: TabId, page_url: &str, fallback_title: &str, progress: &dyn Fn(u8)) -> Option<PageCapture> {
    let started = Instant::now();
    let wk = webkit_archive(tab);
    progress(15);
    let (wk_main, mut resources) = match wk.as_deref() {
        Some(bytes) => (webarchive::read_main(bytes), webarchive::read_subresources(bytes).unwrap_or_default()),
        None => (None, Vec::new()),
    };
    drop(wk);
    let report = run_js(tab, later::CAPTURE_START_JS.to_string(), later::MAX_START_BYTES, Duration::from_secs(30))
        .and_then(|t| later::parse_start(&t));
    progress(25);
    if let Some(report) = &report {
        let have: std::collections::HashSet<String> =
            resources.iter().filter_map(|r| later::clean_url(&r.url)).map(|u| u.to_string()).collect();
        let wanted: Vec<usize> = report
            .urls
            .iter()
            .enumerate()
            .filter(|(_, u)| u.as_ref().is_some_and(|u| !have.contains(u.as_str())))
            .map(|(i, _)| i)
            .collect();
        let rounds = wanted.len().div_ceil(FETCH_BATCH).max(1);
        'fetch: for (n, chunk) in wanted.chunks(FETCH_BATCH).enumerate() {
            if started.elapsed() > CAPTURE_BUDGET {
                break;
            }
            progress((25 + 70 * n / rounds) as u8);
            run_js(tab, later::fetch_js(chunk), 64, Duration::from_secs(45));
            loop {
                let Some(text) =
                    run_js(tab, later::DRAIN_JS.to_string(), later::MAX_DRAIN_BYTES, Duration::from_secs(30))
                else {
                    break 'fetch;
                };
                let Some((items, more)) = later::parse_drain(&text, &report.urls) else { break 'fetch };
                resources.extend(items);
                if !more {
                    break;
                }
            }
        }
        run_js(tab, later::END_JS.to_string(), 64, Duration::from_secs(5));
    }
    progress(100);
    // The server's HTML runs its scripts as it did online; WebKit's copy of
    // the live document (when the HTML could not be fetched again) already
    // ran them and is shown with JavaScript off.
    let (html, scripts) = match (report.as_ref().and_then(|r| r.html.clone()), wk_main) {
        (Some(h), _) => (h.into_bytes(), true),
        (None, Some(m)) if m.data.len() <= later::MAX_PAGE_BYTES => (m.data, false),
        _ => return None,
    };
    let title = report
        .as_ref()
        .map(|r| r.title.clone())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| fallback_title.to_string());
    Some(PageCapture { url: page_url.to_string(), title, html, scripts, resources })
}

/// AI conversations (owner request 2026-11-15; chatgpt.com, claude.ai,
/// gemini.google.com): the thread as a page of its own
/// (`snorkle_core::conversation`): earlier turns loaded, the thread
/// scrolled through so every turn is read (long threads keep only the
/// turns in view in the document), then the reader's place restored.
/// The page is shown with JavaScript off, with the images WebKit holds
/// for it. Without any turn found, WebKit's copy of the live document
/// (also with JavaScript off): the site's own HTML is an app shell that
/// shows nothing offline.
fn capture_conversation(
    tab: TabId,
    site: Site,
    url: &Url,
    title: &str,
    saved_ms: u64,
    captured: bool,
    progress: &dyn Fn(u8),
) -> Option<PageCapture> {
    let started = Instant::now();
    // In capture mode (2026-11-16) the reader has scrolled through the
    // thread already: what was captured is saved as it is.
    let steps = if captured {
        0
    } else {
        run_js(tab, conversation::start_js(), conversation::MAX_STEP_BYTES, Duration::from_secs(30))
            .and_then(|t| conversation::parse_steps(&t))
            .unwrap_or(0)
    };
    progress(10);
    while steps > 0 && started.elapsed() < Duration::from_secs(85) {
        let Some((done, pct)) =
            run_js(tab, conversation::STEP_JS.to_string(), conversation::MAX_STEP_BYTES, Duration::from_secs(15))
                .and_then(|t| conversation::parse_step(&t))
        else {
            break;
        };
        progress(10 + (pct as u32 * 70 / 100) as u8);
        if done {
            break;
        }
    }
    let end = run_js(tab, conversation::END_JS.to_string(), conversation::MAX_END_BYTES, Duration::from_secs(30));
    progress(85);
    let wk = webkit_archive(tab);
    progress(95);
    match end.and_then(|t| conversation::parse(&t)) {
        Some(conv) => {
            let resources = wk
                .as_deref()
                .and_then(webarchive::read_subresources)
                .unwrap_or_default()
                .into_iter()
                .filter(|r| later::clean_url(&r.url).is_some_and(|u| conv.images.contains(&u)))
                .collect();
            let html = conversation::to_html(&conv, site, url, title, saved_ms);
            Some(PageCapture { url: url.to_string(), title: title.to_string(), html, scripts: false, resources })
        }
        None => {
            let bytes = wk?;
            let main = webarchive::read_main(&bytes).filter(|m| m.data.len() <= later::MAX_PAGE_BYTES)?;
            let resources = webarchive::read_subresources(&bytes).unwrap_or_default();
            Some(PageCapture { url: url.to_string(), title: title.to_string(), html: main.data, scripts: false, resources })
        }
    }
}

/// Capture mode for an AI conversation (owner request 2026-11-16): begins
/// noting the thread's turns as the reader scrolls (`conversation::
/// capture_begin_js`). `Some(count)` when it began.
pub fn begin_capture(tab: TabId) -> Option<u32> {
    run_js(tab, conversation::capture_begin_js(), conversation::MAX_STEP_BYTES, Duration::from_secs(10))
        .and_then(|t| conversation::parse_count(&t))
}

/// How many turns capture mode holds, or `None` when none is running.
pub fn capture_count(tab: TabId) -> Option<u32> {
    run_js(tab, conversation::CAPTURE_COUNT_JS.to_string(), conversation::MAX_STEP_BYTES, Duration::from_secs(5))
        .and_then(|t| conversation::parse_count(&t))
}

/// Ends capture mode without saving.
pub fn cancel_capture(tab: TabId) {
    run_js(tab, conversation::CAPTURE_CANCEL_JS.to_string(), conversation::MAX_STEP_BYTES, Duration::from_secs(5));
}

/// Save for Later (blocking): the archive when the tab has a live page
/// (`live`; its view modes are taken off the loaded page first so hidden
/// images and CSS backgrounds load and are kept, owner request 2026-11-09;
/// its settings and installed scripts are left alone), then the item is
/// stored and the tab closed. No thumbnail is taken (owner request
/// 2026-11-23: saved pages are listed without pictures). The chrome is told
/// how far it is (`ChromeEvent::LaterProgress`). If storing fails, the page
/// gets its view modes back.
pub fn save(shared: &Arc<Shared>, tab: TabId, url: &Url, title: &str, live: bool, captured: bool) -> Result<(), String> {
    let store = shared.store.clone().ok_or("Saving is not available.")?;
    let report = |p: u8| (shared.emit)(ChromeEvent::LaterProgress(tab, "save", p.min(100)));
    report(1);
    if live {
        plain_view(tab);
    }
    report(10);
    let progress = |p: u8| report(10 + (p as u32 * 86 / 100) as u8);
    let capture = match conversation::site_of(url) {
        _ if !live => None,
        Some(site) => capture_conversation(tab, site, url, title, wall_ms(), captured, &progress),
        None => capture(tab, url.as_str(), title, &progress),
    };
    let added = store.later().add(url.as_str(), title, None, capture, wall_ms());
    match added {
        Ok(Some(_)) => {}
        failed => {
            if live {
                restore_view(tab);
            }
            return Err(match failed {
                Err(e) => e.to_string(),
                _ => "This page can't be saved.".into(),
            });
        }
    }
    report(100);
    let effects = shared.browser().close(tab, now_ms());
    shared.run(effects);
    Ok(())
}

/// Save for Later on a history row (blocking; owner request 2026-11-23):
/// loads `url` in a hidden tab of the default profile
/// (`Browser::open_in_background`, through the navigation policy), waits
/// for it to finish loading, then saves it as a tab's own button does
/// (`save`), which closes the tab. A page that does not load (blocked, an
/// error, 40 s) or cannot be saved is not saved, and its tab is closed.
pub fn save_url(shared: &Arc<Shared>, url: Url) -> Result<(), String> {
    let (tab, effects) = shared.browser().open_in_background(url, now_ms());
    shared.run(effects);
    let tab = tab.ok_or("This page can't be opened.")?;
    (shared.emit)(ChromeEvent::LaterProgress(tab, "save", 1));
    let close = || {
        let effects = shared.browser().close(tab, now_ms());
        shared.run(effects);
    };
    if !wait_loaded(shared, tab, Duration::from_secs(40)) {
        close();
        return Err("The page didn't load, so it wasn't saved.".into());
    }
    // Lazy content and data requests settle after the load event.
    std::thread::sleep(Duration::from_millis(1500));
    let page = {
        let b = shared.browser();
        b.tab(tab).and_then(|t| {
            let url = t.committed_url.clone().filter(|u| matches!(u.scheme(), "http" | "https"))?;
            Some((url, t.title.clone(), t.life == snorkle_core::tabs::Life::Live && t.notice.is_none()))
        })
    };
    let Some((page, title, live)) = page else {
        close();
        return Err("The page didn't load, so it wasn't saved.".into());
    };
    let saved = save(shared, tab, &page, &title, live, false);
    if saved.is_err() {
        close();
    }
    saved
}

fn wall_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Shows the tab's loaded page without view modes (black and white,
/// hidden media, dark), then waits for it to show its
/// images. Only that page changes: the tab's view-mode settings and the
/// scripts installed for its (and its popups') later loads stay as they
/// are, so no other tab is affected.
fn plain_view(tab: TabId) {
    snorkle_content::dispatch_main(move || with_host(|h| h.force_plain(tab, true)));
    // Hidden images fade in (0.3 s) and CSS background images start
    // loading only now.
    std::thread::sleep(Duration::from_millis(1500));
}

fn restore_view(tab: TabId) {
    snorkle_content::dispatch_main(move || with_host(|h| h.force_plain(tab, false)));
}

/// Shows page `page` (the first page when `None`) of saved item `item` in
/// `tab`, or in a new tab when `tab` is `None` (blocking: reads the
/// archive). With `picking`, the page is shown with JavaScript off and link
/// taps choose pages to add. Returns the tab.
pub fn show(
    shared: &Arc<Shared>,
    tab: Option<TabId>,
    item: &str,
    page: Option<&str>,
    picking: bool,
) -> Result<TabId, String> {
    let store = shared.store.clone().ok_or("Saving is not available.")?;
    let open = store.later().archive(item, page).ok_or("This page has no saved copy.")?;
    // A saved copy has its own tab (never an ordinary one): opening the
    // item again returns to it.
    let existing = shared.browser().saved_tab(item);
    let tab = match (tab, existing) {
        (Some(t), _) => {
            if shared.browser().saved_copy(t).is_none_or(|c| c.item != item) {
                return Err("That tab is gone.".into());
            }
            t
        }
        (None, Some(t)) if !picking => {
            let effects = shared.browser().activate(t, now_ms());
            shared.run(effects);
            return Ok(t);
        }
        (None, Some(t)) => {
            let effects = shared.browser().activate(t, now_ms());
            shared.run(effects);
            t
        }
        (None, None) => {
            let (t, effects) = shared.browser().new_tab(Profile::Default, now_ms());
            shared.run(effects);
            t
        }
    };
    let copy = SavedCopy {
        item: item.to_string(),
        page: open.page.clone(),
        pages: open.pages.clone(),
        saved_ms: open.saved_ms,
        committed: false,
        picking: picking.then(Vec::new),
        adding: false,
    };
    let effects = shared.browser().show_saved_copy(tab, copy);
    shared.run(effects);
    if shared.browser().saved_copy(tab).is_none() {
        return Err("The saved copy could not be shown here.".into());
    }
    let (url, data, scripts) = (open.page, open.data, open.scripts && !picking);
    snorkle_content::dispatch_main(move || with_host(|h| h.load_archive(tab, &url, data, scripts)));
    Ok(tab)
}

/// `Effect::OpenSavedPage`: a link (or Reload) in a saved archive's tab.
pub fn open_page(shared: Arc<Shared>, tab: TabId, item: String, url: Url) {
    let _ = std::thread::Builder::new().name("snorkle-saved".into()).spawn(move || {
        if let Err(e) = show(&shared, Some(tab), &item, Some(url.as_str()), false) {
            shared.toast(&e);
        }
    });
}

/// Adds the chosen links' pages to a saved item (blocking): each is loaded
/// live in `tab`, captured once it has finished loading, and stored; then
/// the item's first page is shown again. Returns how many were added.
pub fn add_pages(shared: &Arc<Shared>, tab: TabId, item: &str, links: Vec<Url>) -> Result<usize, String> {
    let store = shared.store.clone().ok_or("Saving is not available.")?;
    let total = links.len();
    let mut captures = Vec::new();
    shared.browser().set_adding(tab, true);
    let report = |done: usize, p: u8| {
        let overall = (done * 100 + p as usize) / total.max(1);
        (shared.emit)(ChromeEvent::LaterProgress(tab, "add", overall.min(99) as u8));
    };
    for (i, link) in links.into_iter().enumerate() {
        report(i, 0);
        let effects = shared.browser().navigate_trusted(tab, link.clone(), now_ms());
        shared.run(effects);
        if !wait_loaded(shared, tab, Duration::from_secs(40)) {
            continue;
        }
        // Lazy content and data requests settle after the load event.
        std::thread::sleep(Duration::from_millis(1500));
        let title = shared.browser().tab(tab).map(|t| t.title.clone()).unwrap_or_default();
        if let Some(c) = capture(tab, link.as_str(), &title, &|p| report(i, 30 + p * 70 / 100)) {
            captures.push(c);
        }
    }
    let added = captures.len();
    let stored =
        if added > 0 { store.later().add_pages(item, captures).map(|_| ()).map_err(|e| e.to_string()) } else { Ok(()) };
    shared.browser().set_adding(tab, false);
    (shared.emit)(ChromeEvent::LaterProgress(tab, "add", 100));
    stored?;
    show(shared, Some(tab), item, None, false)?;
    Ok(added)
}

/// Waits until `tab` has started and finished a load (or `limit`).
fn wait_loaded(shared: &Arc<Shared>, tab: TabId, limit: Duration) -> bool {
    let start = Instant::now();
    let mut seen_loading = false;
    while start.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(250));
        let b = shared.browser();
        let Some(t) = b.tab(tab) else { return false };
        if t.notice.is_some() {
            return false;
        }
        if t.loading || t.provisional {
            seen_loading = true;
        } else if seen_loading || start.elapsed() > Duration::from_secs(3) {
            return t.committed_url.is_some();
        }
    }
    false
}
