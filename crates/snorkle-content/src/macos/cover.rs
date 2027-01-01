//! The macOS content host: a still picture of a page laid over it while it
//! is shown another way for a moment (see the iPadOS host's `cover.rs`).

use super::views::CoverView;
use super::*;

/// What covers a page, kept with its view.
#[derive(Default)]
pub(super) struct Cover {
    view: RefCell<Option<Retained<CoverView>>>,
    /// Still wanted: a picture that comes after the cover was taken off is
    /// not laid.
    wanted: Cell<bool>,
}

impl Cover {
    fn lay(&self, view: Retained<CoverView>) {
        if let Some(old) = self.view.borrow_mut().replace(view) {
            old.removeFromSuperview();
        }
    }

    fn take(&self) -> Option<Retained<CoverView>> {
        self.wanted.set(false);
        self.view.borrow_mut().take()
    }
}

impl ContentHost {
    /// Covers `tab`'s page with a picture of itself as it is shown now (see
    /// the iPadOS host). With night vision the cover is black: WebKit leaves
    /// out `backdrop-filter` when it draws a page for the app here, and
    /// night vision over dark pages needs it, so the picture would be bright.
    pub fn cover_page(&mut self, tab: TabId, done: crate::OpenedDone) {
        let view = self.injections.view_for(tab);
        let (altered, night) = (view.altered, view.night);
        let Some(v) = self.views.get(&tab).filter(|v| altered && !v.container.isHidden()) else {
            done(false);
            return;
        };
        let (mtm, container, cover) = (self.mtm, v.container.clone(), v.cover.clone());
        cover.wanted.set(true);
        let lay = move |image: Option<&NSImage>| {
            let on = cover.wanted.get();
            if on {
                let c = CoverView::new(mtm, container.bounds(), image);
                container.addSubview(&c);
                cover.lay(c);
            }
            on
        };
        if night {
            done(lay(None));
            return;
        }
        let done = RefCell::new(Some(done));
        let block = RcBlock::new(move |image: *mut NSImage, _err: *mut NSError| {
            let Some(done) = done.borrow_mut().take() else { return };
            let image = unsafe { image.as_ref() };
            done(image.is_some() && lay(image));
        });
        unsafe {
            let cfg = objc2_web_kit::WKSnapshotConfiguration::new(mtm);
            v.web.takeSnapshotWithConfiguration_completionHandler(Some(&cfg), &block);
        }
    }

    pub fn uncover_page(&mut self, tab: TabId) {
        if let Some(c) = self.views.get(&tab).and_then(|v| v.cover.take()) {
            c.removeFromSuperview();
        }
    }
}
