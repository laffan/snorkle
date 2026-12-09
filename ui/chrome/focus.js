// Browser chrome (see core.js): focus mode and its list, Focus Blocked.
'use strict';

// ---- Focus mode (owner request 2026-12-08) ---------------------------------
//
// A second block list, Focus Blocked, whose sites are blocked only while
// focus mode is on: for a time (hours and minutes) or until a time of day,
// at most 12 hours ahead. The core keeps the list and the end
// (`snorkle_core::blocklist`), ends it on time and refuses what is not
// allowed; here are its parts of the chrome:
// - Menu → Start Focus Mode… (Focus Mode Until 3:45 PM… while it is on):
//   the modal below, to start it, extend it or end it early;
// - ⋯ → Focus Block This Site: adds the site and its subdomains;
// - Settings → Blocked → Focus Blocked: the list, as the main one (adding is
//   free; while focus mode is on, changing, removing and ending it early
//   mean typing out the passage: settings.js, `openUnblock`).
// Built here rather than in index.html (the 700-line rule); every string
// shown is set with textContent.

let focusEndTimer = 0;

function focusOn() {
  return !!(blocked.focus_until_ms && blocked.focus_until_ms > Date.now());
}

function loadFocus() {
  return T.core.invoke('get_blocked').then((b) => { blocked = b; renderBlocked(); return b; }).catch((e) => { toast(String(e)); });
}

// The menu's label, Settings' section and the modal, from `blocked`.
// Called by renderBlocked (settings.js).
function renderFocus() {
  const on = focusOn();
  $('menu-focus').textContent = on ? `Focus Mode Until ${focusTime(blocked.focus_until_ms)}…` : 'Start Focus Mode…';
  // Ask again just after it ends (the core ends it; this updates the labels).
  clearTimeout(focusEndTimer);
  if (on) focusEndTimer = setTimeout(loadFocus, Math.min(blocked.focus_until_ms - Date.now() + 1500, 2 ** 31 - 1));
  renderFocusSection();
  if (focusModalOpen()) renderFocusModal();
  markFocusBlocked();
}

// ---- Settings → Blocked → Focus Blocked --------------------------------------

const focusSection = (() => {
  const panel = document.querySelector('section[data-panel="blocked"]');
  const head = el('h3', 'settings-sub', 'Focus Blocked');
  const note = el('p', 'muted small', 'Blocked only while focus mode is on (Menu → Start Focus Mode…), for up to 12 hours. Patterns work as above. Adding is immediate; while focus mode is on, changing or removing a pattern, or ending it early, means typing out the passage.');
  const status = el('div', 'option focus-status');
  const statusText = el('div', 'option-title');
  const statusBtn = el('button', 'button');
  const endBtn = el('button', 'button');
  endBtn.textContent = 'End Early…';
  status.append(statusText, endBtn, statusBtn);
  const add = el('div', 'blocked-add');
  const input = el('input');
  Object.assign(input, { type: 'text', autocomplete: 'off', spellcheck: false, maxLength: 300, placeholder: 'reddit\\.com' });
  input.setAttribute('autocapitalize', 'off');
  input.setAttribute('autocorrect', 'off');
  input.setAttribute('enterkeyhint', 'done');
  input.setAttribute('aria-label', 'Address pattern to block during focus mode');
  const addBtn = el('button', 'button primary', 'Add');
  add.append(input, addBtn);
  const msg = el('div', 'muted small blocked-msg');
  msg.setAttribute('role', 'status');
  const list = el('ul', 'list blocked-list');
  // After the main list and its message.
  panel.append(head, note, status, add, msg, list);

  const addPattern = () => {
    const pattern = input.value.trim();
    if (!pattern) return;
    T.core.invoke('add_focus_blocked', { pattern })
      .then((b) => { blocked = b; input.value = ''; msg.textContent = ''; renderBlocked(); })
      .catch((e) => { msg.textContent = String(e); });
  };
  addBtn.addEventListener('click', addPattern);
  input.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); addPattern(); } });
  input.addEventListener('input', () => { msg.textContent = ''; });
  statusBtn.addEventListener('click', () => openFocusModal());
  endBtn.addEventListener('click', () => endFocusEarly());
  return { statusText, statusBtn, endBtn, list };
})();

function renderFocusSection() {
  const { statusText, statusBtn, endBtn, list } = focusSection;
  const on = focusOn();
  statusText.textContent = on ? `Focus mode is on until ${focusTime(blocked.focus_until_ms)}.` : 'Focus mode is off.';
  statusBtn.textContent = on ? 'Extend…' : 'Start…';
  endBtn.hidden = !on;
  list.replaceChildren();
  if (!blocked.focus_patterns.length) list.append(el('li', 'empty muted small', 'Nothing is focus blocked.'));
  for (const p of blocked.focus_patterns) {
    const li = el('li');
    li.append(el('span', 'pattern mono-inline', p));
    const edit = el('button', 'button blocked-edit', 'Edit…');
    edit.setAttribute('aria-label', `Edit or remove ${p}`);
    edit.addEventListener('click', () => loadFocus().then(() => openUnblock(p, 'focus')));
    li.append(edit);
    list.append(li);
  }
}

function endFocusEarly() {
  closeFocusModal();
  loadFocus().then(() => {
    if (focusOn()) openUnblock(`on until ${focusTime(blocked.focus_until_ms)}`, 'end-focus');
  });
}

// ---- the modal: for how long, or until when ----------------------------------

const focusModal = (() => {
  const backdrop = el('div', 'backdrop');
  backdrop.id = 'focus-modal';
  backdrop.hidden = true;
  const box = el('div', 'modal focus-modal');
  box.setAttribute('role', 'dialog');
  box.setAttribute('aria-modal', 'true');
  box.setAttribute('aria-labelledby', 'focus-title');
  const head = el('div', 'modal-head');
  const title = el('h1', '', 'Focus Mode');
  title.id = 'focus-title';
  head.append(title);
  const state = el('p', 'muted small');
  const seg = el('div', 'seg focus-seg');
  seg.setAttribute('role', 'group');
  seg.setAttribute('aria-label', 'How to set the end');
  const forBtn = el('button', '', 'For');
  const untilBtn = el('button', '', 'Until');
  seg.append(forBtn, untilBtn);

  const num = (label, min, max) => {
    const i = el('input', 'focus-num');
    Object.assign(i, { type: 'text', inputMode: 'numeric', autocomplete: 'off', maxLength: 2 });
    i.dataset.min = String(min);
    i.dataset.max = String(max);
    i.setAttribute('aria-label', label);
    return i;
  };
  const hours = num('Hours', 0, 12);
  const minutes = num('Minutes', 0, 59);
  minutes.placeholder = '0';
  const forRow = el('div', 'focus-row');
  forRow.append(hours, el('span', '', 'hours'), minutes, el('span', '', 'minutes'));

  const clockH = num('Hour', 1, 12);
  const clockM = num('Minute', 0, 59);
  const ampm = el('div', 'seg');
  ampm.setAttribute('role', 'group');
  ampm.setAttribute('aria-label', 'AM or PM');
  const am = el('button', '', 'AM');
  const pm = el('button', '', 'PM');
  ampm.append(am, pm);
  const untilRow = el('div', 'focus-row');
  untilRow.append(clockH, el('span', 'focus-colon', ':'), clockM, ampm);

  const ends = el('p', 'focus-ends');
  ends.setAttribute('aria-live', 'polite');
  const warn = el('p', 'muted small');
  const msg = el('p', 'muted small blocked-msg');
  msg.setAttribute('role', 'status');
  const actions = el('div', 'actions');
  const endBtn = el('button', 'button', 'End Early…');
  const cancel = el('button', 'button', 'Cancel');
  const go = el('button', 'button primary', 'Start');
  actions.append(endBtn, el('span', 'spacer'), cancel, go);
  box.append(head, state, seg, forRow, untilRow, ends, warn, msg, actions);
  backdrop.append(box);
  document.body.append(backdrop);

  const m = { backdrop, state, forBtn, untilBtn, forRow, untilRow, hours, minutes, clockH, clockM, amBtn: am, pmBtn: pm, ends, warn, msg, endBtn, go, mode: 'for', pm: false };
  const setMode = (mode) => { m.mode = mode; renderFocusModal(); (mode === 'for' ? hours : clockH).focus(); };
  forBtn.addEventListener('click', () => setMode('for'));
  untilBtn.addEventListener('click', () => setMode('until'));
  am.addEventListener('click', () => { m.pm = false; renderFocusModal(); });
  pm.addEventListener('click', () => { m.pm = true; renderFocusModal(); });
  for (const i of [hours, minutes, clockH, clockM]) {
    i.addEventListener('input', () => {
      const digits = i.value.replace(/\D/g, '').slice(0, 2);
      if (digits !== i.value) i.value = digits;
      m.msg.textContent = '';
      renderFocusModal();
    });
    i.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { ev.preventDefault(); startFocus(); } });
  }
  cancel.addEventListener('click', () => closeFocusModal());
  go.addEventListener('click', () => startFocus());
  endBtn.addEventListener('click', () => endFocusEarly());
  backdrop.addEventListener('pointerdown', (ev) => { if (ev.target === backdrop) closeFocusModal(); });
  return m;
})();

function focusModalOpen() { return !focusModal.backdrop.hidden; }

function openFocusModal() {
  closeMenu();
  if (modalOpen) setModal(false);
  const m = focusModal;
  m.msg.textContent = '';
  // From the last choice, or an hour.
  const last = pref('focusLast') || '';
  const [h, mi] = /^\d+:\d+$/.test(last) ? last.split(':') : ['1', '0'];
  m.hours.value = h;
  m.minutes.value = mi === '0' ? '' : mi;
  // Until: the next full hour after an hour from now.
  const at = new Date(Date.now() + 3600000);
  const h24 = at.getMinutes() ? (at.getHours() + 1) % 24 : at.getHours();
  m.clockH.value = String(h24 % 12 || 12);
  m.clockM.value = '00';
  m.pm = h24 >= 12;
  m.backdrop.hidden = false;
  renderFocusModal();
  reportLayout();
  (m.mode === 'for' ? m.hours : m.clockH).focus();
  loadFocus();
}

function closeFocusModal() {
  if (!focusModalOpen()) return;
  focusModal.backdrop.hidden = true;
  reportLayout();
}

const clampField = (i) => {
  if (i.value === '') return 0;
  const n = parseInt(i.value, 10);
  return Number.isFinite(n) ? n : NaN;
};

// The end chosen (ms since the epoch), or a reason it cannot be used.
function focusChoice() {
  const m = focusModal;
  const now = Date.now();
  const max = blocked.max_focus_ms || 12 * 3600000;
  if (m.mode === 'for') {
    const h = clampField(m.hours);
    const mi = clampField(m.minutes);
    if (!(h >= 0 && h <= 12 && mi >= 0 && mi <= 59)) return { error: 'Hours from 0 to 12, minutes from 0 to 59.' };
    const ms = (h * 60 + mi) * 60000;
    if (ms < 60000) return { error: 'Choose at least a minute.' };
    if (ms > max) return { error: 'Focus mode lasts at most 12 hours.' };
    return { until: now + ms, last: `${h}:${mi}` };
  }
  const h = parseInt(m.clockH.value, 10);
  const mi = m.clockM.value === '' ? 0 : parseInt(m.clockM.value, 10);
  if (!(h >= 1 && h <= 12 && mi >= 0 && mi <= 59)) return { error: 'Enter a time such as 3:30.' };
  const d = new Date(now);
  d.setHours((h % 12) + (m.pm ? 12 : 0), mi, 0, 0);
  // The next time the clock shows it: today, or tomorrow.
  if (d.getTime() <= now) d.setDate(d.getDate() + 1);
  const until = d.getTime();
  if (until - now < 60000) return { error: 'Choose a time at least a minute away.' };
  if (until - now > max) return { error: 'That is more than 12 hours away.' };
  return { until };
}

function renderFocusModal() {
  const m = focusModal;
  const on = focusOn();
  m.state.textContent = on
    ? `On until ${focusTime(blocked.focus_until_ms)}. It can be extended; ending it early means typing out the passage.`
    : 'Sites in Focus Blocked (Settings → Blocked) do not open until it ends: at most 12 hours from now.';
  m.forBtn.setAttribute('aria-pressed', String(m.mode === 'for'));
  m.untilBtn.setAttribute('aria-pressed', String(m.mode === 'until'));
  m.forRow.hidden = m.mode !== 'for';
  m.untilRow.hidden = m.mode !== 'until';
  m.amBtn.setAttribute('aria-pressed', String(!m.pm));
  m.pmBtn.setAttribute('aria-pressed', String(m.pm));
  const c = focusChoice();
  const shorter = on && c.until && c.until < blocked.focus_until_ms;
  m.ends.textContent = c.error ? c.error
    : shorter ? `That ends before ${focusTime(blocked.focus_until_ms)}: focus mode can only be extended.`
    : `Ends at ${focusTime(c.until)}.`;
  m.ends.classList.toggle('bad', !!(c.error || shorter));
  m.warn.textContent = blocked.focus_patterns.length ? ''
    : 'Focus Blocked is empty: add sites with ⋯ → Focus Block This Site, or in Settings → Blocked.';
  m.go.textContent = on ? 'Extend' : 'Start';
  m.go.disabled = !!(c.error || shorter);
  m.endBtn.hidden = !on;
}

function startFocus() {
  const c = focusChoice();
  if (c.error) { focusModal.msg.textContent = c.error; return; }
  T.core.invoke('start_focus', { untilMs: c.until })
    .then((b) => {
      blocked = b;
      if (c.last) setPref('focusLast', c.last);
      closeFocusModal();
      renderBlocked();
      toast(`Focus mode is on until ${focusTime(b.focus_until_ms)}.`);
    })
    .catch((e) => { focusModal.msg.textContent = String(e); });
}

// ---- the menus ------------------------------------------------------------------

$('menu-focus').addEventListener('click', () => openFocusModal());

// ⋯ → Focus Block This Site: added at once; while focus mode is on it is
// blocked at once too (and only the passage undoes that), so asked first.
$('focus-block-site').addEventListener('click', withTab((t) => {
  setActions(false);
  const site = t.adblock && t.adblock.site;
  if (!site) return;
  const add = () => T.core.invoke('focus_block_site', { tab: t.id })
    .then(() => { toast(focusOn() ? `Blocked ${site} until ${focusTime(blocked.focus_until_ms)}.` : `${site} is blocked while focus mode is on.`); return loadFocus(); })
    .catch((e) => toast(String(e)));
  if (!focusOn()) { add(); return; }
  askConfirm(`Block ${site} until focus mode ends (${focusTime(blocked.focus_until_ms)})? Unblocking it earlier means typing out a passage.`, 'Block', null, add);
}));

// The menu shows whether it is on; asked at launch and when the menu opens.
$('menu').addEventListener('click', () => loadFocus());
loadFocus();

// ---- pins and bookmarks while focus mode is on -------------------------------
//
// Owner request 2026-12-09: a pin or bookmark whose address focus mode
// blocks is greyed out and cannot be opened until it ends (the core says
// which: `focus_blocked`, so the matching stays in Rust). Its item menu
// still opens (right-click), to edit, unpin or remove it. Called after the
// pins and bookmarks are drawn (items.js) and whenever the lists or focus
// mode change (renderFocus).
let focusMarkGeneration = 0;
function markFocusBlocked() {
  const generation = ++focusMarkGeneration;
  const nodes = [...document.querySelectorAll('#pins .pin[data-url], #bookmarks .bm[data-url]')];
  const mark = (node, on) => {
    if (node.classList.contains('focus-blocked') === on) return;
    node.classList.toggle('focus-blocked', on);
    const open = node.querySelector(':scope > button.open');
    if (open) open.disabled = on;
    const name = node.title || (open && open.title) || 'This page';
    if (on) { node.dataset.title = node.title; node.title = `${name} is blocked during focus mode`; }
    else if (node.dataset.title !== undefined) { node.title = node.dataset.title; delete node.dataset.title; }
  };
  if (!focusOn() || !nodes.length) { for (const n of nodes) mark(n, false); return; }
  T.core.invoke('focus_blocked', { urls: nodes.map((n) => n.dataset.url) }).then((hits) => {
    if (generation !== focusMarkGeneration) return;
    nodes.forEach((n, i) => mark(n, !!(hits && hits[i])));
  }).catch(() => {});
}
