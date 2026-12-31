// Browser chrome (see core.js): the right-click menu, as the system's.
'use strict';

// ---- context menus (owner request 2026-12-31) --------------------------------
//
// One menu for everything that is right-clicked in the chrome (tabs, pins,
// bookmarks, groups, research sessions, the view-mode buttons, the
// notebook's items) and for images in pages. Until then each was a list
// under its row, as wide as the sidebar and shut in by it. After Apple's
// guidelines for context menus:
//   - it opens where the pointer is (under the row for a finger), and may
//     reach over the page, which is cut out under it (layout.js);
//   - at most three groups; what deletes comes last, in red;
//   - a symbol and a verb each, in title case, an ellipsis where the
//     choice asks for something more; no shortcuts;
//   - what does not apply is left out, not greyed;
//   - one level of submenu (Send To), beside it.
// ↑ ↓ choose, → and ← go in and out of a submenu, a letter goes to the next
// item starting with it, ↩ or Space takes it, Escape closes. With a finger:
// touch and hold (drag.js); moving on from there drags the row as before.
//
// Items: { label, icon, run, danger, on } or { label, icon, items: [...] }
// or '-' (a separator; doubled and outer ones are dropped). Page-derived
// labels (a session's name) are set with textContent only.

const MENU_ICONS = {
  link: 'M10 14a4 4 0 0 0 6 .4l3-3a4 4 0 0 0-5.6-5.7L12 7.1M14 10a4 4 0 0 0-6-.4l-3 3a4 4 0 0 0 5.6 5.7L12 16.9',
  copy: 'M9 9h10v11H9zM5 15V4h10v2',
  text: 'M5 6h14M12 6v13M9 19h6',
  edit: 'M4 20l1-4L16.5 4.5l3 3L8 19zM14 7l3 3',
  back: 'M9 14L4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3',
  pin: 'M9 3h6l-1 6 3 4H7l3-4zM12 13v8',
  unpin: 'M9 3h6l-1 6 3 4H7l3-4zM12 13v8M4 4l16 16',
  bookmark: 'M7 4h10v16l-5-4-5 4z',
  group: 'M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM12 10.5v5M9.5 13h5',
  ungroup: 'M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM9.5 13h5',
  send: 'M20 4L3 11l6.5 2.5L12 20zM20 4L9.5 13.5',
  home: 'M4 11l8-7 8 7M6 9.5V20h12V9.5',
  research: 'M10.5 4a6.5 6.5 0 1 1 0 13 6.5 6.5 0 0 1 0-13zM15.5 15.5L20 20',
  plus: 'M12 5v14M5 12h14',
  close: 'M6 6l12 12M18 6L6 18',
  trash: 'M4 7h16M9 7V4h6v3M6.5 7l1 13h9l1-13M10 11v5M14 11v5',
  export: 'M12 15V4M8 8l4-4 4 4M5 13v6h14v-6',
  download: 'M12 4v11M8 11l4 4 4-4M5 19h14',
  image: 'M4 5h16v14H4zM8.5 9.5h.01M4 16l5-4 4 3 3-2 4 3',
  view: 'M2.5 12s3.5-6 9.5-6 9.5 6 9.5 6-3.5 6-9.5 6-9.5-6-9.5-6zM12 9.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5z',
  go: 'M5 12h13M13 7l5 5-5 5',
  fix: 'M7 11V8a5 5 0 0 1 10 0v3M5 11h14v9H5z',
  columns: 'M4 5h4M4 10h4v9H4zM10 5h4M10 10h4v5h-4zM16 5h4M16 10h4v7h-4z',
};

let ctxMenu = null; // { key, node, box, sub, subFor, before, took, touch, closed }
let ctxSubTimer = 0;

// The button whose menu the press under way closed.
let ctxPressed = null;
function ctxMenuOpen() { return !!ctxMenu; }

// `at`: { x, y } in the window (the pointer), or { node } to open under or
// above an element. `opts`: key (what the menu is for, to tell a second
// press on its button from a first), label (for VoiceOver), node (the row
// it acts on, outlined meanwhile), touch, closed (called once it is gone).
function openContextMenu(items, at, opts = {}) {
  // A second press on the button that opened it only closes it (the press
  // did, below).
  const again = !!at.node && ctxPressed === at.node;
  ctxPressed = null;
  closeContextMenu();
  if (again) return;
  const list = tidyMenu(items);
  if (!list.length) return;
  closeMenu();
  const box = menuBox(list, opts.label || 'Actions');
  box.id = 'ctx-menu';
  document.body.appendChild(box);
  const took = !document.hasFocus();
  ctxMenu = { key: opts.key ?? null, node: opts.node || null, from: at.node || null, box, sub: null, subFor: null, before: document.activeElement, took, closed: opts.closed || null };
  if (ctxMenu.node) ctxMenu.node.classList.add('menu-target');
  document.body.classList.add('ctx-open');
  placeMenu(box, at, !!opts.touch);
  syncMenuOpen();
  reportLayout();
  box.focus({ preventScroll: true });
  // The page had the keyboard: the menu borrows it for its arrows and
  // Escape, and gives it back (`hover_focus`, as the notebook does).
  if (took) {
    const mine = ctxMenu;
    T.core.invoke('hover_focus', { on: true }).then(() => {
      if (ctxMenu === mine && !box.contains(document.activeElement)) box.focus({ preventScroll: true });
    }).catch(() => {});
  }
}

// `keep`: what is run next takes the keyboard itself (or the window lost
// it to a press on the page): it is not given back.
function closeContextMenu(keep = false) {
  const m = ctxMenu;
  if (!m) return;
  ctxMenu = null;
  clearTimeout(ctxSubTimer);
  const had = m.box.contains(document.activeElement) || (m.sub && m.sub.contains(document.activeElement));
  m.box.remove();
  if (m.sub) m.sub.remove();
  if (m.node) m.node.classList.remove('menu-target');
  document.querySelectorAll('.menu-target').forEach((n) => n.classList.remove('menu-target'));
  document.body.classList.remove('ctx-open');
  if (!keep) {
    if (had && m.before && m.before.isConnected && m.before !== document.body) m.before.focus({ preventScroll: true });
    if (m.took) T.core.invoke('hover_focus', { on: false }).catch(() => {});
  }
  if (m.closed) m.closed();
  syncMenuOpen();
  reportLayout();
  // The flyout stayed for its menu: it goes unless the pointer is on it.
  if (flyoutMode() && sidebarShown && hoverDevice() && !sbLive) hideFlyoutSoon();
}

// Separators only between items.
function tidyMenu(items) {
  const out = [];
  for (const it of items) {
    if (!it) continue;
    if (it === '-') { if (out.length && out[out.length - 1] !== '-') out.push(it); } else if (!it.items || it.items.length) out.push(it);
  }
  if (out[out.length - 1] === '-') out.pop();
  return out;
}

function menuBox(items, label) {
  const box = el('div', 'ctx-menu');
  box.setAttribute('role', 'menu');
  box.setAttribute('aria-label', label);
  box.tabIndex = -1;
  const icons = items.some((it) => it !== '-' && it.icon);
  const checks = items.some((it) => it !== '-' && it.on !== undefined);
  for (const it of items) {
    if (it === '-') {
      const s = el('div', 'ctx-sep');
      s.setAttribute('role', 'separator');
      box.appendChild(s);
      continue;
    }
    const b = el('button', 'ctx-item' + (it.danger ? ' danger' : ''));
    b.type = 'button';
    b.tabIndex = -1;
    b.setAttribute('role', it.on === undefined ? 'menuitem' : 'menuitemcheckbox');
    if (it.on !== undefined) b.setAttribute('aria-checked', String(!!it.on));
    if (checks) b.appendChild(el('span', 'ctx-check', it.on ? '✓' : ''));
    if (icons) {
      const i = el('span', 'ctx-icon');
      if (it.icon) i.appendChild(svgIcon(MENU_ICONS[it.icon]));
      b.appendChild(i);
    }
    b.appendChild(el('span', 'ctx-label', it.label));
    if (it.items) {
      b.setAttribute('aria-haspopup', 'menu');
      b.setAttribute('aria-expanded', 'false');
      const more = el('span', 'ctx-more');
      more.appendChild(svgIcon('M9 6l6 6-6 6'));
      b.appendChild(more);
    }
    b.addEventListener('pointerenter', (ev) => {
      if (ev.pointerType !== 'mouse') return;
      hotItem(b);
      clearTimeout(ctxSubTimer);
      // A short wait either way, so the pointer can cross other items on
      // its way into the submenu.
      if (box === (ctxMenu && ctxMenu.box)) ctxSubTimer = setTimeout(() => { if (it.items) openSubMenu(b, it); else closeSubMenu(); }, it.items ? 90 : 220);
    });
    b.addEventListener('click', () => { if (it.items) openSubMenu(b, it, true); else takeItem(it); });
    b.menuItem = it;
    box.appendChild(b);
  }
  box.addEventListener('pointerleave', () => { if (!ctxMenu || !ctxMenu.sub || box === ctxMenu.sub) hotItem(null, box); });
  box.addEventListener('contextmenu', (ev) => ev.preventDefault());
  box.addEventListener('keydown', menuKey);
  return box;
}

function takeItem(it) {
  closeContextMenu(!!it.keeps);
  it.run();
}

// The item in force (pointed at, or reached with the arrows).
function hotItem(b, box = b && b.parentElement) {
  if (!box) return;
  for (const x of box.querySelectorAll('.ctx-item.hot')) if (x !== b) x.classList.remove('hot');
  if (b) { b.classList.add('hot'); b.focus({ preventScroll: true }); }
}

function openSubMenu(b, it, byKey = false) {
  const m = ctxMenu;
  if (!m) return;
  if (m.subFor !== b) {
    closeSubMenu();
    const sub = menuBox(tidyMenu(it.items), it.label);
    sub.id = 'ctx-sub';
    document.body.appendChild(sub);
    m.sub = sub;
    m.subFor = b;
    b.setAttribute('aria-expanded', 'true');
    b.classList.add('open');
    // Beside its item, on the side with room. A gap, so the two are cut out
    // of the page apart (holes that touch are merged into one rectangle).
    const r = b.getBoundingClientRect();
    const p = m.box.getBoundingClientRect();
    const w = sub.offsetWidth;
    const right = p.right + 4 + w <= window.innerWidth - 6;
    sub.style.left = Math.round(right ? p.right + 4 : Math.max(6, p.left - 4 - w)) + 'px';
    sub.style.top = Math.round(Math.max(6, Math.min(r.top - 5, window.innerHeight - sub.offsetHeight - 6))) + 'px';
    reportLayout();
  }
  if (byKey) hotItem(m.sub.querySelector('.ctx-item'));
}
function closeSubMenu() {
  const m = ctxMenu;
  if (!m || !m.sub) return;
  m.sub.remove();
  m.subFor.classList.remove('open');
  m.subFor.setAttribute('aria-expanded', 'false');
  m.sub = m.subFor = null;
  reportLayout();
}

function menuKey(ev) {
  const m = ctxMenu;
  if (!m) return;
  const box = ev.currentTarget;
  const all = [...box.querySelectorAll('.ctx-item')];
  const hot = box.querySelector('.ctx-item.hot');
  const at = all.indexOf(hot);
  const inSub = box === m.sub;
  const go = (i) => hotItem(all[(i + all.length) % all.length]);
  if (ev.key === 'ArrowDown') go(at + 1);
  else if (ev.key === 'ArrowUp') go(at < 0 ? all.length - 1 : at - 1);
  else if (ev.key === 'Home') go(0);
  else if (ev.key === 'End') go(all.length - 1);
  else if (ev.key === 'ArrowRight') { if (hot && hot.menuItem.items) openSubMenu(hot, hot.menuItem, true); }
  else if (ev.key === 'ArrowLeft') { if (inSub) { const from = m.subFor; closeSubMenu(); hotItem(from); } }
  else if (ev.key === 'Enter' || ev.key === ' ') { if (hot) hot.click(); }
  else if (ev.key === 'Escape') { if (inSub) { const from = m.subFor; closeSubMenu(); hotItem(from); } else closeContextMenu(); }
  else if (ev.key === 'Tab') closeContextMenu();
  else if (ev.key.length === 1 && !ev.metaKey && !ev.ctrlKey) {
    const k = ev.key.toLowerCase();
    const order = [...all.slice(at + 1), ...all.slice(0, at + 1)];
    const hit = order.find((b) => b.menuItem.label.toLowerCase().startsWith(k));
    if (hit) hotItem(hit);
  } else return;
  ev.preventDefault();
  ev.stopPropagation();
}

// At the pointer: down and to its right, or up or left where there is no
// room. At an element (a button, a row held with a finger): under it, or
// above.
function placeMenu(box, at, touch) {
  box.classList.toggle('touch', touch);
  const w = box.offsetWidth;
  const top = 6 + $('safe-top').offsetHeight;
  const [vw, vh] = [window.innerWidth - 6, window.innerHeight - 6];
  let x = at.x;
  let y = at.y;
  if (at.node) {
    const r = at.node.getBoundingClientRect();
    x = r.left;
    y = r.bottom + 4;
    if (y + box.offsetHeight > vh && r.top - 4 - box.offsetHeight >= top) y = r.top - 4 - box.offsetHeight;
  } else if (x + w > vw) x -= w;
  if (y + box.offsetHeight > vh) y = at.node ? vh - box.offsetHeight : Math.max(vh - box.offsetHeight, y - box.offsetHeight);
  box.style.left = Math.round(Math.max(6, Math.min(x, vw - w))) + 'px';
  box.style.top = Math.round(Math.max(top, y)) + 'px';
}

// Where a right-click's menu opens: the pointer; the row itself when the
// event has no place (a finger held on it: drag.js; a keyboard's menu key).
function menuAt(ev, node) {
  return ev.heldRow || (!ev.clientX && !ev.clientY) ? { node } : { x: ev.clientX + 1, y: ev.clientY + 1 };
}

// Pressing anywhere else closes it, as do scrolling its row away, resizing
// and leaving the window; a press on the page takes the keyboard from the
// chrome, which is how it is noticed here.
document.addEventListener('pointerdown', (ev) => {
  ctxPressed = null;
  if (!ctxMenu) return;
  if (ev.target.closest && ev.target.closest('.ctx-menu')) return;
  // (A left press only: a right-click on the same row opens it anew.)
  if (ctxMenu.from && ev.button === 0 && ctxMenu.from.matches('button') && ctxMenu.from.contains(ev.target)) ctxPressed = ctxMenu.from;
  closeContextMenu();
}, true);
$('side-scroll').addEventListener('scroll', () => closeContextMenu(), { passive: true });
window.addEventListener('resize', () => closeContextMenu());
window.addEventListener('blur', () => { if (ctxMenu) closeContextMenu(true); });

// ---- what each menu holds ------------------------------------------------------

// Send To: the places tabs can go (`sendTargets`, groups.js), a new
// session last.
function sendMenu(what, n = 1) {
  const items = sendTargets().map((t) => ({ label: t.label, icon: t.to === 'new' ? 'plus' : t.to ? 'research' : 'home', run: () => sendTo(t.to, what) }));
  items.splice(-1, 0, '-');
  return { label: n > 1 ? `Send ${n} To` : 'Send To', icon: 'send', items };
}

// Copy Link: the page the tab shows; for a pin or bookmark, the page its
// tab shows now, or its saved address if it has no tab yet.
function itemPageUrl(p) {
  const t = state && state.tabs.find((x) => x.launcher === p.url && x.sheet_over === null);
  return (t && t.url && t.url.full) || p.url;
}
const copyLinkItem = (url) => ({ label: 'Copy Link', icon: 'link', run: () => copyText(url(), 'Link copied.') });

function pinItem(call) {
  if (pins.length >= MAX_PINS) { toast(`Pinned holds up to ${MAX_PINS} sites. Unpin one first.`); return; }
  call().then((ok) => { if (!ok) toast('Already pinned, or nothing to pin yet.'); return Promise.all([loadPins(), loadBookmarks()]); })
    .catch((e) => toast(String(e)));
}

// The menu of a tab, or of every chosen one when it is among them.
function tabMenu(ev, node, t) {
  ev.preventDefault();
  cancelPending();
  const keys = menuTargets('tab', t.id);
  const tabs = keys.map((id) => state.tabs.find((x) => x.id === id)).filter(Boolean);
  const n = tabs.length;
  const one = n === 1 ? tabs[0] : null;
  const url = one && one.url ? one.url.full : '';
  const groupable = tabs.filter((x) => x.launcher === null && !x.saved);
  const movable = groupable.filter((x) => x.sheet_over === null);
  const keepable = one && url && !one.private && one.launcher === null;
  openContextMenu([
    url && copyLinkItem(() => url),
    one && { label: 'Edit…', icon: 'edit', keeps: true, run: () => openEdit({ kind: 'tab', id: one.id }) },
    '-',
    keepable && { label: 'Pin', icon: 'pin', run: () => pinItem(() => T.core.invoke('pin_tab', { tab: one.id, index: pins.length })) },
    keepable && !bookmarks.some((b) => b.url === url) && { label: 'Add Bookmark', icon: 'bookmark', run: () => toggleBookmark(one) },
    groupable.length > 0 && {
      label: n > 1 ? `Group ${groupable.length} Tabs` : 'Add to New Group', icon: 'group', keeps: true, run: () => {
        T.core.invoke('group_tabs', { tabs: groupable.map((x) => x.id), name: '' })
          .then((id) => { clearChosen(); if (id !== null && id !== undefined) renameWhenDrawn('tab', id); })
          .catch((e) => toast(String(e)));
      },
    },
    tabs.some((x) => x.group !== null) && { label: 'Remove from Group', icon: 'ungroup', run: () => invoke('ungroup_tabs', { tabs: tabs.map((x) => x.id) }) },
    movable.length > 0 && sendMenu({ tabs: movable.map((x) => x.id) }, movable.length),
    '-',
    { label: n > 1 ? `Close ${n} Tabs` : 'Close Tab', icon: 'close', run: () => { clearChosen(); invoke('close_tabs', { tabs: tabs.map((x) => x.id) }); } },
  ], menuAt(ev, node), { node, touch: ev.heldRow, label: 'Tab' });
}

function pinMenu(ev, node, p, unpin) {
  ev.preventDefault();
  cancelPending();
  openContextMenu([
    copyLinkItem(() => itemPageUrl(p)),
    { label: 'Edit…', icon: 'edit', keeps: true, run: () => openEdit({ ...p, kind: 'pin' }) },
    // Back to the address it was saved with, in its own tab.
    { label: 'Return to Original Page', icon: 'back', run: () => openLink(p.url, true) },
    '-',
    { label: 'Move to Bookmarks', icon: 'bookmark', run: () => invoke('unpin', { url: p.url, bookmarkIndex: 0 }).then(() => Promise.all([loadPins(), loadBookmarks()])) },
    sendMenu({ urls: [p.url] }),
    '-',
    { label: 'Unpin…', icon: 'unpin', keeps: true, run: unpin },
  ], menuAt(ev, node), { node, touch: ev.heldRow, label: 'Pin' });
}

function bookmarkMenu(ev, node, b) {
  ev.preventDefault();
  cancelPending();
  const keys = menuTargets('bookmark', b.url);
  const items = keys.map((url) => bookmarks.find((x) => x.url === url)).filter(Boolean);
  const n = items.length;
  openContextMenu([
    n === 1 && copyLinkItem(() => itemPageUrl(b)),
    n === 1 && { label: 'Edit…', icon: 'edit', keeps: true, run: () => openEdit({ ...b, kind: 'bookmark' }) },
    n === 1 && { label: 'Return to Original Page', icon: 'back', run: () => openLink(b.url, true) },
    '-',
    n === 1 && { label: 'Move to Pins', icon: 'pin', run: () => pinItem(() => T.core.invoke('pin_bookmark', { url: b.url, index: pins.length })) },
    {
      label: n > 1 ? `Group ${n} Bookmarks` : 'Add to New Group', icon: 'group', keeps: true, run: () => {
        T.core.invoke('group_bookmarks', { urls: items.map((x) => x.url), name: '' })
          .then((id) => { clearChosen(); if (id) renameNewGroup = { kind: 'bookmark', id }; return loadBookmarks(); })
          .catch((e) => toast(String(e)));
      },
    },
    items.some((x) => x.group) && {
      label: 'Remove from Group', icon: 'ungroup', run: async () => {
        for (const x of items.filter((y) => y.group)) await T.core.invoke('move_bookmark', { url: x.url, index: bookmarks.indexOf(x), group: null }).catch(() => {});
        loadBookmarks();
      },
    },
    sendMenu({ urls: items.map((x) => x.url) }, n),
    '-',
    {
      label: n > 1 ? `Remove ${n} Bookmarks` : 'Remove Bookmark', icon: 'trash', danger: true, run: () => {
        clearChosen();
        invoke('remove_bookmarks', { urls: items.map((x) => x.url) }).then(loadBookmarks);
      },
    },
  ], menuAt(ev, node), { node, touch: ev.heldRow, label: 'Bookmark' });
}

// A group heading's menu.
function groupMenu(ev, head, kind, g) {
  ev.preventDefault();
  cancelPending();
  const rename = { label: 'Rename', icon: 'edit', keeps: true, run: () => renameGroup(kind, g.id) };
  let items;
  if (kind === 'tab') {
    const tabs = tabGroupMembers(g.id);
    const priv = tabs.every((id) => (state.tabs.find((t) => t.id === id) || {}).private);
    items = [
      rename,
      { label: 'Ungroup', icon: 'ungroup', run: () => invoke('edit_tab_group', { group: g.id, ungroup: true }) },
      '-',
      !priv && {
        label: 'Move to Bookmarks', icon: 'bookmark', run: () => {
          T.core.invoke('bookmark_tab_group', { group: g.id })
            .then((id) => { if (!id) toast('Nothing to bookmark yet.'); return loadBookmarks(); })
            .catch((e) => toast(String(e)));
        },
      },
      sendMenu({ tabs }, tabs.length),
      '-',
      { label: 'Close Group…', icon: 'close', keeps: true, run: () => removeGroup('tab', g.id) },
    ];
  } else {
    const urls = bookmarkGroupMembers(g.id);
    items = [
      rename,
      { label: 'Ungroup', icon: 'ungroup', run: () => invoke('edit_bookmark_group', { id: g.id, ungroup: true }).then(loadBookmarks) },
      '-',
      sendMenu({ urls }, urls.length),
      '-',
      { label: 'Remove Group…', icon: 'trash', danger: true, keeps: true, run: () => removeGroup('bookmark', g.id) },
    ];
  }
  openContextMenu(items, menuAt(ev, head), { node: head, touch: ev.heldRow, label: g.name });
}
