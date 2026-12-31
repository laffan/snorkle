// Browser chrome (see core.js): the start page's matching (2026-12-31).
// Each word typed must be found in one of a candidate's fields; how well
// decides the order within a section. Whole words and beginnings of words
// first, then words inside words, then initials ("nyt"), letters in order
// close together ("gthb") and, in words of four letters or more, one
// letter wrong, missing, extra or swapped. (Until then the letters only
// had to appear in order anywhere, so a few of them matched most titles.)
'use strict';

// `text` as compared: one unit per character, without case or accents, so
// a place in it is the same place in [...text] (for the highlight).
function foldText(text) {
  let out = '';
  for (const ch of String(text || '')) {
    const f = ch.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
    out += f.length === 1 ? f : ch.length === 1 && f ? f[0] : '\uffff';
  }
  return out;
}
const WORD_BREAK = /[^\p{L}\p{N}]/u;
const startsWord = (s, i) => i === 0 || WORD_BREAK.test(s[i - 1]);

// Whether `a` and `b` differ by at most one letter (wrong, missing, extra,
// or two swapped).
function nearly(a, b) {
  if (Math.abs(a.length - b.length) > 1) return false;
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  if (i === a.length && i === b.length) return true;
  const rest = (x, y) => a.slice(i + x) === b.slice(i + y);
  return rest(1, 1) || rest(1, 0) || rest(0, 1) || (a[i] === b[i + 1] && a[i + 1] === b[i] && rest(2, 2));
}

// One word `w` in the folded `s`: { score, hits } (places in `s`), or null.
// `loose` also tries initials, close letters and one typo (short fields;
// in a clip's whole text they would match nearly anything).
function matchWord(w, s, loose) {
  let best = null;
  const take = (score, hits) => { if (!best || score > best.score) best = { score, hits }; };
  const run = (at, n) => Array.from({ length: n }, (_, k) => at + k);
  for (let at = s.indexOf(w), n = 0; at >= 0 && n < 50; at = s.indexOf(w, at + 1), n++) {
    const end = at + w.length;
    const whole = end === s.length || WORD_BREAK.test(s[end]);
    if (startsWord(s, at)) take(100 + (whole ? 15 : 0) + (at === 0 ? 10 : 0) - Math.min(at, 40) * 0.1, run(at, w.length));
    else take(55 + Math.min(w.length, 8) - Math.min(at, 40) * 0.1, run(at, w.length));
  }
  if (best || !loose || w.length < 2) return best;
  // Initials: each letter the first of a word, words in order.
  const starts = [];
  for (let i = 0; i < s.length; i++) if (!WORD_BREAK.test(s[i]) && startsWord(s, i)) starts.push(i);
  const initials = [];
  for (const i of starts) if (initials.length < w.length && s[i] === w[initials.length]) initials.push(i);
  if (initials.length === w.length) take(75, initials);
  // Letters in order from the start of a word, close together.
  if (w.length >= 3) {
    for (const from of starts) {
      if (s[from] !== w[0]) continue;
      const hits = [];
      let i = from;
      for (const ch of w) {
        const at = s.indexOf(ch, i);
        if (at < 0) break;
        hits.push(at);
        i = at + 1;
      }
      const span = hits.length === w.length ? hits[hits.length - 1] - from + 1 : Infinity;
      if (span <= w.length * 1.6 + 1) take(50 - (span - w.length) * 3, hits);
    }
  }
  // One letter off, against the beginnings of words.
  if (w.length >= 4) {
    for (const from of starts) {
      if (s[from] !== w[0]) continue;
      for (const n of [w.length, w.length + 1, w.length - 1]) {
        const part = s.slice(from, from + n);
        if (part.length === n && nearly(w, part)) { take(38, run(from, n)); break; }
      }
    }
  }
  return best;
}

// `query` against `fields` ([{ text, weight, loose }], the first the one
// shown): { score, hits } with the places found in the first, or null.
// Folded fields are kept on the candidate, so typing on is cheap.
function fuzzyMatch(query, fields) {
  const words = foldText(query).split(/\s+/).filter(Boolean);
  if (!words.length) return null;
  const hits = [];
  let score = 0;
  for (const w of words) {
    let best = null;
    fields.forEach((f, i) => {
      if (f.folded === undefined) f.folded = foldText(f.text);
      const m = f.folded && matchWord(w, f.folded, f.loose !== false);
      if (!m) return;
      if (i === 0) hits.push(...m.hits);
      const s = m.score * f.weight;
      if (best === null || s > best) best = s;
    });
    if (best === null) return null;
    score += best;
  }
  return { score: score / words.length, hits };
}
