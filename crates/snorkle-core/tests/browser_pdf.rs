//! PDF pages (2026-12-10): the main frame's response marks a page as a
//! PDF at its commit, and a back/forward cache load (no response) keeps
//! what the tab last saw at that address.

mod common;
use common::*;

fn pdf(b: &Browser, tab: TabId) -> bool {
    b.view().tabs.into_iter().find(|t| t.id == tab).is_some_and(|t| t.pdf)
}

fn load(b: &mut Browser, tab: TabId, url: &str, response: Option<bool>) {
    let url = u(url);
    let (v, _) = b.decide_navigation(tab, &url, Frame::Main, NavKind::Other, 0);
    assert_eq!(v, Verdict::Allow);
    b.on_provisional_start(tab);
    if let Some(is_pdf) = response {
        b.on_main_document(tab, is_pdf);
    }
    b.on_commit(tab, url);
    b.on_finish(tab);
}

#[test]
fn the_response_marks_a_pdf_at_commit() {
    let mut b = browser(4);
    let (t, _) = open_and_load(&mut b, "https://example.com/", 0);
    assert!(!pdf(&b, t));
    load(&mut b, t, "https://example.com/paper.pdf", Some(true));
    assert!(pdf(&b, t));
    load(&mut b, t, "https://example.com/next", Some(false));
    assert!(!pdf(&b, t));
}

#[test]
fn a_back_forward_cache_load_keeps_what_was_seen() {
    let mut b = browser(4);
    let (t, _) = open_and_load(&mut b, "https://example.com/", 0);
    load(&mut b, t, "https://example.com/doc", Some(true));
    load(&mut b, t, "https://example.com/other", Some(false));
    load(&mut b, t, "https://example.com/doc", None);
    assert!(pdf(&b, t));
    load(&mut b, t, "https://example.com/other", None);
    assert!(!pdf(&b, t));
    // The same address answered with HTML later is forgotten as a PDF.
    load(&mut b, t, "https://example.com/doc", Some(false));
    load(&mut b, t, "https://example.com/doc", None);
    assert!(!pdf(&b, t));
}

#[test]
fn a_response_outside_a_navigation_is_ignored() {
    let mut b = browser(4);
    let (t, _) = open_and_load(&mut b, "https://example.com/", 0);
    b.on_main_document(t, true);
    b.on_url_changed(t, u("https://example.com/#x"), 0);
    assert!(!pdf(&b, t));
}
