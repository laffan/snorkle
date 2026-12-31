// Browser chrome (see core.js): AI help in Site Scripts' two boxes (2026-12-31).
'use strict';

// Each box (CSS, JavaScript) has a sparkle in its bottom right corner that
// opens a chat input beside it. What is asked there changes that box only
// (`ai_write_script`): the code is put in the box to be read, and runs only
// once it is saved. Undo takes it back until the box is typed in. The last
// few requests and their notes go along with the next, so a follow-up can
// be short. Model output: `value` and textContent only.
//
// Until then one form above the boxes ("Write with AI") filled both.

const SCRIPT_BOXES = { css: 'CSS', js: 'JavaScript' };
const SCRIPT_TURNS = 6;
const scriptChats = [];

function scriptChat(box) {
  const target = box.dataset.box;
  const name = SCRIPT_BOXES[target];
  const code = box.querySelector('textarea');
  const talk = el('div', 'code-talk');
  const say = el('p', 'code-say small');
  say.setAttribute('role', 'status');
  const undo = el('button', 'linkbtn', 'Undo');
  undo.type = 'button';
  const row = el('div', 'code-row');
  const form = el('form', 'code-form');
  const input = el('textarea');
  input.rows = 1;
  input.placeholder = 'Describe a change';
  input.setAttribute('aria-label', `Describe a change to the ${name}`);
  input.setAttribute('autocapitalize', 'sentences');
  const send = el('button', 'code-send', '↑');
  send.type = 'submit';
  send.title = 'Send';
  send.setAttribute('aria-label', 'Send');
  form.append(input, send);
  const connect = el('button', 'button code-connect', 'Set Up an AI Service…');
  connect.type = 'button';
  const toggle = el('button', 'icon code-ai');
  toggle.type = 'button';
  toggle.appendChild($('ai-btn').querySelector('svg').cloneNode(true));
  row.append(form, connect, toggle);
  talk.append(say, undo);
  box.append(talk, row);

  let open = false;
  let asked = 0; // the request whose reply is awaited, or 0
  let last = 0;
  let before = null; // what Undo puts back
  let turns = [];

  function render(text) {
    if (text !== undefined) say.textContent = text;
    const ready = !!useChoice('scripts');
    box.classList.toggle('open', open);
    form.hidden = !open || !ready;
    connect.hidden = !open || ready;
    talk.hidden = !open || !say.textContent;
    undo.hidden = before === null;
    toggle.title = open ? 'Close AI help' : `AI help with the ${name}`;
    toggle.setAttribute('aria-label', toggle.title);
    toggle.setAttribute('aria-expanded', String(open));
    // Not typed in while its new contents are on their way.
    code.readOnly = !!asked;
    box.classList.toggle('busy', !!asked);
    send.disabled = !!asked || !input.value.trim();
    grow();
  }
  // As tall as its words, up to about five lines.
  function grow() {
    if (form.hidden) return;
    input.style.height = 'auto';
    input.style.height = Math.min(input.scrollHeight, 104) + 'px';
  }
  function setOpen(on) {
    open = on;
    render();
    if (on && !form.hidden) focusInput(input);
    if (on) show();
  }
  // The panel scrolls so far that the chat is in view.
  function show() { row.scrollIntoView({ block: 'nearest' }); }
  function ask() {
    const use = useChoice('scripts');
    const request = input.value.trim();
    if (asked || !request) return;
    if (!use) { render(); return; }
    const mine = asked = ++last;
    before = null;
    render(`Asking ${AI_LABEL[use.p]}…`);
    show();
    T.core.invoke('ai_write_script', {
      provider: use.p, model: use.id, domain: $('se-domain').value, css: $('se-css').value, js: $('se-js').value,
      target, prompt: request, earlier: turns,
    })
      .then((d) => {
        loadUsage();
        if (asked !== mine) return;
        asked = 0;
        turns = [...turns, { request, note: d.note }].slice(-SCRIPT_TURNS);
        input.value = '';
        const changed = typeof d.code === 'string' && d.code !== code.value;
        if (changed) {
          before = code.value;
          code.value = d.code;
        }
        render(changed ? `${d.note} Not saved yet.`.trim() : d.note || 'Nothing to change.');
        if (open) show();
      })
      .catch((e) => {
        if (asked !== mine) return;
        asked = 0;
        render(String(e));
        if (open) show();
      });
  }

  toggle.addEventListener('click', () => setOpen(!open));
  form.addEventListener('submit', (ev) => { ev.preventDefault(); ask(); });
  input.addEventListener('input', () => render());
  input.addEventListener('keydown', (ev) => {
    if (ev.key === 'Enter' && !ev.shiftKey && !ev.isComposing) { ev.preventDefault(); ask(); }
    // The chat closes, not the panel.
    else if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); setOpen(false); toggle.focus({ preventScroll: true }); }
  });
  connect.addEventListener('click', () => setModal(true, 'ai'));
  undo.addEventListener('click', () => {
    if (before === null) return;
    code.value = before;
    before = null;
    render('Put back as it was.');
  });
  // Typed in since: Undo would take that away too.
  code.addEventListener('input', () => { if (before !== null) { before = null; render(); } });

  return {
    render: () => render(),
    // Another script in the editor: nothing asked, no reply awaited.
    reset() {
      asked = 0;
      before = null;
      turns = [];
      open = false;
      input.value = '';
      render('');
    },
  };
}

function renderScriptChats() { for (const c of scriptChats) c.render(); }
function resetScriptChats() { for (const c of scriptChats) c.reset(); }

document.querySelectorAll('.code-box').forEach((box) => scriptChats.push(scriptChat(box)));
resetScriptChats();
