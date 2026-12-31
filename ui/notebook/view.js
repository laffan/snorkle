// The Notebook (see notebook/base.js): what of the pad is in view (owner
// request 2026-12-31).
//
// The pad is one surface with columns on it (`pad.columns`: a name, a place
// and a width; an item is in the column its middle lies in). It is seen in
// two ways:
//
// - docked, in the sidebar: one part of the pad at a time, across its whole
//   width, scrolled up and down only. The parts (`stops`) are the columns
//   and, for what lies outside them, bands made here: items one above the
//   other are one band; a pad written wide has several. Each is drawn as
//   large as fits the panel (100 % at most), so nothing lies out of reach
//   to the side. The bar's row of names goes from one to the next.
// - in the full window: everything, panned any way and zoomed (zoom.js).
//
// The pan is kept with the pad (`pan`), in either view; docked, the part
// shown is the one nearest to it.
(() => {
  'use strict';
  const NB = window.SnorkleNb;
  const { clampZoom, el } = NB;

  const COLUMN_W = 340;
  const COLUMN_GAP = 40;
  const COLUMN_HEAD = 34;
  const EDGE = 12;
  // A band wider than the panel at this scale is cut into several.
  const MIN_FIT = 0.5;
  const GLIDE_MS = 350;
  // A finger's flick: the speed it leaves with fades as iPadOS scrolls do.
  const FLING_FADE = 0.998;
  const FLING_MIN = 0.12;

  const middle = (b) => (b[0] + b[2]) / 2;
  const columnAt = (pad, b) => (pad.columns || []).find((c) => middle(b) >= c.x - COLUMN_GAP / 2 && middle(b) < c.x + c.w + COLUMN_GAP / 2) || null;

  /** The parts of the pad a panel `vw` wide shows one at a time, left to
   *  right: { name, column, x0, x1, top, bottom }. `boxes`: every item's,
   *  [x0, y0, x1, y1]. The first band outside the columns (`home`) is
   *  always there, empty or not: new things go to it. */
  function stopsOf(pad, boxes, vw) {
    const columns = pad.columns || [];
    const held = new Map(columns.map((c) => [c, { name: c.name, column: c, x0: c.x, x1: c.x + c.w, top: c.y, bottom: c.y + COLUMN_HEAD }]));
    const grow = (s, b) => {
      s.x0 = Math.min(s.x0, b[0]); s.x1 = Math.max(s.x1, b[2]);
      s.top = Math.min(s.top, b[1]); s.bottom = Math.max(s.bottom, b[3]);
    };
    const most = Math.max(vw / MIN_FIT, COLUMN_W + 2 * EDGE);
    const bands = [];
    const loose = [];
    for (const b of boxes) {
      const c = columnAt(pad, b);
      if (c) grow(held.get(c), b);
      else loose.push(b);
    }
    for (const b of loose.sort((p, q) => p[0] - q[0])) {
      const last = bands[bands.length - 1];
      if (last && b[0] < last.x1 + EDGE && Math.max(last.x1, b[2]) - last.x0 <= most) grow(last, b);
      else bands.push({ name: '', column: null, x0: b[0], x1: b[2], top: b[1], bottom: b[3] });
    }
    if (!bands.length || bands[0].x0 > EDGE + COLUMN_W) bands.unshift({ name: '', column: null, x0: EDGE, x1: EDGE, top: 0, bottom: 0 });
    // The first band starts at the pad's own left edge, so its one item
    // does not pull the view along as it is dragged.
    if (bands[0].x0 > EDGE) bands[0].x0 = EDGE;
    bands[0].home = true;
    bands.forEach((b, i) => { b.name = columns.length ? (i ? `New (${i + 1})` : 'New') : `Part ${i + 1}`; });
    return [...bands, ...held.values()].sort((p, q) => p.x0 - q.x0);
  }

  // ctx: { host, pad(), boxes(), get() → { pan, zoom }, put(pan, zoom)
  // (draws), keep() (stores the pan), seen() → { w, h }, moved(stops, at) }.
  function createPadView(ctx) {
    const { host } = ctx;
    let full = false;
    let stops = null; // made when needed; dropped as the pad changes
    let at = 0;

    const size = () => {
      const w = host.clientWidth;
      const h = host.clientHeight;
      return w && h ? { w, h } : ctx.seen();
    };
    // Docked, a column's heading is not drawn (the bar names the part).
    const list = () => {
      if (!stops) {
        stops = stopsOf(ctx.pad(), ctx.boxes(), size().w);
        if (!full) for (const s of stops) if (s.column) s.top = Math.min(s.bottom, s.column.y + COLUMN_HEAD);
      }
      return stops;
    };
    const fitOf = (s) => clampZoom(Math.min(1, size().w / Math.max(1, s.x1 - s.x0 + EDGE)));
    const lockX = (s, z) => Math.round(EDGE - s.x0 * z);

    // The pan kept within what there is to see: docked, from the part's
    // first item to half a panel past its last (room to write on); in the
    // full window, some of the pad always in view.
    function clamp(p, z) {
      const { w, h } = size();
      if (!full) {
        const s = list()[at];
        const max = 22 - s.top * z;
        const min = Math.min(max, h * 0.5 - s.bottom * z);
        return { x: lockX(s, z), y: Math.min(max, Math.max(min, p.y)) };
      }
      const all = list();
      const x0 = Math.min(...all.map((s) => s.x0)) * z;
      const x1 = Math.max(...all.map((s) => s.x1)) * z;
      const y0 = Math.min(...all.map((s) => s.top)) * z;
      const y1 = Math.max(...all.map((s) => s.bottom)) * z;
      const some = 80;
      return {
        x: Math.min(w - some - x0, Math.max(some - x1, p.x)),
        y: Math.min(h - some - y0, Math.max(some - y1, p.y)),
      };
    }

    // Docked: the part shown at the scale that fits it, at the same height.
    function lock(topY) {
      const s = list()[at];
      const z = fitOf(s);
      ctx.put(clamp({ x: 0, y: -topY * z }, z), z);
      ctx.moved(list(), at);
    }
    // A box's part: its column, else the band its middle is over.
    function partOf(b) {
      const c = columnAt(ctx.pad(), b);
      const x = middle(b);
      const i = list().findIndex((s) => (c ? s.column === c : !s.column && x >= s.x0 - 1 && x <= s.x1 + 1));
      return i < 0 ? at : i;
    }
    const topOf = () => { const { pan, zoom } = ctx.get(); return -pan.y / zoom; };
    function nearest() {
      const { pan, zoom } = ctx.get();
      const x = (EDGE - pan.x) / zoom;
      let best = 0;
      list().forEach((s, i) => { if (Math.abs(s.x0 - x) < Math.abs(list()[best].x0 - x)) best = i; });
      return best;
    }

    // ---- moving: glides, flicks ----
    let frame = 0;
    const stop = () => { cancelAnimationFrame(frame); frame = 0; };
    function glideTo(to) {
      stop();
      const { pan: from, zoom } = ctx.get();
      const t0 = performance.now();
      const step = (t) => {
        const k = Math.min(1, Math.max(0, (t - t0) / GLIDE_MS));
        const e = 1 - Math.pow(1 - k, 3);
        ctx.put({ x: from.x + (to.x - from.x) * e, y: from.y + (to.y - from.y) * e }, zoom);
        if (k < 1) frame = requestAnimationFrame(step);
        else { frame = 0; ctx.keep(); }
      };
      frame = requestAnimationFrame(step);
    }
    let speed = { x: 0, y: 0, t: 0 };
    function moveBy(dx, dy) {
      const { pan, zoom } = ctx.get();
      const now = performance.now();
      const dt = Math.max(1, now - speed.t);
      const old = dt < 100 ? 0.3 : 0;
      speed = { x: (dx / dt) * (1 - old) + speed.x * old, y: (dy / dt) * (1 - old) + speed.y * old, t: now };
      ctx.put(clamp({ x: pan.x + (full ? dx : 0), y: pan.y + dy }, zoom), zoom);
    }
    // The end of a pan: a finger's goes on with the speed it had.
    function release(finger) {
      let { x: vx, y: vy } = speed;
      if (!full) vx = 0;
      if (!finger || performance.now() - speed.t > 60 || Math.hypot(vx, vy) < FLING_MIN) { ctx.keep(); return; }
      stop();
      let last = performance.now();
      const step = (t) => {
        const dt = Math.min(50, Math.max(0, t - last));
        last = t;
        const { pan, zoom } = ctx.get();
        const to = clamp({ x: pan.x + vx * dt, y: pan.y + vy * dt }, zoom);
        const stuck = Math.abs(to.x - pan.x) + Math.abs(to.y - pan.y) < 0.05 && dt > 0;
        ctx.put(to, zoom);
        const fade = Math.pow(FLING_FADE, dt);
        vx *= fade; vy *= fade;
        if (stuck || Math.hypot(vx, vy) < 0.02) { frame = 0; ctx.keep(); } else frame = requestAnimationFrame(step);
      };
      frame = requestAnimationFrame(step);
    }

    // Brings a box of the pad into view: 'near' moves only if it is not in
    // view already; 'top' puts it at the top. `now`: without the glide.
    function reveal(b, how = 'near', now = false) {
      const { w, h } = size();
      let jump = now;
      if (!full) {
        const i = partOf(b);
        if (i !== at) { at = i; jump = true; lock(topOf()); }
      }
      const { pan, zoom: z } = ctx.get();
      const [x0, y0, x1, y1] = b.map((v) => v * z);
      const inX = x0 + pan.x >= 0 && x1 + pan.x <= w;
      const inY = y0 + pan.y >= 0 && y1 + pan.y <= h;
      if (how === 'near' && inY && (inX || !full) && !jump) return;
      const to = clamp({
        x: inX && how === 'near' ? pan.x : x1 - x0 > w * 0.9 || how === 'top' ? 24 - x0 : w / 2 - (x0 + x1) / 2,
        y: how === 'top' ? 40 - y0 : inY ? pan.y : y1 - y0 > h * 0.8 ? 20 - y0 : h / 2 - (y0 + y1) / 2,
      }, z);
      if (Math.abs(to.x - pan.x) < 1 && Math.abs(to.y - pan.y) < 1) return;
      if (!jump) { glideTo(to); return; }
      ctx.put(to, z);
      ctx.keep();
    }

    return {
      full: () => full,
      /** Docked or full; the same part of the pad stays in view. */
      setFull(on) {
        if (on === full) return;
        stop();
        let top = topOf();
        const s = list()[at] || list()[0];
        // The panel is another width now.
        stops = null;
        if (on) {
          full = true;
          const { w } = size();
          // At the top of the part: with the columns' headings, above it.
          const heads = Math.min(...ctx.pad().columns.map((c) => c.y)) - 14;
          if (top > heads && top < heads + 2 * COLUMN_HEAD + 14) top = heads;
          // From the pad's left edge, or from the part that was shown when
          // it would not be in view then.
          const left = list()[0].x0;
          const x = s.x0 - left + Math.min(COLUMN_W, s.x1 - s.x0) + 60 <= w ? left : s.x0;
          ctx.put(clamp({ x: 40 - x, y: Math.min(40, -top) }, 1), 1);
        } else {
          full = false;
          at = nearest();
          lock(top);
        }
        ctx.keep();
      },
      stops: list,
      /** Which part a box is in (its place in `stops`). */
      partOf,
      at: () => at,
      home: () => list().find((s) => s.home),
      go(i) {
        if (full || !list()[i]) return;
        stop();
        at = i;
        const s = list()[i];
        // A column from its top; new things from the newest, at the foot.
        const z = fitOf(s);
        lock(s.home ? (s.bottom * z + 24 - size().h) / z : -1e9);
        ctx.keep();
      },
      /** After the pad is read or replaced, or the panel changes size. */
      settle() { stops = null; if (!full) { at = nearest(); lock(topOf()); } },
      resized() { stops = null; if (!full) { at = Math.min(at, list().length - 1); lock(topOf()); } },
      /** The pad was sorted: its top left in the full window; docked, the
       *  first part with anything in it when the one shown is empty now. */
      sorted() {
        const all = list();
        if (full) {
          const top = Math.min(...ctx.pad().columns.map((c) => c.y), ...all.filter((s) => s.bottom > s.top).map((s) => s.top));
          const { zoom } = ctx.get();
          glideTo(clamp({ x: 40 - all[0].x0 * zoom, y: (14 - top) * zoom }, zoom));
          return;
        }
        const s = all[at];
        if (s && s.bottom <= s.top && all[1]) this.go(at ? 0 : 1);
      },
      /** The pad's items changed: the same part (it may have moved). */
      changed() {
        const was = stops && stops[at];
        stops = null;
        if (full) return;
        const all = list();
        const same = !was ? -1 : was.home ? all.findIndex((s) => s.home) : all.findIndex((s) => (was.column ? s.column === was.column : !s.column && !s.home && Math.abs(s.x0 - was.x0) < COLUMN_W));
        at = same >= 0 ? same : nearest();
        lock(topOf());
      },
      clamp: (p) => clamp(p, ctx.get().zoom),
      moveBy, release, reveal, stop,
    };
  }

  // ---- the columns' headings -----------------------------------------------
  //
  // On the pad, above their items: the name, over a line as wide as the
  // column. A right-click (or a press held) renames it or takes the column
  // away (its items stay where they are). `ctx`: { pad(), menu, push(step),
  // changed(), redraw() }.
  function columnHeads(ctx) {
    const pad = ctx.pad();
    if (!pad.columns.length) return [];
    const was = () => ({ kind: 'arrange', moves: [], columns: pad.columns.map((c) => ({ ...c })) });
    const place = (e, x, y, w) => Object.assign(e.style, { left: `${x}px`, top: `${y}px`, width: `${w}px` });
    const heads = pad.columns.map((c) => {
      const e = el('div', 'notepad-column', c.name);
      place(e, c.x, c.y, c.w);
      const rename = () => {
        const f = el('input', 'notepad-column-name');
        f.value = c.name;
        f.maxLength = 40;
        f.setAttribute('aria-label', 'Column name');
        let done = false;
        const finish = (keep) => {
          if (done) return;
          done = true;
          const name = f.value.replace(/\s+/g, ' ').trim();
          if (keep && name && name !== c.name) { ctx.push(was()); c.name = name; ctx.changed(); }
          ctx.redraw();
        };
        f.addEventListener('keydown', (ev) => {
          ev.stopPropagation();
          if (ev.key === 'Enter') finish(true);
          else if (ev.key === 'Escape') { ev.preventDefault(); finish(false); }
        });
        f.addEventListener('blur', () => finish(true));
        f.addEventListener('pointerdown', (ev) => ev.stopPropagation());
        e.replaceChildren(f);
        f.focus();
        f.select();
      };
      const menu = (at, touch) => ctx.menu([
        { label: 'Rename', icon: 'edit', keeps: true, run: rename },
        '-',
        { label: 'Remove Heading', icon: 'close', run: () => { ctx.push(was()); pad.columns = pad.columns.filter((x) => x !== c); ctx.redraw(); ctx.changed(); } },
      ], at, { node: e, touch, label: c.name });
      e.addEventListener('contextmenu', (ev) => { ev.preventDefault(); menu({ x: ev.clientX, y: ev.clientY }, false); });
      e.addEventListener('dblclick', rename);
      let hold = 0;
      const off = () => clearTimeout(hold);
      e.addEventListener('pointerdown', (ev) => { if (ev.pointerType === 'touch') { off(); hold = setTimeout(() => menu({ node: e }, true), 450); } });
      for (const t of ['pointerup', 'pointercancel', 'pointermove']) e.addEventListener(t, (ev) => { if (t !== 'pointermove' || Math.hypot(ev.movementX, ev.movementY) > 2) off(); });
      return e;
    });
    // What is not in a column yet, left of them.
    const first = pad.columns.reduce((a, c) => (c.x < a.x ? c : a));
    if (first.x >= EDGE + COLUMN_W) {
      const e = el('div', 'notepad-column new', 'New');
      place(e, EDGE, first.y, COLUMN_W);
      heads.unshift(e);
    }
    return heads;
  }

  Object.assign(NB, { COLUMN_W, COLUMN_GAP, COLUMN_HEAD, EDGE, GLIDE_MS, columnAt, stopsOf, createPadView, columnHeads });
})();
