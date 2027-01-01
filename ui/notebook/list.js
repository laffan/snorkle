// The Notebook (see notebook/base.js): the list (owner request 2026-12-09).
//
// Every item of the pad that has a title or a link — links, quotes, clips
// and typed notes (the items the ☰ menu counts; not handwriting) —
// one a row, top to bottom as they lie on the pad. A row shows a thumbnail
// (a clip's picture; for the rest, an icon of what it is), its title (a
// quote's words, a typed note's first line, a clip's headline: below) and
// its site. A press on the row goes to its page, as a press on its chip
// does; a typed note written beside no page is shown on the pad instead.
// Expanded (2026-12-09, the toggle beside the list button), clips show
// their whole picture, as wide as the notebook.
//
// A clip's title (owner request 2026-12-09: clips from one site's feed all
// read as that site): the headline read when it was clipped (the words set
// largest in it, `target.headline`); for clips made before, the first of
// its links, then of its lines, that reads like a headline (15 characters
// and 3 words or more, not the page's own title); else the page's title.
// When the headline is a link's words (a story card's own link), the row
// names that link's site and goes there instead of back to the feed.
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
  const words = (v) => String(v || '').replace(/\s+/g, ' ').trim();

  function clipHead(l) {
    const t = l.target;
    const links = (Array.isArray(t.links) ? t.links : []).filter((k) => k && typeof k.url === 'string');
    const page = words(t.title).toLowerCase();
    const headlike = (v) => { const w = words(v); return w.length >= 15 && w.split(' ').length >= 3 && w.toLowerCase() !== page && !/^https?:/i.test(w); };
    const linkFor = (h) => {
      const f = words(h).toLowerCase();
      return links.find((k) => { const w = words(k.title).toLowerCase(); return !!w && (w === f || (Math.min(w.length, f.length) >= 15 && (w.includes(f) || f.includes(w)))); }) || null;
    };
    if (words(t.headline)) return { title: words(t.headline), link: linkFor(t.headline) };
    const k = links.find((x) => headlike(x.title));
    if (k) return { title: words(k.title), link: k };
    const line = String(t.text || '').split('\n').map(words).find(headlike);
    if (line) return { title: line, link: linkFor(line) };
    return { title: words(t.title) || `Clip from ${siteOf(t.url) || 'a page'}`, link: null };
  }

  // What a row says and where it goes: { title, site, target } (target
  // null: shown on the pad).
  function itemOf(l) {
    const k = kindOf(l);
    const url = typeof l.target.url === 'string' && l.target.url ? l.target.url : '';
    if (k === 'clip') {
      const h = clipHead(l);
      if (h.link) return { title: h.title, site: siteOf(h.link.url), target: { kind: 'page', url: h.link.url, title: h.title } };
      return { title: h.title, site: siteOf(url), target: url ? l.target : null };
    }
    const title = k === 'note' ? noteTitle(l.text) : linkLabel(l.target);
    return { title, site: siteOf(url), target: url ? l.target : null };
  }

  // `box`: the element to fill. `env`: pad() → the pad; goTo(target);
  // show(link) — the item on the pad; remove(link); big() — clips shown
  // whole (expanded) rather than as thumbnails.
  function createItemList(box, env) {
    box.setAttribute('role', 'list');
    box.setAttribute('aria-label', 'Items in the notebook');

    function picture(l, cls) {
      const img = el('img', cls);
      img.src = l.image;
      img.alt = '';
      img.draggable = false;
      img.decoding = 'async';
      const size = NB.pictureSize(l.image);
      if (size) img.style.aspectRatio = `${size.w} / ${size.h}`;
      return img;
    }

    function thumb(l, k) {
      const t = el('span', 'notepad-list-thumb');
      if (k === 'clip' && l.image) t.appendChild(picture(l, ''));
      else t.appendChild(k === 'note' ? ICONS.note() : ICONS.link());
      return t;
    }

    function row(l, big) {
      const k = kindOf(l);
      const it = itemOf(l);
      const whole = big && k === 'clip' && !!l.image;
      const r = el('div', `notepad-list-row notepad-list-${k}${whole ? ' whole' : ''}`);
      r.setAttribute('role', 'listitem');
      const go = el('button', 'notepad-list-go');
      go.type = 'button';
      const text = el('span', 'notepad-list-words');
      text.appendChild(el('span', 'notepad-list-title', it.title));
      if (it.site) text.appendChild(el('span', 'notepad-list-site', it.site));
      if (whole) go.append(text, picture(l, 'notepad-list-full'));
      else go.append(thumb(l, k), text);
      go.title = it.target ? `Go to ${it.target.title || it.site || it.target.url}` : 'Show it in the notebook';
      go.addEventListener('click', () => (it.target ? env.goTo(it.target) : env.show(l)));
      // Dragged with a mouse or trackpad, its links go to the tab list, as
      // from the pad (a finger scrolls the list).
      if (env.dragOut && NB.outLinks(l).length) {
        go.addEventListener('pointerdown', (e) => { if (e.pointerType !== 'mouse') e.stopImmediatePropagation(); });
        NB.pressLinks(go, { links: () => NB.outLinks(l), dragOut: env.dragOut, took: () => { if (NB.leaves(l)) env.remove(l); } });
      }
      const del = el('button', 'notepad-list-del');
      del.type = 'button';
      del.title = 'Delete from the notebook';
      del.setAttribute('aria-label', `Delete “${it.title.slice(0, 80)}”`);
      del.appendChild(ICONS.trash());
      del.addEventListener('click', () => env.remove(l));
      r.append(go, del);
      return r;
    }

    function render() {
      const items = [...env.pad().links].sort((a, b) => a.y - b.y || a.x - b.x);
      const big = !!(env.big && env.big());
      box.classList.toggle('big', big);
      const top = box.scrollTop;
      box.replaceChildren();
      if (!items.length) {
        box.appendChild(el('p', 'notepad-list-empty', 'Nothing here yet. Links, quotes, clips and typed notes are listed here.'));
        return;
      }
      for (const l of items) box.appendChild(row(l, big));
      box.scrollTop = top;
    }

    return { render };
  }

  Object.assign(NB, { noteTitle, clipHead, createItemList });
})();
