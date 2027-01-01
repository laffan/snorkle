//! User scripts/styles and view modes: stored scripts, the session's
//! app-wide view modes and per-tab exemptions → what every content view
//! gets injected. Generation and
//! validation live in `snorkle_core::userscripts` / `snorkle_core::viewmodes`;
//! injection in `snorkle_content`.

use std::sync::Arc;

use snorkle_content::{Injections, ViewInjections};
use snorkle_core::userscripts;
use snorkle_core::viewmodes::{self, ViewModes};

use crate::state::{with_host, Shared};

fn view(modes: ViewModes) -> ViewInjections {
    ViewInjections {
        sources: viewmodes::injections(modes),
        apply_js: viewmodes::apply_js(modes),
        dark: modes.dark,
        night: modes.night,
        // What `plain_js` takes off (night vision stays).
        altered: modes.desaturate || modes.hide_media || modes.dark || modes.dim,
    }
}

/// The backdrop's view modes, from the app-wide ones (night vision is kept
/// whatever else).
pub fn backdrop_modes(app: ViewModes, dim: bool) -> ViewModes {
    if dim {
        ViewModes { desaturate: false, hide_media: false, dark: false, night: app.night, dim: true }
    } else {
        ViewModes { hide_media: false, dim: false, ..app }
    }
}

/// Rebuilds the injected scripts for every content view. With `run_now`,
/// loaded pages are also brought in line with their view modes at once.
pub fn apply(shared: &Arc<Shared>, run_now: bool) {
    let scripts = shared.store.as_ref().map(|s| s.user_scripts()).unwrap_or_default();
    let modes = shared.view_modes();
    let live: Vec<_> = shared.browser().view().tabs.iter().map(|t| t.id).collect();
    shared.exempt().retain(|t, set| live.contains(t) && !set.is_empty());
    // Tabs whose modes differ from the app-wide ones get their own scripts.
    let mut tabs: std::collections::HashMap<_, _> = live
        .iter()
        .map(|t| (*t, shared.modes_for(*t)))
        .filter(|(_, m)| *m != modes)
        .map(|(t, m)| (t, view(m)))
        .collect();
    // The start page's backdrop (not listed with the tabs) has its own:
    // its images are never hidden, and with Darken images they are dimmed
    // instead of black and white or dark pages (`viewmodes::DIM_CSS`).
    let backdrop = {
        let b = shared.browser();
        b.backdrop_tab().zip(b.backdrop().map(|d| d.dim))
    };
    if let Some((tab, dim)) = backdrop {
        tabs.insert(tab, view(backdrop_modes(modes, dim)));
    }
    let injections = Injections { user: userscripts::injections(&scripts), view: view(modes), tabs };
    snorkle_content::dispatch_main(move || with_host(|h| h.set_injections(injections, run_now)));
}
