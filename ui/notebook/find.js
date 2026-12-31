// The Notebook (see notebook/base.js): the search field, first in the bar
// and always there (owner request 2026-12-31; from 2026-11-16 until then a
// button opened a row under the bar). ↩ / ⇧↩ (or the arrows) step through
// the matches; Escape or × clears it.
(() => {
  'use strict';
  const { ICONS, el } = window.SnorkleNb;

  // `search(q)` and `step(d)` answer { at, count }; `end()` stops.
  function createFindField({ search, step, end }) {
    const row = el('div', 'notepad-search');
    row.setAttribute('role', 'search');
    const input = el('input');
    input.type = 'text';
    input.setAttribute('enterkeyhint', 'search');
    input.placeholder = 'Search';
    input.title = 'Search notes, quotes, clips and pages (⌘F here)';
    input.setAttribute('aria-label', 'Search the notebook');
    input.setAttribute('autocapitalize', 'off');
    input.setAttribute('autocorrect', 'off');
    input.setAttribute('autocomplete', 'off');
    input.spellcheck = false;
    input.maxLength = 200;
    const count = el('span', 'notepad-search-count');
    count.setAttribute('aria-live', 'polite');
    const button = (text, label, title, act) => {
      const b = el('button', 'notepad-tool', text);
      b.type = 'button';
      b.title = title;
      b.setAttribute('aria-label', label);
      b.addEventListener('click', act);
      return b;
    };
    const prev = button('‹', 'Previous match', 'Previous (⇧↩)', () => show(step(-1)));
    const next = button('›', 'Next match', 'Next (↩)', () => show(step(1)));
    const clear = button('×', 'Clear the search', 'Clear (Esc)', () => { reset(); input.focus(); });
    const icon = ICONS.search();
    icon.classList.add('notepad-search-icon');
    row.append(icon, input, count, prev, next, clear);

    const words = () => input.value.trim();
    let timer = 0;
    let looked = '';
    function show(r) {
      const q = words();
      count.textContent = !q ? '' : r.count ? `${r.at + 1}/${r.count}` : 'None';
      count.classList.toggle('none', !!q && !r.count);
      prev.hidden = next.hidden = !q || r.count < 2;
      busy();
    }
    // With words in it: its × shows, and in a narrow sidebar it takes the
    // place of the buttons beside it (notebook.css).
    function busy() {
      clear.hidden = !words();
      row.classList.toggle('busy', !!words());
    }
    function look() {
      clearTimeout(timer);
      looked = words();
      if (looked) show(search(input.value));
      else { end(); show({ at: -1, count: 0 }); }
    }
    function reset() {
      input.value = '';
      look();
    }
    show({ at: -1, count: 0 });

    input.addEventListener('input', () => {
      clearTimeout(timer);
      busy();
      timer = setTimeout(look, 120);
    });
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        if (looked !== words()) look();
        else if (looked) show(step(e.shiftKey || e.key === 'ArrowUp' ? -1 : 1));
      } else if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (input.value) reset();
        else input.blur();
      }
    });

    return {
      row,
      show,
      active: () => !!words(),
      // What is searched changed: the same words again.
      again() { if (words()) look(); },
      /** ⌘F, ⌘G and ⌘⇧G in the notebook. */
      key(name) {
        if (name === 'find' || !words()) { input.focus(); input.select(); } else show(step(name === 'find_prev' ? -1 : 1));
      },
    };
  }

  Object.assign(window.SnorkleNb, { createFindField });
})();
