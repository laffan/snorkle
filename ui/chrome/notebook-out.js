// Browser chrome (see core.js): Links dragged out of the notebook into the tab list.
'use strict';

// The reverse of a tab dropped on the notebook (owner request 2027-01-01).
// The notebook (notebook/chips.js, list.js) says what is dragged and where
// the pointer is, in window coordinates; here it is shown as a row under
// the pointer, the tab list shows where it would go (as for a bookmark
// dragged there, drag.js) and, let go over it, a tab is made for each link.
// `phase`: 'move', 'end' (let go), or 'cancel' (given up, or back over the
// pad). `links`: [{ url, title }]. Answers whether the tab list took them.
let notebookOut = null;
function dragFromNotebook(phase, links, x, y) {
  if (phase === 'cancel' || !links.length) { endNotebookOut(); return false; }
  if (!notebookOut) {
    const ghost = el('div', 'ghost nb-out', links[0].title || links[0].url);
    if (links.length > 1) ghost.appendChild(el('span', 'drag-count', String(links.length)));
    document.body.appendChild(ghost);
    document.body.classList.add('dragging');
    notebookOut = { ghost };
  }
  if (!$('tabs').querySelector('.drop-zone')) {
    const zone = el('div', 'drop-zone');
    zone.setAttribute('aria-label', 'Drop here to open in a tab');
    $('tabs').appendChild(zone);
  }
  notebookOut.ghost.style.left = x + 10 + 'px';
  notebookOut.ghost.style.top = y + 8 + 'px';
  const spot = tabSpotAt(x, y);
  showDropFeedback(spot);
  if (phase !== 'end') return !!spot;
  endNotebookOut();
  if (!spot) return false;
  T.core.invoke('links_to_tabs', { links: links.map((l) => ({ url: l.url, title: l.title || '' })), before: spot.before, group: spot.group })
    .catch((e) => toast(String(e)));
  return true;
}
function endNotebookOut() {
  if (!notebookOut) return;
  notebookOut.ghost.remove();
  notebookOut = null;
  document.body.classList.remove('dragging');
  document.querySelectorAll('.drop-zone').forEach((n) => n.remove());
  showDropFeedback(null);
}
// Over the tabs, or the empty space under them (the end of the list).
function tabSpotAt(x, y) {
  const hit = document.elementFromPoint(x, y);
  if (!hit || !hit.closest('#side-scroll') || hit.closest('#private-head, #private-tabs')) return null;
  if (hit.closest('#tabs')) return tabListSpot(hit, x, y);
  return y >= $('tabs').getBoundingClientRect().bottom ? tabListSpot($('tabs'), x, y) : null;
}
