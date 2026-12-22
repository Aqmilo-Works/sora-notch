// Teleprompter reading position and how it is drawn. Shared by the panel (prompter.js) and the overlay window
// (prompter-overlay.js), so both show the same text at the same place.
export const WPS = 2.6; // words per second at 1x
// Reading speed in words per minute: any ten between MIN and MAX, or a preset. The clock runs on `speed` (1 = WPS).
export const WPM = {min: 60, max: 400, step: 10, start: 150};
export const PRESETS = [['Slow', 120], ['Normal', 150], ['Fast', 180]];
// label, font size, line height (px): three lines of the largest still fit the reading window of the panel
export const SIZES = [['S', 14, 24], ['M', 16, 28], ['L', 18, 30]];
// the dock under the camera for the same sizes: font size, line height (px); the window is sized in prompter.rs
export const DOCK = [[15, 27], [17, 30], [20, 34]];
export const OPACITY = [1, .85, .7];
const esc = s => s.replace(/[&<>]/g, c => ({'&': '&amp;', '<': '&lt;', '>': '&gt;'}[c]));

/** A cue like [pause] or [smile]: shown as a small tag, not read. */
export const isCue = t => /^\[[^\]]+\][.,;:!?]*$/.test(t);
const said = list => list.filter(t => !isCue(t));

/** A line that starts with # is a section title: shown, not read. Everything else is paragraphs of sentences of words
 * (cues kept in place, see isCue). */
export function parse(text) {
  const out = [];
  for (const raw of String(text || '').split(/\n+/)) {
    const t = raw.trim(); if (!t) continue;
    const h = t.match(/^#+\s*(.*)$/);
    if (h) { if (h[1]) out.push({h: h[1]}); continue; }
    // A sentence ends at punctuation followed by a space, so 3.14 and sora.com stay whole. A cue is one token, also when it
    // has spaces in it or sticks to a word.
    const sentences = t.split(/(?<=[.!?])\s+/).map(s => s.match(/\[[^\]]+\][.,;:!?]*|(?:(?!\[[^\]]+\])\S)+/g) || []).filter(s => s.length);
    if (sentences.length) out.push({p: sentences});
  }
  return out;
}
/** The words that are read (titles left out). */
export const count = text => parse(text).reduce((n, b) => n + (b.p ? said(b.p.flat()).length : 0), 0);

// What a cue does to the pace: [pause] and [breathe] hold before the next word (seconds at 1x), [slow] slows the rest of
// its sentence. Any other cue is only shown.
const HOLD = {pause: 2, breathe: 1}, SLOW = 1.4;
/** Reading time against words. A unit is the time of one word at normal pace: `word(u)` is the words read after u units,
 * `unit(w)` where word w begins (before its hold), `total` the whole script. */
export function clock(text) {
  const start = [], hold = [], cost = []; let total = 0, wait = 0;
  for (const b of parse(text)) for (const sentence of b.p || []) {
    let slow = 1;
    for (const t of sentence) {
      if (isCue(t)) { const q = t.replace(/^\[|\][.,;:!?]*$/g, '').trim().toLowerCase(); if (HOLD[q]) wait += HOLD[q] * WPS; else if (q === 'slow') slow = SLOW; continue; }
      hold.push(wait); start.push(total + wait); cost.push(slow); total += wait + slow; wait = 0;
    }
  }
  const n = start.length;
  return {
    total,
    word(u) {
      if (u >= total) return n;
      let lo = 0, hi = n - 1; // the last word whose hold has begun
      while (lo < hi) { const m = (lo + hi + 1) >> 1; if (start[m] - hold[m] <= u) lo = m; else hi = m - 1; }
      return lo + Math.max(0, u - start[lo]) / cost[lo];
    },
    unit(w) {
      const i = Math.max(0, Math.floor(w)); if (i >= n) return total;
      const f = Math.max(0, w - i);
      return f ? start[i] + f * cost[i] : start[i] - hold[i];
    },
  };
}

/** The section titles with the word they start at (for the Cues list and its times). */
export function sections(text) {
  const out = []; let n = 0;
  for (const b of parse(text)) { if (b.h) out.push({name: b.h, at: n}); else n += said(b.p.flat()).length; }
  return out;
}

/** Where Left / Right jump to: the section titles, or the sentences when there are none. Word indexes. */
export function marks(text) {
  let i = 0; const titles = [], sentences = [];
  for (const b of parse(text)) {
    if (b.h) { titles.push(i); continue; }
    for (const s of b.p) { const n = said(s).length; if (n) sentences.push(i); i += n; }
  }
  return [...new Set(titles.length ? titles : sentences)].filter(v => v < i);
}
/** The mark after (dir > 0) or before the word `w`; going back from just past a mark goes to the one before it. */
export function jump(list, w, dir) {
  if (dir > 0) return list.find(v => v > w + .5) ?? null;
  const before = list.filter(v => v < w - 1.5);
  return before.length ? before[before.length - 1] : 0;
}

/** Every word is its own span, so the reading position maps to a place on screen (a cue is an <em>, not counted).
 * A paragraph flows as one block. */
export function fill(el, text) {
  el.innerHTML = parse(text).map(b => b.h ? `<h6>${esc(b.h)}</h6>`
    : `<p>${b.p.flat().map(w => isCue(w) ? `<em>${esc(w.replace(/^\[|\][.,;:!?]*$/g, ''))}</em>` : `<span>${esc(w)}</span>`).join(' ')}</p>`).join('');
  el._key = null; el._read = 0;
}

/** The first word and the top of every line, measured again when the size or the width changes. */
function lineMap(el) {
  const key = el.clientWidth + ':' + el.scrollHeight;
  if (el._key === key) return el._map;
  const spans = el.getElementsByTagName('span'), map = [];
  for (let i = 0; i < spans.length; i++) { const t = spans[i].offsetTop; if (!map.length || t - map[map.length - 1][1] > 2) map.push([i, t]); }
  el._key = key; el._map = map; el._n = spans.length;
  return map;
}

/** `w` is the words read so far. Scroll moves the text smoothly through each line; Lines keeps three lines lit and moves
 * the block up when the word being read starts a new line. `view` is the height of the reading window, `lh` one line.
 * The words already read are dimmed (class rd). */
export function paint(el, mode, w, view, lh) {
  const map = lineMap(el); if (!map.length) return;
  const spans = el.getElementsByTagName('span'), read = Math.min(spans.length, Math.floor(w + .05));
  if (read !== el._read) { for (let i = Math.min(read, el._read); i < Math.max(read, el._read); i++) spans[i].classList.toggle('rd', i < read); el._read = read; }
  let k = 0; while (k + 1 < map.length && map[k + 1][0] <= w) k++;
  if (mode === 'lines') { el.style.transform = `translateY(${Math.min(0, lh - map[k][1])}px)`; return; }
  const [first, top] = map[k], below = map[k + 1] || [el._n, top + lh];
  const y = top + Math.min(1, Math.max(0, (w - first) / Math.max(1, below[0] - first))) * (below[1] - top);
  el.style.transform = `translateY(${view * .4 - y}px)`;
}

