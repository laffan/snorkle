// Browser chrome (see core.js): pages' JavaScript dialogs.

// `alert`, `confirm` and `prompt` (2026-11-30, channel C26; before, they
// were suppressed with a note). The page waits while the chrome asks, in
// its confirmation above the pill: a hole, so the page cannot draw over or
// under it. The dialog names the site of the frame that asks (from WebKit,
// not the page) and shows the page's text, cleaned in Rust, as text only.
// One at a time, and only for the tab in front: a dialog of another tab
// waits until that tab is chosen, and choosing another tab puts the one
// shown back in the queue (with what was typed). Escape or Cancel answers
// Cancel (an alert has OK only). From a page's second dialog on, Block
// Dialogs answers Cancel to it, and to the page's later ones until the tab
// loads another page.
const pageDialogs = [];
// Dialogs shown per tab and page (`${tab} ${address}`), for Block Dialogs.
const dialogCounts = new Map();

function nextPageDialog() {
  if (!state) return;
  for (let i = pageDialogs.length - 1; i >= 0; i--) {
    if (!state.tabs.some((t) => t.id === pageDialogs[i].tab)) pageDialogs.splice(i, 1);
  }
  if (confirmAction) return;
  const d = pageDialogs.find((x) => x.tab === state.active || x.tab === state.sheet);
  if (d) showPageDialog(d);
}

function answerPageDialog(d, ok) {
  const i = pageDialogs.indexOf(d);
  if (i < 0) return;
  pageDialogs.splice(i, 1);
  const text = d.kind === 'prompt' && ok ? String(d.text !== undefined ? d.text : d.def) : null;
  T.core.invoke('answer_page_dialog', { ask: d.ask, ok, text }).catch(() => {});
  setTimeout(nextPageDialog, 0);
}

// Cancel to this one and to every other the page has waiting, once the
// app has the tab's page blocked (so none slips in between).
function blockPageDialogs(d) {
  const answerAll = () => { for (const x of pageDialogs.filter((x) => x.tab === d.tab)) answerPageDialog(x, false); };
  T.core.invoke('block_page_dialogs', { tab: d.tab }).catch(() => {}).finally(answerAll);
}

function showPageDialog(d) {
  const t = state.tabs.find((x) => x.id === d.tab);
  if (!d.counted) {
    const key = `${d.tab} ${t && t.url ? t.url.full : ''}`;
    d.nth = (dialogCounts.get(key) || 0) + 1;
    dialogCounts.set(key, d.nth);
    d.counted = true;
  }
  const block = d.nth > 1 ? { label: 'Block Dialogs', run: () => blockPageDialogs(d) } : null;
  askConfirm('', 'OK', d.tab, () => answerPageDialog(d, true), block, { cancel: () => answerPageDialog(d, false), dialog: d });
  $('confirm-pop').classList.add('page-dialog');
  const who = document.createElement('span');
  who.className = 'dialog-from';
  const site = d.from || 'This page';
  who.textContent = d.frame
    ? (d.from ? `${d.from}, in a frame inside this page, says:` : 'A frame inside this page says:')
    : `${site} says:`;
  const message = document.createElement('span');
  message.className = 'dialog-message';
  message.textContent = d.message;
  $('confirm-text').replaceChildren(who, message);
  $('confirm-cancel').textContent = 'Cancel';
  $('confirm-cancel').hidden = d.kind === 'alert';
  const input = $('confirm-input');
  input.hidden = d.kind !== 'prompt';
  if (d.kind === 'prompt') {
    input.value = d.text !== undefined ? d.text : d.def;
    focusInput(input, true);
  } else {
    focusInput($('confirm-ok'));
  }
  reportLayout();
}

$('confirm-input').addEventListener('input', () => {
  if (confirmAction && confirmAction.dialog) confirmAction.dialog.text = $('confirm-input').value;
});
$('confirm-input').addEventListener('keydown', (ev) => {
  if (ev.key === 'Enter' && !ev.isComposing && confirmAction) { ev.preventDefault(); confirmAction.run(); }
  else if (ev.key === 'Escape' && confirmAction) { ev.preventDefault(); ev.stopPropagation(); closeConfirm(); }
});

T.event.listen('page_dialog', (e) => {
  const p = e.payload || {};
  if (!['alert', 'confirm', 'prompt'].includes(p.kind) || typeof p.ask !== 'number') return;
  pageDialogs.push({
    ask: p.ask,
    tab: p.tab,
    kind: p.kind,
    from: String(p.from || ''),
    frame: !!p.frame,
    message: String(p.message || ''),
    def: String(p.default || ''),
  });
  nextPageDialog();
});
// The host answered it itself (the tab navigated, its page went).
T.event.listen('page_dialog_closed', (e) => {
  const i = pageDialogs.findIndex((x) => x.ask === e.payload);
  if (i < 0) return;
  const [d] = pageDialogs.splice(i, 1);
  if (confirmAction && confirmAction.dialog === d) closeConfirm(false);
  nextPageDialog();
});
