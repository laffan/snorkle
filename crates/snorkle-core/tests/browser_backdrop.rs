//! `Browser` state machine (2026-12-06): the page behind new tabs' start
//! page (Settings → General → New tab).

mod common;
use common::*;

fn shows(out: &[Effect], tab: TabId, pane: Pane) -> bool {
    out.iter().any(|e| matches!(e, Effect::ShowView { tab: t, pane: p } if *t == tab && *p == pane))
}

fn loads(out: &[Effect], tab: TabId, url: &str) -> bool {
    out.iter().any(|e| match e {
        Effect::CreateView { tab: t, then: AfterCreate::Load(l), .. } => *t == tab && l.as_str() == url,
        Effect::Load { tab: t, url: l } => *t == tab && l.as_str() == url,
        _ => false,
    })
}

fn on(dim: bool) -> Option<Backdrop> {
    Some(Backdrop { url: u(DEFAULT_BACKDROP_URL), dim })
}

/// A browser with one loaded tab and the backdrop on, then a new tab
/// whose start page shows the backdrop's loaded page.
fn with_backdrop() -> (Browser, TabId, TabId, TabId) {
    let mut b = browser(6);
    let (a, _) = open_and_load(&mut b, "https://a.example/", 0);
    b.set_backdrop(on(false));
    let bd = b.backdrop_tab().expect("made with the setting");
    let (n, out) = b.new_tab(Profile::Default, 1);
    assert!(loads(&out, bd, DEFAULT_BACKDROP_URL), "loaded when a start page comes on screen");
    let out = webkit_load(&mut b, bd, DEFAULT_BACKDROP_URL);
    assert!(shows(&out, bd, Pane::Full), "shown behind the start page");
    (b, a, n, bd)
}

#[test]
fn the_backdrop_shows_behind_start_pages_and_is_never_listed_saved_or_recorded() {
    let mut b = browser(6);
    let (a, _) = open_and_load(&mut b, "https://a.example/", 0);
    let out = b.set_backdrop(on(false));
    let bd = b.backdrop_tab().unwrap();
    assert!(!out.iter().any(|e| matches!(e, Effect::CreateView { .. })), "no page until a start page shows");
    assert!(!b.view().backdrop);
    let (n, out) = b.new_tab(Profile::Default, 1);
    assert!(loads(&out, bd, DEFAULT_BACKDROP_URL));
    let out = webkit_load(&mut b, bd, DEFAULT_BACKDROP_URL);
    assert!(shows(&out, bd, Pane::Full));
    assert!(!out.iter().any(|e| matches!(e, Effect::RecordHistory { .. })), "not a visit");
    let v = b.view();
    assert!(v.backdrop);
    assert_eq!(v.active, Some(n), "the start page's tab stays active");
    assert!(!v.tabs.iter().any(|t| t.id == bd), "not listed");
    assert!(!b.session().tabs.iter().any(|t| t.url.contains("pdimagearchive")), "not saved");
    // Never made active, never closed by a tab command.
    b.activate(bd, 2);
    assert_eq!(b.active(), Some(n));
    b.close(bd, 2);
    assert!(b.tab(bd).is_some());
    // Leaving the start page hides it; coming back shows it again.
    let out = b.activate(a, 3);
    assert!(out.contains(&Effect::HideView(bd)));
    assert!(!b.view().backdrop);
    let (_, out) = b.new_tab(Profile::Default, 4);
    assert!(shows(&out, bd, Pane::Full));
    assert!(!loads(&out, bd, DEFAULT_BACKDROP_URL), "still live: not loaded again");
    // Off: it goes.
    let out = b.set_backdrop(None);
    assert!(out.iter().any(|e| matches!(e, Effect::DestroyView { tab, .. } if *tab == bd)));
    assert!(b.backdrop_tab().is_none());
    assert!(b.pop_closed().is_none(), "nothing for ⌘⇧T to reopen");
}

#[test]
fn not_behind_pages_private_tabs_or_notices() {
    let (mut b, _, n, bd) = with_backdrop();
    // Typing an address: the backdrop stays until the page commits.
    b.navigate_input(n, "https://typed.example/", 5).unwrap();
    assert!(b.view().backdrop, "still behind the start page while loading");
    let out = webkit_load(&mut b, n, "https://typed.example/");
    assert!(out.contains(&Effect::HideView(bd)), "the page takes the pane");
    assert!(shows(&out, n, Pane::Full));
    // A private tab's start page shows nothing of the default profile.
    let (_, out) = b.new_tab(Profile::Private, 6);
    assert!(!shows(&out, bd, Pane::Full));
    assert!(!b.view().backdrop);
}

#[test]
fn a_link_followed_in_the_backdrop_opens_in_the_start_pages_tab() {
    let (mut b, _, n, bd) = with_backdrop();
    let target = "https://pdimagearchive.org/images/abc";
    let (v, out) = b.decide_navigation(bd, &u(target), Frame::Main, NavKind::LinkActivated, 10);
    assert_eq!(v, Verdict::Cancel, "the backdrop keeps its page");
    assert!(loads(&out, n, target), "the start page's tab goes there");
    assert_eq!(b.active(), Some(n));
    assert_eq!(displayed(&b, bd).as_deref(), None, "the backdrop is never listed");
    // Script and form navigations away are refused, not followed.
    for kind in [NavKind::Other, NavKind::FormSubmitted] {
        let (v, out) = b.decide_navigation(bd, &u("https://elsewhere.example/"), Frame::Main, kind, 11);
        assert_eq!(v, Verdict::Cancel, "{kind:?}");
        assert!(!out.iter().any(|e| matches!(e, Effect::Load { .. } | Effect::CreateView { .. })), "{kind:?}");
    }
    // Its own fragments, reloads and frames are its own.
    assert_eq!(
        b.decide_navigation(bd, &u(&format!("{DEFAULT_BACKDROP_URL}#x")), Frame::Main, NavKind::LinkActivated, 12).0,
        Verdict::Allow
    );
    assert_eq!(b.decide_navigation(bd, &u(DEFAULT_BACKDROP_URL), Frame::Main, NavKind::Reload, 12).0, Verdict::Allow);
    assert_eq!(
        b.decide_navigation(bd, &u("https://frames.example/"), Frame::Sub, NavKind::Other, 12).0,
        Verdict::Allow
    );
}

#[test]
fn backdrop_links_are_checked_and_limited() {
    let (mut b, _, n, bd) = with_backdrop();
    // Another app's link is never opened from it.
    let (v, out) = b.decide_navigation(bd, &u("tel:123"), Frame::Main, NavKind::LinkActivated, 10);
    assert_eq!(v, Verdict::Cancel);
    assert!(!out.iter().any(|e| matches!(e, Effect::OpenExternal(_))));
    assert!(notice(&b, n).is_none());
    assert!(b.view().backdrop, "still shown: no notice on it");
    // At most MAX_DIVERTS a minute.
    for i in 0..MAX_DIVERTS + 2 {
        let url = format!("https://pdimagearchive.org/images/{i}");
        let (_, out) = b.decide_navigation(bd, &u(&url), Frame::Main, NavKind::LinkActivated, 20 + i as u64);
        assert_eq!(loads(&out, n, &url), i < MAX_DIVERTS, "link {i}");
    }
    // A window it asks for opens nothing; its address goes to the start
    // page's tab like a link (here: over the limit, so nowhere).
    let (popup, _) = b.open_popup(bd, Some(&u("https://pdimagearchive.org/x")), PopupStyle::Tab, 40);
    assert!(popup.is_none());
}

#[test]
fn a_failed_backdrop_is_tried_again_only_when_a_start_page_comes_back() {
    let mut b = browser(6);
    let (a, _) = open_and_load(&mut b, "https://a.example/", 0);
    b.set_backdrop(on(true));
    let bd = b.backdrop_tab().unwrap();
    let (_n, out) = b.new_tab(Profile::Default, 1);
    assert!(loads(&out, bd, DEFAULT_BACKDROP_URL));
    b.decide_navigation(bd, &u(DEFAULT_BACKDROP_URL), Frame::Main, NavKind::Other, 2);
    b.on_provisional_start(bd);
    let out = b.on_fail(bd, true, NavErrorKind::Network, Some(u(DEFAULT_BACKDROP_URL)), "offline");
    assert!(!loads(&out, bd, DEFAULT_BACKDROP_URL), "no retry loop");
    assert!(!b.view().backdrop, "the plain start page");
    b.activate(a, 3);
    let (_, out) = b.new_tab(Profile::Default, 4);
    assert!(loads(&out, bd, DEFAULT_BACKDROP_URL), "tried again for the next start page");
}

#[test]
fn a_new_address_replaces_the_backdrop_and_dim_alone_keeps_it() {
    let (mut b, _, _, bd) = with_backdrop();
    let out = b.set_backdrop(on(true));
    assert_eq!(b.backdrop_tab(), Some(bd), "darkening is a style, not a new page");
    assert!(!out.iter().any(|e| matches!(e, Effect::DestroyView { .. })));
    assert!(b.backdrop().unwrap().dim);
    let out = b.set_backdrop(Some(Backdrop { url: u("https://other.example/wall"), dim: true }));
    assert!(out.iter().any(|e| matches!(e, Effect::DestroyView { tab, .. } if *tab == bd)));
    let fresh = b.backdrop_tab().unwrap();
    assert_ne!(fresh, bd);
    assert!(loads(&out, fresh, "https://other.example/wall"), "the start page on screen gets the new page");
    // A blocked address is never loaded behind a start page.
    block(&mut b, &[r"other\.example"]);
    b.set_backdrop(None);
    let out = b.set_backdrop(Some(Backdrop { url: u("https://other.example/wall"), dim: true }));
    assert!(!out.iter().any(|e| matches!(e, Effect::CreateView { .. } | Effect::Load { .. })));
}

#[test]
fn closing_the_active_tab_never_lands_on_the_backdrop() {
    let (mut b, a, n, bd) = with_backdrop();
    b.close(a, 5);
    b.close(n, 6);
    let now = b.active().unwrap();
    assert_ne!(now, bd);
    assert!(b.view().tabs.iter().any(|t| t.id == now));
}
