//! SECURITY-REVIEW: media in content web views (2026-11-30): pausing a
//! page's playback when the user leaves its tab (`Effect::PauseMedia`), and element fullscreen
//! (`CONTENT_VIEW_SPEC.element_fullscreen`). While an element is in
//! fullscreen WebKit moves the `WKWebView` out of its container into a
//! window of its own and back when it ends (`WKWebView.fullscreenState`,
//! observed in `delegates.rs`); when it ends, the host lays the page out
//! again for its pane (`ContentHost::fullscreen_ended`).
//!
//! Security assumptions: element fullscreen lets a page cover the chrome
//! (a fake address bar is possible; ARCHITECTURE §3); it is ended whenever
//! the tab's view is hidden or destroyed, so a page cannot stay in front
//! of browser UI the user asked for. Main thread only.

use objc2::sel;
use objc2_foundation::NSObjectProtocol;

use crate::platform::WKWebView;

/// `WKFullscreenState` (`NS_ENUM(NSInteger)`): not in fullscreen, and in
/// it (entering and exiting are 1 and 3).
pub const NOT_IN_FULLSCREEN: isize = 0;
pub const IN_FULLSCREEN: isize = 2;

/// The page's `WKFullscreenState` (0 where WebKit has none).
///
/// # Safety
/// Main thread.
pub unsafe fn fullscreen_state(web: &WKWebView) -> isize {
    if !web.respondsToSelector(sel!(fullscreenState)) {
        return NOT_IN_FULLSCREEN;
    }
    #[cfg(target_os = "macos")]
    let state = web.fullscreenState().0;
    #[cfg(target_os = "ios")]
    let state = web.fullscreenState();
    state
}

/// Whether an element of the page is in (or entering or leaving)
/// fullscreen.
///
/// # Safety
/// Main thread.
pub unsafe fn in_fullscreen(web: &WKWebView) -> bool {
    fullscreen_state(web) != NOT_IN_FULLSCREEN
}

/// Ends the page's element fullscreen, if it has one (also closes its
/// picture in picture: WebKit closes both together).
///
/// # Safety
/// Main thread.
pub unsafe fn leave_fullscreen(web: &WKWebView) {
    if in_fullscreen(web) && web.respondsToSelector(sel!(closeAllMediaPresentationsWithCompletionHandler:)) {
        web.closeAllMediaPresentationsWithCompletionHandler(None);
    }
}

/// The user left the tab: its fullscreen ends and every playing medium in
/// the page and its frames is paused (WebKit's `pauseAllMediaPlayback`;
/// the page or the user can play it again).
///
/// # Safety
/// Main thread.
pub unsafe fn pause(web: &WKWebView) {
    leave_fullscreen(web);
    if web.respondsToSelector(sel!(pauseAllMediaPlaybackWithCompletionHandler:)) {
        web.pauseAllMediaPlaybackWithCompletionHandler(None);
    }
}
