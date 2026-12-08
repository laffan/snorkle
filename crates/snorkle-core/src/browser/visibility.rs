//! What is shown where, the session to save, block and ad-block lists, and
//! the chrome's view of the state.

use super::*;

impl Browser {
    pub(super) fn desired_shown(&self) -> Vec<(TabId, Pane)> {
        // The History preview, once it has a page to show, is shown alone
        // (the chrome's dialog, with its overlay, covers the rest).
        if let Some(p) = self.preview_tab().filter(|p| self.showable(*p)) {
            return vec![(p, Pane::Preview)];
        }
        if self.chrome_overlay {
            return Vec::new();
        }
        // While a popup sheet shows a notice, nothing is shown, so the
        // chrome can draw the notice.
        if self.front_sheet().is_some_and(|(sheet, _)| self.tab(sheet).is_some_and(|t| t.notice.is_some())) {
            return Vec::new();
        }
        let mut shown: Vec<(TabId, Pane)> = self.on_screen_tabs().into_iter().filter(|(t, _)| self.showable(*t)).collect();
        // The start page's backdrop, in the start page's pane.
        if let (Some(b), Some(pane)) = (self.backdrop_tab(), self.start_page_pane()) {
            if self.showable(b) && !shown.iter().any(|(_, p)| *p == pane) {
                shown.push((b, pane));
            }
        }
        shown
    }

    /// The tabs the user is on, with where each goes: the active tab, or
    /// its pair, or a popup sheet with its opener underneath (full width),
    /// whether or not the chrome covers them for now (an overlay, the
    /// History preview) and whether or not they have a page to show.
    pub(super) fn on_screen_tabs(&self) -> Vec<(TabId, Pane)> {
        if let Some((sheet, opener)) = self.front_sheet() {
            return vec![(opener, Pane::Full), (sheet, Pane::Sheet)];
        }
        match (self.split_view(), self.active) {
            (Some(s), _) => match s.orientation {
                SplitOrientation::Columns => vec![(s.left, Pane::Left), (s.right, Pane::Right)],
                SplitOrientation::Rows => vec![(s.left, Pane::Top), (s.right, Pane::Bottom)],
            },
            (None, Some(a)) => vec![(a, Pane::Full)],
            (None, None) => Vec::new(),
        }
    }

    /// The active tab and its opener, if the active tab is a popup sheet.
    pub(super) fn front_sheet(&self) -> Option<(TabId, TabId)> {
        let t = self.tab(self.active?)?;
        let opener = t.opener.filter(|_| t.sheet).and_then(|o| self.tab(o))?;
        Some((t.id, opener.id))
    }

    pub(super) fn sync_visibility(&mut self, out: &mut Vec<Effect>) {
        self.ensure_backdrop(out);
        // The host lays out a pair's panes with its ratio: send it first.
        if let Some(s) = self.split_view().filter(|_| self.front_sheet().is_none()) {
            if s.ratio != self.shown_ratio {
                self.shown_ratio = s.ratio;
                out.push(Effect::SetSplitRatio(s.ratio));
            }
        }
        // A tab the user left pauses its media (2026-11-30). Only tabs
        // with a web view can be playing anything.
        let watched: Vec<TabId> = self.on_screen_tabs().into_iter().map(|(t, _)| t).collect();
        if watched != self.watched {
            for old in &self.watched {
                if !watched.contains(old) && self.tab(*old).is_some_and(|t| t.life == Life::Live) {
                    out.push(Effect::PauseMedia(*old));
                }
            }
            self.watched = watched;
        }
        let want = self.desired_shown();
        if want == self.shown {
            return;
        }
        for (old, _) in &self.shown {
            if !want.iter().any(|(t, _)| t == old) {
                out.push(Effect::HideView(*old));
            }
        }
        let mut raised = false;
        for (tab, pane) in &want {
            if !self.shown.contains(&(*tab, *pane)) || (raised && *pane == Pane::Sheet) {
                // Showing a view raises it, so a sheet already on screen is
                // raised again to stay above a pane shown under it.
                out.push(Effect::ShowView { tab: *tab, pane: *pane });
                raised = true;
            }
        }
        self.shown = want;
    }

    /// Non-private tabs only, by construction.
    pub fn session(&self) -> Session {
        let persistable: Vec<&Tab> = self
            .tabs
            .iter()
            .filter(|t| !t.is_private() && !t.sheet && t.saved.is_none() && !t.is_aside())
            .filter(|t| t.committed_url.as_ref().map(|u| matches!(u.scheme(), "http" | "https")).unwrap_or(false))
            .collect();
        let active = self.active.and_then(|a| persistable.iter().position(|t| t.id == a));
        Session {
            tabs: persistable
                .iter()
                .map(|t| SessionTab {
                    url_bar_attached: t.url_bar_attached,
                    exempt: t.view_exempt.clone(),
                    zoom: (t.zoom != crate::tabs::DEFAULT_ZOOM).then_some(t.zoom),
                    launcher: t.launcher.clone(),
                    url: t.committed_url.as_ref().map(|u| u.to_string()).unwrap_or_default(),
                    title: t.title.clone(),
                    name: t.name.clone(),
                    emoji: t.emoji.clone(),
                    space: t.space.clone(),
                    group: t.group,
                })
                .collect(),
            active,
            // Groups with a saved tab; every research session (an empty one
            // is kept: its notebook is still there).
            groups: self
                .groups
                .iter()
                .filter(|g| persistable.iter().any(|t| t.group == Some(g.id)))
                .map(|g| crate::storage::SessionGroup { id: g.id, name: g.name.clone(), collapsed: g.collapsed })
                .collect(),
            research: self
                .research
                .iter()
                .map(|r| crate::storage::SessionResearch { id: r.id.clone(), name: r.name.clone(), created_ms: r.created_ms })
                .collect(),
        }
    }

    pub fn blocklist(&self) -> &BlockList {
        &self.blocklist
    }

    /// Settings → Blocked changed (or the stored list was loaded): tabs
    /// showing a page that is now blocked are hidden behind the notice at
    /// once. Pages no longer blocked stay behind theirs until reloaded,
    /// except focus mode's: once it is off (ended, or the time given is
    /// past its end) its notices go, and each tab shows the page under its
    /// notice (unless the main list blocks that one).
    pub fn set_blocklist(&mut self, list: BlockList) -> Vec<Effect> {
        let focus_ended = !list.focus_active();
        self.blocklist = list;
        let ids: Vec<TabId> = self.tabs.iter().map(|t| t.id).collect();
        for id in ids {
            if let Some(t) = self.tab_mut(id) {
                let focus_notice = matches!(t.notice, Some(Notice::UserBlocked { focus_until_ms: Some(_), .. }));
                if focus_ended && focus_notice {
                    t.notice = None;
                }
            }
            self.block_if_listed(id);
        }
        let mut out = Vec::new();
        self.sync_visibility(&mut out);
        out.push(Effect::NotifyChrome);
        out
    }

    pub fn adblock_allowlist(&self) -> &BTreeSet<String> {
        &self.adblock_allowed
    }

    pub fn set_adblock_allowlist(&mut self, sites: BTreeSet<String>) -> Vec<Effect> {
        self.adblock_allowed = sites;
        vec![Effect::NotifyChrome]
    }

    pub fn set_adblock_status(&mut self, status: AdblockStatus) -> Vec<Effect> {
        self.adblock_status = status;
        vec![Effect::NotifyChrome]
    }

    pub fn view(&self) -> ChromeState {
        ChromeState {
            tabs: self.tabs.iter().filter(|t| !t.is_aside()).map(|t| tab_view(t, &self.adblock_allowed)).collect(),
            active: self.active,
            os: self.os,
            content_visible: !self.shown.is_empty(),
            split: self.split_view(),
            splits: self.splits.clone(),
            sheet: self.front_sheet().map(|(s, _)| s),
            max_live_tabs: self.budget.max_live,
            adblock: self.adblock_status.clone(),
            space: self.space().map(str::to_string),
            research: self.research_views(),
            groups: self.groups.clone(),
            preview: self.preview_tab(),
            backdrop: self.backdrop_tab().is_some_and(|b| self.shown.iter().any(|(t, _)| *t == b)),
        }
    }
}
