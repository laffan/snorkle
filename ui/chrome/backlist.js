// Browser chrome (see core.js): holding Back lists the tab's earlier pages.
'use strict';

// ---- Back's list (owner request 2026-12-08) --------------------------------
//
// Holding the back button (or right-clicking it) lists the tab's 15 most
// recent earlier pages, nearest first, from WebKit's back list (Rust:
// `back_list`; titles cleaned there, hosts in display form, set here with
// textContent). Choosing one goes that many steps back (`go_back_by`),
// through the navigation policy and the block lists like Back.

const BACK_HOLD_MS = 450;
let backPress = null;
let backListTab = null;

function backPopOpen() { return !$('back-pop').hidden; }

function closeBackPop() {
  if (!backPopOpen()) return;
  $('back-pop').hidden = true;
  backListTab = null;
  syncMenuOpen();
  reportLayout();
}

function openBackPop() {
  const t = activeTab();
  if (!t) return;
  const tab = t.id;
  T.core.invoke('back_list', { tab }).then((entries) => {
    const now = activeTab();
    if (!now || now.id !== tab) return;
    const pop = $('back-pop');
    pop.replaceChildren();
    if (!entries.length) {
      pop.append(el('div', 'empty', 'No earlier pages in this tab.'));
    }
    entries.forEach((e, i) => {
      const b = el('button');
      b.setAttribute('role', 'menuitem');
      const title = (e.title || '').trim();
      b.append(el('span', 'label', title || e.host || 'Untitled'));
      if (title && e.host) b.append(el('span', 'state', e.host));
      b.addEventListener('click', () => {
        closeBackPop();
        invoke('go_back_by', { tab, steps: i + 1 });
      });
      pop.append(b);
    });
    closeMenu();
    setActions(false);
    backListTab = tab;
    pop.hidden = false;
    syncMenuOpen();
    reportLayout();
    const first = pop.querySelector('button');
    if (first && document.activeElement === $('back')) first.focus();
  }).catch((e) => toast(String(e)));
}

// Whether the click that ends a hold should be ignored (the hold acted).
function backHeld() {
  const held = !!(backPress && backPress.fired);
  backPress = null;
  return held;
}

{
  const btn = $('back');
  btn.addEventListener('pointerdown', (ev) => {
    if (ev.button > 0) return;
    if (backPress) clearTimeout(backPress.timer);
    const press = { fired: false, timer: 0 };
    press.timer = setTimeout(() => { press.fired = true; openBackPop(); }, BACK_HOLD_MS);
    backPress = press;
  });
  const cancel = () => { if (backPress) clearTimeout(backPress.timer); };
  btn.addEventListener('pointerup', cancel);
  btn.addEventListener('pointerleave', cancel);
  btn.addEventListener('pointercancel', cancel);
  btn.addEventListener('contextmenu', (ev) => {
    ev.preventDefault();
    cancel();
    if (backPress) backPress.fired = true;
    openBackPop();
  });
}
