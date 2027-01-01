// The Notebook (see notebook/base.js): the notebook: its bar over the canvas.
(() => {
  'use strict';
  const NB = window.SnorkleNb;
  const { ICONS, RED_INK, SVG_NS, WRITING_PAUSE_MS, capture, createFindField, createItemList, createSurface, darkCopy, el, emptyPad, icon, pageOf, penRestedMs, pref, setPref } = NB;

  // ---- the notebook: its bar over the canvas (NotepadBody.tsx) ----------------------------------

  const COLOR_KEY = 'nbPenColor';
  const BIG_KEY = 'nbListBig';
  const TOOLS_KEY = 'nbTools';
  const SAVE_MS = 600;

  // `root`: the panel to fill. `env` (from chrome/wiring.js):
  //   invoke(cmd, args) → Promise; toast(text);
  //   place() → { url, title } of the page shown (null: none, or private);
  //   goTo(target) — open a link's page; openLink(href) — a typed link;
  //   setClipMode(on) → Promise<boolean>; dragLink(phase, x, y, fromX, fromY)
  //   → Promise<target|null> on 'end'; count(n) — the number of items
  //   (chips, not strokes) after each change, for the notebook's button;
  //   menu(items, at, opts) — the chrome's context menu;
  //   setFull(on) — the notebook over the whole window, or back in the
  //   sidebar (the chrome then calls the notebook's own `setFull`);
  //   sort — the AI service that sorts older items (notebook/sort.js);
  //   readPicture(id) → Promise<words> — where the words are in a stored
  //   clip's picture (notebook/search.js);
  //   copyText(text, done) → Promise — plain text on the system clipboard
  //   (natively; toasts `done`, or that it failed).
  function create(root, env) {
    let pad = emptyPad();
    // Plain text on the clipboard: the chrome's, else the web API's.
    const copyOut = (text, done) => {
      if (env.copyText) return env.copyText(text, done);
      const fail = () => env.toast('Could not copy (clipboard unavailable).');
      if (!navigator.clipboard) { fail(); return Promise.resolve(); }
      return navigator.clipboard.writeText(text).then(() => { if (done) env.toast(done); }, fail);
    };
    let loaded = false;
    let surface = null;
    let visit = 0;
    let lastPage = '';

    // --- saving (model.ts): the whole pad, a moment after each change,
    // once the pen has paused; at once when the app is put away.
    let saveTimer = 0;
    let pending = false;
    // The number of items (chips, not strokes) for the notebook's button.
    const reportCount = () => { if (env.count) env.count(pad.links.length); };
    // Returns the save (resolved once written; false if it failed), so an
    // export can wait.
    function flush() {
      clearTimeout(saveTimer);
      if (!pending || !loaded) return Promise.resolve();
      pending = false;
      return env.invoke('save_notebook', { notebook: JSON.stringify(pad) }).catch((e) => { env.toast(String(e)); return false; });
    }
    function saveSoon() {
      pending = true;
      reportCount();
      clearTimeout(saveTimer);
      const wait = () => {
        const rest = penRestedMs();
        if (rest >= WRITING_PAUSE_MS) flush();
        else saveTimer = setTimeout(wait, WRITING_PAUSE_MS - rest);
      };
      saveTimer = setTimeout(wait, SAVE_MS);
    }
    document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'hidden') { if (surface) surface.commitText(); flush(); } });
    window.addEventListener('pagehide', flush);

    // --- the bar: a row that is always there (search, the tools' switch,
    // the quote button, the full window) and the tools, in one capsule as
    // the URL bar's (2026-11-25), shown or put away by that switch
    // (owner request 2026-12-31; remembered).
    root.classList.add('notepad');
    const bar = el('div', 'notepad-bar');
    const capsule = el('div', 'notepad-capsule');
    const quoteBtn = el('button', 'notepad-tool notepad-quote-btn');
    quoteBtn.type = 'button';
    quoteBtn.title = 'Quote — drag onto a page to link to the sentence there';
    quoteBtn.setAttribute('aria-label', 'Link to a sentence on a page');
    quoteBtn.appendChild(ICONS.quote());
    const clipBtn = el('button', 'notepad-tool notepad-clip-btn');
    clipBtn.type = 'button';
    clipBtn.title = 'Clip — drag over the page to put that part of it in the notebook (⇧⌥-drag works any time)';
    clipBtn.setAttribute('aria-label', 'Clip part of the page');
    clipBtn.setAttribute('aria-pressed', 'false');
    clipBtn.appendChild(ICONS.scissors());

    const toolBtn = (svg, title, label) => {
      const b = el('button', 'notepad-tool');
      b.type = 'button';
      b.title = title;
      b.setAttribute('aria-label', label);
      b.appendChild(svg);
      return b;
    };
    // The list (2026-12-09; until then a minimap and a scroll link that
    // followed the page shown were here).
    const listBtn = toolBtn(ICONS.list(), 'List the links, quotes, clips and notes in the notebook', 'List');
    // Attached to it while the list shows (2026-12-09): clips as
    // thumbnails, or whole, as wide as the notebook (remembered).
    const bigBtn = toolBtn(ICONS.expand(), 'Show clips whole', 'Show clips whole');
    bigBtn.classList.add('notepad-list-big');
    bigBtn.hidden = true;
    const listPair = el('span', 'notepad-list-pair');
    listPair.append(listBtn, bigBtn);
    const sortBtn = toolBtn(ICONS.columns(), 'Sort into columns', 'Sort into columns');
    sortBtn.setAttribute('aria-haspopup', 'menu');
    const fullBtn = toolBtn(ICONS.full(), 'Open in the full window', 'Open in the full window');
    fullBtn.classList.add('notepad-full');
    const toolsBtn = toolBtn(ICONS.tools(), 'Show the tools', 'Tools');
    toolsBtn.classList.add('notepad-tools');
    const grab = el('div', 'notepad-bar-grab');
    const modes = el('div', 'notepad-modes');
    modes.setAttribute('role', 'radiogroup');
    modes.setAttribute('aria-label', 'What the pen does');
    const modeBtn = (child, title, label) => {
      const b = el('button', 'notepad-mode');
      b.type = 'button';
      b.setAttribute('role', 'radio');
      b.title = title;
      b.setAttribute('aria-label', label);
      b.appendChild(child);
      modes.appendChild(b);
      return b;
    };
    const dot = (c) => { const d = el('span', 'notepad-mode-dot'); if (c) d.style.setProperty('--swatch', c); return d; };
    const inkBtn = modeBtn(dot(''), 'Write in ink (black, white in the dark theme)', 'Ink');
    const redBtn = modeBtn(dot(RED_INK), 'Write in red', 'Red');
    const eraserBtn = modeBtn(ICONS.eraser(), 'Eraser — takes out what it passes over', 'Eraser');
    const lassoBtn = modeBtn(ICONS.lasso(), 'Lasso — draw a loop round what to select (or hold still)', 'Lasso');
    const undoBtn = toolBtn(ICONS.undo(), 'Undo (⌘Z)', 'Undo');
    undoBtn.classList.add('notepad-undo');
    undoBtn.disabled = true;
    capsule.append(clipBtn, listPair, sortBtn, grab, modes, undoBtn);

    // Search comes first, always open (notebook/find.js).
    const find = createFindField({
      search: (q) => { setList(false); return surface ? surface.search(q) : { at: -1, count: 0 }; },
      step: (d) => (surface ? surface.stepSearch(d) : { at: -1, count: 0 }),
      end: () => { if (surface) surface.endSearch(); },
    });
    const top = el('div', 'notepad-top');
    top.append(find.row, toolsBtn, quoteBtn, fullBtn);
    bar.append(top, capsule);

    const main = el('div', 'notepad-main');
    const listBox = el('div', 'notepad-list');
    const canvas = el('div', 'notepad-canvas');
    const trash = el('button', 'notepad-trash');
    trash.type = 'button';
    trash.title = 'Clear the notebook';
    trash.setAttribute('aria-label', 'Clear the notebook');
    trash.appendChild(ICONS.trashBig());
    // The scale, while it is not 100 % (pinch); a press sets it back.
    const zoomBtn = el('button', 'notepad-zoom');
    zoomBtn.type = 'button';
    zoomBtn.title = 'Back to 100 %';
    zoomBtn.hidden = true;
    main.append(canvas, trash, zoomBtn);
    // Docked, the parts of the pad (view.js) by name: the one shown, and
    // to either side of it; only when there are several.
    const parts = el('div', 'notepad-parts');
    parts.hidden = true;
    const partStep = (d) => { const p = surface && surface.parts(); if (p) surface.goPart(p.at + d); };
    const partPrev = toolBtn(document.createTextNode('‹'), 'The column before', 'The column before');
    const partName = el('button', 'notepad-part');
    partName.type = 'button';
    partName.setAttribute('aria-haspopup', 'menu');
    const partNext = toolBtn(document.createTextNode('›'), 'The next column', 'The next column');
    partPrev.addEventListener('click', () => partStep(-1));
    partNext.addEventListener('click', () => partStep(1));
    partName.addEventListener('click', () => {
      const p = surface.parts();
      env.menu(p.stops.map((s, i) => ({ label: s.name, on: i === p.at, run: () => surface.goPart(i) })), { node: partName }, { key: 'nb-parts', node: partName, label: 'Columns' });
    });
    parts.append(partPrev, partName, partNext);
    root.append(bar, parts, main);

    // --- state of the bar
    let tool = 'pen';
    let borrowed = false;
    let color = pref(COLOR_KEY, '') === RED_INK ? RED_INK : '';
    let list = null;
    let listBig = pref(BIG_KEY, '0') === '1';
    let clipping = false;
    let confirming = null;
    let full = false;
    let toolsOn = pref(TOOLS_KEY, '0') === '1'; // put away until asked for

    function renderBar() {
      capsule.hidden = !toolsOn;
      toolsBtn.classList.toggle('active', toolsOn);
      toolsBtn.setAttribute('aria-pressed', String(toolsOn));
      toolsBtn.title = toolsOn ? 'Hide the tools' : 'Show the tools';
      const shown = borrowed ? 'lasso' : tool;
      const on = (b, v) => { b.classList.toggle('on', v); b.setAttribute('aria-checked', String(v)); };
      on(inkBtn, shown === 'pen' && color === '');
      on(redBtn, shown === 'pen' && color === RED_INK);
      on(eraserBtn, shown === 'eraser');
      on(lassoBtn, shown === 'lasso');
      listBtn.classList.toggle('active', !!list);
      listBtn.setAttribute('aria-pressed', String(!!list));
      listPair.classList.toggle('open', !!list);
      bigBtn.hidden = !list;
      bigBtn.classList.toggle('active', listBig);
      bigBtn.setAttribute('aria-pressed', String(listBig));
      bigBtn.title = listBig ? 'Show clips as thumbnails' : 'Show clips whole, as wide as the notebook';
      clipBtn.classList.toggle('active', clipping);
      clipBtn.setAttribute('aria-pressed', String(clipping));
      undoBtn.disabled = !(surface && surface.canUndo());
    }

    // The list over the canvas (notebook/list.js), kept up to date with
    // the pad while it is open.
    let unwatchList = null;
    function setList(on) {
      if (on === !!list || (on && !surface)) return;
      if (on) {
        list = createItemList(listBox, {
          pad: () => pad,
          goTo: (t) => env.goTo(t),
          show: (l) => { setList(false); surface.showItem(l); },
          remove: (l) => surface.removeLink(l),
          dragOut: env.dragOut,
          big: () => listBig,
        });
        list.render();
        unwatchList = surface.watch((what) => { if (what === 'content' && list) list.render(); });
        main.appendChild(listBox);
        closeConfirm();
      } else {
        if (unwatchList) unwatchList();
        unwatchList = null;
        list = null;
        listBox.remove();
        listBox.replaceChildren();
      }
      main.classList.toggle('listing', on);
      renderBar();
    }

    function showParts() {
      const p = surface && surface.parts();
      parts.hidden = full || !p || p.stops.length < 2;
      if (parts.hidden) return;
      partName.replaceChildren(el('span', '', p.stops[p.at].name), ICONS.down());
      partPrev.disabled = p.at === 0;
      partNext.disabled = p.at === p.stops.length - 1;
    }

    function showZoom(z) {
      const pct = Math.round(z * 100);
      zoomBtn.hidden = !full || pct === 100;
      zoomBtn.textContent = `${pct} %`;
      zoomBtn.setAttribute('aria-label', `Zoom ${pct} %; back to 100 %`);
    }
    zoomBtn.addEventListener('click', () => { if (surface) surface.zoomTo(1); });

    function pickColor(c) {
      color = c;
      setPref(COLOR_KEY, c);
      if (!surface) return;
      const recoloured = surface.setColor(c);
      if (!recoloured && surface.tool() !== 'pen') surface.setTool('pen');
      renderBar();
    }

    inkBtn.addEventListener('click', () => pickColor(''));
    redBtn.addEventListener('click', () => pickColor(RED_INK));
    eraserBtn.addEventListener('click', () => surface && surface.setTool('eraser'));
    lassoBtn.addEventListener('click', () => surface && surface.setTool('lasso'));
    undoBtn.addEventListener('click', () => surface && surface.undo());
    listBtn.addEventListener('click', () => setList(!list));
    fullBtn.addEventListener('click', () => env.setFull(!full));
    // Put away, they leave nothing on that only they show or turn off: the
    // list, clip mode, the eraser or the lasso (the pen keeps its colour).
    toolsBtn.addEventListener('click', () => {
      toolsOn = !toolsOn;
      setPref(TOOLS_KEY, toolsOn ? '1' : '0');
      if (!toolsOn) {
        setList(false);
        if (clipping) env.setClipMode(false);
        if (surface && surface.tool() !== 'pen') surface.setTool('pen');
      }
      renderBar();
    });
    // Sorting older items into columns (sort.js), or everything.
    sortBtn.addEventListener('click', () => {
      const s = env.sort;
      env.menu(s.ready() ? [
        { label: 'Sort Older Items', icon: 'columns', run: () => { setList(false); surface.sort({}); } },
        { label: 'Sort Everything, Today’s Too', icon: 'columns', run: () => { setList(false); surface.sort({ everything: true }); } },
        '-',
        { label: 'Sort Automatically', on: s.auto(), run: () => { s.setAuto(!s.auto()); if (s.auto()) surface.autoSort(); } },
      ] : [{ label: 'Set Up an AI Service…', icon: 'view', run: () => s.setUp() }], { node: sortBtn }, { key: 'nb-sort', node: sortBtn, label: 'Sort into columns' });
    });
    bigBtn.addEventListener('click', () => {
      listBig = !listBig;
      setPref(BIG_KEY, listBig ? '1' : '0');
      if (list) list.render();
      renderBar();
    });

    // The scissors: clip mode in the page shown, on or off.
    clipBtn.addEventListener('click', () => {
      const on = !clipping;
      env.setClipMode(on).then((ok) => {
        clipping = on && ok !== false;
        renderBar();
      });
    });

    // The quote button: dragged out onto a page, a dashed line from it to
    // the pointer (the page draws the rest over itself); let go there,
    // the sentence there is linked.
    const lineSvg = document.createElementNS(SVG_NS, 'svg');
    lineSvg.setAttribute('class', 'notepad-link-line');
    lineSvg.setAttribute('aria-hidden', 'true');
    const line = document.createElementNS(SVG_NS, 'line');
    const lineEnd = document.createElementNS(SVG_NS, 'circle');
    lineEnd.setAttribute('r', '5');
    lineSvg.append(line, lineEnd);
    // Not while the page shown is loading (2026-11-24): its sentences
    // still move under the line. A load that starts mid-drag ends it.
    let pageLoading = false;
    let endQuoteDrag = null;
    quoteBtn.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      if (pageLoading) { env.toast('Wait for the page to finish loading.'); return; }
      const r = quoteBtn.getBoundingClientRect();
      const x1 = r.left + r.width / 2;
      const y1 = r.top + r.height / 2;
      const x0 = e.clientX;
      const y0 = e.clientY;
      let moved = false;
      capture(quoteBtn, e.pointerId);
      quoteBtn.classList.add('active');
      const move = (ev) => {
        moved ||= Math.hypot(ev.clientX - x0, ev.clientY - y0) > 4;
        if (!moved) return;
        line.setAttribute('x1', String(x1)); line.setAttribute('y1', String(y1));
        line.setAttribute('x2', String(ev.clientX)); line.setAttribute('y2', String(ev.clientY));
        lineEnd.setAttribute('cx', String(ev.clientX)); lineEnd.setAttribute('cy', String(ev.clientY));
        if (!lineSvg.isConnected) document.body.appendChild(lineSvg);
        env.dragLink('move', ev.clientX, ev.clientY, x1, y1);
      };
      const up = (ev) => {
        endQuoteDrag = null;
        quoteBtn.removeEventListener('pointermove', move);
        quoteBtn.removeEventListener('pointerup', up);
        quoteBtn.removeEventListener('pointercancel', up);
        quoteBtn.classList.remove('active');
        lineSvg.remove();
        if (!moved || ev.type === 'pointercancel') { env.dragLink('cancel', 0, 0, 0, 0); return; }
        env.dragLink('end', ev.clientX, ev.clientY, x1, y1).then((target) => {
          if (target && surface) surface.addLink(target);
        });
      };
      endQuoteDrag = () => up({ type: 'pointercancel' });
      quoteBtn.addEventListener('pointermove', move);
      quoteBtn.addEventListener('pointerup', up);
      quoteBtn.addEventListener('pointercancel', up);
    });

    // Clearing, asked first: any press elsewhere drops the question.
    function closeConfirm() {
      if (!confirming) return;
      confirming.remove();
      confirming = null;
      window.removeEventListener('pointerdown', awayConfirm, true);
    }
    function awayConfirm(e) {
      if (!(e.target.closest && e.target.closest('.notepad-confirm, .notepad-trash'))) closeConfirm();
    }
    trash.addEventListener('click', () => {
      if (confirming) { closeConfirm(); return; }
      confirming = el('div', 'notepad-confirm');
      confirming.setAttribute('role', 'dialog');
      confirming.setAttribute('aria-label', 'Clear the notebook');
      const yes = el('button', 'notepad-confirm-clear', 'Clear');
      yes.type = 'button';
      const no = el('button', 'notepad-confirm-cancel', 'Cancel');
      no.type = 'button';
      yes.addEventListener('click', () => { closeConfirm(); if (surface) surface.clear(); });
      no.addEventListener('click', closeConfirm);
      confirming.append(el('span', '', 'Clear the whole notebook?'), yes, no);
      main.appendChild(confirming);
      window.addEventListener('pointerdown', awayConfirm, true);
    });

    // Dragged in (2026-11-16): selected text or an image from a page, let
    // go on the canvas, lands there (the chrome takes what it is from the
    // page itself: `env.drop`); text from elsewhere becomes a typed note,
    // and a picture from elsewhere (2026-12-02) a clip the app draws from
    // the file (the notebook only passes the file on).
    // A note being typed takes a drop into its words as usual.
    let dropDepth = 0;
    const dropShown = (on) => { main.classList.toggle('drop-target', on); if (!on && surface) surface.hover(null); };
    const intoText = (e) => e.target && e.target.closest && e.target.closest('textarea');
    canvas.addEventListener('dragenter', (e) => {
      if (intoText(e)) return;
      e.preventDefault();
      dropDepth++;
      dropShown(true);
    });
    canvas.addEventListener('dragover', (e) => {
      if (intoText(e)) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
      dropShown(true);
      if (surface) surface.hover({ x: e.clientX, y: e.clientY });
    });
    canvas.addEventListener('dragleave', () => {
      dropDepth = Math.max(0, dropDepth - 1);
      if (!dropDepth) dropShown(false);
    });
    canvas.addEventListener('drop', (e) => {
      if (intoText(e)) return;
      e.preventDefault();
      e.stopPropagation();
      dropDepth = 0;
      dropShown(false);
      const dt = e.dataTransfer;
      const text = dt ? dt.getData('text/plain') : '';
      const files = dt && dt.files && dt.files.length ? Array.from(dt.files) : null;
      const at = { x: e.clientX, y: e.clientY };
      Promise.resolve(env.drop({ text, files })).then((got) => {
        if (!got || !surface) return;
        if (got.kind === 'clip') placeClip(got.image, got.target, at);
        else if (got.kind === 'text') surface.addText(got.text, got.target, at);
        else surface.addLink(got.target, null, at);
      });
    });

    // A press in the notebook gives it the keyboard (the canvas's own
    // presses take no focus), so ⌘Z and ⌘F act on it.
    root.tabIndex = -1;
    root.addEventListener('pointerdown', (e) => {
      if (e.target.closest && e.target.closest('input, textarea, button')) return;
      if (!root.contains(document.activeElement)) root.focus({ preventScroll: true });
    }, true);

    // ⌘C / ⌘X / ⌘V in the notebook (2026-11-16; not while typing a note):
    // the lasso's selection is copied as items (kept here, to paste back
    // in) and as text (the system clipboard, for other apps). A paste is
    // caught in a hidden field, so the system's own paste brings its text
    // without a permission prompt; if it is the text copied here, the
    // items are pasted, else the text, as a typed note or a link.
    let copied = null; // { items, text, n }
    let catcher = null;
    let catchTimer = 0;
    const pasted = (text) => {
      clearTimeout(catchTimer);
      if (catcher) catcher.remove();
      catcher = null;
      root.focus({ preventScroll: true });
      if (!surface) return;
      const t = String(text || '').replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, '').trim().slice(0, 4000);
      if (copied && (!t || t === copied.text.trim())) surface.pasteItems(copied.items, ++copied.n);
      else if (t) surface.pasteText(t);
    };
    root.addEventListener('keydown', (e) => {
      if (!(e.metaKey || e.ctrlKey) || e.altKey || e.shiftKey || !surface) return;
      if (e.target.closest && e.target.closest('textarea, input')) return;
      const k = e.key.toLowerCase();
      if (k === 'c' || k === 'x') {
        const c = k === 'x' ? surface.cutItems() : surface.copyItems();
        if (!c) return;
        e.preventDefault();
        copied = { ...c, n: 0 };
        copyOut(c.text, '');
      } else if (k === 'v') {
        catcher = el('textarea', 'notepad-paste-catcher');
        catcher.setAttribute('aria-hidden', 'true');
        catcher.tabIndex = -1;
        catcher.addEventListener('paste', (pe) => {
          pe.preventDefault();
          pasted(pe.clipboardData ? pe.clipboardData.getData('text/plain') : '');
        });
        root.appendChild(catcher);
        catcher.focus({ preventScroll: true });
        // No paste event (nothing on the clipboard the system lets us
        // have): what was copied here, if anything.
        catchTimer = setTimeout(() => { if (catcher) pasted(''); }, 400);
      }
    });

    // Typing over the notebook (owner request 2026-11-16): keyboard focus
    // follows a mouse or trackpad pointer here, and back to what had it
    // (a page) when the pointer leaves (natively: `hover_focus`, macOS),
    // unless a text field elsewhere in the chrome is being typed in. A
    // printable key then begins a typed note where the pointer is; keys
    // with ⌘ or ⌃ stay shortcuts.
    let hovering = false;
    let tookFocus = false;
    let hoverAt = null;
    const typingElsewhere = () => {
      const a = document.activeElement;
      return !!a && !root.contains(a) && (a.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(a.tagName));
    };
    root.addEventListener('pointerenter', (e) => {
      if (e.pointerType !== 'mouse') return;
      hovering = true;
      if (typingElsewhere()) return;
      tookFocus = true;
      if (!root.contains(document.activeElement)) root.focus({ preventScroll: true });
      env.invoke('hover_focus', { on: true }).then(() => {
        if (hovering && !typingElsewhere() && !root.contains(document.activeElement)) root.focus({ preventScroll: true });
      }).catch(() => {});
    });
    root.addEventListener('pointerleave', (e) => {
      if (e.pointerType !== 'mouse') return;
      hovering = false;
      hoverAt = null;
      if (!tookFocus) return;
      tookFocus = false;
      // A note being typed keeps the focus (and the notebook) until done.
      if (document.activeElement && document.activeElement.closest && document.activeElement.closest('textarea, input') && root.contains(document.activeElement)) return;
      if (root.contains(document.activeElement)) root.blur();
      // Nor does a field elsewhere in the chrome give it to the page
      // (2026-12-31: a new tab's field, opened while the pointer was here,
      // lost the keyboard as the pointer left).
      if (typingElsewhere()) return;
      env.invoke('hover_focus', { on: false }).catch(() => {});
    });
    canvas.addEventListener('pointermove', (e) => { if (e.pointerType === 'mouse') hoverAt = [e.clientX, e.clientY]; });
    root.addEventListener('keydown', (e) => {
      if (e.metaKey || e.ctrlKey || e.isComposing || !surface || !hovering || !hoverAt) return;
      if (e.target.closest && e.target.closest('textarea, input')) return;
      if (e.key.length !== 1 || !e.key.trim()) return;
      e.preventDefault();
      surface.typeAt(hoverAt[0], hoverAt[1], e.key);
    });

    // ⌘Z in the notebook (not while typing a note).
    root.addEventListener('keydown', (e) => {
      if (!(e.metaKey || e.ctrlKey) || e.key.toLowerCase() !== 'z' || e.shiftKey) return;
      if (e.target.closest && e.target.closest('textarea, input')) return;
      e.preventDefault();
      if (surface) surface.undo();
    });

    // --- the surface, once the notebook has loaded
    env.invoke('load_notebook').then((json) => {
      if (json) {
        try {
          const p = JSON.parse(json);
          if (p && Array.isArray(p.strokes)) pad = { ...emptyPad(), ...p };
          if (!Array.isArray(pad.columns)) pad.columns = [];
        } catch (e) { /* kept as empty */ }
      }
    }).catch((e) => env.toast(`Couldn't read the notebook: ${e}`)).finally(() => {
      loaded = true;
      surface = createSurface(canvas, {
        pad: () => pad,
        changed: () => { saveSoon(); renderBar(); },
        place: () => {
          const p = env.place();
          return p ? { url: p.url, title: p.title, visit } : { visit };
        },
        goTo: (t) => env.goTo(t),
        openLink: (href) => env.openLink(href),
        dragOut: env.dragOut,
        toolChanged: (t) => { tool = t; renderBar(); },
        lassoBorrowed: (b) => { borrowed = b; renderBar(); },
        searchChanged: (r) => find.show(r),
        zoomChanged: showZoom,
        partsChanged: showParts,
        sort: env.sort,
        sorting: (on) => sortBtn.classList.toggle('waiting', on),
        readPicture: env.readPicture,
        toast: (m) => env.toast(m),
        menu: (items, at, opts) => env.menu(items, at, opts), closeMenu: env.closeMenu,
        copyText: copyOut,
        flush,
      });
      surface.setColor(color);
      surface.setFull(full);
      showZoom(surface.zoom());
      showParts();
      renderBar();
      reportCount();
      for (const f of waiting.splice(0)) f();
    });
    const waiting = [];
    const whenReady = (f) => { if (surface) f(); else waiting.push(f); };

    // A clip (an app-made JPEG), as wide as it was on screen (at most
    // 600 px), at `at` or where links from pages go; then its dark copy.
    function placeClip(image, target, at) {
      const probe = new Image();
      probe.onload = () => {
        const w = Math.min(probe.naturalWidth / Math.min(2, window.devicePixelRatio || 1), 600);
        const link = surface.addLink(target, { image, w: Math.max(80, Math.round(w)) }, at);
        darkCopy(image).then((dark) => surface.setDark(link, dark));
      };
      probe.onerror = () => env.toast('That clip could not be shown.');
      probe.src = image;
    }

    return {
      // The page shown changed (another page, or another tab): a stroke
      // after it starts a new note.
      pageChanged(url) {
        const page = pageOf(url || '');
        if (page === lastPage) return;
        lastPage = page;
        visit++;
      },
      // Clip mode ended in the page (a clip made there, Escape), or the
      // page changed under it.
      clipEnded() { clipping = false; renderBar(); },
      // The page shown is loading (or done): the quote button waits.
      setPageLoading(on) {
        if (pageLoading === !!on) return;
        pageLoading = !!on;
        quoteBtn.classList.toggle('waiting', pageLoading);
        quoteBtn.setAttribute('aria-disabled', String(pageLoading));
        if (pageLoading && endQuoteDrag) endQuoteDrag();
      },
      clipping: () => clipping,
      // An item by its id (the start page's search).
      showItem(id) {
        whenReady(() => {
          const l = pad.links.find((x) => x.id === id);
          if (l) { setList(false); surface.showItem(l); }
        });
      },
      // Something from a page: a quote (target only), or a clip.
      addQuote(target) { whenReady(() => surface.addLink(target)); },
      // Tabs dragged from the sidebar (2026-11-24; those chosen together,
      // 2027-01-01): a link where they were let go (window coordinates),
      // each under the one before.
      addLinksAt(targets, at) {
        whenReady(() => {
          let y = at.y;
          let after = null;
          for (const t of targets) {
            const l = surface.addLink(t, null, { x: at.x, y, after });
            const c = canvas.querySelector(`[data-link="${l.id}"]`);
            y += (c ? c.getBoundingClientRect().height : 30) + 6;
            after = l;
          }
        });
      },
      // Something dragged over it in the chrome (window coordinates; null:
      // no longer): the sidebar's list makes room where it would go.
      hover(at) { if (surface) surface.hover(at); },
      addClip(image, target) { whenReady(() => placeClip(image, target, null)); },
      // A clip's text (for search; not shown), when the words read in its
      // picture come. Set on the clip's target itself: the clip keeps that
      // object, and may still be on its way into the pad.
      // `words`: where recognition read them (for search's marks).
      setClipText(target, text, words) {
        if (!target) return;
        if (Array.isArray(words)) target.words = words;
        if (typeof text === 'string' && text.trim()) target.text = text.slice(0, 4000);
        else if (!Array.isArray(words)) return;
        whenReady(() => {
          if (!pad.links.some((l) => l.target === target)) return;
          saveSoon();
          find.again();
        });
      },
      shown() {
        whenReady(() => { surface.render(); renderBar(); setTimeout(() => { if (surface) surface.autoSort(); }, 600); });
      },
      // ⌘F / ⌘G / ⌘⇧G while the notebook has the focus: its own search.
      hasFocus: () => root.contains(document.activeElement),
      findKey: (name) => find.key(name),
      // Over the whole window, or docked in the sidebar (the chrome has
      // moved it): panned any way and zoomed, or up and down only. The
      // quote button and the scissors need the page: docked only.
      setFull(on) {
        if (full === on) return;
        full = on;
        root.classList.toggle('full', on);
        fullBtn.replaceChildren(on ? ICONS.unfull() : ICONS.full());
        fullBtn.title = on ? 'Back to the sidebar (Esc)' : 'Open in the full window';
        fullBtn.setAttribute('aria-label', fullBtn.title);
        if (surface) { surface.closeMenus(); surface.setFull(on); showZoom(surface.zoom()); }
        showParts();
      },
      hidden() {
        if (surface) { surface.commitText(); surface.closeMenus(); }
        closeConfirm();
        flush();
      },
      flush,
    };
  }

  window.SnorkleNotebook = { create };
})();
