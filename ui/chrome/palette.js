// Browser chrome (see core.js): The start page's input and its rows.
'use strict';

// ---- the start page's search ------------------------------------------------
//
// Rows under the start page's input. The first go to, search for, or (a
// single word) define what was typed; then what matches it (fuzzy.js), each
// kind under its own heading (owner request 2026-12-31): pins, bookmarks,
// clips (the notebook's items), history, and last the tabs already open.
// Going, searching, history and clips load in this tab; choosing an open
// tab, a pin or a bookmark switches to it and closes this empty one, as
// Chrome's omnibox does.

let paletteRows = [];
// Recent history (newest first, one entry per URL) and the notebook's
// items (newest first), loaded when a start page opens.
let paletteHistory = [];
let paletteClips = [];
let paletteSel = 0;
let paletteCache = null;

const PALETTE_SECTIONS = [
  ['pins', 'Pins'],
  ['bookmarks', 'Bookmarks'],
  ['clips', 'Clips'],
  ['history', 'History'],
  ['tabs', 'Open Tabs'],
];
// Rows under the headings in all, and what each kind may always have of
// them before the kinds above take the rest.
const PALETTE_ROWS = 12;
const PALETTE_EACH = 2;
const CLIP_KINDS = { clip: 'Clip', quote: 'Quote', note: 'Note', page: 'Link' };

// Everything the field searches, by section. Kept until something in it
// changes (`paletteChanged`), so each letter typed only matches.
function paletteCandidates() {
  if (paletteCache) return paletteCache;
  const out = { pins: [], bookmarks: [], clips: [], history: [], tabs: [] };
  const site = (url) => String(url || '').replace(/^[a-z]+:\/\/(www\.)?/i, '');
  const fields = (title, host, url) => [{ text: title, weight: 1 }, { text: host, weight: 0.95 }, { text: site(url), weight: 0.7, loose: false }];
  // Pins and bookmarks are everyday browsing's (2026-11-24).
  const research = !!(state && state.space);
  const saved = (kind) => (p) => {
    const title = p.title || p.display.registrable;
    return { kind, icon: () => itemIcon(p), title, host: p.display.registrable, fields: fields(title, p.display.registrable, p.url), run: (here) => leaveStart(here, openLink(p.url)) };
  };
  if (!research) {
    out.pins = pins.map(saved('Pin'));
    out.bookmarks = bookmarks.map(saved('Bookmark'));
  }
  out.clips = paletteClips.map((c) => ({
    kind: CLIP_KINDS[c.kind] || 'Clip',
    icon: () => (c.url ? rowIcon(c.url, { registrable: c.site }, null) : glyph('note')),
    title: c.title,
    host: c.kind === 'page' ? c.site : c.page || c.site,
    fields: [{ text: c.title, weight: 1 }, { text: c.page, weight: 0.9 }, { text: site(c.url), weight: 0.7, loose: false }, { text: c.text, weight: 0.8, loose: false }],
    run: (here) => openClip(here, c),
  }));
  // Pages already pinned or bookmarked are not repeated.
  const seen = new Set(research ? [] : [...pins, ...bookmarks].map((p) => p.url));
  for (const h of paletteHistory) {
    if (seen.has(h.url)) continue;
    seen.add(h.url);
    const title = h.title || h.display.registrable;
    out.history.push({ kind: 'History', icon: () => rowIcon(h.url, h.display, null), title, host: h.display.registrable, fields: fields(title, h.display.registrable, h.url), run: (here) => goHere(here, h.url) });
  }
  for (const t of (state && state.tabs) || []) {
    // Empty tabs (this one included) are not worth switching to; a
    // research session's start page offers its own tabs only.
    if (!listedHere(t) || !t.url) continue;
    const title = t.name || t.title || t.url.registrable;
    out.tabs.push({ kind: t.private ? 'Private tab' : 'Open tab', icon: () => tabIcon(t), title, host: t.url.registrable, fields: fields(title, t.url.registrable, t.url.full), run: (here) => leaveStart(here, invoke('activate_tab', { tab: t.id })) });
  }
  paletteCache = out;
  return out;
}
function paletteChanged() { paletteCache = null; }

// The matches by section, best first (the newer of two as good), as many
// as PALETTE_ROWS holds.
function paletteMatches(q) {
  const all = paletteCandidates();
  const found = PALETTE_SECTIONS.map(([id, name]) => ({
    name,
    rows: all[id]
      .map((c, at) => ({ c, at, m: fuzzyMatch(q, c.fields) }))
      .filter((r) => r.m)
      .sort((a, b) => b.m.score - a.m.score || a.at - b.at)
      .map((r) => ({ ...r.c, hits: r.m.hits })),
  })).filter((s) => s.rows.length);
  const take = found.map((s) => Math.min(PALETTE_EACH, s.rows.length));
  let left = PALETTE_ROWS - take.reduce((n, t) => n + t, 0);
  found.forEach((s, i) => {
    const more = Math.min(left, s.rows.length - take[i]);
    take[i] += more;
    left -= more;
  });
  return found.map((s, i) => ({ name: s.name, rows: s.rows.slice(0, take[i]) }));
}

// One word of letters (apostrophes and hyphens inside it), as Rust's
// `ai::clean_word` accepts.
function singleWord(q) {
  return [...q].length <= 64 && /^\p{Alphabetic}(?:[\p{Alphabetic}'’-]*\p{Alphabetic})?$/u.test(q);
}

function renderPalette() {
  const q = $('palette-input').value.trim();
  // Nothing until something is typed (owner request 2026-11-24; before,
  // open tabs, pins, bookmarks and recent history were listed).
  const groups = [];
  if (q) {
    const head = [];
    const action = (kind, glyphName, note, run) => head.push({ kind, glyph: glyphName, note, title: q, host: '', hits: [], run });
    if (looksLikeAddress(q)) action('Go to', 'go', 'Go to site', (here) => goHere(here, q));
    action('Search', 'search', 'Search Google', (here) => invoke('search_google', { query: q, private: !!(here && here.private), tab: here ? here.id : null }));
    // Define (owner request 2026-11-08): a single word only; the AI's
    // definition appears above the input (2026-11-09).
    if (singleWord(q)) action('Define', 'define', 'Define', (here) => defineWord(here, q));
    groups.push({ name: '', rows: head }, ...paletteMatches(q));
  }
  const rows = groups.flatMap((g) => g.rows);
  paletteRows = rows;
  paletteSel = Math.min(paletteSel, Math.max(0, rows.length - 1));
  const list = $('palette-list');
  list.replaceChildren();
  let i = 0;
  for (const g of groups) {
    if (g.name) {
      const h = el('li', 'section', g.name);
      h.setAttribute('role', 'presentation');
      h.addEventListener('pointerdown', (ev) => ev.preventDefault());
      list.appendChild(h);
    }
    for (const r of g.rows) list.appendChild(paletteRow(r, i++));
  }
  // Empty until something is typed (the list then takes no room).
  const input = $('palette-input');
  input.setAttribute('aria-expanded', String(rows.length > 0));
  pickPalette(paletteSel);
}

function paletteRow(r, i) {
  const li = el('li');
  li.id = `palette-row-${i}`;
  li.dataset.row = String(i);
  li.setAttribute('role', 'option');
  // Every row has the same column before its words (after Search's
  // omnibox, 2026-11-29): the site's icon for a place, a symbol for an
  // action.
  const mark = el('span', 'mark');
  mark.appendChild(r.glyph ? glyph(r.glyph) : r.icon());
  li.appendChild(mark);
  const t = el('span', 't');
  // Highlight matched characters (built from text nodes, never markup).
  const hits = new Set(r.hits);
  [...r.title].forEach((ch, k) => t.appendChild(hits.has(k) ? el('mark', null, ch) : document.createTextNode(ch)));
  li.appendChild(t);
  if (r.host || r.note) li.appendChild(el('span', 'h', r.host || r.note));
  li.setAttribute('aria-label', `${r.kind}: ${r.title}`);
  li.addEventListener('pointerdown', (ev) => ev.preventDefault()); // keep the input focused
  li.addEventListener('click', () => choosePalette(i));
  return li;
}

// The picked row: washed, in view, and named to assistive technology.
function pickPalette(i) {
  paletteSel = i;
  for (const li of $('palette-list').querySelectorAll('li[data-row]')) {
    const on = Number(li.dataset.row) === i;
    li.setAttribute('aria-selected', String(on));
    if (on) li.scrollIntoView({ block: 'nearest' });
  }
  if (paletteRows.length) $('palette-input').setAttribute('aria-activedescendant', `palette-row-${i}`);
  else $('palette-input').removeAttribute('aria-activedescendant');
}

// A pin's or bookmark's icon at row size: its emoji, the bundled icon, the
// saved favicon, or its letter.
function itemIcon(p) {
  if (p.emoji) return emojiIcon(p.emoji);
  const saved = p.icon && p.icon.startsWith('data:image/png;base64,') ? (chromeDark() && p.icon_dark && p.icon_dark.startsWith('data:image/png;base64,') ? p.icon_dark : p.icon) : null;
  if (!saved || prefabIcon(p.url)) return rowIcon(p.url, p.display, tabIcons.bookmarks.get(p.url));
  const img = el('img', 'tab-icon');
  img.alt = '';
  img.addEventListener('error', () => img.replaceWith(rowIcon(null, p.display, null)));
  img.src = saved;
  return img;
}

// Small line symbols (16 pt box, stroked in the text's colour), built as
// SVG nodes, never markup.
const GLYPHS = {
  search: ['M7 2.5a4.5 4.5 0 1 1 0 9a4.5 4.5 0 1 1 0-9z', 'M10.3 10.3L13.5 13.5'],
  go: ['M3 8h9.5', 'M9 4.5L12.5 8L9 11.5'],
  define: ['M2.5 3.5h3.5A2 2 0 0 1 8 5.5v8a1.5 1.5 0 0 0-1.5-1.5h-4z', 'M13.5 3.5H10A2 2 0 0 0 8 5.5v8a1.5 1.5 0 0 1 1.5-1.5h4z'],
  note: ['M3.5 2.5h6.5l2.5 2.5v8.5h-9z', 'M5.8 7.5h4.4', 'M5.8 10h3'],
};
function glyph(name, cls) {
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.setAttribute('class', 'glyph' + (cls ? ' ' + cls : ''));
  svg.setAttribute('aria-hidden', 'true');
  for (const d of GLYPHS[name] || []) {
    const path = document.createElementNS(SVG_NS, 'path');
    path.setAttribute('d', d);
    svg.appendChild(path);
  }
  return svg;
}

function looksLikeAddress(q) {
  if (/\s/.test(q)) return false;
  try {
    const u = new URL(/^[a-z][a-z0-9+.-]*:\/\//i.test(q) ? q : 'https://' + q);
    return ['http:', 'https:'].includes(u.protocol) && (u.hostname.includes('.') || u.hostname === 'localhost');
  } catch (_) { return false; }
}

// Loads `q` (typed, or a history address) in the start page's tab.
function goHere(here, q) {
  if (here) invoke('navigate', { tab: here.id, input: q });
}

// A clip, quote or link from the notebook: its page, here (a clip's page
// scrolled to it, notebook-back.js), or in the tab that shows it already.
// What has no page is shown in the notebook.
function openClip(here, c) {
  if (c.url) openTarget({ kind: c.kind, url: c.url, at: c.at, from: c.from || undefined, text: c.text, drawn: c.drawn === null ? undefined : c.drawn }, here);
  else showInNotebook(c.id);
}

// After switching to another tab, pin or bookmark (`switched`, a
// promise): closes the start page's empty tab, unless it is half of a
// split view.
function leaveStart(here, switched) {
  if (!here || pairOf(here.id)) return;
  Promise.resolve(switched).then(() => {
    const t = state && state.tabs.find((x) => x.id === here.id);
    if (t && !t.url && state.active !== here.id) invoke('close_tab', { tab: here.id });
  });
}

function choosePalette(i) {
  const r = paletteRows[i];
  const here = activeTab();
  if (!r || !here || here.url) return;
  $('palette-input').blur();
  r.run(here);
}

function loadPalettePlaces() {
  const got = (set) => (items) => {
    set(items);
    paletteChanged();
    if (startShown) renderPalette();
  };
  T.core.invoke('list_history', { limit: 2000 }).then(got((items) => { paletteHistory = items; })).catch(() => {});
  const space = notebookSpace;
  T.core.invoke('notebook_items', { space }).then(got((items) => { if (space === notebookSpace) paletteClips = items; })).catch(() => {});
}

// ⌘T and New Tab: a new empty tab, which shows the start page (focused).
// There is only ever one start page (2026-11-24; Rust leaves a blank tab
// shown as it is, and closes one that is left): on it, ⌘T only gives its
// field the focus.
function openNewTab(priv) {
  closeMenu();
  if (narrow) setSidebar(false);
  const t = activeTab();
  if (t && !t.url && !t.loading && !t.notice && !t.saved && t.launcher === null && !!t.private === !!priv) {
    focusInput($('palette-input'), true);
    return;
  }
  invoke('new_tab', { private: !!priv });
}

// Focuses an input the chrome opened from a shortcut. After a shortcut a
// page (or nothing) has keyboard focus, and focusing inside the chrome's
// web view does nothing until that web view is first responder: ask the
// host for it, then focus again. The host says whether the chrome has the
// focus; while it has not (right after the app returns from another app,
// or while the page left is still being taken off the screen), ask again,
// a few times (2026-12-31; until then it was asked once more only if the
// field was not focused in the document, which it always was, so a field
// that looked ready could get no typing).
// The input asked for last: an earlier request's retries never take the
// focus from it (2026-11-24: the start page of a new research session
// took it back from the topic being named), nor from what was pressed or
// focused since.
let focusWanted = null;
const FOCUS_AGAIN_MS = [60, 150, 350];
function focusInput(input, select) {
  focusWanted = input;
  const typed = input.value;
  const wanted = () => focusWanted === input && input.isConnected && !input.hidden;
  const go = (fresh) => {
    if (!wanted()) return;
    // Focused before the web view was: focused anew, so typing starts.
    if (fresh && document.activeElement === input) { refocusing = true; input.blur(); refocusing = false; }
    input.focus({ preventScroll: true });
    // Not over what was typed meanwhile.
    if (select && input.value === typed) input.select();
  };
  const ready = () => document.hasFocus() && document.activeElement === input;
  const ask = (tries) => {
    const had = ready();
    T.core.invoke('focus_chrome').catch(() => false).then((has) => {
      if (!wanted()) return;
      if (!had) go(true);
      if (has !== false && ready()) return;
      if (tries < FOCUS_AGAIN_MS.length) setTimeout(() => { if (wanted() && !(has !== false && ready())) ask(tries + 1); }, FOCUS_AGAIN_MS[tries]);
    });
  };
  go(false);
  ask(0);
}
let refocusing = false;
// (That blur is not the end of what was being edited: a name being typed
// is kept on blur.)
document.addEventListener('blur', (ev) => { if (refocusing) ev.stopImmediatePropagation(); }, true);
document.addEventListener('focusin', (ev) => { if (!refocusing && focusWanted && ev.target !== focusWanted) focusWanted = null; });
document.addEventListener('pointerdown', () => { focusWanted = null; }, true);

// Back from another app: a shown start page or open find bar gets focus
// again (no new tab: only a launch opens one).
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState !== 'visible') return;
  if (findOpen) focusInput($('find-input'));
  else if (startShown) focusInput($('palette-input'));
});

// Typing with a start page in front and nothing being edited goes to its
// field (2026-12-31): after a press on the page around the field, on a
// button or a row, after a sheet over it was closed, or when the window
// comes back, the field had lost the focus and typing did nothing.
function startTakesTyping() {
  if (!startShown || modalOpen || panel || confirmAction || recordingKey || overlayDialogOpen()) return false;
  const a = document.activeElement;
  return !editableTarget(a) && !(a && a.closest && a.closest('[role="menu"], [role="dialog"]'));
}
function overlayDialogOpen() {
  return ['edit-modal', 'copy-modal', 'unblock-modal'].some((id) => !$(id).hidden) || focusModalOpen();
}
document.addEventListener('keydown', (ev) => {
  if (ev.defaultPrevented || ev.isComposing || ev.metaKey || ev.ctrlKey || !startTakesTyping()) return;
  const input = $('palette-input');
  // An accent's first key: the field composes it.
  if (ev.key === 'Dead' || ev.key === 'Process') { input.focus({ preventScroll: true }); return; }
  if (ev.key.length !== 1 && ev.key !== 'Backspace') return;
  // A space presses the button that has the focus.
  if (ev.key === ' ' && document.activeElement !== document.body) return;
  ev.preventDefault();
  input.focus({ preventScroll: true });
  if (ev.key === 'Backspace') input.value = [...input.value].slice(0, -1).join('');
  else input.value += ev.key;
  input.dispatchEvent(new Event('input', { bubbles: true }));
});
window.addEventListener('focus', () => { if (startTakesTyping() && !focusWanted) $('palette-input').focus({ preventScroll: true }); });
// A click on the page around the field (a mouse: with a finger that is how
// the keyboard is put away).
$('start').addEventListener('click', (ev) => {
  if (ev.pointerType === 'mouse' && ev.target === $('start')) focusInput($('palette-input'));
});

$('palette-input').addEventListener('input', () => { paletteSel = 0; renderPalette(); });
$('palette-input').addEventListener('keydown', (ev) => {
  if (ev.isComposing) return;
  if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') {
    ev.preventDefault();
    const n = paletteRows.length;
    if (n) pickPalette((paletteSel + (ev.key === 'ArrowDown' ? 1 : n - 1)) % n);
  } else if (ev.key === 'Enter') {
    ev.preventDefault();
    choosePalette(paletteSel);
  } else if (ev.key === 'Escape') {
    // A tab, not a dialog: Escape clears what was typed.
    ev.preventDefault();
    ev.stopPropagation();
    if ($('palette-input').value) { $('palette-input').value = ''; paletteSel = 0; renderPalette(); }
    else $('palette-input').blur();
  }
});

// ⌘⇧] / ⌘⇧[: the next or previous tab in the sidebar's order, wrapping,
// as in Chrome. Pins and bookmarks count where they have a tab (one not
// yet opened is skipped rather than loaded); a split pair's halves are
// stepped through in turn.
function cycleTab(step) {
  if (!state) return;
  const launcherTabs = new Map();
  for (const t of state.tabs) if (t.launcher !== null && t.sheet_over === null && !t.private) launcherTabs.set(t.launcher, t.id);
  const ids = [];
  for (const n of $('sidebar').querySelectorAll('.pin[data-url], .bm[data-url], .tab[data-tab]')) {
    // Not the pins and bookmarks a research session hides, nor the tabs
    // of a folded group (2026-11-24).
    if ((state.space && !n.classList.contains('tab')) || n.closest('.collapsed')) continue;
    const id = n.dataset.tab !== undefined ? Number(n.dataset.tab) : launcherTabs.get(n.dataset.url);
    if (id !== undefined && !ids.includes(id)) ids.push(id);
  }
  if (!ids.length) return;
  const at = ids.indexOf(shownTab());
  const next = at < 0 ? ids[step > 0 ? 0 : ids.length - 1] : ids[(at + step + ids.length) % ids.length];
  if (next !== shownTab()) invoke('activate_tab', { tab: next });
}
