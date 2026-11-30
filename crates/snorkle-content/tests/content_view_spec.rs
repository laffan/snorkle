//! Security suite: the configuration every content WKWebView is built from.
// The spec is a const, so these assertions are constant by design: they
// fail the build's test run when someone edits CONTENT_VIEW_SPEC.
#![allow(clippy::assertions_on_constants)]

use snorkle_content::CONTENT_VIEW_SPEC as S;

#[test]
fn no_page_to_native_channels() {
    assert!(S.user_scripts.is_empty(), "user scripts inject code into every page");
    assert!(S.script_message_handlers.is_empty(), "window.webkit.messageHandlers is a page-to-native channel");
    assert!(S.url_scheme_handlers.is_empty(), "custom schemes let pages fetch from native code");
}

#[test]
fn console_capture_is_the_only_on_demand_channel() {
    // Signed off 2026-10-30 (SECURITY_REVIEW C13): installed only while the
    // user has console capture on.
    assert_eq!(S.console_capture_handler, snorkle_core::console::PAGE_HANDLER_NAME);
}

#[test]
fn anti_spoofing_and_popup_settings() {
    assert!(!S.javascript_can_open_windows_automatically);
    // On at the owner's request (2026-11-30, sites' video players); the
    // residual spoofing risk is in ARCHITECTURE.md §3 and SECURITY_REVIEW.
    assert!(S.element_fullscreen, "sites' own video players need the Fullscreen API");
    assert!(!S.allows_link_preview);
    assert!(S.upgrade_known_hosts_to_https);
    assert!(!S.limits_navigations_to_app_bound_domains);
    assert!(S.fraudulent_website_warning);
    assert!(S.safari_desktop_user_agent);
}

#[test]
#[cfg(not(debug_assertions))]
fn not_inspectable_in_release() {
    assert!(!S.inspectable);
}
