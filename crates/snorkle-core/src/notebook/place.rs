//! Where a clip belongs (owner request 2027-01-01): the address of the post,
//! comment or story it shows, rather than of the feed it was seen in, and
//! finding it again in a page by its words.
//!
//! Both are constant code in the watcher's client world ([`PLACE_JS`], added
//! by [`super::watch_js`]), called for a clip's region
//! ([`super::region_text_js`]) and on going back to one ([`find_js`]).
//!
//! What the page says is only a suggestion: an address is taken when it is
//! http(s), on the same site as the page ([`clip_place`]), and it is opened
//! only when the clip is pressed, through the navigation policy.

use url::Url;

use super::region::{clip_box, Region};
use super::web_url;

/// The most of a clip's words looked for, and the length of each piece.
const MAX_PIECES: usize = 12;
const PIECE_CHARS: usize = 60;
const MIN_PIECE_CHARS: usize = 8;

/// `nb.place(root, x, y, x1, y1)`: the page's address as it is now, the
/// clip's own address (`u`, may be empty) and whether pictures are laid out
/// in the region (`m`). `nb.find(first, pieces, at)`: scrolls to the words
/// and outlines them; `y` found, `n` not there yet, `s` the page was
/// scrolled, pressed or typed in since the first call.
///
/// The clip's own address, from the element clipped (or the elements under
/// nine points of a drawn box, three in four agreeing) outwards: at the first element
/// around it that holds links of the kind sites give their items — around a
/// time or whose words are one ("3h", "Dec 30"), `rel=bookmark`, `u-url`, a
/// "permalink" in the class, title or attributes, a LinkedIn post's id — the
/// only address among them, or the first when that element is the item
/// itself (an `article` …); none when there are several. Failing those, the
/// one linked heading of the item around it (a story's card). Nothing past
/// the page's `main`, nor where the heading is the page's own.
pub(super) const PLACE_JS: &str = r#"(function(){var nb=window.__snorkleNb;if(!nb||nb.place)return;
var MON='(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\\.?',TIME='(?:,?\\s*(?:at|·)?\\s*\\d{1,2}:\\d\\d(?:\\s*[ap]\\.?m\\.?)?)?',
DATE=new RegExp('^(?:just now|yesterday|today|(?:an?|\\d+)\\s*(?:s|secs?|seconds?|m|mins?|minutes?|h|hrs?|hours?|d|days?|w|wks?|weeks?|mo|months?|y|yrs?|years?)\\.?(?:\\s+ago)?|(?:'+MON+'\\s+\\d{1,2}(?:st|nd|rd|th)?|\\d{1,2}(?:st|nd|rd|th)?\\s+'+MON+')(?:,?\\s+\\d{4})?'+TIME+'|\\d{1,4}[\\/.-]\\d{1,2}[\\/.-]\\d{1,4}'+TIME+')$','i'),
ITEM='article,[role="article"],[role="listitem"]',HEAD='h1,h2,h3,h4,h5,h6,[role="heading"]';
function page(u){return String(u).replace(/#(?![\/!]).*$/,'');}
function full(u){try{u=new URL(u,document.baseURI);}catch(x){return '';}
return /^https?:$/.test(u.protocol)&&u.href.length<=2048&&(u.pathname!=='/'||u.search||u.hash)&&!/^\/\d{4}(\/\d{1,2}){0,2}\/?$/.test(u.pathname)?u.href:'';}
function up(e){if(e.parentElement)return e.parentElement;var r=e.getRootNode&&e.getRootNode();return r&&r.host||null;}
function edge(e){return e===document.body||e===document.documentElement||e.matches('main,[role="main"],[role="feed"]');}
function words(e){var t=e.textContent||'';return t.length<200?t.replace(/\s+/g,' ').trim():'';}
function around(a){var e=a;for(var i=0;i<12&&e.parentElement&&/^inline|contents/.test(getComputedStyle(e).display);i++)e=e.parentElement;return e;}
function strongs(){var out=[],add=function(e,u){u=full(u);if(u)out.push([e,u]);},all=function(s,f){var l=document.querySelectorAll(s);for(var i=0;i<l.length&&i<6000;i++)f(l[i]);};
all('time,relative-time,time-ago,faceplate-timeago',function(t){var a=t.closest('a[href]')||t.querySelector('a[href]');if(a)add(a,a.href);});
all('a[rel~="bookmark"][href],a.u-url[href],a[class*="permalink" i][href],a.js-share-link[href],a[title*="permalink" i][href],a[aria-label*="permalink" i][href],a[title*="permanent link" i][href]',function(a){if(!a.closest('.h-card,.p-author,.mention'))add(a,a.href);});
all('[permalink],[data-permalink]',function(e){add(e,e.getAttribute('permalink')||e.getAttribute('data-permalink'));});
if(/(^|\.)linkedin\.com$/.test(location.hostname))all('[data-urn],[data-id]',function(e){var m=/^urn:li:(?:activity|share|ugcPost):\d+$/.exec(e.getAttribute('data-urn')||e.getAttribute('data-id'));if(m)add(e,'https://www.linkedin.com/feed/update/'+m[0]+'/');});
all('a[href]',function(a){var w=words(a);if(w.length<40&&DATE.test(w)&&(around(a).textContent||'').length<160)add(a,a.href);});
return out;}
function ownHead(e){var h=e.querySelector('h1');return !!h&&!h.querySelector('a[href]')&&!h.closest('a[href]');}
function strong(from,all){for(var e=from,i=0;e&&i<60&&!edge(e);i++,e=up(e)){
for(var k=0;k<all.length;k++)if(all[k][0]===e&&!e.matches('a'))return all[k][1];
var us=[];for(k=0;k<all.length;k++)if(e.contains(all[k][0])&&us.indexOf(all[k][1])<0)us.push(all[k][1]);
if(us.length)return ownHead(e)?null:us.length===1||e.matches(ITEM)?us[0]:null;
if(e.matches(ITEM))return null;}return null;}
function headLink(h){var a=h.closest('a[href]');if(!a){a=h.querySelector('a[href]');if(a&&words(a).length*2<words(h).length&&!/^#/.test(a.getAttribute('href')))a=null;}return a?full(a.href):'';}
function item(e){if(e.matches(ITEM+',li,a[href]'))return true;var p=e.parentElement,n=0;if(!p)return false;
for(var i=0;i<p.children.length&&n<3;i++){var c=p.children[i];if(c.tagName===e.tagName&&(c.classList[0]||'')===(e.classList[0]||''))n++;}return n>=3;}
function weak(from){for(var e=from,i=0;e&&i<60&&!edge(e);i++,e=up(e)){if(e.matches('nav,footer'))return null;
var hs=e.querySelectorAll(HEAD),us=[],own=e.matches(HEAD)?[e]:[],u;for(var k=0;k<hs.length&&k<40;k++)own.push(hs[k]);
for(k=0;k<own.length;k++){u=headLink(own[k]);if(!u){if(own[k].tagName==='H1')return null;continue;}if(us.indexOf(u)<0)us.push(u);}
if(us.length>1)return null;if(us.length&&item(e))return us[0];}return null;}
function media(root,x,y,x1,y1){var l=(root||document.body||document.documentElement).querySelectorAll('*'),n=root?[root]:[];for(var i=0;i<l.length&&i<30000;i++)n.push(l[i]);
return n.some(function(e){var r=e.getBoundingClientRect();if(Math.min(r.right,x1)-Math.max(r.left,x)<=64||Math.min(r.bottom,y1)-Math.max(r.top,y)<=64)return false;
var c=getComputedStyle(e);if(c.visibility==='hidden'||c.opacity==='0')return false;
return /^(img|picture|video|canvas|svg|iframe|embed|object|model)$/i.test(e.tagName)||e!==document.body&&/url\(/.test(c.backgroundImage)&&(c.backgroundRepeat==='no-repeat'||/cover|contain/.test(c.backgroundSize));});}
nb.place=function(root,x,y,x1,y1){var here=location.href,u='',all,tally={},best='',n=0;try{all=strongs();
if(root)u=strong(root,all)||weak(root)||'';
else{for(var i=1;i<4;i++)for(var j=1;j<4;j++){var e=document.elementFromPoint(x+(x1-x)*i/4,y+(y1-y)*j/4),v=e&&(strong(e,all)||weak(e));if(!v)continue;n++;tally[v]=(tally[v]||0)+1;if(!best||tally[v]>tally[best])best=v;}
if(best&&tally[best]*4>=n*3)u=best;}}catch(x0){}
if(page(u)===page(here)&&(page(u)===u||u===here))u='';var m=true;try{m=media(root,x,y,x1,y1);}catch(x2){}
return {p:here.slice(0,4096),u:u,m:m?1:0};};
var run=null;['wheel','touchmove','keydown','pointerdown'].forEach(function(t){window.addEventListener(t,function(e){if(e.isTrusted&&run)run.stop=true;},{capture:true,passive:true});});
function squash(s){return s.toLowerCase().replace(/[\s\u00ad\u200b-\u200f\u202a-\u202e\u2060-\u2069\ufeff]+/g,'');}
function locate(pieces,at){var tw=document.createTreeWalker(document.body||document.documentElement,NodeFilter.SHOW_TEXT,{acceptNode:function(t){var p=t.parentElement;return p&&/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|TEXTAREA)$/.test(p.tagName)?NodeFilter.FILTER_REJECT:NodeFilter.FILTER_ACCEPT;}}),nodes=[],parts=[],pos=0,t;
while((t=tw.nextNode())&&nodes.length<80000&&pos<4e6){var v=squash(t.nodeValue);if(v){nodes.push([t,pos]);parts.push(v);pos+=v.length;}}
var all=parts.join(''),want=[];pieces.forEach(function(d){var p=squash(d[1]);if(!p)return;var l=[];for(var i=all.indexOf(p);i>=0&&l.length<400;i=all.indexOf(p,i+p.length))l.push(i);want.push([p.length,l,d[0]]);});
function loc(p,end){var a=0,b=nodes.length-1;while(a<b){var m=(a+b+1)>>1;if(nodes[m][1]<=(end?p-1:p))a=m;else b=m-1;}
var s=nodes[a][0].nodeValue,k=p-nodes[a][1],i=0,c=0;for(;i<s.length;i++){if(end&&c>=k)break;var q=squash(s[i]).length;if(!end&&q&&c>=k)break;c+=q;}return [nodes[a][0],i];}
function range(a,b){var r=document.createRange(),s=loc(a),e=loc(b,true);r.setStart(s[0],s[1]);r.setEnd(e[0],e[1]);return r;}
function seen(a,n){var r=range(a,a+n).getBoundingClientRect();return r.width>0&&r.height>0?r:null;}
want.sort(function(a,b){return b[0]-a[0];});
var best=null;for(var i=0;i<want.length&&!best;i++)want[i][1].forEach(function(p){var r=seen(p,want[i][0]);if(!r)return;
var from=p,to=p+want[i][0],score=0;want.forEach(function(w){var near=null,d=w[2]-want[i][2],x=p+d,slack=40+Math.abs(d)*.5;w[1].forEach(function(q){if(Math.abs(q-x)<=slack&&(near===null||Math.abs(q-x)<Math.abs(near-x)))near=q;});
if(near===null||!seen(near,w[0]))return;score++;from=Math.min(from,near);to=Math.max(to,near+w[0]);});
var far=at?Math.abs(r.top+scrollY-at[1]):0;if(!best||score>best.score||score===best.score&&far<best.far)best={score:score,far:far,from:from,to:to};});
return best?range(best.from,best.to):null;}
function inner(n){for(var e=n.parentElement;e&&e!==document.documentElement&&e!==document.body;e=e.parentElement)if(/auto|scroll/.test(getComputedStyle(e).overflowY)&&e.scrollHeight>e.clientHeight+1)return true;return false;}
function into(r){r.startContainer.parentElement.scrollIntoView({block:r.getBoundingClientRect().height>innerHeight*.7?'start':'center',behavior:'instant'});}
nb.find=function(first,pieces,at){if(first)run={stop:false};if(!run||run.stop)return 's';var me=run,r=locate(pieces,at),P=8;if(!r)return 'n';
if(inner(r.startContainer))into(r);var q=r.getBoundingClientRect(),f=nb.back(q.left+scrollX-P,q.top+scrollY-P,q.width+2*P,q.height+2*P);q=r.getBoundingClientRect();
if(q.top<0||q.top>innerHeight-20){into(r);q=r.getBoundingClientRect();}
var top=q.top,left=10;function fit(){var b=r.getBoundingClientRect();f.style.setProperty('left',(b.left+scrollX-P)+'px','important');f.style.setProperty('top',(b.top+scrollY-P)+'px','important');f.style.setProperty('width',(b.width+2*P)+'px','important');f.style.setProperty('height',(b.height+2*P)+'px','important');}
fit();var timer=setInterval(function(){if(me!==run||me.stop||--left<0){clearInterval(timer);return;}
if(!r.startContainer.isConnected||!r.getBoundingClientRect().height){var n=locate(pieces,at);if(!n)return;r=n;}
var b=r.getBoundingClientRect();if(Math.abs(b.top-top)>24){if(inner(r.startContainer))into(r);else window.scrollBy({top:b.top-top,left:0,behavior:'instant'});top=r.getBoundingClientRect().top;}fit();},250);
return 'y';};})();"#;

/// Where a clip came from: its own address, and the page it was clipped on
/// when that is another.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub url: Option<String>,
    pub from: Option<String>,
}

/// The addresses a clip keeps, from what its page said ([`Region::page`],
/// [`Region::own`]) and the address the tab is known to be at: the page's
/// current one counts only within that one's origin (it is newer when the
/// page changed its address by itself), the clip's own only on the same
/// site.
pub fn clip_place(region: &Region, tab: &Url) -> Place {
    let read = |u: &Option<String>| u.as_deref().and_then(web_url).and_then(|u| Url::parse(&u).ok());
    let page = read(&region.page).filter(|p| p.origin() == tab.origin()).unwrap_or_else(|| tab.clone());
    let Some(at) = web_url(page.as_str()) else { return Place::default() };
    let site = |u: &Url| crate::url_display::display(u).registrable;
    match read(&region.own).filter(|u| site(u) == site(&page) && *u != page) {
        Some(own) => Place { url: Some(own.to_string()), from: Some(at) },
        None => Place { url: Some(at), from: None },
    }
}

/// Looks for a clip's words in its page and goes there ([`PLACE_JS`],
/// `nb.find`); empty when it has none worth looking for. `at`: its box in
/// the page it was clipped on, when this is that page: the nearest of
/// several places is taken. The words go in as JSON strings, into constant
/// code in the client world.
pub fn find_js(text: &str, at: Option<[f64; 4]>, first: bool) -> String {
    let pieces = pieces(text);
    if pieces.is_empty() {
        return String::new();
    }
    let at = at.and_then(|a| clip_box(Some(&serde_json::json!(a))));
    format!(
        "(function(){{var n=window.__snorkleNb;return n&&n.find?n.find({first},{},{}):'n';}})()",
        serde_json::json!(pieces),
        serde_json::json!(at),
    )
}

/// The pieces of a clip's words looked for: its lines cut to at most
/// [`PIECE_CHARS`], the longest first (then as they come).
///
/// Each with where it begins in the clip's words, spaces not counted, so
/// one that stands in many places is looked for beside the others.
fn pieces(text: &str) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut at = 0;
    for line in text.lines() {
        let chars: Vec<char> = line.trim().chars().collect();
        for (i, c) in chars.chunks(PIECE_CHARS).enumerate() {
            let p: String = c.iter().collect();
            let long = c.iter().filter(|c| c.is_alphanumeric()).count() >= MIN_PIECE_CHARS;
            if i < 4 && long && !out.iter().any(|(_, o)| *o == p) {
                out.push((at, p));
            }
            at += c.iter().filter(|c| !c.is_whitespace()).count();
        }
    }
    if out.is_empty() {
        let all = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if all.chars().any(char::is_alphanumeric) {
            out.push((0, all.chars().take(PIECE_CHARS).collect()));
        }
    }
    out.sort_by_key(|(_, p)| std::cmp::Reverse(p.chars().count()));
    out.truncate(MAX_PIECES);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(page: &str, own: &str) -> Region {
        Region { page: Some(page.into()), own: Some(own.into()), ..Region::default() }
    }

    #[test]
    fn a_clip_keeps_its_own_address_on_the_same_site_only() {
        let tab = Url::parse("https://social.example/home").unwrap();
        let at = |page: &str, own: &str| clip_place(&region(page, own), &tab);
        let post = "https://social.example/ann/status/12";
        assert_eq!(
            at("https://social.example/home", post),
            Place { url: Some(post.into()), from: Some("https://social.example/home".into()) }
        );
        // A page that moved by itself (pushState): where it is now.
        assert_eq!(at("https://social.example/list/3", "").url.as_deref(), Some("https://social.example/list/3"));
        // Another origin is not this tab's page; another site, another
        // scheme or credentials not the clip's address.
        assert_eq!(at("https://evil.example/", "").url.as_deref(), Some("https://social.example/home"));
        for own in ["https://evil.example/x", "javascript:alert(1)", "https://u:p@social.example/x", "nonsense"] {
            let p = at("https://social.example/home", own);
            assert_eq!(p, Place { url: Some("https://social.example/home".into()), from: None }, "{own}");
        }
        // A subdomain is the same site; the page itself is no other address.
        assert!(at("https://social.example/home", "https://m.social.example/p/1").from.is_some());
        assert!(at("https://social.example/home", "https://social.example/home").from.is_none());
        // Not a web page: nothing.
        let file = Url::parse("file:///tmp/a.html").unwrap();
        assert_eq!(clip_place(&region("", ""), &file), Place::default());
    }

    #[test]
    fn the_words_looked_for_are_its_longest_lines_in_pieces() {
        let long = "a long line of a post that goes on past sixty characters and is cut there";
        let p = pieces(&format!("Ann\n3h\n{long}\nA second, shorter line\n"));
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].1.chars().count(), PIECE_CHARS);
        let cut = long.chars().skip(PIECE_CHARS).collect::<String>();
        let solid = long.chars().filter(|c| !c.is_whitespace()).count();
        assert!(long.starts_with(&p[0].1) && p[0].0 == 5, "{p:?}");
        assert_eq!(p[1], (5 + solid, "A second, shorter line".to_string()));
        assert_eq!(p[2].1, cut);
        // Only short words: together.
        assert_eq!(pieces("Ann\n3h"), [(0, "Ann 3h".to_string())]);
        assert!(pieces(" \n—\n").is_empty() && find_js("", None, true).is_empty());
        assert_eq!(pieces(&"some words in a line here\n".repeat(99)).len(), 1);
        let many: String = (0..99).map(|i| format!("line number {i} here\n")).collect();
        assert_eq!(pieces(&many).len(), MAX_PIECES);
    }

    #[test]
    fn words_go_into_the_page_as_strings() {
        let js = find_js("it's \"quoted\" \\ and </script> here", Some([1.0, 2.0, 3.0, 4.0]), true);
        assert!(js.contains(r#"n.find(true,[[0,"it's \"quoted\" \\ and </script> here"]],[1.0,2.0,3.0,4.0])"#), "{js}");
        assert!(find_js("some words here", Some([f64::NAN, 0.0, 0.0, 0.0]), false).contains("],null)"));
    }
}
