// Browser chrome (see core.js): AI help in Site Scripts' two boxes (2026-12-31).
'use strict';

// Each box (CSS, JavaScript) has a sparkle in its bottom right corner that
// opens a chat input beside it. What is asked there changes that box only:
// the code is put in the box to be read, and runs only once it is saved.
// Undo takes it back until the box is typed in. The last few requests and
// their notes go along with the next, so a follow-up can be short. Model
// output: `value` and textContent only.
//
// The model can be shown the page on screen, if it is of the script's site.
// That takes a yes each time: `ai_ask_script` reads the page (which stays in
// the app) and says how many tokens it is and about what it would cost, and
// only the answer to that question sends anything (`ai_write_script`).

const SCRIPT_BOXES = { css: 'CSS', js: 'JavaScript' };
const SCRIPT_TURNS = 6;
const scriptChats = [];

// Estimates are no more exact than this: two digits, then noughts.
function aboutTokens(n) {
  const unit = 10 ** Math.max(0, Math.floor(Math.log10(Math.max(n, 1))) - 1);
  return (Math.round(n / unit) * unit).toLocaleString();
}
function aboutMoney(micros) { return micros < 10000 ? 'less than $0.01' : `about ${money(micros)}`; }
function estimateText(e, model) {
  const tokens = `About ${aboutTokens(e.input)} tokens to read and ${aboutTokens(e.output)} to write`;
  return priced(e.cost_micros) ? `${tokens}: ${aboutMoney(e.cost_micros)} with ${model}.` : `${tokens}. The price of ${model} isn’t known here.`;
}
function priced(v) { return v !== null && v !== undefined; }

function scriptChat(box) {
  const target = box.dataset.box;
  const name = SCRIPT_BOXES[target];
  const code = box.querySelector('textarea');
  const talk = el('div', 'code-talk');
  const said = el('div', 'code-said small');
  const say = el('p', 'code-say');
  say.setAttribute('role', 'status');
  const warn = el('p', 'code-warn', 'It sends, loads or reads data in a way the code before didn’t. Look at that part before you save.');
  const used = el('p', 'code-used muted');
  said.append(say, warn, used);
  const undo = el('button', 'linkbtn', 'Undo');
  undo.type = 'button';
  // The question before anything is sent.
  const confirm = el('div', 'code-confirm small');
  confirm.tabIndex = -1;
  confirm.setAttribute('role', 'group');
  const question = el('p', 'code-question');
  const cost = el('p', 'code-cost muted');
  question.id = `ask-${target}`;
  cost.id = `cost-${target}`;
  confirm.setAttribute('aria-labelledby', question.id);
  confirm.setAttribute('aria-describedby', cost.id);
  const answers = el('div', 'code-answers');
  const answer = (label, cls, act) => {
    const b = el('button', cls, label);
    b.type = 'button';
    b.addEventListener('click', act);
    answers.appendChild(b);
    return b;
  };
  const withPage = answer('Send Page', 'button primary', () => write(true));
  const withoutPage = answer('Without Page', 'button', () => write(false));
  answer('Cancel', 'button', () => cancel(true));
  confirm.append(question, cost, answers);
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
  talk.append(said, undo);
  box.append(talk, confirm, row);

  let open = false;
  let asked = 0; // the request being read, asked about or sent, or 0
  let last = 0;
  let reading = false; // the page, for that request
  let held = null; // the question on show: { id, use, request }
  let before = null; // what Undo puts back
  let turns = [];

  function render(text, reply) {
    if (text !== undefined) {
      say.textContent = text;
      warn.hidden = !(reply && reply.reaches_out);
      const tokens = reply ? reply.input + reply.output : 0;
      used.textContent = tokens ? `Used ${tokens.toLocaleString()} tokens, ${priced(reply.cost_micros) ? aboutMoney(reply.cost_micros) : 'price unknown'}.` : '';
      used.hidden = !used.textContent;
    }
    const ready = !!useChoice('scripts');
    box.classList.toggle('open', open);
    form.hidden = !open || !ready;
    connect.hidden = !open || ready;
    confirm.hidden = !open || !held;
    talk.hidden = !open || !!held || !say.textContent;
    undo.hidden = before === null;
    toggle.title = open ? 'Close AI help' : `AI help with the ${name}`;
    toggle.setAttribute('aria-label', toggle.title);
    toggle.setAttribute('aria-expanded', String(open));
    // Neither is typed in on the way: what was counted is what is sent, and
    // the box's new contents would replace what was typed.
    code.readOnly = input.readOnly = !!asked;
    box.classList.toggle('busy', !!asked && !held);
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
    if (!on) cancel(false);
    render();
    if (on && !form.hidden) focusInput(input);
    if (on) show();
  }
  // The panel scrolls so far that the chat is in view.
  function show() { row.scrollIntoView({ block: 'nearest' }); }
  function drop(id) { T.core.invoke('ai_drop_script', { id }).catch(() => {}); }
  // Before anything is sent. The words stay.
  function cancel(refocus) {
    if (!held && !reading) return;
    if (held) drop(held.id);
    held = null;
    reading = false;
    asked = 0;
    render('');
    if (refocus) focusInput(input);
  }
  // First the page is read and counted, then the user is asked.
  function ask() {
    const use = useChoice('scripts');
    const request = input.value.trim();
    if (asked || !request) return;
    if (!use) { render(); return; }
    const mine = asked = ++last;
    const tab = activeTab();
    reading = true;
    before = null;
    render('Reading the page…');
    show();
    T.core.invoke('ai_ask_script', {
      tab: tab ? tab.id : null, provider: use.p, model: use.id,
      domain: $('se-domain').value, css: $('se-css').value, js: $('se-js').value,
      target, prompt: request, earlier: turns,
    })
      .then((q) => {
        if (asked !== mine) { drop(q.id); return; }
        reading = false;
        held = { id: q.id, use, request };
        const page = q.page;
        question.textContent = page ? `Send this page (${page.site}) to ${AI_LABEL[use.p]}?`
          : q.without === 'silent' ? 'The page didn’t answer. Ask without it?'
            : `The page on screen isn’t part of ${$('se-domain').value.trim()}. Ask without it?`;
        cost.textContent = estimateText(page ? page.estimate : q.estimate, use.name)
          + (page && page.cut ? ' The page is too long to send whole: this is its first part.' : '');
        withPage.hidden = !page;
        withoutPage.title = estimateText(q.estimate, use.name);
        withoutPage.classList.toggle('primary', !page);
        render('');
        confirm.focus({ preventScroll: true });
        show();
      })
      .catch((e) => failed(mine, e));
  }
  function failed(mine, e) {
    if (asked !== mine) return;
    reading = false;
    asked = 0;
    render(String(e));
    if (open) show();
  }
  function write(page) {
    if (!held) return;
    const { id, use, request } = held;
    const mine = asked;
    held = null;
    render(`Asking ${AI_LABEL[use.p]}…`);
    show();
    T.core.invoke('ai_write_script', { id, page })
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
        render(changed ? `${d.note} Not saved yet.`.trim() : d.note || 'Nothing to change.', d);
        if (open) show();
      })
      .catch((e) => failed(mine, e));
  }

  toggle.addEventListener('click', () => setOpen(!open));
  form.addEventListener('submit', (ev) => { ev.preventDefault(); ask(); });
  input.addEventListener('input', () => render());
  input.addEventListener('keydown', (ev) => {
    if (ev.key === 'Enter' && !ev.shiftKey && !ev.isComposing) { ev.preventDefault(); ask(); }
    // The chat closes, not the panel.
    else if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); setOpen(false); toggle.focus({ preventScroll: true }); }
  });
  // Escape answers the question with no.
  confirm.addEventListener('keydown', (ev) => {
    if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); cancel(true); }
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
    // The panel closed: a question isn't left standing (nor its page kept).
    leave: () => cancel(false),
    // Another script in the editor: nothing asked, no reply awaited.
    reset() {
      if (held) drop(held.id);
      held = null;
      reading = false;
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
function leaveScriptChats() { for (const c of scriptChats) c.leave(); }
function resetScriptChats() { for (const c of scriptChats) c.reset(); }

document.querySelectorAll('.code-box').forEach((box) => scriptChats.push(scriptChat(box)));
resetScriptChats();
