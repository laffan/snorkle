// The Notebook (see notebook/base.js): dark copies of clips. (Until
// 2026-12-09 this file also held the minimap, taken out at the owner's
// request.)
(() => {
  'use strict';
  const NB = window.SnorkleNb;

  // ---- a clip as dark pages draw it (zotero-helper's darkPagesCopy) ---------------------------

  const DARK_FILTER = 'invert(1) hue-rotate(180deg)';
  const HUE_180 = [-0.574, 1.43, 0.144, 0.426, 0.43, 0.144, 0.426, 1.43, -0.856];

  // `src`: a data URL the app made (a JPEG of its own web view). Resolves
  // to the white-on-black copy, or '' if it cannot be drawn.
  function darkCopy(src) {
    return new Promise((resolve) => {
      const img = new Image();
      img.onload = () => {
        try {
          const out = document.createElement('canvas');
          out.width = img.naturalWidth;
          out.height = img.naturalHeight;
          const ctx = out.getContext('2d');
          if (!ctx || !out.width || !out.height) { resolve(''); return; }
          if ('filter' in CanvasRenderingContext2D.prototype) {
            ctx.filter = DARK_FILTER;
            ctx.drawImage(img, 0, 0);
          } else {
            ctx.drawImage(img, 0, 0);
            const data = ctx.getImageData(0, 0, out.width, out.height);
            const d = data.data;
            const m = HUE_180;
            for (let i = 0; i < d.length; i += 4) {
              const r = 255 - d[i], gr = 255 - d[i + 1], b = 255 - d[i + 2];
              d[i] = m[0] * r + m[1] * gr + m[2] * b;
              d[i + 1] = m[3] * r + m[4] * gr + m[5] * b;
              d[i + 2] = m[6] * r + m[7] * gr + m[8] * b;
            }
            ctx.putImageData(data, 0, 0);
          }
          resolve(out.toDataURL('image/jpeg', 0.82));
        } catch (e) { resolve(''); }
      };
      img.onerror = () => resolve('');
      img.src = src;
    });
  }

  Object.assign(NB, { DARK_FILTER, HUE_180, darkCopy });
})();
