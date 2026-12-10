// Browser chrome (see core.js): Download and Share over a PDF (owner
// request 2026-12-10). When the page in front is a PDF (the core's `pdf`,
// from the main frame's response), two buttons float at the pane's top
// right, cut out of the page like the pill (`floatingHoles`, layout.js).
// Download: the tab's web view downloads the PDF into Downloads, with the
// page's cookies (`download_page`, the D1 path). Share: the system share
// sheet for the PDF's address (`share_page`), as the pill's share button.
'use strict';

// From the pane's top and right edges (points).
const PDF_INSET = 12;

const pdfBar = (() => {
  const bar = el('div', 'pdf-bar');
  bar.id = 'pdf-bar';
  bar.hidden = true;
  const icon = (paths) => `<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${paths}</svg>`;
  const button = (label, svg) => {
    const b = el('button', 'icon');
    b.type = 'button';
    b.setAttribute('aria-label', label);
    b.title = label;
    b.innerHTML = svg; // constant markup
    bar.appendChild(b);
    return b;
  };
  const down = button('Download PDF', icon('<path d="M12 3.5V15M7.5 10.5 12 15l4.5-4.5"/><path d="M5 17.5v1A2.5 2.5 0 0 0 7.5 21h9a2.5 2.5 0 0 0 2.5-2.5v-1"/>'));
  const share = button('Share PDF', icon('<path d="M12 15V3.5M7.5 8 12 3.5 16.5 8"/><path d="M8 11H6.5A1.5 1.5 0 0 0 5 12.5v7A1.5 1.5 0 0 0 6.5 21h11a1.5 1.5 0 0 0 1.5-1.5v-7a1.5 1.5 0 0 0-1.5-1.5H16"/>'));
  down.addEventListener('click', withTab((t) => {
    if (!t.pdf) return;
    T.core.invoke('download_page', { tab: t.id }).catch((err) => toast(String(err)));
  }));
  share.addEventListener('click', withTab((t) => {
    if (!t.pdf) return;
    const r = share.getBoundingClientRect();
    invoke('share_page', { tab: t.id, x: r.left, y: r.top, w: r.width, h: r.height });
  }));
  document.body.appendChild(bar);
  return bar;
})();

// Called by `reportLayout` with the focused pane's top and right inset
// (window points), before the holes are measured.
function placePdfBar(top, right, overlay) {
  const t = activeTab();
  const show = !!(t && t.pdf && t.live && !overlay && state.sheet === null);
  pdfBar.hidden = !show;
  if (!show) return;
  pdfBar.style.top = top + PDF_INSET + 'px';
  pdfBar.style.right = right + PDF_INSET + 'px';
}
