// The Notebook (see notebook/base.js): search in the pad.
(() => {
  'use strict';
  const NB = window.SnorkleNb;
  const { el, pictureSize, strokeBox } = NB;

  // ---- search in the pad (owner request 2026-11-16; zotero-helper has none) ----
  //
  // Split out of the canvas (notebook/surface.js) for the 700-line rule:
  // `ctx` carries what it reads of the canvas's closure.
  function createPadSearch(ctx) {
    const { env, chips, layer, labels, ink } = ctx;
    //
    // What can be found: a typed note's words, a quote's words, and for
    // every item (handwritten notes included) the title and address of the
    // page it came from, and a clip's links (2026-11-25). Handwriting itself
    // is not read. Every word of the query must appear (case and accents
    // ignored). Matches are outlined, everything else faded, and the words
    // themselves are marked (owner request 2026-12-31): in what is written
    // on the item, and in a clip's picture where recognition read them;
    // stepping goes through them top to bottom and brings each into view.
    let search = null; // { terms, hits, at, frames }
    const fold = (t) => String(t || '').normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();
    // The same, with where each folded character came from.
    function foldAt(t) {
      let out = '';
      const at = [];
      for (let i = 0; i < t.length;) {
        const c = String.fromCodePoint(t.codePointAt(i));
        const f = fold(c);
        for (let k = 0; k < f.length; k++) at.push(i);
        out += f;
        i += c.length;
      }
      at.push(t.length);
      return { out, at };
    }
    const where = (url) => String(url || '').replace(/^[a-z]+:\/\/(www\.)?/i, '');
    const clipLinks = (l) => (Array.isArray(l.target.links) ? l.target.links : []).flatMap((k) => [k && k.title, k && where(k.url)]);
    const linkWords = (l) => fold([l.text, l.target.headline, l.target.text, l.target.title, where(l.target.url), ...clipLinks(l)].filter(Boolean).join(' '));
    const noteWords = (n) => fold([n.title, where(n.url)].filter(Boolean).join(' '));

    function noteBox(id) {
      let b = null;
      for (const st of env.pad().strokes) {
        if (st.note !== id) continue;
        const k = strokeBox(st);
        b = b ? [Math.min(b[0], k[0]), Math.min(b[1], k[1]), Math.max(b[2], k[2]), Math.max(b[3], k[3])] : [...k];
      }
      return b;
    }

    function findHits() {
      const pad = env.pad();
      const hits = [];
      const all = (words) => search.terms.every((t) => words.includes(t));
      for (const l of pad.links) {
        if (!all(linkWords(l))) continue;
        const c = chips.get(l.id);
        hits.push({ link: l.id, box: [l.x, l.y, l.x + (c ? c.offsetWidth : 120), l.y + (c ? c.offsetHeight : 30)] });
      }
      for (const n of pad.notes) {
        if (!all(noteWords(n))) continue;
        const box = noteBox(n.id);
        if (box) hits.push({ note: n.id, box });
      }
      // Column by column, each from its top.
      for (const h of hits) h.part = ctx.partOf(h.box);
      hits.sort((a, b) => a.part - b.part || a.box[1] - b.box[1] || a.box[0] - b.box[0]);
      return hits;
    }

    // Marks the matches (and fades the rest) as they are drawn now.
    function paintSearch() {
      if (!search) return;
      const on = search.terms.length > 0;
      const linkHits = new Set(search.hits.filter((h) => h.link).map((h) => h.link));
      const cur = search.hits[search.at] || null;
      for (const [id, c] of chips) {
        c.classList.toggle('nb-dim', on && !linkHits.has(id));
        c.classList.toggle('nb-hit', linkHits.has(id));
        c.classList.toggle('nb-current', !!cur && cur.link === id);
      }
      for (const f of search.frames) f.remove();
      search.frames = search.hits.filter((h) => h.note).map((h) => {
        const f = el('div', 'nb-note-hit' + (cur === h ? ' nb-current' : ''));
        Object.assign(f.style, { left: `${h.box[0] - 6}px`, top: `${h.box[1] - 6}px`, width: `${h.box[2] - h.box[0] + 12}px`, height: `${h.box[3] - h.box[1] + 12}px` });
        layer.insertBefore(f, labels);
        return f;
      });
      markWords();
      ink.dim(on ? new Set(search.hits.filter((h) => h.note).map((h) => h.note)) : null);
    }

    // ---- the words themselves ----
    //
    // Boxes laid over them. In an item's text: where its letters are drawn
    // (measured from ranges; the text itself is not changed. Not the CSS
    // Custom Highlight API: WebKit leaves a highlight out where text cannot
    // be selected, as here). In a clip's picture: from the places text
    // recognition gave its words (`target.words`: [x, y, w, h, word], in
    // ten-thousandths of the picture). Clips from before those were kept are
    // read when they first come up in a search.
    const HELD = 2000; // marks at most

    // The places of the words in an item's text, in its own units.
    function textBoxes(chip, room) {
      const out = [];
      const own = chip.getBoundingClientRect();
      const scale = own.width / chip.offsetWidth;
      if (!scale) return out; // not laid out
      const r = document.createRange();
      const walk = document.createTreeWalker(chip, NodeFilter.SHOW_TEXT);
      for (let n = walk.nextNode(); n && out.length < room; n = walk.nextNode()) {
        const { out: text, at } = foldAt(n.data);
        for (const t of search.terms) {
          for (let i = text.indexOf(t); i >= 0 && out.length < room; i = text.indexOf(t, i + t.length)) {
            r.setStart(n, at[i]);
            r.setEnd(n, at[i + t.length]);
            for (const b of r.getClientRects()) {
              // (Words cut off at the item's edge are not marked past it.)
              const right = Math.min(b.right, own.right);
              const foot = Math.min(b.bottom, own.bottom);
              if (right - b.left < 1 || foot - b.top < 1) continue;
              out.push([(b.left - own.left) / scale - chip.clientLeft, (b.top - own.top) / scale - chip.clientTop, (right - b.left) / scale, (foot - b.top) / scale]);
            }
          }
        }
      }
      return out;
    }

    function wordsOver(chip, cls, boxes, unit) {
      const over = el('span', cls);
      for (const b of boxes) {
        const m = el('span', 'nb-word');
        ['left', 'top', 'width', 'height'].forEach((k, i) => { m.style[k] = `${b[i]}${unit}`; });
        over.appendChild(m);
      }
      chip.appendChild(over);
      return over;
    }

    function wordBoxes(l, chip) {
      const size = pictureSize(l.image);
      const hits = (Array.isArray(l.target.words) ? l.target.words : []).filter((w) => { const f = fold(w[4]); return search.terms.some((t) => f.includes(t)); });
      if (!hits.length || !size) return;
      wordsOver(chip, 'nb-words nb-in-picture', hits.map((w) => w.slice(0, 4).map((v) => v / 100)), '%').style.aspectRatio = `${size.w} / ${size.h}`;
    }

    function markWords() {
      for (const c of chips.values()) for (const o of c.querySelectorAll('.nb-words')) o.remove();
      if (!search || !search.terms.length) return;
      // Measured first, then drawn, so the pad is laid out once.
      let room = HELD;
      const found = [];
      for (const h of search.hits) {
        const c = h.link && chips.get(h.link);
        if (!c) continue;
        const boxes = textBoxes(c, room);
        room -= boxes.length;
        found.push([h, c, boxes]);
      }
      for (const [h, c, boxes] of found) {
        if (boxes.length) wordsOver(c, 'nb-words', boxes, 'px');
        const l = env.pad().links.find((k) => k.id === h.link);
        if (l && l.image) { wordBoxes(l, c); readLater(l); }
      }
    }

    // One picture at a time, each once a session.
    const asked = new Set();
    const waiting = [];
    let reading = false;
    function readLater(l) {
      if (Array.isArray(l.target.words) || asked.has(l.id) || !env.readPicture) return;
      asked.add(l.id);
      waiting.push(l);
      readNext();
    }
    function readNext() {
      const l = !reading && waiting.shift();
      if (!l) return;
      reading = true;
      env.readPicture(l.id).then((words) => {
        if (!Array.isArray(words) || !env.pad().links.includes(l)) return;
        l.target.words = words;
        env.changed();
        paintSearch();
      }).catch(() => {}).finally(() => { reading = false; readNext(); });
    }

    // Brings a match into view (only if it is not already).
    const showHit = (h) => { if (h) ctx.reveal(h.box); };

    function setSearch(query) {
      const terms = fold(query).split(/\s+/).filter(Boolean);
      if (!search) search = { terms: [], hits: [], at: -1, frames: [] };
      search.terms = terms;
      search.hits = terms.length ? findHits() : [];
      // The first match from the top of the view down, else the first.
      const top = -ctx.pan().y / ctx.zoom();
      const part = ctx.part();
      const next = search.hits.findIndex((h) => h.part > part || (h.part === part && h.box[3] >= top));
      search.at = search.hits.length ? (next >= 0 ? next : 0) : -1;
      paintSearch();
      showHit(search.hits[search.at]);
      return { at: search.at, count: search.hits.length };
    }

    function stepSearch(dir) {
      if (!search || !search.hits.length) return { at: -1, count: 0 };
      search.at = (search.at + dir + search.hits.length) % search.hits.length;
      paintSearch();
      showHit(search.hits[search.at]);
      return { at: search.at, count: search.hits.length };
    }

    function endSearch() {
      if (!search) return;
      for (const f of search.frames) f.remove();
      search = null;
      markWords();
      for (const c of chips.values()) c.classList.remove('nb-dim', 'nb-hit', 'nb-current');
      ink.dim(null);
    }

    // The pad changed while searching: the matches again, where they are
    // now (the view stays where it is).
    function refreshSearch() {
      if (!search || !search.terms.length) { paintSearch(); return; }
      const was = search.hits[search.at];
      search.hits = findHits();
      const same = was ? search.hits.findIndex((h) => (h.link && h.link === was.link) || (h.note && h.note === was.note)) : -1;
      search.at = search.hits.length ? Math.max(0, same) : -1;
      paintSearch();
      if (env.searchChanged) env.searchChanged({ at: search.at, count: search.hits.length });
    }

    return { setSearch, stepSearch, endSearch, refreshSearch, paintSearch, active: () => !!search };
  }

  Object.assign(NB, { createPadSearch });
})();
