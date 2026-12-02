//! SECURITY-REVIEW: pictures dragged onto the notebook from elsewhere
//! (2026-12-02; `snorkle_core::notebook::picture`). The app never decodes
//! one: the fixed page the core made (the picture alone, a data: URL of a
//! sniffed type, nothing else allowed by its content security policy) is
//! drawn in a throwaway web view as favicons are (`favicon.rs`): its own
//! non-persistent data store, JavaScript off, no user scripts, off-screen,
//! a navigation delegate that allows only that `about:blank` document.
//! WebKit decodes the picture in its sandboxed WebContent process; the app
//! receives the snapshot WebKit draws and encodes it as JPEG
//! (`clip_jpeg`). One picture at a time, 20 s at most each.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{Bool, NSObject};
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{
    NSError, NSNumber, NSObjectProtocol, NSString, NSURLAuthenticationChallenge, NSURLCredential,
    NSURLSessionAuthChallengeDisposition,
};
use objc2_ui_kit::{UIColor, UIImage, UIScrollViewContentInsetAdjustmentBehavior, UIView};
use objc2_web_kit::{
    WKContentMode, WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKSnapshotConfiguration, WKWebViewConfiguration, WKWebsiteDataStore,
};

use super::bindings::WKWebView;
use crate::ThumbDone;

const TIMEOUT: Duration = Duration::from_secs(20);

struct Request {
    html: String,
    size: (f64, f64),
    done: ThumbDone,
}

struct Job {
    generation: u64,
    size: (f64, f64),
    web: Retained<WKWebView>,
    _nav: Retained<PictureNav>,
    done: ThumbDone,
}

#[derive(Default)]
struct Renderer {
    queue: VecDeque<Request>,
    current: Option<Job>,
    generation: u64,
    root: Option<Retained<UIView>>,
}

thread_local! {
    static RENDERER: RefCell<Renderer> = RefCell::new(Renderer::default());
}

/// Queues `html` (`snorkle_core::notebook::picture_document`), drawn
/// `size` points large. `done` runs on the main thread with a JPEG, or
/// `None`.
pub fn render(root: &UIView, html: String, size: (f64, f64), done: ThumbDone) {
    let start_now = RENDERER.with(|r| {
        let mut r = r.borrow_mut();
        r.root.get_or_insert_with(|| root.retain());
        r.queue.push_back(Request { html, size, done });
        r.current.is_none()
    });
    if start_now {
        start_next();
    }
}

fn start_next() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let next = RENDERER.with(|r| {
        let mut r = r.borrow_mut();
        if r.current.is_some() {
            return None;
        }
        let req = r.queue.pop_front()?;
        r.generation += 1;
        Some((req, r.generation, r.root.clone()?))
    });
    let Some((req, generation, root)) = next else { return };
    let (w, h) = req.size;
    let web = unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        config.defaultWebpagePreferences().setAllowsContentJavaScript(false);
        // Mobile content mode, so the page's viewport (the picture's
        // width) is honoured.
        config.defaultWebpagePreferences().setPreferredContentMode(WKContentMode::Mobile);
        // Off-screen but inside the window, so WebKit renders it.
        let frame = CGRect::new(CGPoint::new(-w - 64.0, -h - 64.0), CGSize::new(w, h));
        WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), frame, &config)
    };
    web.setOpaque(false);
    web.setBackgroundColor(Some(&UIColor::whiteColor()));
    web.setUserInteractionEnabled(false);
    let scroll = unsafe { web.scrollView() };
    scroll.setContentInsetAdjustmentBehavior(UIScrollViewContentInsetAdjustmentBehavior::Never);
    scroll.setScrollEnabled(false);
    let nav = PictureNav::new(mtm, generation);
    unsafe { web.setNavigationDelegate(Some(objc2::runtime::ProtocolObject::from_ref(&*nav))) };
    root.addSubview(&web);
    RENDERER.with(|r| {
        r.borrow_mut().current = Some(Job { generation, size: req.size, web: web.clone(), _nav: nav, done: req.done })
    });
    unsafe { web.loadHTMLString_baseURL(&NSString::from_str(&req.html), None) };
    std::thread::spawn(move || {
        std::thread::sleep(TIMEOUT);
        crate::webkit::dispatch_main(move || finish(generation, None));
    });
}

fn snapshot(generation: u64) {
    let job = RENDERER.with(|r| {
        r.borrow().current.as_ref().filter(|j| j.generation == generation).map(|j| (j.web.clone(), j.size))
    });
    let Some((web, (w, h))) = job else { return };
    let Some(mtm) = MainThreadMarker::new() else { return };
    unsafe {
        let cfg = WKSnapshotConfiguration::new(mtm);
        cfg.setRect(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w, h)));
        cfg.setSnapshotWidth(Some(&NSNumber::new_f64(w)));
        cfg.setAfterScreenUpdates(true);
        let block = RcBlock::new(move |image: *mut UIImage, _err: *mut NSError| {
            let jpeg = image
                .as_ref()
                .and_then(|i| crate::clip_jpeg(|q| i.jpeg_representation(q).map(|d| d.to_vec())));
            finish(generation, jpeg);
        });
        web.takeSnapshotWithConfiguration_completionHandler(Some(&cfg), &block);
    }
}

fn finish(generation: u64, jpeg: Option<Vec<u8>>) {
    let job = RENDERER.with(|r| {
        let mut r = r.borrow_mut();
        match &r.current {
            Some(j) if j.generation == generation => r.current.take(),
            _ => None,
        }
    });
    let Some(job) = job else { return };
    unsafe {
        job.web.setNavigationDelegate(None);
        job.web.stopLoading();
    }
    job.web.removeFromSuperview();
    (job.done)(jpeg);
    start_next();
}

pub struct NavIvars {
    generation: Cell<u64>,
}

define_class!(
    /// Allows only the fixed about:blank document; snapshots on finish.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SnorklePictureNavigation"]
    #[ivars = NavIvars]
    struct PictureNav;

    unsafe impl NSObjectProtocol for PictureNav {}

    unsafe impl WKNavigationDelegate for PictureNav {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(
            &self,
            _w: &WKWebView,
            action: &WKNavigationAction,
            handler: &block2::Block<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            let is_blank = unsafe { action.request().URL() }
                .and_then(|u| u.absoluteString())
                .map(|s| s.to_string() == "about:blank")
                .unwrap_or(false);
            let main = unsafe { action.targetFrame() }.map(|f| unsafe { f.isMainFrame() }).unwrap_or(false);
            let policy =
                if is_blank && main { WKNavigationActionPolicy::Allow } else { WKNavigationActionPolicy::Cancel };
            handler.call((policy,));
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish(&self, _w: &WKWebView, _n: Option<&WKNavigation>) {
            snapshot(self.ivars().generation.get());
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail(&self, _w: &WKWebView, _n: Option<&WKNavigation>, _e: &NSError) {
            finish(self.ivars().generation.get(), None);
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional(&self, _w: &WKWebView, _n: Option<&WKNavigation>, _e: &NSError) {
            finish(self.ivars().generation.get(), None);
        }

        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn auth(
            &self,
            _w: &WKWebView,
            _c: &NSURLAuthenticationChallenge,
            handler: &block2::Block<dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential)>,
        ) {
            handler.call((NSURLSessionAuthChallengeDisposition::CancelAuthenticationChallenge, std::ptr::null_mut()));
        }

        #[unsafe(method(webView:authenticationChallenge:shouldAllowDeprecatedTLS:))]
        fn deprecated_tls(
            &self,
            _w: &WKWebView,
            _c: &NSURLAuthenticationChallenge,
            handler: &block2::Block<dyn Fn(Bool)>,
        ) {
            handler.call((Bool::NO,));
        }
    }
);

impl PictureNav {
    fn new(mtm: MainThreadMarker, generation: u64) -> Retained<Self> {
        let this: Allocated<Self> = Self::alloc(mtm);
        let this = this.set_ivars(NavIvars { generation: Cell::new(generation) });
        unsafe { msg_send![super(this), init] }
    }
}
