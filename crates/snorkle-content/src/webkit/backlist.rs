//! SECURITY-REVIEW: the tab's back list (WebKit's `backForwardList`), for
//! the back button's long-press menu (owner request 2026-12-08). Read
//! only from the chrome's own command (`back_list`); no page can ask for
//! it. Titles are page-controlled: cleaned and capped here, shown with
//! `textContent` by the chrome. Going to an entry is WebKit's own history
//! navigation (`goToBackForwardListItem:`), so the navigation delegate
//! still asks the core (policy, the block lists) as for Back.
//!
//! Both platforms' `WKWebView` (the iPadOS hand-written binding, objc2's
//! on macOS) are reached as plain objects, so this one copy serves both.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSArray, NSString, NSURL};

use crate::BackItem;

/// The most entries the menu lists, most recent first.
pub const MAX_BACK_ITEMS: usize = 15;
/// The most characters kept of an entry's title.
const MAX_TITLE_CHARS: usize = 200;

/// Either platform's `WKWebView` as a plain object.
pub(crate) fn web_object<T: objc2::Message>(web: &T) -> &AnyObject {
    // SAFETY: every Objective-C object is an `AnyObject`.
    unsafe { &*(web as *const T).cast::<AnyObject>() }
}

/// # Safety
/// `web` must be a `WKWebView`; main thread.
pub(crate) unsafe fn items(web: &AnyObject) -> Vec<BackItem> {
    let list: Option<Retained<AnyObject>> = msg_send![web, backForwardList];
    let Some(list) = list else { return Vec::new() };
    let back: Option<Retained<NSArray<AnyObject>>> = msg_send![&*list, backList];
    let Some(back) = back else { return Vec::new() };
    let n = back.count();
    let mut out = Vec::with_capacity(n.min(MAX_BACK_ITEMS));
    // `backList` runs oldest first; the menu wants the nearest first.
    for i in (0..n).rev().take(MAX_BACK_ITEMS) {
        let item = back.objectAtIndex(i);
        let url: Option<Retained<NSURL>> = msg_send![&*item, URL];
        let title: Option<Retained<NSString>> = msg_send![&*item, title];
        let url = url.and_then(|u| u.absoluteString()).map(|s| s.to_string()).unwrap_or_default();
        let title = title.map(|t| t.to_string()).unwrap_or_default();
        out.push(BackItem { url, title: snorkle_core::text::sanitize_page_text(&title, MAX_TITLE_CHARS) });
    }
    out
}

/// Goes `steps` entries back (1 is Back). Returns whether there was such
/// an entry.
///
/// # Safety
/// `web` must be a `WKWebView`; main thread.
pub(crate) unsafe fn go_back_by(web: &AnyObject, steps: u16) -> bool {
    let list: Option<Retained<AnyObject>> = msg_send![web, backForwardList];
    let Some(list) = list else { return false };
    let index = -(steps as isize);
    let item: Option<Retained<AnyObject>> = msg_send![&*list, itemAtIndex: index];
    let Some(item) = item else { return false };
    let _: Option<Retained<AnyObject>> = msg_send![web, goToBackForwardListItem: &*item];
    true
}
