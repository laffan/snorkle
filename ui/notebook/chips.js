// The Notebook (see notebook/base.js): chips: links, quotes, clips.
(() => {
  'use strict';
  const NB = window.SnorkleNb;
  const { ICONS, capture, el, icon, linkLabel, onPress, pictureSize, renderText, siteOf } = NB;

  // A clip's copy buttons (2026-11-24): its text, and its picture.
  const COPY_TEXT_ICON = () => icon([['rect', { x: '5', y: '5', width: '8.5', height: '9', rx: '1.5' }], ['path', { d: 'M10.5 5V3a1 1 0 0 0-1-1H3.5a1 1 0 0 0-1 1v7a1 1 0 0 0 1 1H5' }], ['path', { d: 'M7 8h4.5M7 10.5h3' }]], 12);
  const COPY_IMAGE_ICON = () => icon([['rect', { x: '2', y: '3', width: '12', height: '10', rx: '1.5' }], ['circle', { cx: '5.7', cy: '6.4', r: '1.1' }], ['path', { d: 'M2.5 11.5l3.5-3 2.5 2 2-1.6 3 2.6' }]], 12);

  // ---- chips: links, quotes, clips, typed notes (links.ts) ---------------------------------

  const HOLD_MS = 550;
  const CHIP_TAP_PX = 6;
  const LIFT_MS = 280; // a finger's hold; as the tabs' (chrome/drag.js)
  const LIFT_MENU_MS = 320; // and, still not moved, the item's menu
  const MIN_W = 90;
  const MAX_W = 640;
  const MIN_H = 24;

  // ---- a finger on the pad's items (owner request 2027-01-01) ----
  //
  // As on the tabs: moved at once, it scrolls the pad, whatever it began
  // on; let go in place, it is a tap; held for a moment, the thing under it
  // is lifted and the press is its own from there (`lift`; null: it is
  // nothing more). `env.pan` gives the press to the pad, and `env.take`
  // takes it back (surface.js); a second finger ends it (a pinch).
  function fingerPress(ev, node, env, tap, lift) {
    ev.preventDefault();
    ev.stopPropagation();
    if (!env.pan(ev)) return;
    capture(node, ev.pointerId);
    const move = (mv) => { if (mv.pointerId === ev.pointerId && Math.hypot(mv.clientX - ev.clientX, mv.clientY - ev.clientY) > CHIP_TAP_PX) off(); };
    const up = (u) => { if (u.pointerId !== ev.pointerId) return; off(); if (u.type === 'pointerup') tap(u); };
    const hold = lift ? setTimeout(() => { off(); if (env.take(ev.pointerId)) lift(); }, LIFT_MS) : 0;
    const on = [['pointermove', move], ['pointerup', up], ['pointercancel', up], ['pointerdown', () => off()]];
    const off = () => { clearTimeout(hold); for (const [t, fn] of on) window.removeEventListener(t, fn, true); };
    for (const [t, fn] of on) window.addEventListener(t, fn, true);
  }

  // ---- links dragged out of the notebook (owner request 2027-01-01) ----
  //
  // Over the tab list they become tabs (chrome/notebook-out.js). What an
  // item holds: a clip, each of its links, or its page if it has none; a
  // link or a quote, its page; a typed note, none.
  const clipLinkList = (l) => (Array.isArray(l.target.links) ? l.target.links : []).filter((k) => k && typeof k.url === 'string');
  function outLinks(l) {
    if (l.text !== undefined) return [];
    const links = l.image ? clipLinkList(l) : [];
    if (links.length) return links.map((k) => ({ url: k.url, title: String(k.title || '').trim() || siteOf(k.url) }));
    const url = l.target.url;
    return url && /^https?:/i.test(url) ? [{ url, title: l.target.title || siteOf(url) }] : [];
  }
  // A plain link is moved there, as a tab dropped here is moved here; what
  // holds more (a clip, a quote) stays.
  const leaves = (l) => !l.image && l.text === undefined && l.target.kind === 'page';

  // A press on what stands for links: moved, they are dragged; let go in
  // place, `tap`. `took`: the tab list has them. `pad`: on the pad, its
  // `env` (a finger scrolls it).
  function pressLinks(b, { links, dragOut, tap, took, pad }) {
    b.addEventListener('pointerdown', (e) => {
      e.stopPropagation();
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      if (e.pointerType === 'touch' && pad) fingerPress(e, b, pad, () => { if (tap) tap(); }, () => carry(e));
      else carry(e);
    });
    function carry(e) {
      let out = false;
      capture(b, e.pointerId);
      b.classList.toggle('lifted', e.pointerType === 'touch');
      const move = (ev) => {
        if (!out && (!dragOut || Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) <= CHIP_TAP_PX)) return;
        out = true;
        dragOut('move', links(), ev.clientX, ev.clientY);
      };
      const up = (ev) => {
        b.removeEventListener('pointermove', move);
        b.removeEventListener('pointerup', up);
        b.removeEventListener('pointercancel', up);
        b.classList.remove('lifted');
        const let_go = ev.type === 'pointerup';
        if (!out) { if (let_go && tap) { ev.preventDefault(); tap(); } return; }
        // (The click a button gets after the drag is not a press on it.)
        b.addEventListener('click', stop, true);
        setTimeout(() => b.removeEventListener('click', stop, true), 0);
        const made = dragOut(let_go ? 'end' : 'cancel', links(), ev.clientX, ev.clientY);
        if (took) Promise.resolve(made).then((ok) => { if (ok) took(); });
      };
      b.addEventListener('pointermove', move);
      b.addEventListener('pointerup', up);
      b.addEventListener('pointercancel', up);
    }
    // (The keyboard's and VoiceOver's press.)
    if (tap) b.addEventListener('click', (e) => { if (e.detail === 0) tap(); });
  }
  const stop = (e) => { e.preventDefault(); e.stopImmediatePropagation(); };

  function createLinkChips(host, env) {
    // A small button on an item: a finger's swipe from it scrolls too.
    function press(b, act) {
      b.addEventListener('pointerdown', (e) => { if (e.pointerType === 'touch') { e.stopImmediatePropagation(); fingerPress(e, b, env, act, null); } });
      onPress(b, act);
    }

    // An item's menu (right-click, or held): the chrome's own
    // (chrome/contextmenu.js, 2026-12-31), at the pointer; under the item
    // when held with a finger.
    function linkMenu(l, chip, ev = null) {
      const t = l.target;
      const typed = l.text !== undefined;
      env.menu([
        t.url && { label: typed ? 'Go to Its Page' : t.from ? 'Open the Post' : l.image ? 'Go Back to the Page' : 'Open', icon: 'go', run: () => env.goTo(t) },
        t.from && { label: 'Go to the Page It Was Clipped On', icon: 'go', run: () => env.goTo({ ...t, url: t.from, from: undefined }) },
        typed && { label: 'Edit', icon: 'edit', keeps: true, run: () => env.edit(l) },
        '-',
        t.url && { label: 'Copy Link', icon: 'link', run: () => env.copyText(t.url.split('#:~:')[0], 'Link copied.') },
        (typed || t.text) && { label: 'Copy Text', icon: 'text', run: () => env.copyText((typed ? l.text : t.text).trim(), 'Text copied.') },
        l.image && { label: 'Copy Picture', icon: 'image', run: () => copyClipImage(l) },
        l.image && t.text && { label: t.showText ? 'Hide Text' : 'Show Text', icon: 'text', run: () => env.toggle(l, 'words') },
        (l.image || t.kind === 'quote') && !typed && { label: l.fixed ? 'Let It Move' : 'Fix in Place', icon: 'fix', run: () => env.toggle(l, 'fix') },
        '-',
        { label: 'Delete', icon: 'trash', danger: true, run: () => env.remove(l) },
      ], ev && ev.pointerType !== 'touch' ? { x: ev.clientX, y: ev.clientY } : { node: chip }, { node: chip, touch: !!ev && ev.pointerType === 'touch', label: 'Notebook item' });
    }

    function applySize(l, e) {
      if (l.text !== undefined) {
        e.style.maxWidth = l.w ? `${l.w}px` : '';
        return;
      }
      e.style.width = l.w ? `${l.w}px` : '';
      e.style.height = l.h && !l.image ? `${l.h}px` : '';
      e.classList.toggle('sized', Boolean(l.w || l.h));
    }

    function pin(l) {
      const b = el('span', 'notepad-link-pin');
      b.setAttribute('role', 'button');
      b.setAttribute('aria-pressed', String(Boolean(l.fixed)));
      b.title = l.fixed ? 'Fixed — write over it; press to let it move again' : 'Fix it to the pad, to write over it';
      b.appendChild(ICONS.pin());
      press(b, () => env.toggle(l, 'fix'));
      return b;
    }

    function sizeGrip(l, e) {
      const text = l.text !== undefined;
      const grip = el('span', 'notepad-link-size');
      grip.title = text ? 'Drag to set the width the note wraps at' : 'Drag to size it';
      grip.addEventListener('pointerdown', (ev) => {
        ev.stopPropagation();
        ev.preventDefault();
        if (ev.pointerType === 'mouse' && ev.button !== 0) return;
        capture(grip, ev.pointerId);
        const from = { x: ev.clientX, y: ev.clientY, w: e.offsetWidth, h: e.offsetHeight };
        const was = { w: l.w, h: l.h };
        const z = env.zoom();
        const move = (mv) => {
          l.w = Math.round(Math.max(MIN_W, Math.min(MAX_W, from.w + (mv.clientX - from.x) / z)));
          if (!l.image && !text) l.h = Math.round(Math.max(MIN_H, from.h + (mv.clientY - from.y) / z));
          applySize(l, e);
          if (text) e.style.width = `${l.w}px`;
        };
        const up = () => {
          grip.removeEventListener('pointermove', move);
          grip.removeEventListener('pointerup', up);
          grip.removeEventListener('pointercancel', up);
          if (text) e.style.width = '';
          if (l.w !== was.w || l.h !== was.h) env.sized(l, was);
        };
        grip.addEventListener('pointermove', move);
        grip.addEventListener('pointerup', up);
        grip.addEventListener('pointercancel', up);
      });
      return grip;
    }

    // A clip: both its pictures — as the page showed it, and white on
    // black — and the theme and the pin decide which shows (notebook.css).
    // Each has its picture's proportions before it is decoded (2026-11-25),
    // so the chip is as tall as it will be from the start. `bare`: for
    // measuring only, boxes in the pictures' place.
    function clipBody(l, e, bare) {
      const size = pictureSize(l.image);
      const image = (src, cls) => {
        const img = el(bare ? 'span' : 'img', `notepad-clip-img ${cls}`);
        if (size) img.style.aspectRatio = `${size.w} / ${size.h}`;
        if (!bare) {
          img.src = src;
          img.alt = `Clip from ${siteOf(l.target.url) || 'a page'}`;
          img.draggable = false;
        }
        e.appendChild(img);
      };
      image(l.image || '', 'light');
      if (l.imageDark) image(l.imageDark, 'dark');
      e.classList.toggle('has-dark', Boolean(l.imageDark));
      // A clip that is only text has it under its picture (owner request
      // 2027-01-01), as the page breaks its lines; any other can, by its
      // menu.
      if (l.target.showText && clipText(l)) e.appendChild(el('span', 'notepad-clip-words', clipText(l)));
      clipLinks(l, e);
      const foot = el('span', 'notepad-clip-foot');
      foot.append(
        pin(l),
        el('span', 'notepad-link-page', siteOf(l.target.url) || l.target.title || ''),
        textButton(l),
        copyButton(COPY_IMAGE_ICON(), 'Copy this clip as a picture', () => copyClipImage(l)),
      );
      e.appendChild(foot);
    }

    // The links laid out in a clip (owner request 2026-11-25): under its
    // picture, above its page, one a line, as link chips show them (the
    // icon, the link's words, its site). A press on one goes to its page
    // and a drag takes it out, to the tabs; the clip is not moved or
    // followed.
    function clipLinks(l, e) {
      const links = clipLinkList(l);
      if (!links.length) return;
      const list = el('span', 'notepad-clip-links');
      links.forEach((k, i) => {
        const site = siteOf(k.url);
        const words = String(k.title || '').trim();
        const row = el('span', 'notepad-clip-link');
        row.setAttribute('role', 'link');
        row.dataset.i = String(i);
        row.title = `Go to ${words ? `${words} (${site || k.url})` : k.url}`;
        row.append(ICONS.link(), el('span', 'notepad-clip-link-text', words || site || k.url));
        if (words && site) row.appendChild(el('span', 'notepad-link-page', site));
        pressLinks(row, { links: () => [clipLinkTarget(l, i)], dragOut: env.dragOut, tap: () => env.goTo(clipLinkTarget(l, i)), pad: env });
        list.appendChild(row);
      });
      e.appendChild(list);
    }
    function clipLinkTarget(l, i) {
      const k = clipLinkList(l)[i];
      return k ? { kind: 'page', url: k.url, title: k.title || '' } : null;
    }
    // A press on a fixed clip (handled by the canvas): the link under it,
    // if any.
    function linkAt(l, chipEl, cx, cy) {
      if (!chipEl) return null;
      for (const row of chipEl.querySelectorAll('.notepad-clip-link')) {
        const r = row.getBoundingClientRect();
        if (cx >= r.left && cx <= r.right && cy >= r.top && cy <= r.bottom) return clipLinkTarget(l, Number(row.dataset.i));
      }
      return null;
    }

    // Copy buttons on a clip (owner request 2026-11-24). A press on one is
    // its own: the clip is not moved or followed.
    function copyButton(svg, title, act) {
      const b = el('span', 'notepad-clip-copy');
      b.setAttribute('role', 'button');
      b.setAttribute('aria-label', title);
      b.title = title;
      b.appendChild(svg);
      if (act) press(b, act);
      return b;
    }

    // The copy-text button also drags (owner request 2026-11-24): pressed
    // and moved, a quote of the clip's text follows the pointer and is
    // put on the pad where it is let go; pressed and let go in place, the
    // text is copied.
    function textButton(l) {
      const b = copyButton(COPY_TEXT_ICON(), 'Copy the text in this clip (drag it out for a quote)', null);
      b.setAttribute('aria-label', 'Copy the text in this clip');
      b.classList.add('notepad-clip-text');
      b.addEventListener('pointerdown', (e) => {
        e.stopPropagation();
        if (e.pointerType === 'mouse' && e.button !== 0) return;
        e.preventDefault();
        if (e.pointerType === 'touch') fingerPress(e, b, env, () => copyClipText(l), () => carry(e));
        else carry(e);
      });
      function carry(e) {
        const x0 = e.clientX;
        const y0 = e.clientY;
        let ghost = null;
        let text = '';
        capture(b, e.pointerId);
        const move = (ev) => {
          if (!ghost) {
            if (Math.hypot(ev.clientX - x0, ev.clientY - y0) <= CHIP_TAP_PX) return;
            text = clipText(l);
            if (!text) { off(); env.toast('No text was found in this clip.'); return; }
            ghost = el('div', 'notepad-quote-ghost', `“${text.replace(/\s+/g, ' ').slice(0, 80)}${text.length > 80 ? '…' : ''}”`);
            document.body.appendChild(ghost);
          }
          ghost.style.left = `${ev.clientX + 8}px`;
          ghost.style.top = `${ev.clientY + 8}px`;
        };
        const up = (ev) => {
          off();
          if (ev.type === 'pointercancel') { if (ghost) ghost.remove(); return; }
          if (!ghost) { copyClipText(l); return; }
          ghost.remove();
          const r = host.getBoundingClientRect();
          const inside = ev.clientX >= r.left && ev.clientX < r.right && ev.clientY >= r.top && ev.clientY < r.bottom;
          if (!inside) { env.toast('Let go on the notebook to place the quote.'); return; }
          env.quoteAt({ kind: 'quote', url: l.target.url, title: l.target.title || '', text: text.slice(0, 4000) }, { x: ev.clientX, y: ev.clientY });
        };
        const off = () => {
          b.removeEventListener('pointermove', move);
          b.removeEventListener('pointerup', up);
          b.removeEventListener('pointercancel', up);
        };
        b.addEventListener('pointermove', move);
        b.addEventListener('pointerup', up);
        b.addEventListener('pointercancel', up);
      }
      b.addEventListener('click', (e) => { if (e.detail === 0) copyClipText(l); });
      return b;
    }

    // The clip's text: what the page had in its region and what text
    // recognition read in its picture (kept for search, `target.text`).
    function clipText(l) {
      return (l.target.text || '').trim();
    }
    function copyClipText(l) {
      const text = clipText(l);
      if (!text) { env.toast('No text was found in this clip.'); return; }
      env.copyText(text, 'Text copied.');
    }

    // The clip's picture (as the page showed it), as a PNG: the clipboard
    // takes PNG pictures. Given to the clipboard as a promise, so the press
    // that asked still counts while the picture is converted.
    function copyClipImage(l) {
      if (!l.image || !navigator.clipboard || !window.ClipboardItem) { env.toast('Could not copy (clipboard unavailable).'); return; }
      const png = new Promise((resolve, reject) => {
        const img = new Image();
        img.onload = () => {
          const c = document.createElement('canvas');
          c.width = img.naturalWidth;
          c.height = img.naturalHeight;
          c.getContext('2d').drawImage(img, 0, 0);
          c.toBlob((b) => (b ? resolve(b) : reject(new Error('no picture'))), 'image/png');
        };
        img.onerror = () => reject(new Error('no picture'));
        img.src = l.image;
      });
      navigator.clipboard.write([new ClipboardItem({ 'image/png': png })])
        .then(() => env.toast('Picture copied.'), () => env.toast('Could not copy the picture.'));
    }

    function textChip(l) {
      const e = el('div', 'notepad-text');
      e.dataset.link = l.id;
      e.style.left = `${l.x}px`;
      e.style.top = `${l.y}px`;
      const site = siteOf(l.target.url);
      if (site) e.appendChild(el('span', 'notepad-note-label', site));
      e.append(renderText(l.text || ''), sizeGrip(l, e));
      applySize(l, e);
      e.title = site ? `Go to ${l.target.title || site} (double-click to edit)` : 'Double-click to edit';
      handlePresses(l, e);
      return e;
    }

    // Chips' sizes, [width, height] by id (owner report 2026-11-25: clips
    // made while the notebook was hidden piled up, as hidden chips measure
    // nothing): as laid out, else laid out apart, off screen, in one pass
    // (clips with boxes in their pictures' place: nothing is decoded).
    function sizes(items) {
      const out = new Map();
      const apart = el('div', 'notepad notepad-measure');
      for (const [l, c] of items) {
        if (c && c.offsetHeight) out.set(l.id, [c.offsetWidth, c.offsetHeight]);
        else apart.appendChild(chip(l, true));
      }
      if (!apart.childElementCount) return out;
      document.body.appendChild(apart);
      for (const c of apart.children) out.set(c.dataset.link, [c.offsetWidth, c.offsetHeight]);
      apart.remove();
      return out;
    }

    function chip(l, bare = false) {
      if (l.text !== undefined) return textChip(l);
      const quote = l.target.kind === 'quote';
      const e = el('button', `notepad-link${quote ? ' notepad-link-quote' : ''}${l.image ? ' notepad-clip' : ''}${l.fixed ? ' fixed' : ''}`);
      e.type = 'button';
      e.dataset.link = l.id;
      e.style.left = `${l.x}px`;
      e.style.top = `${l.y}px`;
      if (l.image) {
        clipBody(l, e, bare);
        e.appendChild(sizeGrip(l, e));
        applySize(l, e);
      } else if (quote) {
        const icons = el('span', 'notepad-link-icons');
        icons.append(ICONS.link(), pin(l));
        e.appendChild(icons);
      } else e.appendChild(ICONS.link());
      if (!l.image) chipText(l, e, quote);
      const where = l.target.title || siteOf(l.target.url) || 'the page';
      e.title = l.image ? `Go back to where this was clipped: ${where}` : quote ? `Go to the quote on ${where}` : `Go to ${where}`;
      handlePresses(l, e);
      return e;
    }

    function chipText(l, e, quote) {
      const text = el('span', 'notepad-link-text', linkLabel(l.target));
      if (quote) {
        const site = siteOf(l.target.url);
        if (site) text.appendChild(el('span', 'notepad-link-page', ` ${site}`));
      }
      e.appendChild(text);
      if (quote) {
        e.appendChild(sizeGrip(l, e));
        applySize(l, e);
      }
    }

    function handlePresses(l, e) {
      e.addEventListener('contextmenu', (ev) => { ev.preventDefault(); linkMenu(l, e, { clientX: ev.clientX, clientY: ev.clientY }); });
      e.addEventListener('pointerdown', (ev) => {
        if (l.fixed) return;
        ev.stopPropagation();
        ev.preventDefault();
        if (ev.pointerType === 'mouse' && ev.button !== 0) return;
        const on = ev.target instanceof Element ? ev.target : null;
        const tap = (u) => (l.text !== undefined ? env.tapText(l, on, u.clientX, u.clientY) : env.goTo(l.target));
        if (ev.pointerType === 'touch') fingerPress(ev, e, env, tap, () => carry(ev, tap, true));
        else carry(ev, tap, false);
      });
      // The item moves with the pointer; in the sidebar, in its list
      // (`hand`, flow.js). Held on without moving, its menu opens; a finger
      // that moves on from there closes it and drags.
      function carry(ev, tap, lifted) {
        const from = { x: ev.clientX, y: ev.clientY, lx: l.x, ly: l.y };
        const z = env.zoom();
        let moved = false;
        let held = false;
        let hand;
        // Past the pad's edge: its links, on their way to the tab list.
        const links = env.dragOut ? outLinks(l) : [];
        let out = false;
        const past = (mv) => {
          const r = host.getBoundingClientRect();
          return mv.clientX < r.left || mv.clientX >= r.right || mv.clientY < r.top || mv.clientY >= r.bottom;
        };
        const put = () => { e.style.left = `${l.x}px`; e.style.top = `${l.y}px`; };
        const hold = setTimeout(() => { held = true; linkMenu(l, e, ev); }, lifted ? LIFT_MENU_MS : HOLD_MS);
        capture(e, ev.pointerId);
        e.classList.toggle('lifted', lifted);
        const move = (mv) => {
          if (held && !lifted) return;
          moved ||= Math.hypot(mv.clientX - from.x, mv.clientY - from.y) > CHIP_TAP_PX;
          if (!moved) return;
          clearTimeout(hold);
          if (held) { held = false; env.closeMenu(); }
          if (hand === undefined) hand = env.hand(l);
          const off = links.length > 0 && past(mv);
          const [dx, dy] = [(mv.clientX - from.x) / z, (mv.clientY - from.y) / z];
          if (hand) hand.to(dx, dy, off ? null : mv.clientY);
          else {
            l.x = Math.round(from.lx + dx);
            l.y = Math.round(from.ly + dy);
            put();
          }
          if (!out && !off) return;
          out = off;
          env.dragOut(out ? 'move' : 'cancel', links, mv.clientX, mv.clientY);
        };
        const up = (u) => {
          clearTimeout(hold);
          e.removeEventListener('pointermove', move);
          e.removeEventListener('pointerup', up);
          e.removeEventListener('pointercancel', up);
          e.classList.remove('lifted');
          if (held) return;
          if (out) {
            // Let go outside the pad: back where it was, or, a plain link
            // that is a tab now, gone from here.
            const made = env.dragOut(u.type === 'pointerup' ? 'end' : 'cancel', links, u.clientX, u.clientY);
            [l.x, l.y] = [from.lx, from.ly];
            if (hand) hand.back();
            else put();
            if (leaves(l)) Promise.resolve(made).then((ok) => { if (ok) env.remove(l); });
            return;
          }
          if (hand) { if (u.type === 'pointerup') hand.drop(); else hand.back(); } else if (moved) env.moved(l, l.x - from.lx, l.y - from.ly);
          else if (u.type === 'pointerup') tap(u);
        };
        e.addEventListener('pointermove', move);
        e.addEventListener('pointerup', up);
        e.addEventListener('pointercancel', up);
      }
    }

    return { chip, linkAt, sizes };
  }

  Object.assign(NB, { outLinks, leaves, pressLinks, HOLD_MS, CHIP_TAP_PX, MIN_W, MAX_W, MIN_H, createLinkChips });
})();
