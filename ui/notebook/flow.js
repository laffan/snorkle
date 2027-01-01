// The Notebook (see notebook/base.js): in the sidebar, a list (owner request
// 2027-01-01: "much more like a list than a canvas").
//
// The pad is one surface with a place for everything (view.js). In the full
// window that is all it is. In the sidebar, the part of it that is shown is
// kept as a list while it is changed there:
//
// - what is added (a tab, a clip, a link, text, a note typed, a paste)
//   begins at one left edge, in the list where it was let go, else last;
// - what is deleted, sized or rewritten closes its gap, or makes room;
// - what is dragged goes to another place in the list, the others making
//   way as it passes them.
//
// A change lays out the whole part it is in: its rows one under the other,
// a gap apart, at the left edge. A row is an item with what the pen wrote on
// or against it; items that lie side by side (put so in the full window)
// stay so, as one row; ink on its own keeps its shape and its distance from
// the left. Merely looking at the pad in the sidebar, writing on it and
// rubbing out move nothing. What moved goes into the change's own history
// step (`moves`), so one Undo takes both back.
(() => {
  'use strict';
  const NB = window.SnorkleNb;
  const { COLUMN_HEAD, EDGE, LEAD, ROW_GAP, boxGap, columnAt, insetOf, joinBox, strokeBox, unitsOf } = NB;

  const TOP = 14; // the first item of an empty pad
  const INK_ITEM = 10; // ink this near an item belongs to it
  const LEVEL = 4; // this much height in common: side by side
  const EASE_MS = 55; // a row on its way: how fast it gets there
  const SCROLL_ZONE = 36; // a drag this near the pad's edge scrolls it
  const SCROLL = 0.6; // px a ms, once it has been there for SCROLL_IN_MS
  const SCROLL_IN_MS = 400;

  const height = (r) => r.box[3] - r.box[1];
  const has = (b, x, y) => x > b[0] && x < b[2] && y > b[1] && y < b[3];
  const common = (a, b) => Math.max(0, Math.min(a[2], b[2]) - Math.max(a[0], b[0])) * Math.max(0, Math.min(a[3], b[3]) - Math.max(a[1], b[1]));
  const beside = (a, b) => Math.min(a[3], b[3]) - Math.max(a[1], b[1]) > LEVEL && (a[2] <= b[0] + 1 || b[2] <= a[0] + 1);

  // Each item with its ink, and the ink that is no item's: { links,
  // strokes, own (the item's box, without the ink), box }. Ink is one
  // item's at most: the one it is on, else, a word at a time, the nearest.
  function piecesOf({ links, strokes }, sizes) {
    const items = links.map((l) => {
      const [w, h] = sizes.get(l.id) || [120, 40];
      const own = [l.x, l.y, l.x + w, l.y + h];
      return { links: [l], strokes: [], own, box: own };
    });
    const give = (u, list) => { u.strokes.push(...list); for (const s of list) u.box = joinBox(u.box, strokeBox(s)); };
    const loose = [];
    for (const s of strokes) {
      const b = strokeBox(s);
      const on = items.findLast((u) => has(u.own, (b[0] + b[2]) / 2, (b[1] + b[3]) / 2));
      if (on) give(on, [s]);
      else loose.push(s);
    }
    const alone = [];
    for (const word of unitsOf({ links: [], strokes: loose }, new Map())) {
      let best = null;
      let least = Infinity;
      for (const u of items) {
        const far = boxGap(word.box, u.own);
        const v = far || -common(word.box, u.own);
        if (far <= INK_ITEM && v < least) [best, least] = [u, v];
      }
      if (best) give(best, word.strokes);
      else alone.push({ links: [], strokes: word.strokes, own: word.box, box: word.box });
    }
    return [...items, ...alone];
  }

  // `lead`: where what is seen of a row's items begins; null for ink.
  function rowOf(units) {
    const links = units.flatMap((u) => u.links);
    return { units, box: units.map((u) => u.box).reduce(joinBox), lead: links.length ? Math.min(...links.map((l) => l.x + insetOf(l))) : null };
  }
  const byPlace = (a, b) => a.box[1] - b.box[1] || a.box[0] - b.box[0];
  function rowsOf(units) {
    let rows = [];
    for (const u of [...units].sort(byPlace)) {
      const level = rows.filter((r) => r.some((v) => beside(v.box, u.box)));
      rows = [...rows.filter((r) => !level.includes(r)), [...level.flat(), u]];
    }
    const out = [];
    for (const r of rows.map(rowOf).sort(byPlace)) {
      const last = out[out.length - 1];
      // Lines of handwriting keep the distance they were written at.
      if (last && last.lead === null && r.lead === null) out[out.length - 1] = rowOf([...last.units, ...r.units]);
      else out.push(r);
    }
    return out;
  }

  // The places rows take one under the other: the top of each, and of what
  // would come after the last.
  function topsOf(part, rows) {
    const tops = [part.top];
    for (const r of rows) tops.push(tops[tops.length - 1] + height(r) + ROW_GAP);
    return tops;
  }
  const idsOf = (r) => r.units.flatMap((u) => [...u.links, ...u.strokes].map((m) => m.id));
  const inwards = (part, r) => (r.lead === null ? 0 : Math.round(part.edge - r.lead));
  function laid(part, rows) {
    const tops = topsOf(part, rows);
    return rows.map((r, i) => ({
      strokes: r.units.flatMap((u) => u.strokes.map((s) => s.id)), links: r.units.flatMap((u) => u.links.map((l) => l.id)),
      dx: inwards(part, r), dy: Math.round(tops[i] - r.box[1]),
    })).filter((m) => m.dx || m.dy);
  }
  const indexAt = (rows, y) => rows.filter((r) => (r.box[1] + r.box[3]) / 2 < y).length;

  // ctx: { host, view, ink, pad(), sizes(), chipOf(id), labelOf(note),
  // get() → { pan, zoom }, put(pan, zoom, now), push(step),
  // shift(strokeIds, linkIds, dx, dy), placed(moves) (draws the items where
  // they are now), changed() }.
  function createFlow(ctx) {
    const { host, view } = ctx;

    // ---- shown away from their places, and on the way to them ----
    //
    // By id, in the pad's units: { x, y } now, { tx, ty } where it is going
    // (0, 0 is its own place).
    const away = new Map();
    let frame = 0;
    let then = 0;
    let inked = new Set(); // the notes whose ink is
    let held = null; // the drag under way: its turn each frame

    const members = () => { const pad = ctx.pad(); return [...pad.links.map((l) => [l.id, l.x, l.y]), ...pad.strokes.map((s) => [s.id, s.points[0], s.points[1]])]; };
    // Where everything shows in the panel.
    function places() {
      const { pan, zoom } = ctx.get();
      return new Map(members().map(([id, x, y]) => {
        const o = away.get(id);
        return [id, [(x + (o ? o.x : 0)) * zoom + pan.x, (y + (o ? o.y : 0)) * zoom + pan.y]];
      }));
    }
    function paint() {
      for (const [id, o] of away) {
        const c = ctx.chipOf(id);
        const done = !o.tx && !o.ty && Math.abs(o.x) < 0.4 && Math.abs(o.y) < 0.4;
        if (c) c.style.transform = done ? '' : `translate(${o.x}px, ${o.y}px)`;
        if (done) away.delete(id);
      }
      const ink = new Map(ctx.pad().strokes.flatMap((s) => { const o = away.get(s.id); return o ? [[s, [o.x, o.y]]] : []; }));
      if (ink.size || inked.size) { ctx.ink.lift(ink); ctx.ink.drawNow(); }
      // (Each note's page, small above it, goes with its first stroke.)
      const notes = new Map([...ink].reverse().map(([s, at]) => [s.note, at]));
      for (const id of new Set([...inked, ...notes.keys()])) {
        const e = ctx.labelOf(id);
        const at = notes.get(id);
        if (e) e.style.transform = at ? `translate(${at[0]}px, ${at[1]}px)` : '';
      }
      inked = new Set(notes.keys());
    }
    function tick(t) {
      frame = 0;
      const dt = Math.min(64, Math.max(0, t - then));
      then = Math.max(then, t);
      let more = held ? held(dt) : false;
      const k = 1 - Math.exp(-dt / EASE_MS);
      for (const o of away.values()) {
        o.x += (o.tx - o.x) * k;
        o.y += (o.ty - o.y) * k;
        if (Math.abs(o.tx - o.x) < 0.4 && Math.abs(o.ty - o.y) < 0.4) [o.x, o.y] = [o.tx, o.ty];
        else more = true;
      }
      paint();
      if (more && !frame) frame = requestAnimationFrame(tick);
    }
    function start() {
      if (frame) return;
      then = performance.now();
      frame = requestAnimationFrame(tick);
    }
    function toward(r, tx, ty) {
      for (const id of idsOf(r)) {
        const o = away.get(id) || { x: 0, y: 0 };
        if (tx || ty || away.has(id)) away.set(id, Object.assign(o, { tx, ty }));
      }
    }
    function home() {
      for (const o of away.values()) o.tx = o.ty = 0;
      start();
    }
    // From where everything showed (`seen`, places()) to where it is now.
    function slide(seen) {
      for (const id of away.keys()) { const c = ctx.chipOf(id); if (c) c.style.transform = ''; }
      away.clear();
      const { pan, zoom } = ctx.get();
      const h = host.clientHeight;
      if (h) {
        const far = (y) => y < -2 * h || y > 3 * h;
        for (const [id, x, y] of members()) {
          const was = seen.get(id);
          const now = [x * zoom + pan.x, y * zoom + pan.y];
          if (!was || (far(was[1]) && far(now[1]))) continue;
          const [dx, dy] = [(was[0] - now[0]) / zoom, (was[1] - now[1]) / zoom];
          if (Math.abs(dx) > 0.5 || Math.abs(dy) > 0.5) away.set(id, { x: dx, y: dy, tx: 0, ty: 0 });
        }
        ctx.put(pan, zoom, true);
      }
      paint();
      if (away.size) start();
    }

    // ---- the list ----

    // The pad as it is, before a change: its parts (view.js) with their
    // rows; null in the full window.
    function before() {
      if (view.full()) return null;
      const pad = ctx.pad();
      const units = view.stops().map(() => []);
      for (const u of piecesOf(pad, ctx.sizes())) units[view.partOf(u.links.length ? [u.own[0], u.own[1], u.own[2] + EDGE, u.own[3]] : u.box)].push(u);
      const parts = view.stops().map((s, i) => {
        const rows = rowsOf(units[i]);
        const leads = rows.flatMap((r) => (r.lead === null ? [] : [r.lead]));
        const heads = pad.columns.length ? pad.columns[0].y + COLUMN_HEAD : TOP;
        return {
          home: !!s.home,
          rows,
          edge: s.column ? s.column.x + LEAD : s.home || !leads.length ? EDGE + LEAD : Math.min(...leads),
          top: s.column ? s.column.y + COLUMN_HEAD : rows.length ? rows[0].box[1] : heads,
        };
      });
      return { parts, at: view.at(), top: view.top(), seen: places() };
    }

    function apply(moves, top, seen) {
      for (const m of moves) ctx.shift(m.strokes, m.links, m.dx, m.dy);
      if (moves.length) ctx.placed(moves);
      if (top !== null) view.from(top);
      slide(seen);
    }

    // The pad was changed (and drawn): the part it was changed in is laid
    // out. `was`: before(), from before the change, whose history step is
    // `step`. `o`: what is new (`links`, `strokes`) and where it goes (`y`,
    // after the link `next`, or at `index`, in the part shown; none: last,
    // where new things go); or `touch`, an item that is another size now.
    function after(was, step, o = {}) {
      if (!was) return;
      gap = null;
      const pad = ctx.pad();
      const [links, strokes] = [new Set(pad.links), new Set(pad.strokes)];
      const fresh = o.links ? rowsOf(piecesOf({ links: o.links, strokes: o.strokes || [] }, ctx.sizes())) : [];
      const placed = o.y !== undefined || o.index !== undefined;
      const into = placed ? was.at : was.parts.findIndex((p) => p.home);
      let top = null;
      const moves = was.parts.flatMap((p, i) => {
        let touched = fresh.length > 0 && i === into;
        const rows = p.rows.flatMap((r) => {
          const left = r.units.flatMap((u) => {
            if (o.touch && u.links.includes(o.touch)) touched = true;
            const now = { links: u.links.filter((l) => links.has(l)), strokes: u.strokes.filter((s) => strokes.has(s)) };
            if (now.links.length === u.links.length && now.strokes.length === u.strokes.length) return [u];
            touched = true;
            const boxes = [...(now.links.length ? [u.own] : []), ...now.strokes.map(strokeBox)];
            return boxes.length ? [{ ...now, own: u.own, box: boxes.reduce(joinBox) }] : [];
          });
          return left.length ? [rowOf(left)] : [];
        });
        if (!touched) return [];
        const next = o.next ? p.rows.findIndex((r) => r.units.some((u) => u.links.includes(o.next))) : -1;
        if (i === into) rows.splice(o.index ?? (next >= 0 ? next + 1 : o.y === undefined ? rows.length : indexAt(p.rows, o.y)), 0, ...fresh);
        // What was in view stays there, should the list not have been laid
        // out yet.
        const first = i === was.at ? p.rows.findIndex((r) => r.box[3] > was.top) : -1;
        if (first >= 0) top = was.top + topsOf(p, p.rows)[first] - p.rows[first].box[1];
        return laid(p, rows);
      });
      const { pan, zoom } = ctx.get();
      if (placed) for (const l of o.links) was.seen.set(l.id, [l.x * zoom + pan.x, l.y * zoom + pan.y]);
      step.moves = moves;
      apply(moves, top, was.seen);
    }

    // The rows of a part on their way to make room for `tall` at the place
    // `at`, all of it `off` lower than it will be.
    function spread(part, rows, at, tall, off) {
      let y = part.top + off;
      rows.forEach((r, i) => {
        if (i === at) y += tall + ROW_GAP;
        toward(r, inwards(part, r), Math.round(y - r.box[1]));
        y += height(r) + ROW_GAP;
      });
      start();
    }

    // Items (and ink) taken in hand: { to(dx, dy, y), drop(), back() }, or
    // null where they move freely. `to`: how far the pointer is from where
    // it took them, in the pad's units, and its height in the window (null:
    // off the pad; their place is kept).
    function hand(links, strokes = []) {
      const was = links.length ? before() : null;
      const picked = (u) => u.links.some((l) => links.includes(l)) || u.strokes.some((s) => strokes.includes(s));
      const part = was && was.parts.find((p) => p.rows.some((r) => r.units.some((u) => u.links.includes(links[0]))));
      if (!part) return null;
      const mine = [];
      const rest = [];
      let from = -1;
      for (const r of part.rows) {
        const items = r.units.filter((u) => u.links.length);
        // (Ink beside an item goes with it, if no other is beside it.)
        const taken = items.length && items.every(picked) ? r.units : r.units.filter(picked);
        if (taken.length) {
          if (from < 0) from = rest.length;
          mine.push(rowOf(taken));
        }
        const left = r.units.filter((u) => !taken.includes(u));
        if (left.length) rest.push(rowOf(left));
      }
      const tops = topsOf(part, rest);
      const off = mine[0].box[1] - tops[from];
      const tall = mine.reduce((sum, r) => sum + height(r) + ROW_GAP, -ROW_GAP);
      const ids = mine.flatMap(idsOf);
      const pan0 = ctx.get().pan.y;
      let at = from;
      let [dx, dy, cy, near] = [0, 0, null, 0];
      const mark = (on) => { for (const id of ids) { const c = ctx.chipOf(id); if (c) c.classList.toggle('carried', on); } };
      const aim = () => {
        const { pan, zoom } = ctx.get();
        const y = dy - (pan.y - pan0) / zoom;
        for (const id of ids) away.set(id, { x: dx, y, tx: dx, ty: y });
        const want = mine[0].box[1] + y - off;
        if (cy === null) at = from;
        else tops.forEach((t, i) => { if (Math.abs(t - want) < Math.abs(tops[at] - want)) at = i; });
        spread(part, rest, at, tall, off);
      };
      const turn = (dt) => {
        const r = host.getBoundingClientRect();
        const deep = cy === null ? 0 : Math.max(0, cy - (r.bottom - SCROLL_ZONE)) - Math.max(0, r.top + SCROLL_ZONE - cy);
        if (!deep) { near = 0; return false; }
        near += dt;
        const speed = SCROLL * Math.min(1, near / SCROLL_IN_MS) * Math.max(-1, Math.min(1, deep / SCROLL_ZONE));
        if (view.nudge(-speed * dt)) aim();
        return true;
      };
      const done = () => { held = null; mark(false); view.rest(true); };
      held = turn;
      mark(true);
      return {
        to(x, y, clientY = null) { [dx, dy, cy] = [x, y, clientY]; aim(); },
        drop() {
          const seen = places();
          const top = off ? view.top() - off : null;
          const moves = laid(part, [...rest.slice(0, at), ...mine, ...rest.slice(at)]);
          done();
          if (moves.length) ctx.push({ kind: 'flow', moves });
          apply(moves, moves.length ? top : null, seen);
          if (moves.length) ctx.changed();
        },
        back() { done(); home(); },
      };
    }

    // ---- room made for what is not there yet ----
    //
    // Something dragged over the list from elsewhere, or a note as it is
    // typed: the rows below the place make way.
    let gap = null; // { part, rows, at, tall, off }

    // Where a thing at the height `y` of the pad would go: { x, y }.
    function open(y, tall) {
      const was = gap ? null : before();
      if (!gap && !was) return null;
      const g = gap || { part: was.parts[was.at], rows: was.parts[was.at].rows };
      const at = indexAt(g.rows, y);
      const tops = topsOf(g.part, g.rows);
      const off = at ? g.rows[at - 1].box[1] - tops[at - 1] : 0;
      if (!gap || gap.at !== at || gap.tall !== tall) {
        gap = { ...g, at, tall, off };
        spread(g.part, g.rows, at, tall, off);
      }
      return { x: g.part.edge, y: Math.round(tops[at] + off) };
    }
    // The note being typed is `tall` now; `l`: one that is there already.
    function grow(l, tall) {
      if (l && !gap) {
        const was = before();
        const part = was && was.parts.find((p) => p.rows.some((r) => r.units.some((u) => u.links.includes(l))));
        if (!part) return;
        const at = part.rows.findIndex((r) => r.units.some((u) => u.links.includes(l)));
        const own = part.rows[at].units.find((u) => u.links.includes(l)).own;
        const tops = topsOf(part, part.rows);
        gap = { part, rows: part.rows.filter((_, i) => i !== at), at, off: part.rows[at].box[1] - tops[at], more: height(part.rows[at]) - (own[3] - own[1]), tall: 0 };
      }
      if (!gap || gap.tall === tall) return;
      gap.tall = tall;
      spread(gap.part, gap.rows, gap.at, tall + (gap.more || 0), gap.off);
    }
    function close() {
      if (!gap) return;
      gap = null;
      home();
    }

    // ---- in the full window ----

    // Where something from a page goes when it was not dropped somewhere
    // (owner request 2026-11-25: clips made one after another stack, a gap
    // apart, instead of piling up): under everything in the part of the pad
    // that new things go to (view.js, `home`; left of the columns), in line
    // with its lowest item, else at its left.
    function foot() {
      const pad = ctx.pad();
      const part = view.home();
      const mine = (b) => !columnAt(pad, b) && b[0] < Math.max(part.x1, EDGE + 1) && b[2] > part.x0;
      let bottom = pad.columns.length ? pad.columns[0].y + COLUMN_HEAD - ROW_GAP : -Infinity;
      for (const s of pad.strokes) if (mine(strokeBox(s))) bottom = Math.max(bottom, strokeBox(s)[3]);
      const size = ctx.sizes();
      let lowest = null;
      for (const l of pad.links) {
        const [w, h] = size.get(l.id) || [120, 40];
        if (!mine([l.x, l.y, l.x + w, l.y + h])) continue;
        bottom = Math.max(bottom, l.y + h);
        if (!lowest || l.y + h > lowest.b) lowest = { x: l.x, b: l.y + h };
      }
      return [Math.round(lowest ? lowest.x : EDGE), Math.round(bottom === -Infinity ? TOP : bottom + ROW_GAP)];
    }

    // A new item, once drawn, is kept inside the view's width `vw` and
    // moved down past anything it would cover. One dropped where the user
    // let it go (`avoid` false) stays there.
    function settle(link, vw, avoid) {
      const { pan, zoom } = ctx.get();
      const size = ctx.sizes();
      const [w, h] = size.get(link.id);
      const left = -pan.x / zoom + 8;
      const right = (vw - pan.x) / zoom - 8;
      const was = [link.x, link.y];
      if (link.x + w > right) link.x = Math.round(Math.max(left, right - w));
      if (link.x < left) link.x = Math.round(left);
      const boxes = ctx.pad().links.filter((l) => l !== link).map((l) => [l.x, l.y, l.x + size.get(l.id)[0], l.y + size.get(l.id)[1]]);
      for (let i = 0; avoid && i < 40; i++) {
        const hit = boxes.find((b) => link.x < b[2] + 6 && link.x + w > b[0] - 6 && link.y < b[3] + 6 && link.y + h > b[1] - 6);
        if (!hit) break;
        link.y = Math.round(hit[3] + 12);
      }
      if (link.x !== was[0] || link.y !== was[1]) ctx.placed([{ links: [link.id], strokes: [] }]);
    }

    return { before, after, hand, open, grow, close, opened: () => (gap ? gap.at : undefined), places, slide, foot, settle };
  }

  Object.assign(NB, { piecesOf, rowsOf, createFlow });
})();
