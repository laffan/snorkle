// Browser chrome (see core.js): From a notebook item to its page, and to the clip's place in it.
'use strict';

// A page's address without the part after # — but for an address that is a
// route (#/inbox, #!/inbox), which is another page of the same site.
function pageKey(url) {
  let u = String(url || '');
  try { u = new URL(u).href; } catch (e) { /* as it is */ }
  return u.replace(/#(?![/!]).*$/, '');
}

// Opens a notebook link's page: the tab already showing it (the one shown,
// if it does; moved to the quote, if there is one), or a new tab. Through
// the navigation policy. A clip goes back to where it is in its page
// (2026-11-25; see clipBackStep): its `url` is the address of the post or
// story itself where the page gave one (2027-01-01), and `from` the page it
// was clipped on. `here`: an empty tab to open it in rather than a new one
// (the start page's search).
function openTarget(target, here = null) {
  const url = target && target.url;
  if (!url || !/^https?:/i.test(url)) { toast('This note has no page to go to.'); return; }
  if (notebookFull()) setNotebookFull(false);
  const page = pageKey(url);
  const shows = (t) => !!t && !t.private && t.sheet_over === null && !!t.url && pageKey(t.url.full) === page;
  const active = activeTab();
  const open = shows(active) ? active : state && state.tabs.find(shows);
  const back = target.kind === 'clip' ? clipPlace(target, page) : null;
  if (open) {
    const switched = invoke('activate_tab', { tab: open.id });
    if (here) leaveStart(here, switched);
    if (url !== open.url.full && /#(?![/!])/.test(url)) invoke('navigate', { tab: open.id, input: url });
    if (back) { clipBack = { ...back, tab: open.id, fresh: !open.live }; clipBackStep(); }
    return;
  }
  (here ? Promise.resolve(here.id) : T.core.invoke('new_tab', { private: false }))
    .then((id) => {
      if (back) clipBack = { ...back, tab: id, fresh: true };
      return invoke('navigate', { tab: id, input: url });
    })
    .catch((e) => toast(String(e)));
}

// An item with no page to go to, chosen in the start page's search: the
// notebook, open, at that item.
function showInNotebook(id) {
  setNotebook(true);
  ensureNotebook().then((nb) => requestAnimationFrame(() => nb.showItem(id)));
}

// What to look for in a clip's page: its words; its box (`at`) when `page`
// is the page it was clipped on. Null with neither.
function clipPlace(target, page) {
  const at = Array.isArray(target.at) && target.at.length === 4 && pageKey(target.from || target.url) === page ? target.at : null;
  // (`drawn`: words only recognition read, in its picture.)
  const text = target.drawn === true ? '' : String(target.text || '').trim();
  if (!at && !text) return null;
  return { page, at, text, older: target.drawn === undefined, first: true, loaded: false, since: 0, busy: false, until: performance.now() + 30000 };
}

// Going back to a clip. By its words (2027-01-01): they are looked for in
// the page, again and again while it fills in (sites that draw themselves
// with scripts are long loaded before their posts are there), and the page
// scrolls to them and outlines them (`notebook_clip_find`). Not found, the
// page stays where it is and a message says so, rather than scrolling to
// the spot in a feed where the post used to be. It ends when the page is
// scrolled, pressed or typed in.
//
// By its box only where there are no words (a picture): once the clip's
// page is loaded in the tab, it scrolls there (`notebook_clip_back`). Clips
// from before 2027-01-01 do not say whether their words were the page's or
// read in the picture: not found, they go to their box as well.
//
// Given up after 30 s. Run on every render and load progress, and by its
// own timer.
const FIND_EVERY_MS = 400;
const FIND_LOADED_MS = 12000;
const FIND_OLDER_MS = 3000;
let clipBack = null; // clipPlace's, with { tab, fresh }
function clipBackStep() {
  const b = clipBack;
  if (!b || b.busy) return;
  const t = state && state.tabs.find((x) => x.id === b.tab);
  const now = performance.now();
  if (!t) { clipBack = null; return; }
  if (now > b.until) { clipNotFound(b, t); return; }
  if (t.loading) { b.loaded = true; b.since = 0; }
  if (!t.url || !t.live || (b.fresh && !b.loaded)) return;
  if (!t.loading && !b.since) { b.since = now; b.landed = pageKey(t.url.full); }
  const same = pageKey(t.url.full) === b.page;
  if (b.text) {
    if (b.since && now - b.since > (b.older && b.at && same ? FIND_OLDER_MS : FIND_LOADED_MS)) { clipNotFound(b, t); return; }
    b.busy = true;
    T.core.invoke('notebook_clip_find', { tab: b.tab, text: b.text, at: same ? b.at : null, first: b.first })
      .catch(() => 'waiting')
      .then((r) => {
        b.first = false;
        if (clipBack !== b) return;
        if (r === 'found' || r === 'stopped') { clipBack = null; return; }
        if (r === 'none') b.text = '';
        setTimeout(() => { b.busy = false; clipBackStep(); }, FIND_EVERY_MS);
      });
    return;
  }
  if (t.loading) return;
  if (!b.at || !same) { clipBack = null; return; }
  b.busy = true;
  T.core.invoke('notebook_clip_back', { tab: b.tab, x: b.at[0], y: b.at[1], w: b.at[2], h: b.at[3] })
    .then(() => { if (clipBack === b) clipBack = null; })
    .catch(() => { b.busy = false; });
}
function clipNotFound(b, t) {
  clipBack = null;
  const at = pageKey(t.url ? t.url.full : '');
  // (Another page was gone to meanwhile: nothing to say about it.)
  if (!b.text || (at !== b.page && at !== b.landed)) return;
  const there = b.older && b.at && !t.loading && at === b.page;
  if (there) invoke('notebook_clip_back', { tab: b.tab, x: b.at[0], y: b.at[1], w: b.at[2], h: b.at[3] });
  if (state && state.active === b.tab) toast(there ? 'The clip’s words weren’t found here. This is where it was.' : 'The clip’s words aren’t on this page now.');
}
