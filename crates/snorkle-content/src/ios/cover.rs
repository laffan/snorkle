//! The iPadOS content host: a still picture of a page laid over it while it
//! is shown another way for a moment (a notebook clip taken without the view
//! modes; owner report 2027-01-01: in dark mode the screen flashed white).

use objc2_ui_kit::UIImageView;

use super::*;

/// What covers a page, kept with its view.
#[derive(Default)]
pub(super) struct Cover {
    view: RefCell<Option<Retained<UIImageView>>>,
    /// Still wanted: a picture that comes after the cover was taken off is
    /// not laid.
    wanted: Cell<bool>,
}

impl Cover {
    fn lay(&self, view: Retained<UIImageView>) {
        if let Some(old) = self.view.borrow_mut().replace(view) {
            old.removeFromSuperview();
        }
    }

    fn take(&self) -> Option<Retained<UIImageView>> {
        self.wanted.set(false);
        self.view.borrow_mut().take()
    }
}

impl ContentHost {
    /// Covers `tab`'s page with a picture of itself as it is shown now, view
    /// modes included, drawn by the app from its own web view. Only when a
    /// view mode is on that a clip takes off (`ViewInjections::altered`);
    /// `done(false)` otherwise, and when no picture could be drawn. The
    /// cover takes no touches. [`Self::uncover_page`] takes it off; it goes
    /// with the view at the latest.
    pub fn cover_page(&mut self, tab: TabId, done: crate::OpenedDone) {
        let altered = self.injections.view_for(tab).altered;
        let Some(v) = self.views.get(&tab).filter(|v| altered && !v.container.isHidden()) else {
            done(false);
            return;
        };
        let (mtm, container, cover) = (self.mtm, v.container.clone(), v.cover.clone());
        cover.wanted.set(true);
        let done = RefCell::new(Some(done));
        let block = RcBlock::new(move |image: *mut UIImage, _err: *mut NSError| {
            let Some(done) = done.borrow_mut().take() else { return };
            let Some(image) = (unsafe { image.as_ref() }).filter(|_| cover.wanted.get()) else {
                done(false);
                return;
            };
            let picture = UIImageView::initWithImage(UIImageView::alloc(mtm), Some(image));
            // (A scaled page's picture is as large as its viewport.)
            picture.setFrame(container.bounds());
            picture.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight);
            picture.setUserInteractionEnabled(false);
            container.addSubview(&picture);
            cover.lay(picture);
            done(true);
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
