//! SECURITY-REVIEW: WebKit delegate implementations for content web views.
//!
//! These are the only code paths through which a content web view reaches
//! native code. Every callback carries metadata produced by WebKit
//! (URL, frame info, navigation type, NSError) rather than a page-chosen
//! message, and forwards it to [`ContentEvents`] without interpretation.
//! There is deliberately no `WKScriptMessageHandler` anywhere. Downloads
//! (2026-11-03): the policy callbacks may answer `.download`, handing the
//! `WKDownload` to `downloads.rs` (channel D1). JavaScript dialogs
//! (2026-11-30): their completion handlers wait in `dialogs.rs` while the
//! chrome asks the user (channel C26).
//!
//! Security assumptions:
//! - WebKit invokes these on the main thread (`MainThreadOnly` classes).
//! - `decisionHandler`/`completionHandler` blocks must be called exactly
//!   once; every path below does so synchronously, except the ones held
//!   for the user (frame downloads, `downloads.rs`; dialogs, `dialogs.rs`),
//!   which those files answer once.
//! - Fail closed: an unparseable URL in a policy callback cancels the
//!   navigation.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

use block2::Block;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject};
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{
    NSError, NSHTTPURLResponse, NSObjectProtocol, NSString, NSURLAuthenticationChallenge, NSURLCredential,
    NSURLSessionAuthChallengeDisposition, NSURL,
};
use objc2_web_kit::{
    WKDownload, WKFrameInfo, WKMediaCaptureType, WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKNavigationResponse, WKNavigationResponsePolicy, WKNavigationType, WKPermissionDecision, WKSecurityOrigin,
    WKUIDelegate, WKWebViewConfiguration, WKWebpagePreferences, WKWindowFeatures,
};
use snorkle_core::browser::{NavErrorKind, NavKind, PopupStyle, Verdict};
use snorkle_core::policy::Frame;
use snorkle_core::tabs::TabId;
use url::Url;

use crate::platform::{command_held, WKWebView};
use crate::{ContentEvents, DialogKind, PageDialog};

pub struct TabIvars {
    pub tab: TabId,
    pub events: Rc<dyn ContentEvents>,
}

impl TabIvars {
    pub fn new(tab: TabId, events: Rc<dyn ContentEvents>) -> Self {
        TabIvars { tab, events }
    }
}

/// Converts an `NSURL` to a WHATWG-parsed URL; `None` if it does not parse.
pub fn to_url(u: &NSURL) -> Option<Url> {
    let s = u.absoluteString()?;
    Url::parse(&s.to_string()).ok()
}

fn nav_kind(t: WKNavigationType) -> NavKind {
    match t {
        WKNavigationType::LinkActivated => NavKind::LinkActivated,
        WKNavigationType::FormSubmitted => NavKind::FormSubmitted,
        WKNavigationType::BackForward => NavKind::BackForward,
        WKNavigationType::Reload => NavKind::Reload,
        WKNavigationType::FormResubmitted => NavKind::FormResubmitted,
        _ => NavKind::Other,
    }
}

fn classify_error(err: &NSError) -> NavErrorKind {
    let domain = err.domain().to_string();
    let code = err.code();
    match (domain.as_str(), code) {
        ("NSURLErrorDomain", -999) => NavErrorKind::Cancelled,
        // WebKitErrorFrameLoadInterruptedByPolicyChange: our own Cancel.
        ("WebKitErrorDomain", 102) => NavErrorKind::Cancelled,
        // NSURLErrorSecureConnectionFailed … NSURLErrorClientCertificateRequired
        ("NSURLErrorDomain", -1206..=-1200) => NavErrorKind::Certificate,
        ("NSURLErrorDomain", _) => NavErrorKind::Network,
        _ => NavErrorKind::Other,
    }
}

fn failing_url(err: &NSError) -> Option<Url> {
    let info = err.userInfo();
    let key = NSString::from_str("NSErrorFailingURLStringKey");
    let value = info.objectForKey(&key)?;
    let s = value.downcast_ref::<NSString>()?;
    Url::parse(&s.to_string()).ok()
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SnorkleNavigationDelegate"]
    #[ivars = TabIvars]
    pub struct NavDelegate;

    unsafe impl NSObjectProtocol for NavDelegate {}

    unsafe impl WKNavigationDelegate for NavDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_policy(
            &self,
            _web_view: &WKWebView,
            action: &WKNavigationAction,
            handler: &Block<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            match unsafe { self.policy_for(action) } {
                ActionDecision::Now(policy) => handler.call((policy,)),
                ActionDecision::AskDownload(url) => {
                    let h = handler.copy();
                    let i = self.ivars();
                    super::downloads::ask_frame(i.tab, &i.events, url, Box::new(move |allow| h.call((download_or_cancel(allow),))));
                }
            }
        }

        /// Called by WebKit instead of the method above when implemented
        /// (iOS 13+): the same policy, and JavaScript off for the main-frame
        /// load of an offline copy (`ContentHost::load_offline`).
        #[unsafe(method(webView:decidePolicyForNavigationAction:preferences:decisionHandler:))]
        fn decide_policy_with_preferences(
            &self,
            web_view: &WKWebView,
            action: &WKNavigationAction,
            preferences: &WKWebpagePreferences,
            handler: &Block<dyn Fn(WKNavigationActionPolicy, NonNull<WKWebpagePreferences>)>,
        ) {
            let decision = unsafe { self.policy_for(action) };
            let main = unsafe { action.targetFrame() }.is_some_and(|f| unsafe { f.isMainFrame() });
            if main && crate::platform::take_offline_load(web_view as *const WKWebView as *const AnyObject) {
                unsafe { preferences.setAllowsContentJavaScript(false) };
            }
            match decision {
                ActionDecision::Now(policy) => handler.call((policy, NonNull::from(preferences))),
                ActionDecision::AskDownload(url) => {
                    let h = handler.copy();
                    let prefs = objc2::Message::retain(preferences);
                    let i = self.ivars();
                    super::downloads::ask_frame(
                        i.tab,
                        &i.events,
                        url,
                        Box::new(move |allow| h.call((download_or_cancel(allow), NonNull::from(&*prefs)))),
                    );
                }
            }
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_response(
            &self,
            _web_view: &WKWebView,
            response: &WKNavigationResponse,
            handler: &Block<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            // A response WebKit cannot show, or that the server marks as an
            // attachment, becomes a download (`downloads.rs`) when the app
            // allows it: at once in the main frame; from a subframe only if
            // the user agrees (2026-11-04).
            let can_show = unsafe { response.canShowMIMEType() };
            let r = unsafe { response.response() };
            let attachment = r
                .downcast_ref::<NSHTTPURLResponse>()
                .and_then(|h| h.valueForHTTPHeaderField(&NSString::from_str("Content-Disposition")))
                .is_some_and(|v| v.to_string().trim_start().to_ascii_lowercase().starts_with("attachment"));
            if can_show && !attachment {
                if unsafe { response.isForMainFrame() } {
                    let pdf = r.MIMEType().is_some_and(|m| m.to_string().eq_ignore_ascii_case("application/pdf"));
                    self.ivars().events.main_document(self.ivars().tab, pdf);
                }
                handler.call((WKNavigationResponsePolicy::Allow,));
                return;
            }
            let i = self.ivars();
            let url = r.URL().as_deref().and_then(to_url).filter(|u| i.events.may_download(i.tab, u));
            let main = unsafe { response.isForMainFrame() };
            match url {
                Some(_) if main => handler.call((WKNavigationResponsePolicy::Download,)),
                // From a frame inside the page: the user decides (the
                // response waits; no answer within a minute blocks it).
                Some(url) => {
                    let h = handler.copy();
                    super::downloads::ask_frame(
                        i.tab,
                        &i.events,
                        url,
                        Box::new(move |allow| {
                            h.call((if allow { WKNavigationResponsePolicy::Download } else { WKNavigationResponsePolicy::Cancel },))
                        }),
                    );
                }
                None => handler.call((WKNavigationResponsePolicy::Cancel,)),
            }
        }

        /// A link with a `download` attribute became a download.
        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn action_download(&self, _web_view: &WKWebView, _action: &WKNavigationAction, download: &WKDownload) {
            super::downloads::attach(download, self.ivars().tab, &self.ivars().events);
        }

        /// A response became a download (see `decide_response`).
        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn response_download(&self, _web_view: &WKWebView, _response: &WKNavigationResponse, download: &WKDownload) {
            super::downloads::attach(download, self.ivars().tab, &self.ivars().events);
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn did_start(&self, _web_view: &WKWebView, _nav: Option<&WKNavigation>) {
            self.ivars().events.provisional_start(self.ivars().tab);
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn did_commit(&self, web_view: &WKWebView, _nav: Option<&WKNavigation>) {
            if let Some(url) = unsafe { web_view.URL() }.as_deref().and_then(to_url) {
                self.ivars().events.commit(self.ivars().tab, url);
            }
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish(&self, web_view: &WKWebView, _nav: Option<&WKNavigation>) {
            crate::platform::load_ended(web_view);
            self.ivars().events.finish(self.ivars().tab);
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional(&self, web_view: &WKWebView, _nav: Option<&WKNavigation>, error: &NSError) {
            crate::platform::load_ended(web_view);
            let i = self.ivars();
            i.events.fail(
                i.tab,
                true,
                classify_error(error),
                failing_url(error),
                error.localizedDescription().to_string(),
            );
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail(&self, web_view: &WKWebView, _nav: Option<&WKNavigation>, error: &NSError) {
            crate::platform::load_ended(web_view);
            let i = self.ivars();
            i.events.fail(
                i.tab,
                false,
                classify_error(error),
                failing_url(error),
                error.localizedDescription().to_string(),
            );
        }

        /// Certificate policy: always the system's default evaluation. There
        /// is no code path that accepts an untrusted certificate or supplies
        /// a credential.
        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn auth_challenge(
            &self,
            _web_view: &WKWebView,
            _challenge: &NSURLAuthenticationChallenge,
            handler: &Block<dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential)>,
        ) {
            handler.call((NSURLSessionAuthChallengeDisposition::PerformDefaultHandling, std::ptr::null_mut()));
        }

        /// TLS 1.0/1.1: never allowed.
        #[unsafe(method(webView:authenticationChallenge:shouldAllowDeprecatedTLS:))]
        fn deprecated_tls(
            &self,
            _web_view: &WKWebView,
            _challenge: &NSURLAuthenticationChallenge,
            handler: &Block<dyn Fn(Bool)>,
        ) {
            handler.call((Bool::NO,));
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn process_terminated(&self, _web_view: &WKWebView) {
            // A dialog of the page that ended can no longer be answered.
            super::dialogs::dismiss_tab(self.ivars().tab);
            self.ivars().events.process_terminated(self.ivars().tab);
        }
    }
);

/// What to answer a navigation action: now, or after asking the user
/// whether a frame inside the page may download `url`.
enum ActionDecision {
    Now(WKNavigationActionPolicy),
    AskDownload(Url),
}

fn download_or_cancel(allow: bool) -> WKNavigationActionPolicy {
    if allow {
        WKNavigationActionPolicy::Download
    } else {
        WKNavigationActionPolicy::Cancel
    }
}

impl NavDelegate {
    pub fn new(mtm: MainThreadMarker, ivars: TabIvars) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ivars);
        unsafe { msg_send![super(this), init] }
    }

    unsafe fn policy_for(&self, action: &WKNavigationAction) -> ActionDecision {
        match self.policy_now(action) {
            Ok(policy) => ActionDecision::Now(policy),
            Err(url) => ActionDecision::AskDownload(url),
        }
    }

    unsafe fn policy_now(&self, action: &WKNavigationAction) -> Result<WKNavigationActionPolicy, Url> {
        let Some(url) = action.request().URL().as_deref().and_then(to_url) else {
            return Ok(WKNavigationActionPolicy::Cancel);
        };
        // A link with a `download` attribute: a download (`downloads.rs`)
        // if it was clicked and the app allows it: at once in the main
        // frame (or for a link that targets a new window), from a subframe
        // only if the user agrees (`Err`: ask).
        if action.respondsToSelector(objc2::sel!(shouldPerformDownload)) && action.shouldPerformDownload() {
            let main_or_new = action.targetFrame().is_none_or(|f| f.isMainFrame());
            let i = self.ivars();
            if action.navigationType() != WKNavigationType::LinkActivated || !i.events.may_download(i.tab, &url) {
                return Ok(WKNavigationActionPolicy::Cancel);
            }
            return if main_or_new { Ok(WKNavigationActionPolicy::Download) } else { Err(url) };
        }
        // ⌘-click on a link (main frame, or a link that targets a new
        // window): open it in a background tab instead. The modifier flags
        // and navigation type come from WebKit (iOS 18.4+); a page cannot
        // set them.
        let main_or_new = action.targetFrame().is_none_or(|f| f.isMainFrame());
        if main_or_new && action.navigationType() == WKNavigationType::LinkActivated && command_held(action) {
            let i = self.ivars();
            i.events.background_tab_requested(i.tab, url);
            return Ok(WKNavigationActionPolicy::Cancel);
        }
        let frame = match action.targetFrame() {
            // No target frame: a new-window request. WebKit follows up with
            // `createWebViewWithConfiguration`, which runs the policy itself
            // and never creates a web view, so nothing can load here.
            None => return Ok(allow()),
            Some(f) if f.isMainFrame() => Frame::Main,
            Some(_) => Frame::Sub,
        };
        let i = self.ivars();
        Ok(match i.events.decide_navigation(i.tab, &url, frame, nav_kind(action.navigationType())) {
            Verdict::Allow => allow(),
            Verdict::Cancel => WKNavigationActionPolicy::Cancel,
        })
    }
}

/// WebKit's `_WKNavigationActionPolicyAllowWithoutTryingAppLink`
/// (`WKNavigationDelegatePrivate.h`: `WKNavigationActionPolicyAllow + 2`,
/// iOS 9 / macOS 10.11 and later): load in the web view without first
/// offering the URL to an app that claims it. An undocumented value, not a
/// private selector; Chrome for iOS relies on it (WebKit bug 216624).
const ALLOW_WITHOUT_APP_LINK: WKNavigationActionPolicy = WKNavigationActionPolicy(WKNavigationActionPolicy::Allow.0 + 2);

/// "Allow", as Settings → General → Open links in apps says: with plain
/// `Allow`, WebKit itself opens an installed app for a cross-site main-frame
/// navigation to an address the app claims (Google Docs and Sheets jumped
/// to their apps), so by default pages stay in the browser.
fn allow() -> WKNavigationActionPolicy {
    if crate::open_app_links() {
        WKNavigationActionPolicy::Allow
    } else {
        ALLOW_WITHOUT_APP_LINK
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SnorkleUIDelegate"]
    #[ivars = TabIvars]
    pub struct UiDelegate;

    unsafe impl NSObjectProtocol for UiDelegate {}

    unsafe impl WKUIDelegate for UiDelegate {
        /// target=_blank / window.open. The core runs the navigation policy
        /// and creates a tab or sheet; we then return a real web view built
        /// from WebKit's `configuration` (required by WebKit), so
        /// `window.opener` works for OAuth/payment popups. WebKit itself
        /// applies `noopener` where the page or link asks for it. Returning
        /// nil cancels. A window opened with a size (`window.open(url, name,
        /// "width=…")`, as sign-in buttons do) is shown as a sheet over its
        /// opener; anything else as a tab.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            _web_view: &WKWebView,
            config: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            let sized = unsafe { features.width().is_some() || features.height().is_some() };
            self.popup_for(config, action, if sized { PopupStyle::Sheet } else { PopupStyle::Tab })
        }

        /// `window.close()`; the core only honours it for popups.
        #[unsafe(method(webViewDidClose:))]
        fn did_close(&self, _web_view: &WKWebView) {
            self.ivars().events.close_requested(self.ivars().tab);
        }

        // JavaScript dialogs (2026-11-30, channel C26): the page waits
        // while the chrome asks the user (`dialogs.rs`); the frame's origin
        // comes from WebKit.
        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn alert(&self, _web_view: &WKWebView, message: &NSString, frame: &WKFrameInfo, handler: &Block<dyn Fn()>) {
            let h = handler.copy();
            self.ask_user(frame, DialogKind::Alert, message, None, Box::new(move |_, _| h.call(())));
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirm(
            &self,
            _web_view: &WKWebView,
            message: &NSString,
            frame: &WKFrameInfo,
            handler: &Block<dyn Fn(Bool)>,
        ) {
            let h = handler.copy();
            self.ask_user(frame, DialogKind::Confirm, message, None, Box::new(move |ok, _| h.call((Bool::new(ok),))));
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn prompt(
            &self,
            _web_view: &WKWebView,
            prompt: &NSString,
            default: Option<&NSString>,
            frame: &WKFrameInfo,
            handler: &Block<dyn Fn(*mut NSString)>,
        ) {
            let h = handler.copy();
            let reply = move |ok: bool, text: Option<String>| {
                if ok {
                    // OK with an empty field answers "", not null.
                    let s = NSString::from_str(&text.unwrap_or_default());
                    h.call((Retained::as_ptr(&s).cast_mut(),));
                } else {
                    h.call((std::ptr::null_mut(),));
                }
            };
            self.ask_user(frame, DialogKind::Prompt, prompt, default, Box::new(reply));
        }

        /// Camera/microphone: defer to WebKit's own system prompt, which
        /// names the requesting origin.
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn media_permission(
            &self,
            _web_view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            _kind: WKMediaCaptureType,
            handler: &Block<dyn Fn(WKPermissionDecision)>,
        ) {
            handler.call((WKPermissionDecision::Prompt,));
        }

        #[unsafe(method(webView:requestDeviceOrientationAndMotionPermissionForOrigin:initiatedByFrame:decisionHandler:))]
        fn motion_permission(
            &self,
            _web_view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            handler: &Block<dyn Fn(WKPermissionDecision)>,
        ) {
            handler.call((WKPermissionDecision::Prompt,));
        }
    }
);

impl UiDelegate {
    fn popup_for(
        &self,
        config: &WKWebViewConfiguration,
        action: &WKNavigationAction,
        style: PopupStyle,
    ) -> Option<Retained<WKWebView>> {
        let i = self.ivars();
        let raw = unsafe { action.request().URL() };
        let url = raw.as_deref().and_then(to_url);
        // A URL that is present but does not parse is refused (fail closed);
        // no URL at all means an about:blank popup.
        if raw.is_some() && url.is_none() {
            return None;
        }
        let tab = i.events.popup_requested(i.tab, url, style)?;
        Some(unsafe { crate::platform::create_popup(self.mtm(), tab, config, &i.events) })
    }

    pub fn new(mtm: MainThreadMarker, ivars: TabIvars) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ivars);
        unsafe { msg_send![super(this), init] }
    }

    /// Holds `reply` while the app asks the user (`dialogs.rs`).
    fn ask_user(
        &self,
        frame: &WKFrameInfo,
        kind: DialogKind,
        message: &NSString,
        default: Option<&NSString>,
        reply: super::dialogs::Reply,
    ) {
        let i = self.ivars();
        let dialog = PageDialog {
            kind,
            origin: unsafe { frame_origin(frame) },
            main_frame: unsafe { frame.isMainFrame() },
            message: message.to_string(),
            default_text: default.map(|d| d.to_string()).unwrap_or_default(),
        };
        super::dialogs::ask(i.tab, &i.events, dialog, reply);
    }
}

/// A frame's security origin as an http(s) URL with its host (no path),
/// from WebKit; `None` for other origins (`about:blank`, `data:`, opaque).
///
/// # Safety
/// Main thread.
unsafe fn frame_origin(frame: &WKFrameInfo) -> Option<Url> {
    let origin = frame.securityOrigin();
    let scheme = origin.protocol().to_string();
    let host = origin.host().to_string();
    if !matches!(scheme.as_str(), "http" | "https") || host.is_empty() {
        return None;
    }
    let port = origin.port();
    let url = if port > 0 { format!("{scheme}://{host}:{port}/") } else { format!("{scheme}://{host}/") };
    Url::parse(&url).ok().filter(|u| u.host_str().is_some())
}

/// Key paths observed on every content `WKWebView`.
pub const KVO_KEYS: &[&str] =
    &["URL", "title", "estimatedProgress", "canGoBack", "canGoForward", "hasOnlySecureContent", "fullscreenState"];

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SnorkleWebViewObserver"]
    #[ivars = TabIvars]
    pub struct Observer;

    unsafe impl NSObjectProtocol for Observer {}

    impl Observer {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe(
            &self,
            key_path: Option<&NSString>,
            object: Option<&AnyObject>,
            _change: Option<&AnyObject>,
            _context: *mut c_void,
        ) {
            let (Some(key), Some(web)) = (key_path, object.and_then(|o| o.downcast_ref::<WKWebView>())) else {
                return;
            };
            let i = self.ivars();
            unsafe {
                match key.to_string().as_str() {
                    "URL" => {
                        if let Some(u) = web.URL().as_deref().and_then(to_url) {
                            i.events.url_changed(i.tab, u);
                        }
                    }
                    "title" => i.events.title_changed(i.tab, web.title().map(|t| t.to_string()).unwrap_or_default()),
                    "estimatedProgress" => i.events.progress(i.tab, web.estimatedProgress()),
                    "canGoBack" | "canGoForward" => i.events.history_state(i.tab, web.canGoBack(), web.canGoForward()),
                    "hasOnlySecureContent" => i.events.secure_content(i.tab, web.hasOnlySecureContent()),
                    // Element fullscreen (2026-11-30): WebKit moved the web
                    // view out of its container, or back (`media.rs`).
                    // Entering and exiting are passed over.
                    "fullscreenState" => match super::media::fullscreen_state(web) {
                        super::media::IN_FULLSCREEN => i.events.fullscreen(i.tab, true),
                        super::media::NOT_IN_FULLSCREEN => i.events.fullscreen(i.tab, false),
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
    }
);

impl Observer {
    pub fn new(mtm: MainThreadMarker, ivars: TabIvars) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ivars);
        unsafe { msg_send![super(this), init] }
    }
}
