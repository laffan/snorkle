// Browser chrome (see core.js): a page behind new tabs (owner request
// 2026-12-06). Settings → General → New tab: Page behind new tabs (off by
// default), its address (blank: the default page, the Public Domain Image
// Archive's infinite view, which Rust holds, since the chrome names no
// remote addresses) and Darken images (images dark and in black and white
// until pointed at). Remembered here, sent at launch (`set_backdrop`; the
// core's browser/backdrop.rs shows the page and keeps it there). The rows
// are built here rather than in index.html (the 700-line rule).
'use strict';

function backdropPrefs() {
  return {
    on: pref('backdrop') === '1',
    url: pref('backdropUrl') || '',
    dim: pref('backdropDim') === '1',
  };
}
// The address in effect, as Rust last reported it (for the field).
let backdropShown = '';

// An option row as Settings draws them: title and note, then a control.
function backdropOption(title, note, control, id) {
  const row = el('div', 'option');
  const words = el('div');
  const label = el('label', 'option-title', title);
  label.htmlFor = id;
  words.append(label, el('div', 'muted small', note));
  control.id = id;
  row.append(words, control);
  return row;
}

function backdropCheck() {
  const c = el('input', 'option-check');
  c.type = 'checkbox';
  return c;
}

const backdropOn = backdropCheck();
const backdropDim = backdropCheck();
const backdropUrl = el('input', 'backdrop-url');
backdropUrl.type = 'url';
backdropUrl.inputMode = 'url';
backdropUrl.autocomplete = 'off';
backdropUrl.spellcheck = false;
backdropUrl.maxLength = 2048;
backdropUrl.enterKeyHint = 'done';
backdropUrl.setAttribute('autocapitalize', 'off');
backdropUrl.setAttribute('autocorrect', 'off');
const backdropMsg = el('div', 'muted small backdrop-msg');
backdropMsg.setAttribute('role', 'status');

(() => {
  const layout = [...document.querySelectorAll('section[data-panel="general"] > .settings-sub')].find((h) => h.textContent === 'Layout');
  if (!layout) return;
  const urlRow = backdropOption('Page', 'The address of the page shown behind new tabs.', backdropUrl, 'backdrop-url');
  urlRow.classList.add('backdrop-url-row');
  urlRow.firstChild.appendChild(backdropMsg);
  layout.before(
    el('h3', 'settings-sub', 'New tab'),
    backdropOption('Page behind new tabs',
      'A web page fills a new tab behind its search field. Links you follow on it open in that tab. Not shown in private tabs.',
      backdropOn, 'backdrop-on'),
    urlRow,
    backdropOption('Darken images',
      'Images on that page are dark and in black and white until you point at them.',
      backdropDim, 'backdrop-dim'),
  );
})();

function renderBackdropSettings() {
  const p = backdropPrefs();
  backdropOn.checked = p.on;
  backdropDim.checked = p.dim;
  if (document.activeElement !== backdropUrl) backdropUrl.value = p.url || backdropShown;
  for (const c of [backdropUrl, backdropDim]) c.closest('.option').classList.toggle('disabled', !p.on);
  backdropUrl.disabled = backdropDim.disabled = !p.on;
}

function applyBackdrop() {
  const p = backdropPrefs();
  renderBackdropSettings();
  return T.core.invoke('set_backdrop', { on: p.on, url: p.url || null, dim: p.dim }).then((shown) => {
    backdropShown = shown;
    renderBackdropSettings();
  });
}

applyBackdrop().catch(() => {});
backdropOn.addEventListener('change', () => {
  setPref('backdrop', backdropOn.checked ? '1' : '0');
  backdropMsg.textContent = '';
  applyBackdrop().catch((e) => { backdropMsg.textContent = String(e); });
});
backdropDim.addEventListener('change', () => {
  setPref('backdropDim', backdropDim.checked ? '1' : '0');
  applyBackdrop().catch((e) => { backdropMsg.textContent = String(e); });
});
// A new address is kept once Rust accepts it; blank goes back to the
// default page.
function commitBackdropUrl() {
  const before = backdropPrefs().url;
  const typed = backdropUrl.value.trim();
  if (typed === before || (typed === backdropShown && !before)) {
    backdropUrl.value = before || backdropShown;
    backdropMsg.textContent = '';
    return;
  }
  setPref('backdropUrl', typed);
  applyBackdrop().then(() => {
    backdropMsg.textContent = '';
  }).catch((e) => {
    setPref('backdropUrl', before);
    backdropMsg.textContent = String(e);
    applyBackdrop().catch(() => {});
  });
}
backdropUrl.addEventListener('change', commitBackdropUrl);
backdropUrl.addEventListener('keydown', (ev) => {
  ev.stopPropagation();
  if (ev.key === 'Enter' && !ev.isComposing) { ev.preventDefault(); backdropUrl.blur(); }
  else if (ev.key === 'Escape') { ev.preventDefault(); backdropUrl.value = backdropPrefs().url || backdropShown; backdropUrl.blur(); }
});

// While the page is on screen behind a start page (`state.backdrop`), the
// start page's field, its rows and the definition card are cut out of it
// (layout.js, floatingHoles), as the pill is out of pages. They change
// size as rows come and go: the cut-outs follow.
function backdropHoleElements() {
  if (!startShown || !state || !state.backdrop) return [];
  return ['palette-input', 'palette-list', 'define-card'].map($).filter((e) => !e.hidden);
}
if (window.ResizeObserver) {
  const watch = new ResizeObserver(() => { if (state && state.backdrop) reportLayout(); });
  for (const id of ['palette-input', 'palette-list', 'define-card']) watch.observe($(id));
}
