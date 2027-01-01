// The Notebook (see notebook/base.js): copy and paste of the lasso's items.
(() => {
  'use strict';
  const NB = window.SnorkleNb;
  const { bounds, itemsText, newId } = NB;

  // Split out of the canvas (notebook/surface.js) for the 700-line rule:
  // `ctx` carries what it uses of the canvas's closure; `view()` is the
  // part of the pad in view, in the pad's own units.
  function createPadClipboard(ctx) {
    const { env, lasso, ink, history, drawLabels, flow } = ctx;

    // Copy (2026-11-16): the selected strokes (with their notes) and
    // links, as data to paste back in, and as plain text for other apps.
    function copyItems() {
      const sel = lasso.selected();
      if (!sel.strokes.length && !sel.links.length) return null;
      const noteIds = new Set(sel.strokes.map((st) => st.note));
      const items = JSON.parse(JSON.stringify({
        strokes: sel.strokes,
        notes: env.pad().notes.filter((n) => noteIds.has(n.id)),
        links: sel.links,
      }));
      return { items, text: itemsText(sel.links) || 'Handwriting from the Snorkle notebook' };
    }
    function cutItems() {
      const c = copyItems();
      if (c) lasso.remove();
      return c;
    }
    // Items copied before: placed `step` × 24 px down and right of where
    // they were while that is in view, else at the view's top left; new
    // ids; selected, to be moved at once. In the sidebar, in the list there
    // (flow.js). One undo takes them away.
    function pasteItems(items, step) {
      const pad = env.pad();
      let box = [Infinity, Infinity, -Infinity, -Infinity];
      const grow = (b) => { box = [Math.min(box[0], b[0]), Math.min(box[1], b[1]), Math.max(box[2], b[2]), Math.max(box[3], b[3])]; };
      for (const st of items.strokes) grow(bounds(st.points));
      for (const l of items.links) grow([l.x, l.y, l.x + (l.w || 120), l.y + (l.h || 40)]);
      if (!Number.isFinite(box[0])) return;
      const v = ctx.view();
      const inView = box[0] >= v.x && box[1] >= v.y && box[0] < v.x + v.w - 40 && box[1] < v.y + v.h - 40;
      const dx = inView ? 24 * step : Math.round(v.x + 30 - box[0]);
      const dy = inView ? 24 * step : Math.round(v.y + 40 - box[1]);
      const ids = new Map();
      const notes = items.notes.map((n) => { const id = newId('note'); ids.set(n.id, id); return { ...n, id, createdMs: Date.now() }; });
      const strokes = items.strokes.map((st) => {
        if (!ids.has(st.note)) { const id = newId('note'); ids.set(st.note, id); notes.push({ id, createdMs: Date.now() }); }
        return { ...st, id: newId('s'), note: ids.get(st.note), points: st.points.map((p, i) => Math.round((p + (i % 2 ? dy : dx)) * 10) / 10) };
      });
      const links = items.links.map((l) => ({ ...l, id: newId(l.text !== undefined ? 'text' : 'link'), x: Math.round(l.x + dx), y: Math.round(l.y + dy), fixed: undefined }));
      const was = links.length ? flow.before() : null;
      pad.notes.push(...notes);
      pad.strokes.push(...strokes);
      pad.links.push(...links);
      const made = { kind: 'paste', strokes: strokes.map((x) => x.id), links: links.map((x) => x.id), notes: notes.map((x) => x.id) };
      history.push(made);
      ink.redraw();
      drawLabels();
      flow.after(was, made, { links, strokes, y: box[1] + dy });
      lasso.selectItems(strokes, links);
      env.changed();
    }

    return { copyItems, cutItems, pasteItems };
  }

  Object.assign(NB, { createPadClipboard });
})();
