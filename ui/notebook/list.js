// The Notebook (see notebook/base.js): the list (owner request 2026-12-09).
//
// Every item of the pad that has a title or a link — links, quotes, clips
// and typed notes (the items the Notebook button counts; not handwriting) —
// one a row, top to bottom as they lie on the pad. A row says what the item
// is (an icon), its title (a quote's words, a typed note's first line) and
// its site. A press on the row goes to its page, as a press on its chip
// does; a typed note written beside no page is shown on the pad instead.
// The trash can at the row's right (shown while the row is pointed at or
// has focus, always on touch-only devices) deletes the item; Undo brings
// it back. Page-derived text is set with textContent only.
(() => {
  'use strict';
  const NB = window.SnorkleNb;
  const { ICONS, el, linkLabel, siteOf } = NB;

  // A typed note's title: its first line with words, without its Markdown
  // marks (heading, quote, list, task; bold, italic, highlight; a link's
  // address).
  function noteTitle(text) {
    const line = String(text || '').split('\n').map((s) => s.trim()).find(Boolean) || '';
    return line
      .replace(/^(#{1,6}\s+|>\s*|[-*+]\s+(\[[ xX]\]\s+)?|\d+[.)]\s+)/, '')
      .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
      .replace(/(\*\*|==|__|\*|_|`)/g, '')
      .trim() || 'Note';
  }

  const kindOf = (l) => (l.text !== undefined ? 'note' : l.image ? 'clip' : l.target.kind === 'quote' ? 'quote' : 'link');

  function titleOf(l) {
    const k = kindOf(l);
    if (k === 'note') return noteTitle(l.text);
    if (k === 'clip') return l.target.title || `Clip from ${siteOf(l.target.url) || 'a page'}`;
    return linkLabel(l.target);
  }

  // `box`: the element to fill. `env`: pad() → the pad; goTo(target);
  // show(link) — the item on the pad; remove(link).
  function createItemList(box, env) {
    box.setAttribute('role', 'list');
    box.setAttribute('aria-label', 'Items in the notebook');

    function row(l) {
      const k = kindOf(l);
      const r = el('div', `notepad-list-row notepad-list-${k}`);
      r.setAttribute('role', 'listitem');
      const go = el('button', 'notepad-list-go');
      go.type = 'button';
      const glyph = k === 'note' ? ICONS.note() : k === 'clip' ? ICONS.picture() : ICONS.link();
      glyph.classList.add('notepad-list-icon');
      const words = el('span', 'notepad-list-words');
      const title = titleOf(l);
      words.appendChild(el('span', 'notepad-list-title', title));
      const site = siteOf(l.target.url);
      if (site) words.appendChild(el('span', 'notepad-list-site', site));
      go.append(glyph, words);
      const url = typeof l.target.url === 'string' && l.target.url;
      go.title = url ? `Go to ${l.target.title || site || url}` : 'Show it in the notebook';
      go.addEventListener('click', () => (url ? env.goTo(l.target) : env.show(l)));
      const del = el('button', 'notepad-list-del');
      del.type = 'button';
      del.title = 'Delete from the notebook';
      del.setAttribute('aria-label', `Delete “${title.slice(0, 80)}”`);
      del.appendChild(ICONS.trash());
      del.addEventListener('click', () => env.remove(l));
      r.append(go, del);
      return r;
    }

    function render() {
      const items = [...env.pad().links].sort((a, b) => a.y - b.y || a.x - b.x);
      const top = box.scrollTop;
      box.replaceChildren();
      if (!items.length) {
        box.appendChild(el('p', 'notepad-list-empty', 'Nothing here yet. Links, quotes, clips and typed notes are listed here.'));
        return;
      }
      for (const l of items) box.appendChild(row(l));
      box.scrollTop = top;
    }

    return { render };
  }

  Object.assign(NB, { noteTitle, createItemList });
})();
