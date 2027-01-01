// The Notebook (see notebook/base.js): how the pad moves under a finger, a
// mouse or a trackpad, as the tabs' list does (owner request 2027-01-01).
//
// The tabs' list is a scroller of the system's. The pad is not one (a
// Pencil writes on it, a press held draws the lasso, two fingers zoom it),
// so what a system scroller does is done here, with UIScrollView's own
// numbers: let go while moving, the pad goes on and slows by 0.2 % each
// millisecond; past its edge it follows at 0.55 of the way and less the
// further it is; let go there, or run into it, a spring draws it back.
// Each axis by itself: docked, only up and down (`bounds` has one place
// for x); in the full window, any way.
//
// A trackpad. On macOS the system sends the wheel events of a scroll that
// goes on after the fingers are up, so the pad only follows, and is drawn
// back from its edge all the while (no event says the fingers are up). On
// iPadOS it sends none: UIKit slows its own scrollers, and only when the
// page leaves the event alone. So there the pad goes on by itself from the
// first frame with no event; should one come after all, it goes on from
// where the events had put it, so a late event never counts twice.
(() => {
  'use strict';
  const NB = window.SnorkleNb;

  const FADE = 0.998; // UIScrollView.DecelerationRate.normal, per ms
  const RUBBER = 0.55;
  const SPRING = 0.01; // per ms; critically damped (stiffness 100, mass 1)
  const LEAK = 0.012; // per ms: back from the edge under macOS's wheel
  const LEAST = 0.12; // px/ms: let go slower than this, it stays
  const MOST = 12;
  const REST = 0.01;
  const CATCH = 0.05; // a touch stops what moves faster, and does no more
  const NEAR = 0.5; // px
  const FORGET_MS = 30; // the speed is that of the last moment
  const STILL_MS = 60; // no move for so long: it was held still
  const FRAME_MS = 12; // a frame with no wheel event in it
  const GLIDE_MS = 350;

  /** How far past its edge the pad shows when pulled `by` past it, in a
   *  view `d` long; and the other way round. */
  const stretch = (by, d) => Math.sign(by) * d * (1 - 1 / ((Math.abs(by) * RUBBER) / d + 1));
  const unstretch = (shown, d) => {
    const s = Math.min(Math.abs(shown), d * 0.99);
    return (Math.sign(shown) * d * s) / (RUBBER * (d - s));
  };
  const edgeOf = (p, [lo, hi]) => (p < lo ? lo : p > hi ? hi : null);

  /** One axis moved by a hand: `p` by `d`, in a view `len` long. */
  function pulled(p, d, range, len) {
    const from = edgeOf(p, range);
    const free = (from === null ? p : from + unstretch(p - from, len)) + d;
    const edge = edgeOf(free, range);
    return edge === null ? free : edge + stretch(free - edge, len);
  }

  /** One axis by itself, `dt` ms later: its place and its speed. */
  function carried(p, v, range, dt) {
    const edge = edgeOf(p, range);
    if (edge === null) {
      const f = Math.pow(FADE, dt);
      const to = v * f;
      return [p + (v * (f - 1)) / Math.log(FADE), Math.abs(to) < REST ? 0 : to];
    }
    const o = p - edge;
    const k = (v + SPRING * o) * dt;
    const f = Math.exp(-SPRING * dt);
    const to = (o + k) * f;
    const speed = (v - SPRING * k) * f;
    return Math.abs(to) < NEAR && Math.abs(speed) < 0.05 ? [edge, 0] : [edge + to, speed];
  }

  // The speed of a hand: its last moves, the newest counting most.
  function speedometer() {
    let moves = [];
    let last = -Infinity;
    return {
      last: () => last,
      count: () => moves.length,
      add(x, y, t) {
        // (The first move after a rest: since when, is not known.)
        if (t - last > STILL_MS) moves = [];
        else moves = [...moves.slice(-11), { x, y, dt: t - last, t }];
        last = t;
      },
      speed() {
        let [x, y, dt] = [0, 0, 0];
        for (const m of moves) {
          const w = Math.exp((m.t - last) / FORGET_MS);
          x += m.x * w; y += m.y * w; dt += m.dt * w;
        }
        if (!(dt > 1)) return { x: 0, y: 0 };
        const v = Math.hypot(x, y) / dt;
        const k = v < LEAST ? 0 : Math.min(1, MOST / v) / dt;
        return { x: x * k, y: y * k };
      },
    };
  }

  // ctx: { get() → { pan, zoom }, put(pan, zoom, now) (draws; `now`: in
  // this frame), keep() (stores the pan), bounds(zoom) → { x: [lo, hi],
  // y: [lo, hi] }, size() → { w, h } }.
  function createMotion(ctx) {
    const systemCoasts = navigator.maxTouchPoints === 0; // macOS
    const meter = speedometer();
    let frame = 0;
    let v = { x: 0, y: 0 };
    let sent = null; // going on after a wheel event: { pan, t } as it was then
    let unsaved = false;

    const now = () => performance.now();
    const inside = ({ x, y }, b) => edgeOf(x, b.x) === null && edgeOf(y, b.y) === null;
    const place = () => { const { pan, zoom } = ctx.get(); return { pan, zoom, b: ctx.bounds(zoom) }; };

    /** Stops it where it is; true when it was going at some speed. */
    function stop() {
      const fast = !!frame && Math.hypot(v.x, v.y) > CATCH;
      if (frame) unsaved = true;
      cancelAnimationFrame(frame);
      frame = 0;
      v = { x: 0, y: 0 };
      sent = null;
      return fast;
    }
    // `step(dt, t)` each frame until it answers true; the pan is then kept.
    function run(since, step) {
      let was = since;
      const tick = (t) => {
        const dt = Math.min(64, Math.max(0, t - was));
        was = Math.max(was, t);
        frame = 0;
        const done = step(dt, t);
        if (frame) return; // the step started another
        if (done) { unsaved = false; v = { x: 0, y: 0 }; sent = null; ctx.keep(); } else frame = requestAnimationFrame(tick);
      };
      frame = requestAnimationFrame(tick);
    }

    // On from the speed `from`, as it was at `since`.
    function coast(from, since) {
      const { pan, b } = place();
      const { w, h } = ctx.size();
      // Past the edge it shows slower than the hand moves.
      const shown = (p, s, range, len) => { const e = edgeOf(p, range); return e === null ? s : s * RUBBER * (1 - Math.min(1, Math.abs(p - e) / len)) ** 2; };
      v = { x: shown(pan.x, from.x, b.x, w), y: shown(pan.y, from.y, b.y, h) };
      run(since, (dt) => {
        const at = place();
        const [x, vx] = carried(at.pan.x, v.x, at.b.x, dt);
        const [y, vy] = carried(at.pan.y, v.y, at.b.y, dt);
        v = { x: vx, y: vy };
        ctx.put({ x, y }, at.zoom, true);
        return !vx && !vy && inside({ x, y }, at.b);
      });
    }

    function pull(dx, dy) {
      unsaved = true;
      meter.add(dx, dy, now());
      const { pan, zoom, b } = place();
      const { w, h } = ctx.size();
      ctx.put({ x: pulled(pan.x, dx, b.x, w), y: pulled(pan.y, dy, b.y, h) }, zoom);
    }

    /** The hand is off: back within the edges if it was moved (or
     *  `changed`, by the caller), and the pan kept. */
    function rest(changed = false) {
      if (frame || !(changed || unsaved)) return;
      const { pan, b } = place();
      if (!inside(pan, b)) coast({ x: 0, y: 0 }, now());
      else { unsaved = false; ctx.keep(); }
    }

    return {
      stop, pull, rest,
      /** The end of a drag: it goes on with the speed it had. */
      release() {
        const t = now();
        const s = t - meter.last() > STILL_MS ? { x: 0, y: 0 } : meter.speed();
        if (s.x || s.y) coast(s, t);
        else rest();
      },
      wheel(dx, dy) {
        const was = sent;
        stop();
        if (was && now() - was.t < STILL_MS) ctx.put(was.pan, ctx.get().zoom);
        pull(dx, dy);
        const at = now();
        run(at, (dt, t) => {
          const { pan, zoom, b } = place();
          if (!systemCoasts && t - at > FRAME_MS) {
            // (A wheel that clicks sends one event now and then: no speed.)
            const s = meter.count() > 2 ? meter.speed() : { x: 0, y: 0 };
            if (s.x || s.y || !inside(pan, b)) { sent = { pan, t: at }; coast(s, at); return false; }
          }
          if (inside(pan, b)) return t - at > 2 * STILL_MS;
          const f = Math.exp(-LEAK * dt);
          const back = (p, range) => { const e = edgeOf(p, range); return e === null ? p : Math.abs(p - e) * f < NEAR ? e : e + (p - e) * f; };
          if (systemCoasts) ctx.put({ x: back(pan.x, b.x), y: back(pan.y, b.y) }, zoom, true);
          return false;
        });
      },
      /** To a place, without a hand (an item found, a part chosen). */
      glideTo(to) {
        stop();
        const { pan: from, zoom } = ctx.get();
        let gone = 0;
        run(now(), (dt) => {
          gone += dt;
          const k = Math.min(1, gone / GLIDE_MS);
          const e = 1 - Math.pow(1 - k, 3);
          ctx.put({ x: from.x + (to.x - from.x) * e, y: from.y + (to.y - from.y) * e }, zoom, true);
          return k === 1;
        });
      },
    };
  }

  Object.assign(NB, { GLIDE_MS, createMotion });
})();
