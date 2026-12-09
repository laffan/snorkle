// The Notebook (see notebook/base.js): the canvas.
(() => {
  'use strict';
  const NB = window.SnorkleNb;
  const { SVG_NS, capture, createLasso, createLinkChips, createNoteLabels, createPadInk, createPadClipboard, createPadSearch, createTextNotes, clampZoom, dropEmpty, el, newId, panAbout, penDown, penHeard, penUp, shiftItems, strokeBox, takeBack, touches, watchTrackpadZoom } = NB;

  // ---- the canvas (surface.ts) ------------------------------------------------------------

  const PEN_WIDTH = 2;
  const RED_INK = '#ff5f57'; // also notebook.css --nb-red (typed notes' headings)
  const HIT_PX = 12;
  const TAP_PX = 6;
  const STILL_PX = 4;
  const LASSO_HOLD_MS = 500;
  const STALE_MS = 1500;
  const ERASE_PX = 10;
  const ERASER_BUTTON = 32;
  const GLIDE_MS = 350;
  const GRID_PX = 20; // notebook.css, .notepad-canvas background-size

  function createSurface(host, env) {
    const layer = el('div', 'notepad-layer');
    const svg = document.createElementNS(SVG_NS, 'svg');
    svg.setAttribute('class', 'notepad-strokes');
    const labels = el('div', 'notepad-labels');
    layer.append(svg, labels);
    host.appendChild(layer);

    const ink = createPadInk(host, () => env.pad().strokes);
    const under = el('div', 'notepad-layer notepad-under');
    host.prepend(under);
    const chips = new Map();
    const noteLabels = createNoteLabels(env.pad);
    const history = [];
    let current = null;
    let tool = 'pen';
    let color = '';
    let pan = { x: env.pad().pan.x, y: env.pad().pan.y };
    // The scale the pad is drawn at (pinch; notebook/zoom.js): a point of
    // the pad at (x, y) shows at (x·zoom + pan.x, y·zoom + pan.y).
    let zoom = clampZoom(env.pad().pan.z);
    const savePan = () => { env.pad().pan = { x: pan.x, y: pan.y, z: zoom }; };
    // The view's last known size (the panel may be hidden when something
    // arrives from a page).
    let seen = { w: host.clientWidth || 320, h: host.clientHeight || 480 };
    const watchers = new Set();
    const tell = (what) => watchers.forEach((fn) => fn(what));

    let panFrame = 0;
    const showPan = () => {
      panFrame = 0;
      ink.setPan(pan.x, pan.y, zoom);
      layer.style.transform = under.style.transform = `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`;
      host.style.backgroundPosition = `${pan.x}px ${pan.y}px`;
      host.style.backgroundSize = `${GRID_PX * zoom}px ${GRID_PX * zoom}px`;
      host.style.setProperty('--nb-zoom', String(zoom));
      tell('view');
    };
    const applyPan = () => { if (!panFrame) panFrame = requestAnimationFrame(showPan); };

    // A glide of the pan (to a search's match, to a new item, to an item
    // chosen in the list).
    let glide = 0;
    function stopGlide() { cancelAnimationFrame(glide); glide = 0; }

    // The pan eased to `to` (350 ms; a press stops it), then kept.
    function glideTo(to) {
      const from = { ...pan };
      const t0 = performance.now();
      stopGlide();
      const stepGlide = (t) => {
        const k = Math.min(1, (t - t0) / GLIDE_MS);
        const e = 1 - Math.pow(1 - k, 3);
        pan = { x: from.x + (to.x - from.x) * e, y: from.y + (to.y - from.y) * e };
        showPan();
        if (k < 1) glide = requestAnimationFrame(stepGlide);
        else { glide = 0; savePan(); env.changed(); }
      };
      glide = requestAnimationFrame(stepGlide);
    }

    let origin = null;
    const toCanvas = (cx, cy) => {
      const r = origin || host.getBoundingClientRect();
      return [(cx - r.left - pan.x) / zoom, (cy - r.top - pan.y) / zoom];
    };

    const dropEmptyNotes = () => dropEmpty(env.pad());

    const linkChips = createLinkChips(host, {
      moved: (l, dx, dy) => {
        history.push({ kind: 'move', strokes: [], links: [l.id], dx, dy });
        env.changed();
      },
      sized: (l, was) => {
        history.push({ kind: 'size', link: l, was });
        env.changed();
      },
      goTo: (t) => env.goTo(t),
      remove: (l) => removeItems([], [l]),
      toggleFixed: (l) => {
        l.fixed = !l.fixed || undefined;
        history.push({ kind: 'fix', link: l });
        drawLabels();
        env.changed();
      },
      tapText: (l, on, cx, cy) => texts.tap(l, on, cx, cy),
      edit: (l) => texts.edit(l),
      toast: (m) => (env.toast ? env.toast(m) : undefined),
      copyText: (text, done) => env.copyText(text, done),
      zoom: () => zoom,
      // A clip's text dragged out of it: a quote where it was let go.
      quoteAt: (target, at) => (api ? api.addLink(target, null, at) : null),
    });

    const texts = createTextNotes({
      host,
      layer,
      pad: env.pad,
      pan: () => pan,
      zoom: () => zoom,
      place: env.place,
      chipOf: (id) => chips.get(id),
      add: (l) => {
        env.pad().links.push(l);
        history.push({ kind: 'link', id: l.id });
        redrawChip(l);
        env.changed();
      },
      retext: (l, text) => {
        history.push({ kind: 'text', link: l, was: l.text || '' });
        l.text = text;
        redrawChip(l);
        env.changed();
      },
      remove: (l) => removeItems([], [l]),
      goTo: (t) => env.goTo(t),
      openLink: env.openLink,
      flush: env.flush,
    });

    // Search in the pad: notebook/search.js (the closure's state it reads is
    // passed in; `pan` changes, so it is read through a function).
    const padSearch = createPadSearch({ env, chips, layer, labels, ink, host, pan: () => pan, zoom: () => zoom, glideTo });
    const { setSearch, stepSearch, endSearch, refreshSearch } = padSearch;

    function drawLabels() {
      const pad = env.pad();
      labels.replaceChildren();
      under.replaceChildren();
      chips.clear();
      labels.append(...noteLabels.all());
      for (const l of pad.links) {
        const c = linkChips.chip(l);
        chips.set(l.id, c);
        (l.fixed ? under : labels).appendChild(c);
      }
      const editing = chips.get(texts.editing() || '');
      if (editing) editing.classList.add('editing');
      lasso.prune();
      refreshSearch();
      tell('content');
    }

    function redrawChip(l) {
      const old = chips.get(l.id);
      const c = linkChips.chip(l);
      chips.set(l.id, c);
      if (old && old.isConnected) old.replaceWith(c);
      else (l.fixed ? under : labels).appendChild(c);
      lasso.prune();
      refreshSearch();
      tell('content');
    }

    const lasso = createLasso(layer, svg, {
      pad: env.pad,
      lift: (strokes, dx, dy) => ink.lift(strokes, dx, dy),
      chipOf: (id) => chips.get(id),
      moved: (strokes, links, dx, dy) => {
        shift(strokes.map((s) => s.id), links.map((l) => l.id), dx, dy);
        history.push({ kind: 'move', strokes: strokes.map((s) => s.id), links: links.map((l) => l.id), dx, dy });
        env.changed();
      },
      removed: (strokes, links) => removeItems(strokes, links),
    });

    function shift(strokeIds, linkIds, dx, dy) {
      shiftItems(env.pad(), strokeIds, linkIds, dx, dy);
      ink.redraw();
      drawLabels();
    }

    function removeItems(strokes, links) {
      const pad = env.pad();
      pad.strokes = pad.strokes.filter((s) => !strokes.includes(s));
      pad.links = pad.links.filter((l) => !links.includes(l));
      history.push({ kind: 'remove', strokes, notes: dropEmptyNotes(), links });
      ink.redraw();
      drawLabels();
      env.changed();
    }

    // A new link, once drawn, is kept inside the view's width and moved
    // down past anything it would cover (zotero-helper stacked them at the
    // middle, 14 px apart, where a clip could hide a quote). One dropped
    // where the user let it go (`avoid` false) stays there.
    function settle(link, vw, avoid = true) {
      const chip = chips.get(link.id);
      if (!chip) return;
      const w = chip.offsetWidth || 120;
      const h = chip.offsetHeight || 30;
      const left = -pan.x / zoom + 8;
      const right = (vw - pan.x) / zoom - 8;
      if (link.x + w > right) link.x = Math.round(Math.max(left, right - w));
      if (link.x < left) link.x = Math.round(left);
      const boxes = env.pad().links.filter((l) => l !== link).map((l) => {
        const c = chips.get(l.id);
        return [l.x, l.y, l.x + (c ? c.offsetWidth : 120), l.y + (c ? c.offsetHeight : 30)];
      });
      for (let i = 0; avoid && i < 40; i++) {
        const hit = boxes.find((b) => link.x < b[2] + 6 && link.x + w > b[0] - 6 && link.y < b[3] + 6 && link.y + h > b[1] - 6);
        if (!hit) break;
        link.y = Math.round(hit[3] + 12);
      }
      chip.style.left = `${link.x}px`;
      chip.style.top = `${link.y}px`;
      lasso.prune();
      tell('content');
    }

    // Where something from a page goes when it was not dropped somewhere
    // (owner request 2026-11-25: clips made one after another stack, a gap
    // apart, instead of piling up): under everything on the pad, in line
    // with the lowest chip (so a run of clips is one column), else at the
    // left of the view. Chips are measured even while the pad is hidden.
    const STACK_GAP = 24;
    function stackSpot(pad) {
      let bottom = -Infinity;
      for (const s of pad.strokes) bottom = Math.max(bottom, strokeBox(s)[3]);
      const size = linkChips.sizes(pad.links.map((l) => [l, chips.get(l.id)]));
      let lowest = null;
      for (const l of pad.links) {
        const b = l.y + (size.get(l.id) || [0, 40])[1];
        bottom = Math.max(bottom, b);
        if (!lowest || b > lowest.b) lowest = { x: l.x, b };
      }
      const x = lowest ? lowest.x : Math.max(20, (24 - pan.x) / zoom);
      return [Math.round(x), Math.round(bottom === -Infinity ? (40 - pan.y) / zoom : bottom + STACK_GAP)];
    }
    // The pad panned so a stacked item shows: glided to it while the pad
    // is shown (only if it is not in view already), set for next time
    // while it is not.
    function showStacked(link, shown, vw, vh) {
      const [w, h] = (linkChips.sizes([[link, chips.get(link.id)]]).get(link.id) || [120, 40]).map((v) => v * zoom);
      const [x, y] = [link.x * zoom, link.y * zoom];
      const to = { ...pan };
      if (x + to.x < 8 || x + Math.min(w, vw - 16) + to.x > vw - 8) to.x = Math.round(20 - x);
      if (y + h + to.y > vh - 16) to.y = Math.round(vh - 16 - h - y);
      if (y + to.y < 16) to.y = Math.round(Math.max(16, vh * 0.35 - h / 2) - y);
      if (to.x === pan.x && to.y === pan.y) return;
      if (shown) { glideTo(to); return; }
      pan = to;
      savePan();
      showPan();
    }

    function render() {
      lasso.clear();
      pan = { x: env.pad().pan.x, y: env.pad().pan.y };
      zoom = clampZoom(env.pad().pan.z);
      drawLabels();
      cancelAnimationFrame(panFrame);
      showPan();
      ink.drawNow();
    }

    function setTool(t) {
      tool = t;
      host.classList.toggle('erasing', t === 'eraser');
      host.classList.toggle('lassoing', t === 'lasso');
      if (env.toolChanged) env.toolChanged(t);
    }

    function eraseAt(x, y, step) {
      const pad = env.pad();
      const hit = pad.strokes.filter((s) => touches(s, x, y, ERASE_PX / zoom));
      if (!hit.length) return;
      step.strokes.push(...hit);
      pad.strokes = pad.strokes.filter((s) => !hit.includes(s));
      step.notes.push(...dropEmptyNotes());
      ink.redraw();
      drawLabels();
    }

    let g = null;
    let heardAt = 0;
    const me = {};

    function armHold(gs) {
      gs.hold = setTimeout(() => {
        if (g !== gs || (gs.kind !== 'write' && gs.kind !== 'pan')) return;
        if (gs.kind === 'write') ink.drop();
        g = { ...gs, kind: 'lasso', hold: 0, borrowed: true };
        lasso.begin(...toCanvas(gs.from[0], gs.from[1]));
        if (env.lassoBorrowed) env.lassoBorrowed(true);
      }, LASSO_HOLD_MS);
    }

    function onDown(e) {
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      const pen = e.pointerType === 'pen';
      if (e.pointerType === 'touch') fingers.add(e.pointerId);
      // A second finger while one pans: a pinch.
      if (g && g.kind === 'pan' && g.touch && e.pointerType === 'touch' && e.pointerId !== g.id) { startPinch(e); return; }
      if (g) {
        if (pen || performance.now() - heardAt > STALE_MS) end(g, 'pointercancel', g.last[0], g.last[1]);
        else return;
      }
      if (!pen && !e.isPrimary) return;
      e.preventDefault();
      capture(host, e.pointerId);
      stopGlide();
      origin = host.getBoundingClientRect();
      heardAt = performance.now();
      if (e.pointerType !== 'touch') penDown(me);
      const press = { id: e.pointerId, from: [e.clientX, e.clientY], last: [e.clientX, e.clientY], t0: heardAt, hold: 0, touch: e.pointerType === 'touch' };
      const [x, y] = toCanvas(e.clientX, e.clientY);
      let cleared = false;
      if (lasso.has()) {
        if (lasso.contains(x, y)) { g = { ...press, kind: 'move' }; return; }
        lasso.clear();
        cleared = true;
      }
      // Only a pencil draws (owner request 2026-11-16): a finger, a mouse
      // or a trackpad pans, a tap is a tap, and holding still selects (the
      // lasso). The eraser and lasso tools, when chosen, work with a mouse.
      const mouseTool = e.pointerType === 'mouse' && (tool === 'eraser' || tool === 'lasso');
      if (e.pointerType === 'touch' || (e.pointerType !== 'pen' && !mouseTool)) {
        g = { ...press, kind: 'pan', panning: false, cleared };
        armHold(g);
        return;
      }
      if (tool === 'eraser' || e.buttons & ERASER_BUTTON) {
        g = { ...press, kind: 'erase', step: { strokes: [], notes: [] } };
        eraseAt(x, y, g.step);
        return;
      }
      if (tool === 'lasso') {
        g = { ...press, kind: 'lasso' };
        lasso.begin(x, y);
        return;
      }
      g = { ...press, kind: 'write', pts: [x, y], mouse: e.pointerType === 'mouse' };
      ink.begin(x, y, color, PEN_WIDTH);
      armHold(g);
    }

    function onMove(e) {
      if (g && g.kind === 'pinch') { pinchMove(e); return; }
      if (!g || e.pointerId !== g.id) return;
      heardAt = performance.now();
      penHeard(heardAt);
      const [dx, dy] = [e.clientX - g.last[0], e.clientY - g.last[1]];
      g.last = [e.clientX, e.clientY];
      const away = Math.hypot(e.clientX - g.from[0], e.clientY - g.from[1]);
      if (g.hold && away > STILL_PX) { clearTimeout(g.hold); g.hold = 0; }
      const [x, y] = toCanvas(e.clientX, e.clientY);
      if (g.kind === 'pan') {
        if (!g.panning && away <= TAP_PX) return;
        g.panning = true;
        pan = { x: pan.x + dx, y: pan.y + dy };
        applyPan();
      } else if (g.kind === 'lasso') lasso.extend(x, y);
      else if (g.kind === 'move') lasso.drag((e.clientX - g.from[0]) / zoom, (e.clientY - g.from[1]) / zoom);
      else if (g.kind === 'erase') eraseAt(x, y, g.step);
      else {
        const n = g.pts.length;
        if (Math.hypot(x - g.pts[n - 2], y - g.pts[n - 1]) < 0.8) return;
        g.pts.push(Math.round(x * 10) / 10, Math.round(y * 10) / 10);
        ink.extend(g.pts);
      }
    }

    function noteAt(cx, cy) {
      const [x, y] = toCanvas(cx, cy);
      const pad = env.pad();
      for (let i = pad.strokes.length - 1; i >= 0; i--) if (touches(pad.strokes[i], x, y, HIT_PX / zoom)) return pad.strokes[i].note;
      return null;
    }

    function tapOn(cx, cy) {
      const id = noteAt(cx, cy);
      const note = id ? env.pad().notes.find((n) => n.id === id) : null;
      if (note && note.url) return env.goTo({ kind: 'page', url: note.url, title: note.title });
      const fixed = env.pad().links.find((l) => {
        const c = l.fixed && chips.get(l.id);
        const r = c && c.getBoundingClientRect();
        return r && cx >= r.left && cx <= r.right && cy >= r.top && cy <= r.bottom;
      });
      if (fixed) env.goTo(linkChips.linkAt(fixed, chips.get(fixed.id), cx, cy) || fixed.target);
      else texts.bareTap(cx, cy);
      return undefined;
    }

    function onUp(e) {
      fingers.delete(e.pointerId);
      if (g && g.kind === 'pinch' ? g.at.has(e.pointerId) : g && e.pointerId === g.id) end(g, e.type, e.clientX, e.clientY);
    }

    // ---- zoom: two fingers pinch (here), a trackpad pinches (zoom.js) ----
    const fingers = new Set();
    function setZoom(nz, vx, vy) {
      nz = clampZoom(nz);
      if (nz === zoom) return;
      pan = panAbout(pan, zoom, nz, vx, vy);
      zoom = nz;
      applyPan();
      if (env.zoomChanged) env.zoomChanged(zoom);
    }
    // The point of the pad under the two fingers' middle stays under it.
    function startPinch(e) {
      e.preventDefault();
      capture(host, e.pointerId);
      clearTimeout(g.hold);
      const at = new Map([[g.id, g.last], [e.pointerId, [e.clientX, e.clientY]]]);
      const [a, b] = [...at.values()];
      g = { kind: 'pinch', at, last: g.last, from: g.from, t0: g.t0, hold: 0, d0: Math.max(1, Math.hypot(a[0] - b[0], a[1] - b[1])), z0: zoom };
    }
    function pinchMove(e) {
      if (!g.at.has(e.pointerId)) return;
      heardAt = performance.now();
      g.at.set(e.pointerId, [e.clientX, e.clientY]);
      g.last = [e.clientX, e.clientY];
      const [a, b] = [...g.at.values()];
      const mid = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
      const r = origin || host.getBoundingClientRect();
      if (!g.mid) g.mid = mid;
      // The pan follows the middle as it moves (two-finger pan), then the
      // scale changes about it.
      pan = { x: pan.x + mid[0] - g.mid[0], y: pan.y + mid[1] - g.mid[1] };
      g.mid = mid;
      setZoom(g.z0 * Math.hypot(a[0] - b[0], a[1] - b[1]) / g.d0, mid[0] - r.left, mid[1] - r.top);
      applyPan();
    }
    const zoomDone = () => { stopGlide(); savePan(); env.changed(); };
    const trackpad = watchTrackpadZoom(host, {
      zoomBy(f, cx, cy) {
        stopGlide();
        const r = host.getBoundingClientRect();
        setZoom(zoom * f, cx - r.left, cy - r.top);
      },
      touching: () => fingers.size > 0,
      ended: zoomDone,
    });

    function end(done, type, cx, cy) {
      if (g !== done) return;
      g = null;
      origin = null;
      clearTimeout(done.hold);
      penUp(me);
      const tap = type === 'pointerup' && Math.hypot(cx - done.from[0], cy - done.from[1]) < TAP_PX && performance.now() - done.t0 < LASSO_HOLD_MS;
      if (done.kind === 'pinch') { zoomDone(); return; }
      if (done.kind === 'lasso') {
        lasso.finish();
        if (done.borrowed && env.lassoBorrowed) env.lassoBorrowed(false);
        return;
      }
      if (done.kind === 'move') {
        if (tap) lasso.clear();
        else lasso.drop((cx - done.from[0]) / zoom, (cy - done.from[1]) / zoom);
        return;
      }
      if (done.kind === 'erase') {
        if (done.step.strokes.length) {
          history.push({ kind: 'erase', ...done.step });
          env.changed();
        }
        return;
      }
      if (done.kind === 'pan') {
        if (tap && !done.cleared) tapOn(cx, cy);
        else if (done.panning) { env.pad().pan = { ...pan }; env.changed(); }
        return;
      }
      if (done.mouse && tap) {
        ink.drop();
        tapOn(cx, cy);
        return;
      }
      if (type === 'pointercancel' && done.pts.length < 4) { ink.drop(); return; }
      ink.finish();
      finishStroke(done.pts);
    }

    function finishStroke(pts) {
      const pad = env.pad();
      const place = env.place();
      const visit = place ? place.visit : -1;
      let note = current && current.visit === visit && pad.notes.some((n) => n.id === current.note) ? current.note : '';
      if (!note) {
        note = newId('note');
        const n = { id: note, createdMs: Date.now() };
        if (place && place.url) { n.url = place.url; if (place.title) n.title = place.title; }
        pad.notes.push(n);
        current = { note, visit };
      }
      const stroke = { id: newId('s'), points: pts, width: PEN_WIDTH, color, note };
      pad.strokes.push(stroke);
      history.push({ kind: 'stroke', id: stroke.id });
      const lab = noteLabels.grew(stroke);
      if (lab && !lab.isConnected) labels.prepend(lab);
      if (padSearch.active()) refreshSearch();
      tell('content');
      env.changed();
    }

    function onWheel(e) {
      if (trackpad.onWheel(e)) return;
      e.preventDefault();
      stopGlide();
      pan = { x: pan.x - e.deltaX, y: pan.y - e.deltaY };
      applyPan();
      savePan();
      env.changed();
    }

    const stopTouch = (e) => {
      if (!(e.target.closest && e.target.closest('.notepad-link-menu, .notepad-selection-menu, .notepad-text-editor'))) e.preventDefault();
    };
    host.addEventListener('pointerdown', onDown);
    window.addEventListener('pointermove', onMove, true);
    window.addEventListener('pointerup', onUp, true);
    window.addEventListener('pointercancel', onUp, true);
    host.addEventListener('wheel', onWheel, { passive: false });
    host.addEventListener('touchstart', stopTouch, { passive: false });
    host.addEventListener('touchmove', stopTouch, { passive: false });
    const sizeWatch = new ResizeObserver(() => {
      if (host.clientWidth && host.clientHeight) seen = { w: host.clientWidth, h: host.clientHeight };
    });
    sizeWatch.observe(host);

    render();

    // Copy and paste of the lasso's items: notebook/clipboard.js.
    const clipboard = createPadClipboard({
      env, lasso, ink, history, drawLabels,
      view: () => ({ x: -pan.x / zoom, y: -pan.y / zoom, w: (host.clientWidth || seen.w) / zoom, h: (host.clientHeight || seen.h) / zoom }),
    });

    const api = {
      render,
      tool: () => tool,
      zoom: () => zoom,
      // The scale set about the middle of the view (the zoom button: 1).
      zoomTo(nz) {
        stopGlide();
        setZoom(nz, (host.clientWidth || seen.w) / 2, (host.clientHeight || seen.h) / 2);
        zoomDone();
      },
      // An item chosen in the list: the pad glides to it (its top left a
      // little in from the view's).
      showItem(l) {
        if (!env.pad().links.includes(l)) return;
        glideTo({ x: Math.round(24 - l.x * zoom), y: Math.round(40 - l.y * zoom) });
      },
      // An item deleted from the list (one undo brings it back).
      removeLink(l) { if (env.pad().links.includes(l)) removeItems([], [l]); },
      setTool,
      setColor(c) {
        color = c;
        const picked = lasso.strokes().filter((s) => s.color !== c);
        if (!picked.length) return lasso.strokes().length > 0;
        history.push({ kind: 'recolor', was: picked.map((s) => [s, s.color]) });
        for (const s of picked) s.color = c;
        ink.redraw();
        env.changed();
        return true;
      },
      // A link (or, with `clip`, a clip `w` wide) from a page: where it was
      // dropped (`at`, a client point), else stacked under everything on
      // the pad (stackSpot) and the pad panned to it: at once while it is
      // shown, for next time while it is not.
      addLink(target, clip, at) {
        const pad = env.pad();
        const shown = host.clientWidth > 0 && host.clientHeight > 0;
        const vw = shown ? host.clientWidth : seen.w;
        const vh = shown ? host.clientHeight : seen.h;
        const half = clip ? Math.max(80, Math.min(clip.w, (vw / zoom) * 0.7)) / 2 : 90;
        const link = { id: newId('link'), x: 0, y: 0, target };
        if (clip) { link.image = clip.image; if (clip.imageDark) link.imageDark = clip.imageDark; link.w = Math.round(half * 2); }
        const dropped = shown && at;
        if (dropped) {
          const [x, y] = toCanvas(at.x, at.y);
          link.x = Math.round(x - (clip ? half : 12));
          link.y = Math.round(y - 12);
        } else [link.x, link.y] = stackSpot(pad);
        pad.links.push(link);
        history.push({ kind: 'link', id: link.id });
        drawLabels();
        if (dropped) settle(link, vw, false);
        else showStacked(link, shown, vw, vh);
        env.changed();
        return link;
      },
      // A typed note with `text` (dropped text from outside a page), its
      // top left where it was let go.
      addText(text, target, at, avoid = false) {
        const [x, y] = toCanvas(at.x, at.y);
        const link = { id: newId('text'), x: Math.round(x), y: Math.round(y), target, text };
        env.pad().links.push(link);
        history.push({ kind: 'link', id: link.id });
        drawLabels();
        settle(link, host.clientWidth || seen.w, avoid);
        env.changed();
        return link;
      },
      // A picture made later (its dark copy) is given to its link.
      setDark(link, dark) {
        if (!env.pad().links.includes(link) || !dark) return;
        link.imageDark = dark;
        redrawChip(link);
        env.changed();
      },
      undo() {
        texts.commit();
        const step = history.pop();
        if (!step) return;
        lasso.clear();
        takeBack(env.pad(), step);
        ink.redraw();
        drawLabels();
        env.changed();
      },
      canUndo: () => history.length > 0,
      clear() {
        texts.commit();
        const pad = env.pad();
        if (!pad.strokes.length && !pad.links.length) return;
        history.push({ kind: 'clear', strokes: pad.strokes, notes: pad.notes, links: pad.links });
        pad.strokes = [];
        pad.notes = [];
        pad.links = [];
        current = null;
        render();
        env.changed();
      },
      commitText: () => texts.commit(),
      ...clipboard,
      typeAt: (cx, cy, text) => texts.typeAt(cx, cy, text),
      // Text from elsewhere: a web address becomes a link, other text a
      // typed note, near the view's top left.
      pasteText(text) {
        const r = host.getBoundingClientRect();
        const at = { x: r.left + 30, y: r.top + 40 };
        if (/^https?:\/\/\S+$/i.test(text)) this.addLink({ kind: 'page', url: text, title: text });
        else this.addText(text, { kind: 'page' }, at, true);
      },
      watch(fn) { watchers.add(fn); return () => watchers.delete(fn); },
      closeMenus() { linkChips.closeMenu(); lasso.clear(); },
      search: setSearch,
      stepSearch,
      endSearch,
    };
    return api;
  }

  Object.assign(NB, { PEN_WIDTH, RED_INK, HIT_PX, TAP_PX, STILL_PX, LASSO_HOLD_MS, STALE_MS, ERASE_PX, ERASER_BUTTON, GLIDE_MS, createSurface });
})();
