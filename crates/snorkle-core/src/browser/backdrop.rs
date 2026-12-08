//! SECURITY-REVIEW: the start page's backdrop (owner request 2026-12-06).
//! Settings → General → New tab can show a web page behind a new tab's
//! start page (by default the Public Domain Image Archive's infinite view),
//! the start page's field and its rows floating over it.
//!
//! The page lives in one tab of its own, like the History preview's
//! (`preview.rs`): of the default profile, loaded through the navigation
//! policy as an address typed in the bar would be (Settings → Blocked and
//! HTTPS-first apply), never listed with the other tabs, saved in the
//! session, written to history, reopened by ⌘⇧T or made active. It is
//! shown, in the pane of the active tab, while that tab shows the start
//! page: no committed page, no notice, not private (a private tab's start
//! page shows nothing of the default profile), not a sheet, a saved copy
//! or a pin's or bookmark's tab. The chrome cuts the field and its rows
//! out of it (holes, as for the pill), so the page never draws over them.
//!
//! Its tab exists (without a web view) from when the setting is turned on,
//! so the host has its view modes before its page is made; it is closed
//! only when the setting is turned off or changed. Its page is loaded (or
//! loaded again, after it was discarded or its load failed) when a start
//! page comes on screen, not on every state change, so a failing page is
//! not retried in a loop. While hidden it is an
//! ordinary background web view under the live-view budget; while shown it
//! is protected like the tabs on screen.
//!
//! The backdrop keeps its page. A link the user follows there (WebKit's
//! `LinkActivated`, main frame) is cancelled and opened in the start page's
//! tab instead, through the navigation policy as a link with a user
//! gesture from the backdrop's page (as a ⌘-clicked link is), at most
//! [`MAX_DIVERTS`] a minute; `target=_blank` links and `window.open` with
//! an address do the same, and no popup is created. Any other main-frame
//! navigation away from its page once it has committed (a script's,
//! a form's) is cancelled: the page cannot take the user anywhere without
//! their click, and cannot wander off itself; neither does a link to
//! anything but a web page (another app's). Redirects of its own load
//! (before it commits) follow the policy as usual. The pin guard's watcher
//! is not turned on: it would also take the click that ends a drag (the
//! infinite view is panned by dragging).
//!
//! Its look: its own view modes (`src-tauri/src/scripts.rs`): never hide
//! media; with Darken images on, `viewmodes::DIM_CSS` instead of black and
//! white and dark pages.

use super::*;

/// The page behind new tabs (Settings → General → New tab), and whether
/// its images are darkened until pointed at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backdrop {
    pub url: Url,
    pub dim: bool,
}

/// The page offered by default.
pub const DEFAULT_BACKDROP_URL: &str = "https://pdimagearchive.org/infinite-view/";

impl Browser {
    /// The backdrop's tab, if one exists.
    pub fn backdrop_tab(&self) -> Option<TabId> {
        self.tabs.iter().find(|t| t.backdrop).map(|t| t.id)
    }

    pub fn backdrop(&self) -> Option<&Backdrop> {
        self.backdrop.as_ref()
    }

    pub(super) fn is_backdrop(&self, id: TabId) -> bool {
        self.tab(id).is_some_and(|t| t.backdrop)
    }

    /// Settings changed (or were sent at launch): `None` turns the backdrop
    /// off. A new address replaces its page (from the next start page);
    /// only `dim` changing keeps it (the caller installs the new style).
    pub fn set_backdrop(&mut self, backdrop: Option<Backdrop>) -> Vec<Effect> {
        let mut out = Vec::new();
        let new_page = backdrop.as_ref().map(|b| &b.url) != self.backdrop.as_ref().map(|b| &b.url);
        self.backdrop = backdrop.filter(|b| matches!(b.url.scheme(), "http" | "https"));
        if new_page {
            self.drop_backdrop(&mut out);
            // As if the start page had just come on screen.
            self.backdrop_wanted = false;
        }
        if self.backdrop.is_some() && self.backdrop_tab().is_none() {
            self.add_backdrop_tab();
        }
        self.sync_visibility(&mut out);
        out.push(Effect::NotifyChrome);
        out
    }

    /// The pane of the start page on screen, if the backdrop may go there:
    /// the active tab's, while it shows the start page (see the module).
    pub(super) fn start_page_pane(&self) -> Option<Pane> {
        if self.chrome_overlay || self.front_sheet().is_some() {
            return None;
        }
        let t = self.tab(self.active?)?;
        let start = t.committed_url.is_none()
            && t.notice.is_none()
            && t.saved.is_none()
            && !t.sheet
            && t.launcher.is_none()
            && !t.is_private()
            && !t.backdrop;
        if !start {
            return None;
        }
        self.on_screen_tabs().into_iter().find(|(id, _)| *id == t.id).map(|(_, pane)| pane)
    }

    /// Makes the backdrop's tab, or loads its page again, when a start page
    /// has just come on screen and the backdrop is on but has nothing to
    /// show (none yet, discarded, or its last load failed).
    pub(super) fn ensure_backdrop(&mut self, out: &mut Vec<Effect>) {
        let wanted = self.backdrop.is_some() && self.start_page_pane().is_some();
        let fresh = wanted && !self.backdrop_wanted;
        self.backdrop_wanted = wanted;
        if !fresh || !self.os.allows_browsing() {
            return;
        }
        let Some(url) = self.backdrop.as_ref().map(|b| b.url.clone()) else { return };
        let id = match self.backdrop_tab() {
            Some(id) => {
                let t = self.tab(id).expect("backdrop exists");
                if t.life == Life::Live && t.notice.is_none() {
                    return;
                }
                id
            }
            None => self.add_backdrop_tab(),
        };
        let req = Request { url: &url, frame: Frame::Main, source: Source::Typed, initiator: None };
        let target = match policy::decide(&req, self.exceptions(Profile::Default)) {
            _ if self.blocklist.matches(&url) => None,
            Decision::Allow => Some(url),
            Decision::UpgradeToHttps(https) => Some(https),
            Decision::External(_) | Decision::Block(_) => None,
        };
        let Some(target) = target else { return };
        if let Some(t) = self.tab_mut(id) {
            t.notice = None;
            t.https = HttpsUpgrade::default();
        }
        self.load(id, target, Source::Typed, out);
    }

    /// A new backdrop tab, without a web view.
    fn add_backdrop_tab(&mut self) -> TabId {
        let id = self.alloc_id();
        // Its clock: the newest use of any tab (the core is not given the
        // time here); it only orders discards.
        let now = self.tabs.iter().map(|t| t.last_active_ms).max().unwrap_or(0);
        let mut tab = Tab::new(id, Profile::Default, now);
        tab.backdrop = true;
        self.tabs.push(tab);
        id
    }

    /// Removes the backdrop's tab (as the preview's is removed). Whether
    /// there was one.
    pub(super) fn drop_backdrop(&mut self, out: &mut Vec<Effect>) -> bool {
        let Some(id) = self.backdrop_tab() else { return false };
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return false };
        let tab = self.tabs.remove(i);
        if self.shown.iter().any(|(v, _)| *v == id) {
            self.shown.retain(|(v, _)| *v != id);
            out.push(Effect::HideView(id));
        }
        if tab.life == Life::Live {
            out.push(Effect::DestroyView { tab: id, keep_state: false });
        }
        true
    }

    /// A main-frame navigation in the backdrop that is not its own load
    /// (see the module): `Some(verdict)` when the backdrop handles it.
    pub(super) fn backdrop_navigation(
        &mut self,
        id: TabId,
        url: &Url,
        kind: NavKind,
        now: u64,
        out: &mut Vec<Effect>,
    ) -> Option<Verdict> {
        let t = self.tab(id).filter(|t| t.backdrop)?;
        if t.committed_url.is_none() || t.provisional {
            return None;
        }
        // Its own page again (a fragment, a reload) is its own; anything
        // but a web page (another app's link) goes nowhere.
        let web = matches!(url.scheme(), "http" | "https");
        if web && !self.leaves_page(id, url) {
            return None;
        }
        if web && kind == NavKind::LinkActivated {
            self.open_from_backdrop(id, url, now, out);
        }
        Some(Verdict::Cancel)
    }

    /// Opens `url`, followed in the backdrop, in the start page's tab
    /// through the navigation policy as a link with a user gesture. Nothing
    /// when no start page is on screen, the address is refused or the rate
    /// limit is reached.
    pub(super) fn open_from_backdrop(&mut self, id: TabId, url: &Url, now: u64, out: &mut Vec<Effect>) {
        if !matches!(url.scheme(), "http" | "https") || self.start_page_pane().is_none() {
            return;
        }
        let Some(front) = self.active else { return };
        let Some(t) = self.tab_mut(id) else { return };
        t.diverted_ms.retain(|at| now.saturating_sub(*at) < 60_000);
        if t.diverted_ms.len() >= MAX_DIVERTS {
            return;
        }
        t.diverted_ms.push(now);
        let initiator = t.committed_url.clone();
        let source = Source::Page { user_gesture: true };
        let req = Request { url, frame: Frame::Main, source, initiator: initiator.as_ref() };
        let target = match policy::decide(&req, self.exceptions(Profile::Default)) {
            Decision::Allow => url.clone(),
            Decision::UpgradeToHttps(https) => {
                if let Some(t) = self.tab_mut(front) {
                    t.https.http_url = Some(url.clone());
                    t.https.upgrades = 1;
                }
                https
            }
            Decision::External(_) | Decision::Block(_) => return,
        };
        if self.blocklist.matches(&target) {
            let notice = self.user_blocked_notice(&target);
            self.set_notice(front, notice);
        } else {
            self.load(front, target, source, out);
        }
        self.enforce_budget(now, out);
        self.sync_visibility(out);
        out.push(Effect::NotifyChrome);
    }
}
