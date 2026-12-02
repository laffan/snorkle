//! SECURITY-REVIEW: the text-selection menu (owner request 2026-11-01;
//! since 2026-12-02 "Copy", "Send to Notebook" and "Research", until then
//! "Google This", "Ask AI" and "Define") above the text the user selected.
//! A right-click on text selects its sentence and draws handles at the
//! selection's ends to resize it (2026-12-02; [`watch_js`]).
//!
//! A constant watcher runs in WebKit's isolated client world (main frame)
//! and posts where the selection is to a handler registered in that world
//! only (channel C19), so page scripts cannot call it. It reports geometry
//! only; the selected text is read (C20) when the user picks an action.
//!
//! Security assumptions:
//! - Reports are page-influenced (the page decides what is selectable and
//!   where it is): [`parse_report`] accepts only `null` or four bounded
//!   finite numbers and a positive viewport width.
//! - The text read back is cleaned and capped ([`clean_text`]) and only
//!   used as a notebook quote or the topic of a research session (sent to
//!   the user's AI service as data, `ai::research_request`). Copy is
//!   WebKit's own (`copy:` on the web view): the app never reads what is
//!   copied.
//! - The handles are elements in the page (shared with page scripts, which
//!   can move or remove them); they take only real input and change only
//!   the page's own selection.

use serde_json::Value;

use crate::ai::clean_multiline;

/// Name of the selection message handler (client world only).
pub const HANDLER_NAME: &str = "snorkleSelection";
/// Largest report accepted, in bytes.
pub const MAX_REPORT: usize = 256;
/// Characters of selected text used.
pub const MAX_TEXT_CHARS: usize = 2000;

/// Where the selection is, in CSS pixels relative to the visual viewport,
/// and that viewport's width in CSS pixels (the chrome scales by the
/// pane's width in points over `vw`).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct SelectionRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub vw: f64,
}

/// Reports that the page has, or no longer has, a text field or editable
/// region with keyboard focus (2026-11-15; [`parse_edit_report`]).
pub const EDIT_ON: &str = "{\"edit\":1}";
pub const EDIT_OFF: &str = "{\"edit\":0}";

/// Watches the selection: on change (debounced) posts `{"r":[x,y,w,h],
/// "vw":w}` or `null`; on scroll posts `null` at once and the new place
/// when scrolling stops. Constant code, main frame, document end.
///
/// It also posts [`EDIT_ON`] / [`EDIT_OFF`] when the page gains or loses a
/// focused text field (an `input` that takes text, a `textarea`, an
/// editable element or `designMode`; a focused frame counts, since its
/// insides cannot be seen) while the page itself has keyboard focus, so
/// the arrow-key shortcuts leave ⌘← and the others to the text.
///
/// Right-click (owner request 2026-12-02): a real `contextmenu` on plain
/// text (not a link, image, media, control or editable region) selects
/// the sentence under the pointer instead of the word WebKit picked, and
/// takes the place of WebKit's own menu (the chrome's selection menu
/// follows the selection as for any other). A right-click inside a
/// selection that was there before keeps it. Either way two handles are
/// drawn at the selection's ends (elements in the page's top layer, so the
/// view modes' root filters leave them blue); dragging one moves that end
/// (`caretRangeFromPoint`), the menu hiding meanwhile. A press anywhere
/// else, or the selection going, takes them away. Every handler takes only
/// real input (`isTrusted`); nothing new is posted.
pub fn watch_js() -> String {
    WATCH_JS.replace("__HANDLER__", HANDLER_NAME).replace("__EDIT_ON__", EDIT_ON).replace("__EDIT_OFF__", EDIT_OFF)
}

const WATCH_JS: &str = r#"(function(){var w=window.webkit,h=w&&w.messageHandlers&&w.messageHandlers.__HANDLER__;
if(!h||window.__snorkleSel)return;window.__snorkleSel=1;var t=0,last='',hs=null,drag=null,raf=0,pre=false,preAt=0,Z='2147483647',C='#0a84ff';
var ed=0;function act(){var e=document.activeElement;for(var i=0;e&&e.shadowRoot&&e.shadowRoot.activeElement&&i<8;i++)e=e.shadowRoot.activeElement;return e;}
function editable(e){if(!e)return false;if(e.isContentEditable||document.designMode==='on')return true;var n=e.tagName;
if(n==='TEXTAREA'||n==='IFRAME'||n==='FRAME')return true;
return n==='INPUT'&&!/^(button|submit|reset|checkbox|radio|range|color|file|image|hidden)$/i.test(e.type||'text');}
function edit(){var v=document.hasFocus()&&editable(act())?1:0;if(v!==ed){ed=v;h.postMessage(v?'__EDIT_ON__':'__EDIT_OFF__');}}
function editSoon(){setTimeout(edit,0);}
document.addEventListener('focusin',edit,true);document.addEventListener('focusout',editSoon,true);
window.addEventListener('focus',edit);window.addEventListener('blur',editSoon);
window.addEventListener('pagehide',function(){clear();if(ed){ed=0;h.postMessage('__EDIT_OFF__');}});edit();
function send(){t=0;if(drag)return;var s=window.getSelection(),out=null;
if(s&&s.rangeCount&&!s.isCollapsed&&String(s).trim()){var r=s.getRangeAt(0).getBoundingClientRect(),v=window.visualViewport;
if(r.width||r.height){var ox=v?v.offsetLeft:0,oy=v?v.offsetTop:0;
out={r:[Math.round(r.left-ox),Math.round(r.top-oy),Math.round(r.width),Math.round(r.height)],vw:Math.round(v?v.width:innerWidth)};}}
var j=JSON.stringify(out);if(j!==last){last=j;h.postMessage(j);}}
function q(){clearTimeout(t);t=setTimeout(send,250);}
function hideMenu(){clearTimeout(t);if(last!=='null'){last='null';h.postMessage('null');}}
document.addEventListener('selectionchange',function(){q();if(hs&&!drag)placeSoon();});
window.addEventListener('scroll',function(){if(last&&last!=='null'){last='null';h.postMessage('null');}q();if(hs)placeSoon();},{passive:true,capture:true});
window.addEventListener('resize',function(){q();if(hs)placeSoon();});
function ok(e){return !!(e&&e.isTrusted);}
function sel(){var s=window.getSelection();return s&&s.rangeCount&&!s.isCollapsed&&String(s).trim()?s:null;}
function rects(r){var l=r.getClientRects(),o=[];for(var i=0;i<l.length;i++)if(l[i].width>0||l[i].height>0)o.push(l[i]);return o;}
function inSel(x,y){var s=sel();if(!s)return false;var l=rects(s.getRangeAt(0));for(var i=0;i<l.length;i++){var r=l[i];if(x>=r.left-2&&x<=r.right+2&&y>=r.top-2&&y<=r.bottom+2)return true;}return false;}
function skip(tg,x,y){if(document.designMode==='on')return true;var e=tg&&tg.nodeType===1?tg:tg&&tg.parentElement;
if(!e||e.isContentEditable||(e.closest&&e.closest('a[href],img,picture,video,canvas,svg,iframe,input,textarea,select,button,[contenteditable]')))return true;
var l=document.elementsFromPoint?document.elementsFromPoint(x,y):[];for(var i=0;i<l.length&&i<12;i++)if(l[i].tagName==='IMG')return true;return false;}
function blockOf(n){var e=n.nodeType===1?n:n.parentElement;while(e&&e!==document.body&&e!==document.documentElement){var d=getComputedStyle(e).display;if(d!=='inline'&&d!=='contents'&&d.indexOf('inline-')!==0)return e;e=e.parentElement;}return document.body||document.documentElement;}
function sentenceAt(x,y){var c=document.caretRangeFromPoint?document.caretRangeFromPoint(x,y):null;if(!c||!c.startContainer||c.startContainer.nodeType!==3)return null;
var node=c.startContainer,off=c.startOffset,hit=document.elementFromPoint(x,y);if(!hit||!hit.contains(node))return null;
var tw=document.createTreeWalker(blockOf(node),NodeFilter.SHOW_TEXT,{acceptNode:function(n){var p=n.parentElement;return p&&/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE)$/.test(p.tagName)?NodeFilter.FILTER_REJECT:NodeFilter.FILTER_ACCEPT;}}),nodes=[],pos=0,here=-1,n;
while((n=tw.nextNode())&&nodes.length<5000&&pos<40000){if(n===node)here=pos+off;nodes.push([n,pos]);pos+=n.nodeValue.length;}
if(here<0)return null;var text=nodes.map(function(z){return z[0].nodeValue;}).join(''),s=0,e=text.length;
if(window.Intl&&Intl.Segmenter){var g=new Intl.Segmenter(undefined,{granularity:'sentence'}).segment(text).containing(Math.min(here,text.length-1));if(g){s=g.index;e=g.index+g.segment.length;}}
else{var re=/[.!?。！？]+["'”’)\]]*\s+/g,m;while((m=re.exec(text))){if(m.index+m[0].length<=here)s=m.index+m[0].length;else{e=m.index+m[0].length;break;}}}
while(e>s&&/\s/.test(text[e-1]))e--;while(s<e&&/\s/.test(text[s]))s++;if(e<=s)return null;
function loc(p,end){for(var i=0;i<nodes.length;i++){var z=nodes[i],len=z[0].nodeValue.length;if(p<z[1]+len||(end&&p===z[1]+len))return [z[0],p-z[1]];}var k=nodes[nodes.length-1];return [k[0],k[0].nodeValue.length];}
var a=loc(s,false),b=loc(e,true);return [a[0],a[1],b[0],b[1]];}
function put(e,k,v){e.style.setProperty(k,v,'important');}
var BOX={position:'fixed',inset:'auto',margin:'0',padding:'0',border:'0',background:'transparent',overflow:'visible',opacity:'1',filter:'none',transform:'none','box-sizing':'border-box','z-index':Z,width:'22px',height:'0',display:'none',cursor:'text','pointer-events':'auto','touch-action':'none','-webkit-user-select':'none','user-select':'none','-webkit-touch-callout':'none'};
function part(c,st){var e=document.createElement('div');st.position='absolute';st.margin='0';st.padding='0';st.border='0';st.background=C;for(var k in st)put(e,k,st[k]);c.appendChild(e);}
function handle(top){var c=document.createElement('div');for(var k in BOX)put(c,k,BOX[k]);c.setAttribute('aria-hidden','true');
part(c,{left:'10px',width:'2px',top:top?'10px':'0',bottom:top?'0':'10px'});
part(c,{left:'5px',width:'12px',height:'12px','border-radius':'6px',top:top?'0':'auto',bottom:top?'auto':'0'});
c.addEventListener('pointerdown',function(e){grab(e,top);},true);document.documentElement.appendChild(c);
if(c.showPopover){try{c.setAttribute('popover','manual');c.showPopover();}catch(x){}}return c;}
function at(e,x,y,ht){put(e,'left',Math.round(x-11)+'px');put(e,'top',Math.round(y)+'px');put(e,'height',Math.round(ht)+'px');put(e,'display','block');}
function place(){raf=0;if(!hs)return;var s=sel();if(!s){if(!drag)clear();return;}var l=rects(s.getRangeAt(0));
if(!l.length){put(hs[0],'display','none');put(hs[1],'display','none');return;}var a=l[0],b=l[l.length-1];at(hs[0],a.left,a.top-12,a.height+12);at(hs[1],b.right,b.top,b.height+12);}
function placeSoon(){if(!raf)raf=requestAnimationFrame(place);}
function show(){if(!hs)hs=[handle(true),handle(false)];place();}
function clear(){if(raf){cancelAnimationFrame(raf);raf=0;}if(hs){hs[0].remove();hs[1].remove();hs=null;}drag=null;}
function mine(tg){return !!hs&&(hs[0].contains(tg)||hs[1].contains(tg));}
function probe(x,y){hs.forEach(function(e){put(e,'pointer-events','none');});try{return document.caretRangeFromPoint?document.caretRangeFromPoint(x,y):null;}finally{hs.forEach(function(e){put(e,'pointer-events','auto');});}}
function grab(e,top){if(!ok(e)||!hs||(e.pointerType==='mouse'&&e.button!==0))return;e.preventDefault();e.stopPropagation();var s=sel();if(!s)return;
var r=s.getRangeAt(0),l=rects(r),line=top?l[0]:l[l.length-1];if(!line)return;
drag={id:e.pointerId,anchor:top?[r.endContainer,r.endOffset]:[r.startContainer,r.startOffset],dx:(top?line.left:line.right)-e.clientX,dy:line.top+line.height/2-e.clientY};
try{e.currentTarget.setPointerCapture(e.pointerId);}catch(x){}hideMenu();}
document.addEventListener('pointermove',function(e){if(!drag||!ok(e)||e.pointerId!==drag.id)return;e.preventDefault();e.stopPropagation();
var c=probe(e.clientX+drag.dx,e.clientY+drag.dy),a=drag.anchor;if(!c||(c.startContainer===a[0]&&c.startOffset===a[1]))return;
try{window.getSelection().setBaseAndExtent(a[0],a[1],c.startContainer,c.startOffset);}catch(x){}place();},true);
function up(e){if(!drag||!ok(e)||e.pointerId!==drag.id)return;e.preventDefault();e.stopPropagation();drag=null;place();q();}
document.addEventListener('pointerup',up,true);document.addEventListener('pointercancel',up,true);
function press(e){if(!ok(e)||mine(e.target))return;if(e.button===2||(e.button===0&&e.ctrlKey)){if(Date.now()-preAt>500){pre=inSel(e.clientX,e.clientY);preAt=Date.now();}return;}if(e.type==='pointerdown')clear();}
document.addEventListener('pointerdown',press,true);document.addEventListener('mousedown',press,true);
['click','mousedown','mouseup','dblclick'].forEach(function(k){document.addEventListener(k,function(e){if(ok(e)&&mine(e.target)){e.preventDefault();e.stopPropagation();}},true);});
document.addEventListener('contextmenu',function(e){if(!ok(e)||e.defaultPrevented||mine(e.target))return;var x=e.clientX,y=e.clientY,recent=Date.now()-preAt<2000;
var keep=recent?pre:/\s/.test(String(window.getSelection()).trim());preAt=0;
if(keep&&inSel(x,y)){e.preventDefault();show();return;}
if(skip(e.target,x,y))return;var r=sentenceAt(x,y);if(!r)return;e.preventDefault();
try{window.getSelection().setBaseAndExtent(r[0],r[1],r[2],r[3]);}catch(z){return;}show();q();},true);})();"#;

/// Reads the selected text (main frame). Constant code; the result is a
/// string, at most [`MAX_TEXT_CHARS`] characters.
pub const TEXT_JS: &str =
    "(function(){var s=window.getSelection?String(window.getSelection()):'';return s.slice(0,2000);})()";

/// Parses a watcher report: `Some(None)` when nothing is selected,
/// `Some(Some(rect))` for a selection, `None` for anything malformed.
pub fn parse_report(body: &str) -> Option<Option<SelectionRect>> {
    if body.len() > MAX_REPORT {
        return None;
    }
    let v: Value = serde_json::from_str(body).ok()?;
    if v.is_null() {
        return Some(None);
    }
    let r = v.get("r")?.as_array()?;
    if r.len() != 4 {
        return None;
    }
    let n: Vec<f64> = r.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>()?;
    let vw = v.get("vw")?.as_f64()?;
    let bounded = |x: f64| x.is_finite() && x.abs() <= 100_000.0;
    if !n.iter().all(|x| bounded(*x)) || n[2] < 0.0 || n[3] < 0.0 || !bounded(vw) || vw < 1.0 {
        return None;
    }
    Some(Some(SelectionRect { x: n[0], y: n[1], w: n[2], h: n[3], vw }))
}

/// An editing report from [`watch_js`]: `Some(true)` / `Some(false)`, or
/// `None` if the body is not one (exact match only).
pub fn parse_edit_report(body: &str) -> Option<bool> {
    match body {
        EDIT_ON => Some(true),
        EDIT_OFF => Some(false),
        _ => None,
    }
}

/// The selected text as read back: cleaned, capped; `None` if empty.
pub fn clean_text(raw: &str) -> Option<String> {
    let t = clean_multiline(raw, MAX_TEXT_CHARS);
    (!t.is_empty()).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_are_strict() {
        assert_eq!(parse_report("null"), Some(None));
        assert_eq!(
            parse_report(r#"{"r":[10,20,300,18],"vw":1024}"#),
            Some(Some(SelectionRect { x: 10.0, y: 20.0, w: 300.0, h: 18.0, vw: 1024.0 }))
        );
        for bad in [
            r#"{"r":[1,2,3],"vw":9}"#,
            r#"{"r":[1,2,-3,4],"vw":9}"#,
            r#"{"r":[1,2,3,4],"vw":0}"#,
            r#"{"r":[1e9,2,3,4],"vw":9}"#,
            r#"{"r":["1",2,3,4],"vw":9}"#,
            r#"[1,2]"#,
            "nope",
        ] {
            assert!(parse_report(bad).is_none(), "{bad}");
        }
        assert!(parse_report(&format!("{{\"r\":[1,2,3,4],\"vw\":9,\"x\":\"{}\"}}", "a".repeat(400))).is_none());
        assert_eq!(clean_text("  hello \u{202e}\n\n\nworld ").as_deref(), Some("hello\n\nworld"));
        assert!(clean_text(" \n ").is_none());
        assert!(watch_js().contains(&format!("messageHandlers.{HANDLER_NAME}")));
        assert_eq!(parse_edit_report(r#"{"edit":1}"#), Some(true));
        assert_eq!(parse_edit_report(r#"{"edit":0}"#), Some(false));
        for bad in [r#"{"edit":2}"#, r#"{"edit":true}"#, r#" {"edit":1}"#, "null"] {
            assert_eq!(parse_edit_report(bad), None, "{bad}");
        }
        assert!(watch_js().contains(EDIT_ON) && watch_js().contains(EDIT_OFF));
    }

    #[test]
    fn right_click_selects_a_sentence_with_handles() {
        let js = watch_js();
        assert!(!js.contains("__HANDLER__") && !js.contains("__EDIT_"), "placeholders filled");
        // Only real input; WebKit's menu is replaced only when a sentence
        // was selected (links, media, fields and images keep theirs).
        assert!(js.contains("function ok(e){return !!(e&&e.isTrusted);}"));
        assert!(js.contains("addEventListener('contextmenu'"));
        assert!(js.contains("a[href],img,picture,video,canvas,svg,iframe,input,textarea,select,button,[contenteditable]"));
        assert!(js.contains("granularity:'sentence'") && js.contains("setBaseAndExtent"));
        // The handles live in the top layer and post nothing of their own.
        assert!(js.contains("showPopover") && js.contains("setPointerCapture"));
        assert_eq!(js.matches("h.postMessage(").count(), 5, "no new kind of report");
    }
}
