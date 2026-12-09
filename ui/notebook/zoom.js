// The Notebook (see notebook/base.js): zoom (owner request 2026-12-09).
//
// The pad is drawn at a scale `z` (pinch, as a map): a point of the pad at
// (x, y) shows at (x·z + pan.x, y·z + pan.y) in the canvas. Two fingers
// pinch it (notebook/surface.js, from its pointer events); here, the
// trackpad's pinch, which WebKit reports as its own gesture events and
// other engines (and, by some reports, recent Safari) as a wheel event
// with ctrlKey set. Both are listened to; while a gesture is under way, or
// once one has been heard, wheels with ctrlKey are left alone, so one pinch
// never zooms twice. Kept with the pad as `pan.z`, checked in Rust
// (snorkle_core::notebook::clean) within the same limits.
(() => {
  'use strict';
  const NB = window.SnorkleNb;

  const MIN_ZOOM = 0.25;
  const MAX_ZOOM = 4;
  const WHEEL_ZOOM = 0.01;

  const clampZoom = (z) => (Number.isFinite(z) && z > 0 ? Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, z)) : 1);

  /** The pan that keeps the pad's point under (vx, vy) (canvas pixels)
   *  where it is while the scale goes from `z` to `nz`. */
  function panAbout(pan, z, nz, vx, vy) {
    const k = nz / z;
    return { x: vx - (vx - pan.x) * k, y: vy - (vy - pan.y) * k };
  }

  /** The trackpad's pinch over `host`: `zoomBy(factor, clientX, clientY)`
   *  for each step; `touching()` is true while fingers are on the screen
   *  (on iPadOS a finger pinch also sends gesture events: the pointer
   *  events take it). */
  function watchTrackpadZoom(host, { zoomBy, touching, ended }) {
    let gesture = null; // { scale, x, y }
    let heardGesture = false;
    const onStart = (e) => {
      e.preventDefault();
      heardGesture = true;
      gesture = touching() ? null : { scale: 1, x: e.clientX, y: e.clientY };
    };
    const onChange = (e) => {
      e.preventDefault();
      if (!gesture || touching() || !(e.scale > 0)) return;
      const f = e.scale / gesture.scale;
      gesture.scale = e.scale;
      // Some WebKits leave clientX at 0 on gesture events: the point where
      // the gesture began, else the middle.
      const r = host.getBoundingClientRect();
      const x = e.clientX || gesture.x || r.left + r.width / 2;
      const y = e.clientY || gesture.y || r.top + r.height / 2;
      zoomBy(f, x, y);
    };
    const onEnd = (e) => {
      e.preventDefault();
      if (gesture) ended();
      gesture = null;
    };
    let wheelTimer = 0;
    const onWheel = (e) => {
      if (!e.ctrlKey) return false;
      e.preventDefault();
      if (gesture || heardGesture) return true;
      const dy = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY;
      zoomBy(Math.exp(-dy * WHEEL_ZOOM), e.clientX, e.clientY);
      clearTimeout(wheelTimer);
      wheelTimer = setTimeout(ended, 250);
      return true;
    };
    host.addEventListener('gesturestart', onStart);
    host.addEventListener('gesturechange', onChange);
    host.addEventListener('gestureend', onEnd);
    return { onWheel };
  }

  Object.assign(NB, { MIN_ZOOM, MAX_ZOOM, clampZoom, panAbout, watchTrackpadZoom });
})();
