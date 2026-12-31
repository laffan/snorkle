//! SECURITY-REVIEW: view modes, the browser's own ways of drawing pages:
//! desaturate (black and white), hide media (images and video) and dark.
//! Each is set app-wide and a tab can be exempted from it ("Disable for
//! this tab"). (The headers view, channel C14, was replaced by the summary
//! view on 2026-11-16: `crate::summary`.) Night vision (2026-11-17,
//! [`NIGHT_CSS`]) is drawn the same way but is a setting, not a button:
//! Settings → General → Appearance, app-wide, stored, never per tab.
//! Dim (2026-12-06, [`DIM_CSS`]) is only ever on for the start page's
//! backdrop (`browser::backdrop`), when Settings → General → New tab →
//! Darken images is on.
//!
//! This module generates the constant sources the content host injects
//! (via `webkit/injection.rs`).
//!
//! Security assumptions / design:
//! - All sources are constant code (no input from pages or the user), run
//!   in WebKit's isolated client world, main frame only (hide media: every
//!   frame).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::userscripts::{json_str, InjectAt, Injection};

mod tone;
use tone::{tone_fns, TONE_JS, TONE_STOP_JS};

/// The view modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Desaturate,
    HideMedia,
    /// Dark pages: what a site shows light is inverted (media kept as they
    /// are) and media are dimmed; what it shows dark is only dimmed.
    Dark,
    /// Night vision: pages drawn in shades of red only ([`NIGHT_CSS`]).
    /// A setting (Settings → General → Appearance), stored as a launch
    /// mode; the chrome offers no per-tab exemption from it.
    Night,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Desaturate, Kind::HideMedia, Kind::Dark, Kind::Night];
}

/// The app-wide view modes each launch starts with (Settings → General),
/// stored. Dark is also remembered when its toolbar button is pressed; the
/// buttons for black and white and hide media change the current session
/// only. Night vision is only ever set here, so it is always remembered
/// (and in effect from the first page a launch loads).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LaunchModes {
    pub desaturate: bool,
    pub hide_media: bool,
    pub dark: bool,
    pub night: bool,
}

impl Default for LaunchModes {
    fn default() -> Self {
        LaunchModes { desaturate: true, hide_media: true, dark: false, night: false }
    }
}

impl LaunchModes {
    /// The app-wide modes a launch starts with.
    pub fn modes(self) -> ViewModes {
        ViewModes { desaturate: self.desaturate, hide_media: self.hide_media, dark: self.dark, night: self.night, dim: false }
    }

    /// Sets one default.
    pub fn set(&mut self, k: Kind, on: bool) {
        match k {
            Kind::Desaturate => self.desaturate = on,
            Kind::HideMedia => self.hide_media = on,
            Kind::Dark => self.dark = on,
            Kind::Night => self.night = on,
        }
    }
}

/// Which view modes are on (app-wide, or effective for one tab). Each
/// launch starts from the stored [`LaunchModes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewModes {
    pub desaturate: bool,
    pub hide_media: bool,
    pub dark: bool,
    pub night: bool,
    /// Images darkened and in black and white until pointed at
    /// ([`DIM_CSS`]): the start page's backdrop only, never a [`Kind`].
    pub dim: bool,
}

impl Default for ViewModes {
    fn default() -> Self {
        ViewModes { desaturate: true, hide_media: true, dark: false, night: false, dim: false }
    }
}

impl ViewModes {
    pub fn get(&self, k: Kind) -> bool {
        match k {
            Kind::Desaturate => self.desaturate,
            Kind::HideMedia => self.hide_media,
            Kind::Dark => self.dark,
            Kind::Night => self.night,
        }
    }

    pub fn set(&mut self, k: Kind, on: bool) {
        match k {
            Kind::Desaturate => self.desaturate = on,
            Kind::HideMedia => self.hide_media = on,
            Kind::Dark => self.dark = on,
            Kind::Night => self.night = on,
        }
    }

    /// Whether a mode has to know if the page is shown dark ([`tone`]).
    fn wants_tone(&self) -> bool {
        (self.hide_media || self.night) && !self.dark
    }

    /// The modes in effect for a tab exempted from `exempt`.
    pub fn for_tab(mut self, exempt: &BTreeSet<Kind>) -> ViewModes {
        for k in exempt {
            self.set(*k, false);
        }
        self
    }
}

/// Fixed style for dim (the start page's backdrop with Settings → General →
/// New tab → Darken images): images, video and canvases are drawn in black
/// and white at 35 % brightness, and in full when pointed at (also when the
/// link around them is: pages often put `pointer-events: none` on the
/// image itself), fading over 0.35 s. The backdrop then has no black and
/// white or dark pages of its own (`src-tauri/src/scripts.rs`), so a
/// picture pointed at is shown as it is.
pub const DIM_CSS: &str = concat!(
    "img,video,canvas,svg image,input[type=image]",
    "{filter:grayscale(1) brightness(.35)!important;transition:filter .35s ease-out!important}",
    ":is(img,video,canvas,svg image,input[type=image]):hover,a:hover :is(img,video,canvas,svg image)",
    "{filter:none!important}"
);

/// Fixed style for desaturate. `filter` on the root element does not create
/// a containing block for fixed-position content.
pub const GRAYSCALE_CSS: &str = "html{filter:grayscale(1)!important}";
/// Elements hide media turns into gray boxes: images, video, canvas
/// (animations, WebGL), embedded objects and the players of common video
/// sites. Inline SVG icons stay as they are.
const MEDIA_SELECTOR: &str = concat!(
    "img,input[type=image],svg image,video,canvas,object,embed,",
    "nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo,",
    "iframe[src*=\"youtube.com/embed\"],iframe[src*=\"youtube-nocookie.com/embed\"],",
    "iframe[src*=\"player.vimeo.com\"],iframe[src*=\"dailymotion.com/embed\"],",
    "iframe[src*=\"player.twitch.tv\"],iframe[src*=\"tiktok.com/embed\"],",
    "iframe[src*=\"/embed/\"],iframe[src*=\"player\"],iframe[src*=\"video\"]"
);
/// Fixed style for hide media: each media element keeps its box but is
/// drawn as a solid gray rectangle (a gray background, then a filter that
/// flattens every pixel to the same gray); pointing at one fades it in, in
/// black and white. The hidden and shown filters use the same functions in
/// the same order, so the change is interpolated (contrast 0 → 1 brings the
/// picture out of the flat gray). Media under an overlay (video players,
/// images behind transparent links) never get `:hover`, so the pointer
/// tracker in [`style_js`] also marks the media under the pointer with
/// [`REVEAL_ATTR`]. CSS background images are dropped (WebKit then does not
/// fetch them); `<img>` sources are still fetched so pointing can show them.
///
/// Loading: lazy-loading scripts keep images (and some videos) at
/// `opacity: 0` until their real source has loaded, which left no gray box
/// at all, so hidden images and videos are drawn opaque. An image pointed
/// at before it has loaded is marked [`LOADING_ATTR`] by the tracker: it
/// stays a gray box that pulses until it loads, then fades in (the pulse
/// animates a registered custom property, since the `!important` filter
/// cannot be animated directly; without `@property` the box is still).
///
/// The gray is a dark one on a page shown dark ([`tone`]).
pub const NO_MEDIA_CSS: &str = concat!(
    "html.snorkle-page-dark{--snorkle-box:.45;--snorkle-box-bg:#393939}",
    ":root:has(#__snorkle_no_images) :is(img,input[type=image],svg image,video,canvas,object,embed,",
    "nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo,",
    "iframe[src*=\"youtube.com/embed\"],iframe[src*=\"youtube-nocookie.com/embed\"],",
    "iframe[src*=\"player.vimeo.com\"],iframe[src*=\"dailymotion.com/embed\"],",
    "iframe[src*=\"player.twitch.tv\"],iframe[src*=\"tiktok.com/embed\"],",
    "iframe[src*=\"/embed/\"],iframe[src*=\"player\"],iframe[src*=\"video\"])",
    "{background-color:var(--snorkle-box-bg,#c8c8c8)!important;filter:grayscale(1) contrast(0) brightness(var(--snorkle-box,1.57))!important;",
    "transition:filter .3s ease-out,background-color .3s ease-out!important}",
    "img:not([data-snorkle-reveal]):not(:hover),video:not([data-snorkle-reveal]):not(:hover),[data-snorkle-loading]",
    "{opacity:1!important}",
    ":root:has(#__snorkle_no_images) :is(img:hover,input[type=image]:hover,svg image:hover,video:hover,canvas:hover,object:hover,embed:hover,iframe:hover),",
    ":root:has(#__snorkle_no_images) :is(nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo):is(:hover,:has([data-snorkle-reveal])),",
    ":root:has(#__snorkle_no_images) [data-snorkle-reveal][data-snorkle-reveal]",
    "{background-color:transparent!important;filter:grayscale(1) contrast(1) brightness(1)!important}",
    "@property --snorkle-pulse{syntax:'<number>';inherits:false;initial-value:1.57}",
    "@keyframes snorkle-pulse{50%{--snorkle-pulse:1.25}}",
    ":root:has(#__snorkle_no_images) [data-snorkle-loading][data-snorkle-loading][data-snorkle-loading]",
    "{background-color:var(--snorkle-box-bg,#c8c8c8)!important;filter:grayscale(1) contrast(0) brightness(calc(var(--snorkle-pulse,1.57)*var(--snorkle-box,1.57)/1.57))!important;",
    "animation:snorkle-pulse 1.1s ease-in-out infinite!important}",
    "*,*::before,*::after{background-image:none!important}",
    // Video (2026-11-09): WebKit does not reliably apply a filter on a
    // playing <video> itself (its picture is a separate layer), so the gray
    // box goes on the video's frame, marked by the tracker
    // (VIDEO_BOX_ATTR); media inside it get no filter of their own (two
    // ids, so this beats the rules above). Inverted dark pages use dark
    // mode's media box instead (DARK_CSS).
    ":root:not(.snorkle-dark):has(#__snorkle_no_images) [data-snorkle-video-box]",
    "{background-color:var(--snorkle-box-bg,#c8c8c8)!important;filter:grayscale(1) contrast(0) brightness(var(--snorkle-box,1.57))!important;",
    "transition:filter .3s ease-out,background-color .3s ease-out!important}",
    ":root:not(.snorkle-dark):has(#__snorkle_no_images) [data-snorkle-video-box]:is(:hover,[data-snorkle-reveal],:has([data-snorkle-reveal]))",
    "{background-color:transparent!important;filter:grayscale(1) contrast(1) brightness(1)!important}",
    ":root:not(.snorkle-dark):has(#__snorkle_no_images):has(#__snorkle_no_images) [data-snorkle-video-box] :is(",
    "img,input[type=image],svg image,video,canvas,object,embed,iframe,",
    "nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo)",
    "{filter:none!important;background-color:transparent!important;animation:none!important}"
);
/// [`NO_MEDIA_CSS`] for open shadow roots (2026-11-09): web components
/// (NYT's video feed) draw their media inside shadow trees, which the
/// page's style cannot reach, so hide media's tracker adopts this sheet
/// into each open shadow root it finds. The same rules without the
/// `:root:has(…)` switch (the sheet is only there while the mode is on;
/// shadow trees have no `:root`); specificity order is unchanged.
pub fn shadow_no_media_css() -> String {
    NO_MEDIA_CSS
        .replace(":root:not(.snorkle-dark):has(#__snorkle_no_images):has(#__snorkle_no_images) ", "")
        .replace(":root:not(.snorkle-dark):has(#__snorkle_no_images) ", "")
        .replace(":root:has(#__snorkle_no_images) ", "")
}

/// Attribute hide media's tracker puts on each video's frame (see
/// [`VIDEO_BOX_JS`]).
pub const VIDEO_BOX_ATTR: &str = "data-snorkle-video-box";
/// Attribute the pointer tracker puts on the media under the pointer.
pub const REVEAL_ATTR: &str = "data-snorkle-reveal";
/// Attribute the pointer tracker puts on an image under the pointer that
/// has not finished loading.
pub const LOADING_ATTR: &str = "data-snorkle-loading";
/// Attribute dark mode's detector puts on the element that frames a video
/// (see [`DARK_CSS`]).
pub const MEDIA_BOX_ATTR: &str = "data-snorkle-media-box";
/// Attribute dark mode's detector puts on an element of an inverted page
/// whose background would be shown bright: it is inverted back (see
/// [`DARK_CSS`]).
pub const FLIP_ATTR: &str = "data-snorkle-flip";
/// Elements the detector looks at per pass when choosing what to flip.
pub const MAX_FLIP_SCAN: usize = 4000;

/// Fixed style for dark mode (main frame, document start).
/// - Until [`DARK_DETECT_JS`] has looked at the page (root not yet
///   `snorkle-dark-checked`), the page is dimmed to 20 % brightness, so a
///   white page does not flash at full brightness while it loads.
/// - A page found light (root `snorkle-dark`) is inverted with its hues
///   kept (`invert` + `hue-rotate(180deg)`); with black and white also on,
///   the root filter includes `grayscale`.
/// - Images, video and embeds are never shown inverted, and are dimmed
///   (50 %) until pointed at; with hide media on they are black until then.
///   They fade in and out over 0.5 s. A filter fades only into one with the
///   same functions in the same order (else it jumps, as it did on light
///   pages until 2026-12-31), so the resting and shown ones are written so.
/// - Video: a filter on the `<video>` element itself is not reliably
///   applied by WebKit to a playing video (its picture is a separate
///   compositing layer), while the root's inversion still reaches it, so
///   videos were shown inverted. The detector therefore marks the element
///   that frames each video (the nearest ancestor with the same box, in
///   the document rather than a shadow tree) with [`MEDIA_BOX_ATTR`]; the
///   counter-filter goes on that element, and media inside it get none.
///   A video with no such ancestor keeps the filter on itself.
/// - Sections kept dark (2026-11-08): on an inverted page the detector
///   marks each element whose own opaque background would be shown bright
///   (a dark header or footer, a dark code block) with [`FLIP_ATTR`], and
///   it is inverted back, so it shows its original dark colour (its text
///   flips with it and stays readable). Inside such a section a light
///   element (a white card) would now show white: it is flipped again.
///   At most two levels; media whose nearest flipped ancestor shows the
///   page as it is get the dark-page media filters instead of the
///   counter-inversion.
pub const DARK_CSS: &str = concat!(
    "html.snorkle-dark-checked,html:not(.snorkle-dark-checked){transition:none!important}",
    "html:not(.snorkle-dark-checked){filter:brightness(.2)!important;opacity:0!important}",
    "html.snorkle-dark{filter:invert(1) hue-rotate(180deg)!important;min-height:100%!important}",
    "html.snorkle-dark.snorkle-dark-bg{background-color:#fff!important}",
    "html.snorkle-dark:has(#__snorkle_grayscale){filter:invert(1) hue-rotate(180deg) grayscale(1)!important}",
    // Halving RGB is equivalent to a 50% black overlay (alpha is unchanged).
    // Dim before counter-inversion so the root inversion cannot brighten it.
    "html.snorkle-dark:not(:has(#__snorkle_no_images)) :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo)",
    "{filter:brightness(.5) invert(1) hue-rotate(180deg)!important}",
    "html.snorkle-dark:not(:has(#__snorkle_no_images)) :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo):hover",
    "{filter:brightness(1) invert(1) hue-rotate(180deg)!important}",
    "html:not(.snorkle-dark):not(.snorkle-dark):not(:has(#__snorkle_no_images)) :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo)",
    "{filter:brightness(.5)!important}",
    "html:not(.snorkle-dark):not(.snorkle-dark):not(:has(#__snorkle_no_images)) :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo):hover",
    "{filter:brightness(1)!important}",
    // Hidden media on an inverted page: black, then white before the root's
    // inversion. Revealed media remain un-inverted.
    "html.snorkle-dark:has(#__snorkle_no_images) :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo)",
    "{background:#000!important;filter:brightness(0) invert(1) hue-rotate(180deg) grayscale(1)!important}",
    "html.snorkle-dark:has(#__snorkle_no_images) :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo):is(:hover,[data-snorkle-reveal],:has([data-snorkle-reveal]))",
    "{filter:brightness(1) invert(1) hue-rotate(180deg) grayscale(1)!important}",
    // Revealed before it has loaded: keep the placeholder black.
    "html.snorkle-dark:has(#__snorkle_no_images) :is(img,input[type=image])[data-snorkle-loading][data-snorkle-loading]",
    "{background:#000!important;filter:brightness(0) invert(1) hue-rotate(180deg) grayscale(1)!important;animation:none!important}",
    // Pages already using a dark theme need black without counter-inversion.
    "html:not(.snorkle-dark):not(.snorkle-dark):has(#__snorkle_no_images) :is(img,video,canvas,embed,object,iframe,svg image,input[type=image]):not(:hover):not([data-snorkle-reveal]),html:not(.snorkle-dark):not(.snorkle-dark):has(#__snorkle_no_images) [data-snorkle-loading][data-snorkle-loading]",
    "{background:#000!important;filter:grayscale(1) contrast(1) brightness(0)!important;animation:none!important}",
    // Sections kept dark (2026-11-08): an element whose background the
    // inversion would turn bright is inverted back (FLIP_ATTR). Inside
    // one, light elements are flipped again (at most two levels deep).
    "html.snorkle-dark [data-snorkle-flip]{filter:invert(1) hue-rotate(180deg)!important}",
    // Media whose nearest flipped ancestor shows the page as it is (exactly
    // one flipped ancestor): no counter-inversion, as on a dark page. The
    // `:not(...)` adds enough specificity to beat each inverted-page rule.
    "html.snorkle-dark:not(:has(#__snorkle_no_images)) [data-snorkle-flip] :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo):not([data-snorkle-flip] [data-snorkle-flip] *)",
    "{filter:brightness(.5)!important}",
    "html.snorkle-dark:not(:has(#__snorkle_no_images)) [data-snorkle-flip] :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo):hover:not([data-snorkle-flip] [data-snorkle-flip] *)",
    "{filter:brightness(1)!important}",
    "html.snorkle-dark:has(#__snorkle_no_images) [data-snorkle-flip] :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo):not([data-snorkle-flip] [data-snorkle-flip] *):not(:hover):not([data-snorkle-reveal]):not(:has([data-snorkle-reveal]))",
    "{background:#000!important;filter:grayscale(1) contrast(1) brightness(0)!important;animation:none!important}",
    "html.snorkle-dark:has(#__snorkle_no_images) [data-snorkle-flip] :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo):not([data-snorkle-flip] [data-snorkle-flip] *):is(:hover,[data-snorkle-reveal],:has([data-snorkle-reveal]))",
    "{background:transparent!important;filter:grayscale(1) contrast(1) brightness(1)!important}",
    "html.snorkle-dark:has(#__snorkle_no_images) [data-snorkle-flip] :is(img,input[type=image])[data-snorkle-loading][data-snorkle-loading]:not([data-snorkle-flip] [data-snorkle-flip] *)",
    "{background:#000!important;filter:grayscale(1) contrast(1) brightness(0)!important;animation:none!important}",
    // The fade, both ways, and only on a page that has been checked: what
    // the detector changes takes effect at once.
    "html:has(#__snorkle_dark):has(#__snorkle_dark) :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo,[data-snorkle-video-box])",
    "{transition:none!important}",
    "html.snorkle-dark-checked:has(#__snorkle_dark):has(#__snorkle_dark) :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo,[data-snorkle-video-box])",
    "{transition:filter .5s ease-out,background-color .5s ease-out!important}",
    // Media inside a video's frame: the frame's filter already covers
    // them (two ids, so this beats every rule above).
    "html:has(#__snorkle_dark):has(#__snorkle_dark) [data-snorkle-media-box] :is(img,video,canvas,embed,object,iframe,svg image,input[type=image],[data-snorkle-media-box],nyt-betamax,mux-player,mux-video,media-controller,media-player,hls-video,lite-youtube,lite-vimeo)",
    "{filter:none!important}"
);

/// Decides whether the page is light (then marks the root `snorkle-dark`).
/// The page's own background: the root's, else the body's; if both are
/// transparent, the canvas, which is dark only when the page opts into a
/// dark color scheme (CSS `color-scheme`, or `<meta name="color-scheme">`)
/// and the system is dark.
/// Runs at document end, on load and once more 1.5 s later. Constant code.
///
/// The mode is a layer over the page, never a preference told to it
/// (2026-12-31): the site is told the system's light or dark, shows
/// whichever of its themes it chooses, and is changed only if that is
/// light. (From 2026-11-15 until then the mode also made the web view
/// prefer dark, and the first check waited up to 0.6 s for that to reach
/// the page.) So the page is checked again when what it shows may have
/// changed:
/// - the system turns light or dark (the page is hidden by [`DARK_CSS`]
///   until it has been checked, so a site changing its theme is never
///   shown inverted on the way);
/// - the root's or the body's `class`, `style` or theme attributes change
///   (sites that apply their theme from a script after loading), or a
///   colour transition on either ends: within 0.12 s (changes that only
///   touch this script's own `snorkle-*` classes are ignored).
///
/// It also marks each video's frame with [`MEDIA_BOX_ATTR`] (see
/// [`DARK_CSS`]): the nearest ancestor whose box matches the video's to
/// within 4 px (up to 8 levels, crossing shadow roots to their host),
/// skipping elements inside shadow trees, which the style cannot reach.
/// Videos are looked for in the document and in open shadow roots one
/// level deep; marks are refreshed when the document changes (at most once
/// every 0.5 s), when a video's size becomes known, and on resize. The
/// search for shadow roots walks every element, so it runs only with the
/// light check (document end, load, 1.5 s); later passes reuse its hosts.
///
/// Whatever a check changes shows at once, not as a fade ([`DARK_CSS`]; a
/// picture would start as its negative): `still` takes the root's
/// `snorkle-dark-checked` off first, and it is put back when the new styles
/// have been worked out, before anything is drawn.
pub const DARK_DETECT_JS: &str = concat!(
    "(function(){",
    tone_fns!(),
    "function check(full){var d=document.documentElement;if(!d)return;d.classList.remove('snorkle-dark-bg');var k=tone(d),l=k.l,root=k.root;\
flips(l>0.5);if(d.classList.contains('snorkle-dark')!==l>0.5)still();d.classList.toggle('snorkle-dark',l>0.5);d.classList.toggle('snorkle-dark-bg',root===null);boxes(full!==false);watch();\
if(!d.classList.contains('snorkle-dark-checked')){void d.offsetWidth;d.classList.add('snorkle-dark-checked');}}\
function still(){document.documentElement.classList.remove('snorkle-dark-checked');}\
function mark(e,a,on){if(e.hasAttribute(a)===on)return;still();if(on)e.setAttribute(a,'');else e.removeAttribute(a);}\
if(window.__snorkleDark){window.__snorkleDark.check();return;}\
var BOX='data-snorkle-media-box',marked=[],timer=0,hosts=[];\
function videos(full){var out=[].slice.call(document.querySelectorAll('video'));\
if(full){hosts=[];var all=document.querySelectorAll('*');for(var i=0;i<all.length&&i<30000;i++){if(all[i].shadowRoot)hosts.push(all[i]);}}\
hosts.forEach(function(e){var r=e.shadowRoot;if(r&&e.isConnected)out=out.concat([].slice.call(r.querySelectorAll('video')));});return out;}\
function frame(v){var r=v.getBoundingClientRect();if(r.width<2||r.height<2)return null;var e=v;\
for(var i=0;i<8;i++){var p=e.parentElement||(e.parentNode&&e.parentNode.host)||null;\
if(!p||p===document.body||p===document.documentElement)return null;var q=p.getBoundingClientRect();\
if(Math.abs(q.left-r.left)>4||Math.abs(q.top-r.top)>4||Math.abs(q.right-r.right)>4||Math.abs(q.bottom-r.bottom)>4)return null;\
if(p.getRootNode()===document)return p;e=p;}return null;}\
function boxes(full){timer=0;var want=[];videos(full===true).forEach(function(v){var b=frame(v);if(b&&want.indexOf(b)<0)want.push(b);});\
marked.forEach(function(e){if(want.indexOf(e)<0)mark(e,BOX,false);});want.forEach(function(e){mark(e,BOX,true);});marked=want;}\
var FLIP='data-snorkle-flip',flipped=[],MED=/^(img|video|canvas|svg|iframe|object|embed|picture|audio)$/i;\
function flips(on){var want=[],gone=[],fixed=[],n=0,d=document.documentElement;\
function walk(e,depth,up){for(var c=e.firstElementChild;c&&n<4000;c=c.nextElementSibling){n++;\
if(MED.test(c.tagName)||c.hasAttribute(BOX))continue;var s=getComputedStyle(c);if(s.display==='none')continue;\
if(s.position==='fixed')fixed.push(c);var k=col(s.backgroundColor),f=false;\
if(k&&k[1]>=0.5&&depth<2&&(depth%2===0?1-k[0]:k[0])>0.6){var r=c.getBoundingClientRect();f=r.width>=24&&r.height>=16;}\
if(f){want.push([c,up]);walk(c,depth+1,c);}else walk(c,depth,up);}}\
if(on&&document.body)walk(document.body,0,null);\
want=want.filter(function(w){var bad=gone.indexOf(w[1])>=0||fixed.some(function(x){return x!==w[0]&&w[0].contains(x);});if(bad)gone.push(w[0]);return !bad;}).map(function(w){return w[0];});\
flipped.forEach(function(e){if(want.indexOf(e)<0)mark(e,FLIP,false);});want.forEach(function(e){mark(e,FLIP,true);});flipped=want;}\
function later(){if(!timer)timer=setTimeout(function(){check(false);},500);}\
function soon(){if(!timer)timer=setTimeout(function(){check(false);},120);}\
function onMeta(e){if(e.target&&e.target.tagName==='VIDEO')later();}\
var obs=new MutationObserver(later);obs.observe(document,{childList:true,subtree:true});\
function own(v){return String(v||'').split(/\\s+/).filter(function(c){return c&&c.indexOf('snorkle-')!==0;}).sort().join(' ');}\
var seen=null,aobs=new MutationObserver(function(l){for(var i=0;i<l.length;i++){var m=l[i];\
if(m.attributeName!=='class'||own(m.oldValue)!==own(m.target.getAttribute('class'))){soon();return;}}});\
function watch(){var b=document.body;if(b===seen)return;seen=b;aobs.disconnect();\
var o={attributes:true,attributeOldValue:true,attributeFilter:['class','style','data-theme','data-color-mode','data-color-scheme','data-mode','theme']};\
aobs.observe(document.documentElement,o);if(b)aobs.observe(b,o);}\
function onTr(e){var t=e.target;if((t===document.documentElement||t===document.body)&&/background|color/.test(e.propertyName||''))soon();}\
var mq=window.matchMedia?matchMedia('(prefers-color-scheme: dark)'):null;\
function onScheme(){clearTimeout(timer);timer=0;document.documentElement.classList.remove('snorkle-dark-checked');soon();}\
if(mq&&mq.addEventListener)mq.addEventListener('change',onScheme);\
document.addEventListener('loadedmetadata',onMeta,true);document.addEventListener('transitionend',onTr,true);window.addEventListener('resize',later);\
window.__snorkleDark={check:check,stop:function(){obs.disconnect();aobs.disconnect();clearTimeout(timer);\
document.removeEventListener('loadedmetadata',onMeta,true);document.removeEventListener('transitionend',onTr,true);window.removeEventListener('resize',later);\
if(mq&&mq.removeEventListener)mq.removeEventListener('change',onScheme);\
marked.forEach(function(e){e.removeAttribute(BOX);});marked=[];\
flipped.forEach(function(e){e.removeAttribute(FLIP);});flipped=[];}};\
check();window.addEventListener('load',check);window.addEventListener('pageshow',check);window.addEventListener('pagehide',function(){document.documentElement.classList.remove('snorkle-dark-checked');});setTimeout(check,1500);})();"
);

const DARK_STOP_JS: &str = "(function(){var d=document.documentElement;if(d){d.classList.remove('snorkle-dark');d.classList.remove('snorkle-dark-bg');d.classList.remove('snorkle-dark-checked');}if(window.__snorkleDark&&window.__snorkleDark.stop)window.__snorkleDark.stop();delete window.__snorkleDark;})();";

/// Night vision (2026-11-17; Settings → General → Appearance): the page
/// drawn in shades of red only, with no blue or green light, so the eyes
/// stay adapted to the dark (the rods that see at night are nearly blind
/// to deep red). Each pixel's luminance goes to the red channel, through
/// two layers over the viewport, the root's pseudo-elements, at the top
/// of the page's stacking order:
/// - `html::before`: `backdrop-filter: grayscale(1)`, everything under it
///   reduced to its luminance;
/// - `html::after`: pure red with `mix-blend-mode: multiply`, that grey
///   times (1, 0, 0). Whatever the first layer misses (a page element at
///   the same z-index, later in the document) is still multiplied, so no
///   green or blue is left under it.
///
/// Filter functions and a blend mode only: WebKit draws an SVG `url()`
/// filter off its accelerated path and does not accept one in
/// `backdrop-filter`.
///
/// A root `filter` would apply over these layers (it covers the root's
/// pseudo-elements) and turn the red grey (black and white) or cyan (dark
/// pages' inversion). So while night vision is on the root's filter is
/// cleared (`:has` twice outranks dark mode's
/// `:has(#__snorkle_grayscale)` rule), and dark pages' inversion moves
/// into the first layer: a backdrop filter over the whole viewport draws
/// the same picture as that filter on the root, and the flips and media
/// counter-filters below it come out as before. Dark mode's `opacity: 0`
/// while it checks a page is kept.
/// - A dark page with a transparent root: the red layer would paint the
///   transparent canvas red, so the root is given black
///   (`snorkle-dark-bg` without `snorkle-dark`: checked, not inverted; or
///   `snorkle-page-bare`, without dark pages: [`tone`]).
/// - Top-layer elements (modal dialogs, popovers, full screen) are drawn
///   over the root and its layers; each gets a red layer of its own (the
///   multiply only, so green and blue are gone but brightness is not
///   kept as luminance).
///
/// A page's own `html::before`/`::after` are replaced while it is on.
/// Not undone for Save for Later's thumbnail ([`plain_js`]): the page
/// stays red for the 1.5 s it shows plainly, and so does the thumbnail.
pub const NIGHT_CSS: &str = concat!(
    "html:has(#__snorkle_night):has(#__snorkle_night){filter:none!important}",
    "html::before,html::after{content:\"\"!important;display:block!important;position:fixed!important;",
    "inset:0!important;width:auto!important;height:auto!important;margin:0!important;padding:0!important;",
    "border:0!important;opacity:1!important;visibility:visible!important;transform:none!important;",
    "filter:none!important;clip-path:none!important;-webkit-mask:none!important;mask:none!important;",
    "animation:none!important;transition:none!important;pointer-events:none!important;",
    "z-index:2147483647!important}",
    "html::before{background:none!important;mix-blend-mode:normal!important;",
    "-webkit-backdrop-filter:grayscale(1)!important;backdrop-filter:grayscale(1)!important}",
    "html.snorkle-dark::before{-webkit-backdrop-filter:invert(1) hue-rotate(180deg) grayscale(1)!important;",
    "backdrop-filter:invert(1) hue-rotate(180deg) grayscale(1)!important}",
    "html::after{background:#f00!important;-webkit-backdrop-filter:none!important;",
    "backdrop-filter:none!important;mix-blend-mode:multiply!important}",
    "html.snorkle-page-bare,html.snorkle-dark-checked.snorkle-dark-bg:not(.snorkle-dark){background-color:#000!important}",
    ":is(:modal,:popover-open,:fullscreen):not(html)::after{content:\"\"!important;display:block!important;",
    "position:absolute!important;inset:0!important;background:#f00!important;",
    "mix-blend-mode:multiply!important;pointer-events:none!important;z-index:2147483647!important}"
);

/// Injected sources for the modes in `modes` (constant code).
pub fn injections(modes: ViewModes) -> Vec<Injection> {
    let mut out = Vec::new();
    if modes.desaturate {
        out.push(Injection {
            source: style_js("__snorkle_grayscale", GRAYSCALE_CSS, true, false),
            at: InjectAt::DocumentStart,
            all_frames: false,
        });
    }
    if modes.hide_media {
        // In every frame: embedded players and ads live in iframes.
        out.push(Injection {
            source: style_js("__snorkle_no_images", NO_MEDIA_CSS, true, true),
            at: InjectAt::DocumentStart,
            all_frames: true,
        });
    }
    if modes.dark {
        out.push(Injection {
            source: style_js("__snorkle_dark", DARK_CSS, true, false),
            at: InjectAt::DocumentStart,
            all_frames: false,
        });
        out.push(Injection { source: DARK_DETECT_JS.to_string(), at: InjectAt::DocumentEnd, all_frames: false });
    }
    if modes.wants_tone() {
        out.push(Injection { source: TONE_JS.to_string(), at: InjectAt::DocumentEnd, all_frames: false });
    }
    if modes.dim {
        out.push(Injection {
            source: style_js("__snorkle_dim", DIM_CSS, true, false),
            at: InjectAt::DocumentStart,
            all_frames: false,
        });
    }
    if modes.night {
        // Main frame only: frames are drawn inside it, under its layers.
        out.push(Injection {
            source: style_js("__snorkle_night", NIGHT_CSS, true, false),
            at: InjectAt::DocumentStart,
            all_frames: false,
        });
    }
    out
}

/// Brings an already-loaded page in line with `modes` (adds or removes the
/// styles). Constant code.
pub fn apply_js(modes: ViewModes) -> String {
    let dark = if modes.dark { DARK_DETECT_JS } else { DARK_STOP_JS };
    style_js("__snorkle_grayscale", GRAYSCALE_CSS, modes.desaturate, false)
        + &style_js("__snorkle_no_images", NO_MEDIA_CSS, modes.hide_media, true)
        + &style_js("__snorkle_dark", DARK_CSS, modes.dark, false)
        + &style_js("__snorkle_night", NIGHT_CSS, modes.night, false)
        + &style_js("__snorkle_dim", DIM_CSS, modes.dim, false)
        + dark
        + if modes.wants_tone() { TONE_JS } else { TONE_STOP_JS }
}

/// Save for Later's thumbnail (2026-11-09): takes black and white, hidden
/// media and dark pages off an already-loaded page, without changing what
/// is installed for its later loads (the tab's `apply_js` puts them back).
/// Night vision is left on: the page is on screen meanwhile. Constant code.
pub fn plain_js() -> String {
    style_js("__snorkle_grayscale", GRAYSCALE_CSS, false, false)
        + &style_js("__snorkle_no_images", NO_MEDIA_CSS, false, true)
        + &style_js("__snorkle_dark", DARK_CSS, false, false)
        + &style_js("__snorkle_dim", DIM_CSS, false, false)
        + DARK_STOP_JS
}

/// Hide media's video frames (2026-11-09; the same search as dark mode's
/// media box, [`DARK_DETECT_JS`]): open shadow roots up to four levels deep
/// get [`shadow_no_media_css`] adopted (web components such as NYT's
/// `<nyt-betamax>` and its video feed draw their media there, where the
/// page's style cannot reach). For each video, in the document or in one
/// of those roots, the nearest ancestor (skipping box-less
/// `display: contents` wrappers) in a styled tree
/// whose box matches the video's to within 4 px, else one that contains it
/// and is at most twice its area (a letterboxed player), else the video
/// itself, is marked [`VIDEO_BOX_ATTR`]. The pointer tracker cannot see
/// into shadow trees, so those frames and the images in those roots are
/// revealed by position;
/// [`NO_MEDIA_CSS`] grays that element. Shadow roots are watched for changes
/// and their videos' `play` events (which do not leave the shadow tree) are
/// heard, so a hidden video there is paused like one in the document.
/// Shadow roots are looked for again at most every 2 s. Refreshed when the
/// document changes (at most every 0.5 s),
/// when a video's size becomes known, on resize, at document end, on load
/// and 1.5 s later (these three also look for shadow roots, which walks
/// every element). Runs inside the tracker of [`style_js`] (`s` is its
/// state); constant code.
const VIDEO_BOX_JS: &str = "var VB='data-snorkle-video-box';s.vb=[];s.roots=[];s.sheet=null;try{s.sheet=new CSSStyleSheet();s.sheet.replaceSync(SCSS);}catch(e){s.sheet=null;}s.vt=0;s.last=0;s.hooked=new WeakSet();\
s.scan=function(){s.last=Date.now();var roots=[];var look=function(list,depth){for(var i=0;i<list.length&&i<30000;i++){var r=list[i].shadowRoot;\
if(r&&roots.indexOf(r)<0){roots.push(r);if(depth<4)look(r.querySelectorAll('*'),depth+1);}}};\
look(document.querySelectorAll('*'),1);s.roots=roots;\
roots.forEach(function(r){if(s.hooked.has(r))return;s.hooked.add(r);watch(r);\
r.addEventListener('play',s.onPlay,true);r.addEventListener('loadedmetadata',s.onMeta,true);});\
if(s.sheet)roots.forEach(function(r){try{if(r.adoptedStyleSheets.indexOf(s.sheet)<0)r.adoptedStyleSheets=r.adoptedStyleSheets.concat([s.sheet]);}catch(e){}});};\
s.media=function(){var out=[].slice.call(document.querySelectorAll('video'));\
s.roots.forEach(function(r){if(r.host&&r.host.isConnected)out=out.concat([].slice.call(r.querySelectorAll('video')));});return out;};\
s.styled=function(n){var t=n.getRootNode();return t===document||s.roots.indexOf(t)>=0;};\
s.frame=function(v){var r=v.getBoundingClientRect();if(r.width<2||r.height<2)return null;var e=v;\
for(var i=0;i<16;i++){var p=e.parentElement||(e.parentNode&&e.parentNode.host)||null;\
if(!p||p===document.body||p===document.documentElement)break;var q=p.getBoundingClientRect();\
if(q.width===0&&q.height===0){e=p;continue;}\
var same=Math.abs(q.left-r.left)<=4&&Math.abs(q.top-r.top)<=4&&Math.abs(q.right-r.right)<=4&&Math.abs(q.bottom-r.bottom)<=4;\
var near=q.left<=r.left+4&&q.top<=r.top+4&&q.right>=r.right-4&&q.bottom>=r.bottom-4&&q.width*q.height<=r.width*r.height*2;\
if(!same&&!near)break;if(s.styled(p))return p;if(!same)break;e=p;}\
return s.styled(v)?v:null;};\
s.boxes=function(full){s.vt=0;if(full===true||Date.now()-s.last>2000)s.scan();var want=[];s.simg=[];\
s.roots.forEach(function(r){if(r.host&&r.host.isConnected)r.querySelectorAll('img,canvas,svg image,input[type=image]').forEach(function(m){s.simg.push(m);});});\
s.media().forEach(function(v){var b=s.frame(v);if(b&&want.indexOf(b)<0)want.push(b);\
if(v.tagName==='VIDEO'&&v.getRootNode()!==document&&!v.paused&&!s.shown(v))v.pause();});\
s.vb.forEach(function(e){if(want.indexOf(e)<0)e.removeAttribute(VB);});\
want.forEach(function(e){if(!e.hasAttribute(VB))e.setAttribute(VB,'');});s.vb=want;};\
s.later=function(){if(!s.vt)s.vt=setTimeout(s.boxes,500);};\
s.full=function(){s.boxes(true);};\
s.onMeta=function(e){if(e.target&&e.target.tagName==='VIDEO')s.later();};\
document.addEventListener('loadedmetadata',s.onMeta,true);window.addEventListener('resize',s.later);\
document.addEventListener('DOMContentLoaded',s.full);window.addEventListener('load',s.full);s.vt2=setTimeout(s.full,1500);\
if(document.readyState!=='loading')s.full();";

/// Adds (or removes) a fixed style. While on, the style re-attaches itself
/// if the page removes it (single-page apps that rebuild `<head>`). With
/// `pause_media`, videos that start playing are paused unless the pointer is
/// over them (hidden media should not play), and `MEDIA_SELECTOR` is used
/// for nothing else.
fn style_js(id: &str, css: &str, on: bool, pause_media: bool) -> String {
    let key = json_str(&format!("{id}_state"));
    let id = json_str(id);
    let attr = json_str(REVEAL_ATTR);
    let ld = json_str(LOADING_ATTR);
    if !on {
        return format!(
            "(function(){{var s=window[{key}];if(!s)return;s.obs.disconnect();s.st.remove();\
             if(s.onPlay)document.removeEventListener('play',s.onPlay,true);\
             if(s.onMove){{document.removeEventListener('pointermove',s.onMove,true);\
             document.removeEventListener('scroll',s.onScroll,true);document.removeEventListener('mouseout',s.onOut,true);\
             document.removeEventListener('load',s.onLoad,true);document.removeEventListener('error',s.onLoad,true);\
             if(s.raf)cancelAnimationFrame(s.raf);s.rev.forEach(function(e){{e.removeAttribute({attr});e.removeAttribute({ld});}});}}\
             if(s.vb){{clearTimeout(s.vt);clearTimeout(s.vt2);document.removeEventListener('loadedmetadata',s.onMeta,true);\
             window.removeEventListener('resize',s.later);document.removeEventListener('DOMContentLoaded',s.full);\
             window.removeEventListener('load',s.full);s.vb.forEach(function(e){{e.removeAttribute('data-snorkle-video-box');}});\
             s.roots.forEach(function(r){{r.removeEventListener('play',s.onPlay,true);r.removeEventListener('loadedmetadata',s.onMeta,true);\
             if(s.sheet){{try{{r.adoptedStyleSheets=r.adoptedStyleSheets.filter(function(x){{return x!==s.sheet;}});}}catch(e){{}}}}}});}}\
             delete window[{key}];}})();"
        );
    }
    // Pointer tracker: marks every media element under the pointer (also
    // under overlays, which `:hover` misses), at most once per frame. Video
    // boxes are also checked by geometry, since players often put a layer
    // with `pointer-events:none` or their controls over the video. An image
    // under the pointer that has not loaded yet is marked loading (a lazy
    // one is asked to load now) until its load or error event.
    let pause = if pause_media {
        format!(
            "var sel={sel};s.rev=[];s.raf=0;s.x=null;\
             s.mark=function(){{s.raf=0;var on=[];if(s.x!==null){{\
             var els=document.elementsFromPoint?document.elementsFromPoint(s.x,s.y):[];\
             for(var i=0;i<els.length;i++){{var e=els[i];if(e.matches&&e.matches(sel))on.push(e);}}\
             document.querySelectorAll('video').forEach(function(v){{if(on.indexOf(v)>=0)return;var r=v.getBoundingClientRect();\
             if(s.x>=r.left&&s.x<=r.right&&s.y>=r.top&&s.y<=r.bottom)on.push(v);}});\
             (s.vb||[]).concat(s.simg||[]).forEach(function(b){{if(on.indexOf(b)>=0)return;var r=b.getBoundingClientRect();\
             if(s.x>=r.left&&s.x<=r.right&&s.y>=r.top&&s.y<=r.bottom)on.push(b);}});}}\
             s.rev.forEach(function(e){{if(on.indexOf(e)<0){{e.removeAttribute({attr});e.removeAttribute({ld});}}}});\
             on.forEach(function(e){{if(!e.hasAttribute({attr}))e.setAttribute({attr},'');s.load(e);}});s.rev=on;}};\
             s.load=function(e){{var p=e.tagName==='IMG'&&!e.complete;if(p&&e.loading==='lazy')e.loading='eager';\
             if(p!==e.hasAttribute({ld})){{if(p)e.setAttribute({ld},'');else e.removeAttribute({ld});}}}};\
             s.onLoad=function(e){{var t=e.target;if(t&&t.hasAttribute&&t.hasAttribute({ld}))s.load(t);}};\
             document.addEventListener('load',s.onLoad,true);document.addEventListener('error',s.onLoad,true);\
             s.queue=function(){{if(!s.raf)s.raf=requestAnimationFrame(s.mark);}};\
             s.onMove=function(e){{if(e.pointerType==='touch')return;s.x=e.clientX;s.y=e.clientY;s.queue();}};\
             s.onScroll=function(){{if(s.x!==null)s.queue();}};\
             s.onOut=function(e){{if(!e.relatedTarget){{s.x=null;s.queue();}}}};\
             document.addEventListener('pointermove',s.onMove,{{passive:true,capture:true}});\
             document.addEventListener('scroll',s.onScroll,{{passive:true,capture:true}});\
             document.addEventListener('mouseout',s.onOut,true);\
             s.shown=function(t){{if(t.matches(':hover')||t.hasAttribute({attr}))return true;\
             var b=s.frame?s.frame(t):null;return !!(b&&b!==t&&(b.matches(':hover')||b.hasAttribute({attr})||b.querySelector('['+{attr}+']')));}};\
             s.onPlay=function(e){{var t=e.target;if(t&&t.matches&&t.matches(sel)&&!s.shown(t)&&t.pause)t.pause();}};\
             document.addEventListener('play',s.onPlay,true);\
             document.querySelectorAll('video').forEach(function(v){{if(!v.paused&&!s.shown(v))v.pause();}});var SCSS={scss};{vbox}",
            sel = json_str(MEDIA_SELECTOR),
            scss = json_str(&shadow_no_media_css()),
            vbox = VIDEO_BOX_JS
        )
    } else {
        String::new()
    };
    // The root element may not exist yet at document start; the observer
    // watches the document, <html> and <head> (each once it exists) and
    // re-attaches the style whenever it is missing.
    format!(
        "(function(){{if(window[{key}])return;var s={{}};window[{key}]=s;\
         var st=document.createElement('style');st.id={id};st.textContent={css};s.st=st;\
         var seen=[];var watch=function(n){{if(n&&seen.indexOf(n)<0){{seen.push(n);s.obs.observe(n,{{childList:true,subtree:true}});}}}};\
         var put=function(){{if(s.queue)s.queue();if(s.later)s.later();watch(document.documentElement);watch(document.head);\
         var r=document.head||document.documentElement;if(r&&!st.isConnected)r.appendChild(st);}};\
         s.obs=new MutationObserver(put);watch(document);put();{pause}}})();",
        css = json_str(css)
    )
}

#[cfg(test)]
mod tests;
