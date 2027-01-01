// Browser chrome (see core.js): Links dragged out of the notebook into the tab list.
'use strict';

// The reverse of a tab dropped on the notebook (owner request 2027-01-01).
// The notebook (notebook/chips.js, list.js) says what is dragged and where
// the pointer is, in window coordinates; here it is shown as a row under
// the pointer, the tab list shows where it would go (as for a bookmark
// dragged there, drag.js) and, let go over it, a tab is made for each link
// and shown: the list goes to it and it is marked for a moment.
// `phase`: 'move', 'end' (let go), or 'cancel' (given up, or back over the
// pad). `links`: [{ url, title }]. Answers 'end' with whether the tab list
// has them: a promise, kept once the tabs are made, so that nothing leaves
// the notebook for a tab that is not there.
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
  return T.core.invoke('links_to_tabs', { links: links.map((l) => ({ url: l.url, title: l.title || '' })), before: spot.before, group: spot.group })
    .then((ids) => {
      showArrived(ids);
      if (ids.length < links.length) toast(`${ids.length} of ${links.length} links opened; the others can’t be opened in a tab.`);
      return ids.length > 0;
    }, (e) => { toast(String(e)); return false; });
}

// Tabs just made from links: a long list may be elsewhere, and a tab is
// listed with others of its site, or in a folded group (its heading stands
// for it then). The state with them may come before or after the answer, and
// the rows be drawn again meanwhile (their icons), so each drawing marks
// them (`afterRender`, groups.js) until the mark has faded.
const ARRIVED_MS = 1400;
let arrived = null; // { ids, at, shown }
function showArrived(ids) {
  if (!ids.length) return;
  arrived = { ids, at: performance.now(), shown: false };
  markArrived();
}
function markArrived() {
  if (!arrived) return;
  const gone = performance.now() - arrived.at;
  if (gone > ARRIVED_MS) { arrived = null; return; }
  const rows = new Set(arrived.ids.map((id) => {
    let row = $('tabs').querySelector(`.tab[data-tab="${id}"]`);
    const folded = '.tgroup.collapsed, .site-group.collapsed';
    for (let box = row && row.closest(folded); box; box = box.parentElement.closest(folded)) row = box.firstElementChild;
    return row;
  }).filter(Boolean));
  for (const row of rows) {
    row.style.setProperty('--arrived', `${-Math.round(gone)}ms`);
    row.classList.add('arrived');
  }
  if (arrived.shown || !rows.size) return;
  arrived.shown = true;
  [...rows][0].scrollIntoView({ block: 'nearest' });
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
