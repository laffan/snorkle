//! Whether a page is shown light or dark (2026-12-31): sites show their own
//! dark theme whenever the system is dark, so the modes that draw something
//! of their own on a page have to know which it is. Dark pages decide
//! whether to invert it (`DARK_DETECT_JS`); hide media chooses its boxes'
//! gray, and night vision the canvas of a page that has no background
//! ([`TONE_JS`], while dark pages is off). Constant code, the client world,
//! main frame only; it reads computed colours and sets classes on the root.

/// The reading itself, shared by both scripts: `tone(root element)` is
/// `{ l, root, bare }`: the luminance of what is shown (0 to 1), of the
/// root's own background (null when transparent), and whether neither the
/// root nor the body has a background. What covers most of nine points of
/// the view decides (many sites colour a wrapper), then the body, then the
/// root; with none of them, the canvas, which is dark only when the page
/// opts into a dark color scheme (CSS `color-scheme`, or
/// `<meta name="color-scheme">`) and the system is dark.
macro_rules! tone_fns {
    () => {
        "function col(c){var m=/rgba?\\(([\\d.]+)[, ]+([\\d.]+)[, ]+([\\d.]+)(?:[,/ ]+([\\d.]+%?))?/.exec(c||'');if(!m)return null;\
var a=m[4]===undefined?1:(m[4].slice(-1)==='%'?parseFloat(m[4])/100:parseFloat(m[4]));return [(0.2126*m[1]+0.7152*m[2]+0.0722*m[3])/255,a];}\
function lum(c){var k=col(c);return k&&k[1]>=0.1?k[0]:null;}\
function tone(d){var root=lum(getComputedStyle(d).backgroundColor),l=root,bare;\
if(document.body){var body=lum(getComputedStyle(document.body).backgroundColor);if(body!==null)l=body;}bare=l===null;\
var light=0,dark=0;[0.25,0.5,0.75].forEach(function(x){[0.25,0.5,0.75].forEach(function(y){var e=document.elementFromPoint(innerWidth*x,innerHeight*y);\
for(var i=0;e&&i<16;i++,e=e.parentElement){if(/^(IMG|VIDEO|CANVAS|SVG|IFRAME)$/.test(e.tagName))continue;var v=lum(getComputedStyle(e).backgroundColor);if(v!==null){if(v>0.5)light++;else dark++;break;}}});});\
if(light+dark>=3)l=light>=dark?1:0;\
if(l===null){var cs=String(getComputedStyle(d).colorScheme||''),mt=document.querySelector(\"meta[name='color-scheme' i]\");if(mt)cs+=' '+mt.content;\
l=(/dark/.test(cs)&&matchMedia('(prefers-color-scheme: dark)').matches)?0:1;}return {l:l,root:root,bare:bare};}"
    };
}
pub(super) use tone_fns;

/// Marks the root of a page shown dark `snorkle-page-dark` (hide media's
/// boxes are then a dark gray, `NO_MEDIA_CSS`) and, when it has no
/// background of its own either, `snorkle-page-bare` (night vision gives it
/// a black one, `NIGHT_CSS`: its red layer would paint a transparent canvas
/// red under light text). At document end, on load, 1.5 s later, when the
/// system turns light or dark, and when the root's or the body's `class`,
/// `style` or theme attributes change.
pub const TONE_JS: &str = concat!(
    "(function(){if(window.__snorkleTone){window.__snorkleTone.check();return;}",
    tone_fns!(),
    "var A='snorkle-page-dark',B='snorkle-page-bare',t=0,u=0,seen=null,obs=new MutationObserver(soon);\
function check(){var d=document.documentElement;if(!d)return;d.classList.remove(B);var k=tone(d),on=k.l<0.4;\
d.classList.toggle(A,on);d.classList.toggle(B,on&&k.bare);watch();obs.takeRecords();}\
function watch(){var b=document.body;if(seen===b&&b)return;seen=b;obs.disconnect();\
var o={attributes:true,attributeFilter:['class','style','data-theme','data-color-mode','data-color-scheme','data-mode','theme']};\
obs.observe(document.documentElement,o);if(b)obs.observe(b,o);}\
function soon(){clearTimeout(t);clearTimeout(u);t=setTimeout(check,120);u=setTimeout(check,700);}\
var mq=matchMedia('(prefers-color-scheme: dark)');mq.addEventListener('change',soon);\
window.addEventListener('load',check);window.addEventListener('pageshow',check);\
window.__snorkleTone={check:check,stop:function(){obs.disconnect();clearTimeout(t);clearTimeout(u);mq.removeEventListener('change',soon);\
window.removeEventListener('load',check);window.removeEventListener('pageshow',check);}};check();u=setTimeout(check,1500);})();"
);

/// Takes [`TONE_JS`] off a loaded page.
pub const TONE_STOP_JS: &str = "(function(){var d=document.documentElement;if(window.__snorkleTone){window.__snorkleTone.stop();delete window.__snorkleTone;}if(d)d.classList.remove('snorkle-page-dark','snorkle-page-bare');})();";

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::*;

    const OFF: ViewModes = ViewModes { desaturate: false, hide_media: false, dark: false, night: false, dim: false };

    #[test]
    fn hide_media_and_night_vision_know_a_dark_page() {
        for m in [ViewModes { hide_media: true, ..OFF }, ViewModes { night: true, ..OFF }] {
            assert!(injections(m)
                .iter()
                .any(|i| i.source == TONE_JS && i.at == InjectAt::DocumentEnd && !i.all_frames));
            assert!(apply_js(m).ends_with(TONE_JS));
        }
        // Dark pages decide for themselves; nothing else needs it.
        for m in
            [OFF, ViewModes { hide_media: true, night: true, dark: true, ..OFF }, ViewModes { desaturate: true, ..OFF }]
        {
            assert!(!injections(m).iter().any(|i| i.source == TONE_JS));
            assert!(apply_js(m).ends_with(TONE_STOP_JS));
        }
        assert!(NO_MEDIA_CSS.contains("html.snorkle-page-dark{--snorkle-box:.45;--snorkle-box-bg:#393939}"));
        assert!(NIGHT_CSS.contains("html.snorkle-page-bare,html.snorkle-dark-checked.snorkle-dark-bg"));
    }

    #[test]
    fn the_page_is_only_read() {
        assert!(!TONE_JS.contains("messageHandlers") && !TONE_JS.contains("innerHTML"));
        // Its own classes do not set it off again.
        assert!(TONE_JS.contains("obs.takeRecords()"));
    }
}
