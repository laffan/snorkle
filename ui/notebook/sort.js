// The Notebook (see notebook/base.js): older items sorted into columns
// (owner request 2026-12-31: "AI keeps the canvas arranged as a series of
// columns … the organizer does not touch anything added that day, unless
// asked; anything not saved that day is moved into categories it detects").
//
// What moves is a unit: an item (a link, a quote, a clip, a typed note)
// with what the pen wrote on or against it and what lies on it; ink on its
// own is a unit too. A unit any part of which was added today stays where
// it is. The older ones that are in no column yet are described to the AI
// service (a number, what it is, its title, its site, its first words: no
// pictures, no addresses), which names the categories and says which unit
// goes in which; the app does the arranging. What it leaves out goes to
// "Other". Columns that are there keep their items and grow at the foot.
//
// Once a day, as the notebook is opened (`env.due`), or from the bar's
// Sort button, which can also sort everything anew. One Undo takes a whole
// sort back.
(() => {
  'use strict';
  const NB = window.SnorkleNb;
  const { COLUMN_GAP, COLUMN_HEAD, COLUMN_W, EDGE, LEAD, ROW_GAP, columnAt, insetOf, siteOf, strokeBox } = NB;

  const INK_ITEM = 10; // ink this near an item belongs to it
  const INK_INK = 20; // and to other ink
  const MOST = 200; // units described at once
  const FEWEST = 4; // older units before the first columns are made by themselves
  const OTHER = 'Other';

  /** When something was made: its id holds it (`newId`, base.js). */
  function madeAt(id) {
    const m = /^[a-z]+-([0-9a-z]{6,10})-/.exec(String(id || ''));
    const t = m ? parseInt(m[1], 36) : NaN;
    return t > 1.5e12 && t < 4e12 ? t : 0;
  }
  const today = () => { const d = new Date(); return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime(); };
  const gap = (a, b) => Math.hypot(Math.max(0, a[0] - b[2], b[0] - a[2]), Math.max(0, a[1] - b[3], b[1] - a[3]));
  const holds = (a, b) => { const x = (b[0] + b[2]) / 2; const y = (b[1] + b[3]) / 2; return x > a[0] && x < a[2] && y > a[1] && y < a[3]; };
  const join = (a, b) => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])];

  /** The pad's units: { links, strokes, box, made }. `sizes`: the chips',
   *  [width, height] by id. */
  function unitsOf(pad, sizes) {
    const parts = [
      ...pad.links.map((l) => { const [w, h] = sizes.get(l.id) || [120, 40]; return { link: l, box: [l.x, l.y, l.x + w, l.y + h] }; }),
      ...pad.strokes.map((s) => ({ stroke: s, box: strokeBox(s) })),
    ].sort((a, b) => a.box[1] - b.box[1]);
    const root = parts.map((_, i) => i);
    const find = (i) => { while (root[i] !== i) { root[i] = root[root[i]]; i = root[i]; } return i; };
    // Top to bottom: only what starts before the others' foot can touch.
    let open = [];
    parts.forEach((b, i) => {
      open = open.filter((j) => parts[j].box[3] + INK_INK >= b.box[1]);
      for (const j of open) {
        const a = parts[j];
        const one = a.link && b.link ? holds(a.box, b.box) || holds(b.box, a.box) : gap(a.box, b.box) <= (a.stroke && b.stroke ? INK_INK : INK_ITEM);
        if (one) root[find(i)] = find(j);
      }
      open.push(i);
    });
    const units = new Map();
    parts.forEach((p, i) => {
      const r = find(i);
      const u = units.get(r) || { links: [], strokes: [], box: p.box, made: 0 };
      if (p.link) u.links.push(p.link);
      else u.strokes.push(p.stroke);
      u.box = join(u.box, p.box);
      u.made = Math.max(u.made, madeAt((p.link || p.stroke).id));
      units.set(r, u);
    });
    return [...units.values()];
  }

  const line = (v, max) => String(v || '').replace(/\s+/g, ' ').trim().slice(0, max);

  /** What the service is told of a unit (nothing of its picture). */
  function describe(pad, u, n) {
    const l = u.links[0];
    if (!l) {
      const note = pad.notes.find((x) => x.id === u.strokes[0].note) || {};
      return { n, kind: 'handwriting', title: line(note.title, 120), site: siteOf(note.url), text: '' };
    }
    const kind = l.text !== undefined ? 'note' : l.image ? 'clip' : l.target.kind === 'quote' ? 'quote' : 'link';
    const words = u.links.map((k) => k.text ?? k.target.headline ?? k.target.text ?? '').join(' ');
    const more = l.image && l.target.headline ? l.target.text : '';
    return { n, kind, title: line(l.target.title, 120), site: siteOf(l.target.url), text: line(`${words} ${more || ''}`, 200) };
  }

  const same = (a, b) => a.trim().toLowerCase() === b.trim().toLowerCase();

  // ctx: { pad(), sizes(), push(step), shift(strokeIds, linkIds, dx, dy),
  // done() (redraws and stores), busy() (a press or typing under way) };
  // env.sort: { ready(), due(), sorted(), ask(items, names) → Promise<[{
  // name, items }]>, auto(), setAuto(on), setUp() }.
  function createSorter(ctx, env) {
    let asking = false;

    const older = (everything) => {
      const pad = ctx.pad();
      const day = today();
      return unitsOf(pad, ctx.sizes()).filter((u) => everything || (u.made < day && !columnAt(pad, u.box)));
    };

    // `groups`: [{ name, units }]. Units go to the foot of their column,
    // made if there is none of the name; columns left empty go.
    function arrange(groups, everything) {
      const pad = ctx.pad();
      const step = { kind: 'arrange', moves: [], columns: pad.columns.map((c) => ({ ...c })) };
      const keyOf = (u) => (u.links[0] || u.strokes[0]).id;
      const moving = new Set(groups.flatMap((g) => g.units.map(keyOf)));
      const still = unitsOf(pad, ctx.sizes()).filter((u) => !moving.has(keyOf(u)));
      const before = everything ? [] : [...pad.columns].sort((a, b) => a.x - b.x);
      const kept = before
        .map((c) => ({ name: c.name, x: c.x, w: c.w, members: still.filter((u) => columnAt(pad, u.box) === c), added: [] }))
        .filter((c) => c.members.length || groups.some((g) => same(g.name, c.name)));
      const inColumns = new Set(kept.flatMap((c) => c.members));
      const loose = still.filter((u) => !inColumns.has(u));
      const columns = [...kept];
      for (const g of groups) {
        let c = columns.find((x) => same(x.name, g.name));
        if (!c) { c = { name: g.name, x: null, w: COLUMN_W, members: [], added: [] }; columns.push(c); }
        c.added.push(...g.units);
      }
      // The first columns start right of what stays, their first items
      // level with it; later ones where the columns are.
      const y = before.length ? before[0].y : Math.round(loose.length ? Math.min(...loose.map((u) => u.box[1])) - COLUMN_HEAD : 8);
      let x = before.length ? before[0].x : EDGE + COLUMN_W + COLUMN_GAP;
      const move = (u, dx, dy) => {
        if (!dx && !dy) return;
        step.moves.push({ strokes: u.strokes.map((s) => s.id), links: u.links.map((l) => l.id), dx, dy });
      };
      // In line by what is seen of them, as in the sidebar (flow.js).
      const leadOf = (u) => (u.links.length ? Math.min(...u.links.map((l) => l.x + insetOf(l))) : u.box[0]);
      const made = [];
      for (const c of columns) {
        const left = c.x ?? x;
        c.w = Math.ceil(Math.max(COLUMN_W, ...c.members.map((u) => u.box[2] - left), ...c.added.map((u) => u.box[2] - u.box[0])));
        // A new column is not laid over what stays.
        for (let i = 0; c.x === null && i < 50; i++) {
          const hit = loose.find((u) => u.box[0] < x + c.w + COLUMN_GAP / 2 && u.box[2] > x - COLUMN_GAP / 2);
          if (!hit) break;
          x = Math.ceil(hit.box[2]) + COLUMN_GAP;
        }
        let foot = y + COLUMN_HEAD;
        for (const u of c.members) {
          move(u, Math.round(x - left), 0);
          foot = Math.max(foot, u.box[3] + ROW_GAP);
        }
        for (const u of c.added.sort((a, b) => a.made - b.made || a.box[1] - b.box[1])) {
          move(u, Math.round(x + LEAD - leadOf(u)), Math.round(foot - u.box[1]));
          foot += u.box[3] - u.box[1] + ROW_GAP;
        }
        made.push({ name: c.name, x: Math.round(x), y, w: c.w });
        x += c.w + COLUMN_GAP;
      }
      for (const m of step.moves) ctx.shift(m.strokes, m.links, m.dx, m.dy);
      pad.columns = made;
      ctx.push(step);
      ctx.done();
      return made.length;
    }

    // `everything`: today's too, into columns made anew. `quiet`: run by
    // itself (says nothing unless something moved).
    async function run({ everything = false, quiet = false } = {}) {
      if (asking) return;
      const units = older(everything).sort((a, b) => a.made - b.made).slice(0, MOST);
      if (!units.length) {
        if (!quiet) env.toast(ctx.pad().links.length ? 'Nothing older to sort: today’s items stay where they are.' : 'The notebook is empty.');
        else env.sort.sorted();
        return;
      }
      asking = true;
      if (env.sorting) env.sorting(true);
      const pad = ctx.pad();
      const names = everything ? [] : pad.columns.map((c) => c.name);
      const keyOf = (u) => [...u.links, ...u.strokes].map((p) => p.id);
      const keys = units.map(keyOf);
      try {
        const got = await env.sort.ask(units.map((u, i) => describe(pad, u, i + 1)), names);
        // The pad may have changed meanwhile: its units again, each to the
        // group of the first of its parts that was sent.
        const nameOf = new Map();
        for (const g of got) for (const n of g.items) for (const id of keys[n - 1] || []) if (!nameOf.has(id)) nameOf.set(id, g.name);
        for (const id of keys.flat()) if (!nameOf.has(id)) nameOf.set(id, OTHER);
        const groups = new Map([...got.map((g) => g.name), OTHER].map((name) => [name, { name, units: [] }]));
        let count = 0;
        for (const u of older(everything)) {
          const name = nameOf.get(keyOf(u).find((id) => nameOf.has(id)));
          if (!name) continue;
          groups.get(name).units.push(u);
          count++;
        }
        const made = [...groups.values()].filter((g) => g.units.length);
        if (ctx.pad() === pad && count && !ctx.busy()) {
          const n = arrange(made, everything);
          env.toast(`Sorted ${count === 1 ? '1 item' : `${count} items`} into ${n === 1 ? '1 column' : `${n} columns`}. Undo puts them back.`);
        }
        env.sort.sorted();
      } catch (e) {
        // By itself it says nothing (tried again the next time the
        // notebook is opened); asked, it says why.
        if (!quiet) env.toast(String((e && e.message) || e));
      } finally {
        asking = false;
        if (env.sorting) env.sorting(false);
      }
    }

    return {
      run,
      /** Once a day, when there is something older to sort. */
      auto() {
        if (asking || ctx.busy() || !env.sort || !env.sort.due()) return;
        const n = older(false).length;
        if (!n || (!ctx.pad().columns.length && n < FEWEST)) return;
        run({ quiet: true });
      },
    };
  }

  Object.assign(NB, { madeAt, unitsOf, boxGap: gap, joinBox: join, createSorter });
})();
