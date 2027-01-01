//! Non-iOS stand-in for [`ContentHost`]. iPadOS is the only target
//! platform; this exists so the app, its IPC-isolation tests and the chrome
//! UI can be built and exercised on a development machine. It renders no
//! web content and records the effects it was asked to apply.

use std::collections::BTreeSet;
use std::rc::Rc;

use snorkle_core::browser::Effect;
use snorkle_core::os::OsVersion;
use snorkle_core::tabs::TabId;

use crate::ContentEvents;

pub struct ContentHost {
    live: BTreeSet<TabId>,
    pub applied: Vec<Effect>,
    pub top: f64,
    pub left: f64,
    _events: Rc<dyn ContentEvents>,
}

impl ContentHost {
    /// # Safety
    /// Trivially safe on non-iOS targets; the signature matches the iOS
    /// version, where `root_view` must be a valid `UIView*`.
    pub unsafe fn new(_root_view: *mut std::ffi::c_void, events: Rc<dyn ContentEvents>) -> Self {
        ContentHost { live: BTreeSet::new(), applied: Vec::new(), top: 0.0, left: 0.0, _events: events }
    }

    pub fn apply(&mut self, effect: &Effect) {
        match effect {
            Effect::CreateView { tab, .. } | Effect::AdoptPopup { tab } => {
                self.live.insert(*tab);
            }
            Effect::DestroyView { tab, .. } => {
                self.live.remove(tab);
            }
            _ => {}
        }
        self.applied.push(effect.clone());
    }

    pub fn set_insets(&mut self, top: f64, left: f64, _right: f64, _bottom: f64, _holes: Vec<crate::Hole>, _animate: Option<f64>) {
        self.top = crate::clamp_inset(top, 1024.0);
        self.left = crate::clamp_inset(left, 1366.0);
    }

    pub fn window_controls_top(&self) -> f64 {
        0.0
    }

    /// The page panes' corner radius (nothing to round without WebKit).
    pub fn set_page_radius(&mut self, radius: f64) {
        let _ = crate::page_radius(radius);
    }

    /// Where the chrome's sidebar is (no pointer to look for here).
    pub fn set_sidebar_frame(&mut self, _frame: Option<crate::pointer::Frame>) {}

    /// The History preview's rectangle (nothing to place without WebKit).
    pub fn set_preview_frame(&mut self, frame: Option<(f64, f64, f64, f64)>) {
        let _ = frame.and_then(|r| crate::preview_rect(r, 1366.0, 1024.0));
    }

    /// Runs the conversion (so it is exercised in desktop builds) but has
    /// no WebKit to install into.
    pub fn install_rules(&mut self, _key: String, make: crate::MakeRuleLists, done: crate::RulesDone) {
        std::thread::spawn(move || done(make().map(|lists| lists.len())));
    }

    pub fn set_injections(&mut self, _injections: crate::Injections, _run_now: bool) {}

    pub fn scroll_to_summary(&mut self, _tab: snorkle_core::tabs::TabId, _blocks: &[u32]) {}

    /// No pages render off iOS.
    pub fn read_page_blocks(&mut self, _tab: snorkle_core::tabs::TabId, done: crate::TextDone) {
        done(None);
    }

    /// No pages render off iOS.
    pub fn find(
        &mut self,
        _tab: snorkle_core::tabs::TabId,
        _query: String,
        _step: snorkle_core::find::FindStep,
        done: crate::TextDone,
    ) {
        done(None);
    }

    pub fn end_find(&mut self, _tab: snorkle_core::tabs::TabId) {}

    /// # Safety
    /// Trivially safe off iOS (nothing is retained).
    pub unsafe fn set_chrome_view(&mut self, _view: *mut std::ffi::c_void) {}

    pub fn focus_chrome(&mut self) -> bool {
        false
    }
    pub fn hover_focus(&mut self, _on: bool) -> bool {
        false
    }

    pub fn set_appearance(&mut self, _appearance: crate::Appearance) {}

    pub fn set_swipe_navigation(&mut self, _on: bool) {}

    pub fn set_pull_to_refresh(&mut self, _on: bool) {}

    /// No pages render off iOS: nothing to save.
    pub fn save_offline(&mut self, _tab: TabId, done: crate::DataDone) {
        done(None);
    }

    pub fn load_offline(&mut self, _tab: TabId, _url: &url::Url, _data: Vec<u8>) {}

    pub fn web_archive(&mut self, _tab: TabId, _max: usize, done: crate::DataDone) {
        done(None);
    }

    pub fn run_capture(&mut self, _tab: TabId, _body: &str, _max: usize, done: crate::TextDone) {
        done(None);
    }

    pub fn force_plain(&mut self, _tab: TabId, _on: bool) {}

    pub fn load_archive(&mut self, _tab: TabId, _url: &url::Url, _data: Vec<u8>, _scripts: bool) {}

    pub fn image_result(
        &mut self,
        _action: snorkle_core::imagemenu::ImageAction,
        _url: &url::Url,
        _data: Vec<u8>,
        _mime: &str,
        _from: (f64, f64, f64, f64),
    ) -> Result<(), String> {
        Ok(())
    }

    pub fn set_shortcuts(&mut self, _bindings: Vec<crate::KeyBinding>, _suspend: bool) {}

    pub fn text_editing_changed(&mut self) {}

    pub fn clip_region(&mut self, _tab: TabId, _rect: (f64, f64, f64, f64), _vw: f64, done: crate::ThumbDone) {
        done(None);
    }

    pub fn notebook_run(&mut self, _tab: TabId, _source: &str) {}

    pub fn notebook_read(&mut self, _tab: TabId, _source: &str, done: crate::TextDone) {
        done(None);
    }

    pub fn plain_page(&mut self, _tab: TabId, _on: bool) {}

    pub fn cover_page(&mut self, _tab: TabId, done: crate::OpenedDone) {
        done(false);
    }

    pub fn uncover_page(&mut self, _tab: TabId) {}

    /// No downloads off iOS and macOS.
    pub fn cancel_download(&mut self, _id: u64) {}

    pub fn answer_frame_download(&mut self, _ask: u64, _allow: bool) {}

    /// No pages, so no dialogs to answer.
    pub fn answer_page_dialog(&mut self, _ask: u64, _ok: bool, _text: Option<String>) {}

    /// No pages, so no fullscreen.
    pub fn fullscreen_ended(&mut self, _tab: TabId) {}

    pub fn export_file(&mut self, _path: &std::path::Path) -> Result<(), String> {
        Err("Files can be saved on iPadOS and macOS only (this is the desktop preview).".into())
    }

    pub fn share_file(&mut self, _path: &std::path::Path, _from: (f64, f64, f64, f64)) -> Result<(), String> {
        Err("Files can be shared on iPadOS and macOS only (this is the desktop preview).".into())
    }

    pub fn share(&mut self, _url: &str, _from: (f64, f64, f64, f64)) {}

    pub fn back_list(&self, _tab: TabId) -> Vec<crate::BackItem> {
        Vec::new()
    }

    pub fn copy_selection(&mut self, _tab: snorkle_core::tabs::TabId) {}

    /// No downloads off iOS and macOS.
    pub fn download_page(&mut self, _tab: snorkle_core::tabs::TabId, _url: &url::Url) -> bool {
        false
    }

    /// No system pasteboard off iOS and macOS: nothing is copied.
    pub fn copy_text(&mut self, _text: &str) -> bool {
        false
    }

    /// No pictures are drawn off iOS and macOS.
    pub fn render_picture(&mut self, _html: String, _size: (f64, f64), done: crate::ThumbDone) {
        done(None);
    }

    /// No pages render off iOS and macOS.
    pub fn thumbnail(&mut self, _tab: snorkle_core::tabs::TabId, done: crate::ThumbDone) {
        done(None);
    }

    /// No apps to open off iOS.
    pub fn open_in_app(&mut self, _url: &url::Url, done: crate::OpenedDone) {
        done(false);
    }

    pub fn read_selection(&mut self, _tab: snorkle_core::tabs::TabId, done: crate::TextDone) {
        done(None);
    }

    /// No pages render off iOS.
    pub fn read_page_text(&mut self, _tab: snorkle_core::tabs::TabId, done: crate::TextDone) {
        done(None);
    }

    pub fn clear_data(&mut self, _kind: crate::DataKind) {}

    pub fn set_console_capture(&mut self, _on: bool) {}

    /// No WebKit off iOS: no favicons.
    pub fn fetch_favicon(&mut self, _host: String, done: crate::FaviconDone) {
        done(None);
    }

    pub fn live_views(&self) -> usize {
        self.live.len()
    }
}

/// Runs `f` on the current thread (no UIKit run loop off iOS).
pub fn dispatch_main(f: impl FnOnce() + Send + 'static) {
    f()
}

pub fn physical_memory() -> u64 {
    8 * 1024 * 1024 * 1024
}

/// Pretends to be the newest known OS so desktop dev builds are not gated.
pub fn os_version() -> OsVersion {
    OsVersion::new(27, 0, 0)
}

/// No backups to keep out of off iOS and macOS.
pub fn exclude_from_backup(_path: &std::path::Path) {}

/// See `os_version`.
pub fn webkit_version() -> OsVersion {
    os_version()
}

/// No network stack off iOS (desktop preview): AI requests fail politely.
pub mod http {
    pub fn send(_req: snorkle_core::ai::HttpRequest, done: crate::HttpDone) {
        done(Err("AI requests run on iPadOS only (this is the desktop preview).".into()));
    }

    pub fn fetch_image(_url: &url::Url, done: crate::ImageDone) {
        done(Err("Images can be saved on iPadOS only (this is the desktop preview).".into()));
    }

    pub fn fetch_page_head(_url: &url::Url, done: Box<dyn FnOnce(Option<Vec<u8>>) + Send>) {
        done(None);
    }
}

/// No text recognition off iOS and macOS.
pub mod ocr {
    #[derive(Clone, Debug, Default)]
    pub struct Read {
        pub text: String,
        pub words: Vec<snorkle_core::notebook::Word>,
    }
    pub fn recognize_text(_jpeg: &[u8], _max_chars: usize) -> Option<Read> {
        None
    }
}

/// No passkeys off iOS and macOS (the desktop preview shows no pages).
pub mod passkeys {
    use crate::PasskeyPermission;

    pub fn entitled() -> Option<bool> {
        None
    }

    pub fn permission() -> PasskeyPermission {
        PasskeyPermission::Unavailable
    }

    pub fn request_permission(done: Box<dyn FnOnce(PasskeyPermission) + Send>) {
        done(PasskeyPermission::Unavailable);
    }
}

/// In-memory stand-in for the Keychain (desktop preview and tests).
pub mod keychain {
    use std::collections::HashMap;
    use std::sync::Mutex;

    static KEYS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

    pub fn get(account: &str) -> Option<String> {
        KEYS.lock().ok()?.as_ref()?.get(account).cloned()
    }

    pub fn set(account: &str, secret: &str) -> Result<(), String> {
        let mut k = KEYS.lock().map_err(|_| "Keychain unavailable".to_string())?;
        k.get_or_insert_with(HashMap::new).insert(account.to_string(), secret.to_string());
        Ok(())
    }

    pub fn delete(account: &str) {
        if let Ok(mut k) = KEYS.lock() {
            if let Some(m) = k.as_mut() {
                m.remove(account);
            }
        }
    }
}
