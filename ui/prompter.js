// The Teleprompter tab (a tall panel): the scripts on the left, and on the right the editor (typed text sits on a line, a
// small pill marks the next letter) with buttons that insert a section title or a cue tag. Play reads the script in the
// window under the camera (prompter-overlay.html) and closes the notch panel, so the dock shows on its own. This panel keeps the position and tells that window; reading runs at the chosen speed and is
// steered from any app with Ctrl+Alt+P (pause), arrows (lines, sections), +/- (speed) and H (stop).
import {WPS, WPM, PRESETS, SIZES, OPACITY, clock, count, marks, jump} from './prompter-core.js';

const KEY = 'sora.prompter';
const ICON = {
  play: '<path d="M8 5.5v13l10-6.5Z"/>', pause: '<path d="M8 5.5h2.6v13H8zM13.4 5.5H16v13h-2.6z"/>',
  stop: '<rect x="7" y="7" width="10" height="10" rx="2"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  more: '<circle cx="6" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="18" cy="12" r="1.8"/>',
};
const svg = n => `<svg viewBox="0 0 24 24" aria-hidden="true">${ICON[n]}</svg>`;
const el = (tag, cls, html) => { const e = document.createElement(tag); if (cls) e.className = cls; if (html != null) e.innerHTML = html; return e; };
const mmss = s => { s = Math.max(0, Math.floor(s)); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0'); };
// Cue tags the buttons insert: shown as small tags and not read (prompter-core.js isCue).
const CUES = ['pause', 'breathe', 'smile', 'slow'];
const uid = () => Math.random().toString(36).slice(2, 9);

export function createPrompter({invoke, menu}) {
  const ev = window.__TAURI__?.event;
  const saved = (() => { try { return JSON.parse(localStorage.getItem(KEY)) || {}; } catch { return {}; } })();
  // The scripts: older versions kept one, in saved.text.
  const scripts = Array.isArray(saved.scripts) && saved.scripts.length ? saved.scripts.filter(x => x && typeof x.text === 'string').map(x => ({id: String(x.id || uid()), text: x.text})) : [{id: uid(), text: typeof saved.text === 'string' ? saved.text : ''}];
  if (!scripts.length) scripts.push({id: uid(), text: ''});
  const S = {
    cur: scripts.some(x => x.id === saved.cur) ? saved.cur : scripts[0].id, text: '', speed: saved.speed >= WPM.min / WPS / 60 && saved.speed <= WPM.max / WPS / 60 ? saved.speed : WPM.start / WPS / 60,
    size: Math.min(2, Math.max(0, saved.size ?? 1)), mode: saved.mode === 'lines' ? 'lines' : 'scroll',
    mirror: saved.mirror === true, opacity: Math.min(OPACITY.length - 1, Math.max(0, saved.opacity ?? 0)),
    run: false, playing: false, u0: 0, t0: 0,
  };
  S.text = scripts.find(x => x.id === S.cur).text;
  const save = () => { try { localStorage.setItem(KEY, JSON.stringify({scripts, cur: S.cur, speed: S.speed, size: S.size, mode: S.mode, mirror: S.mirror, opacity: S.opacity})); } catch {} };
  const total = () => count(S.text);
  let timed = null, timedText = null;
  const clk = () => { if (timedText !== S.text) { timedText = S.text; timed = clock(S.text); } return timed; };
  // The position is kept in time units (see clock), so a [pause] takes its time; pos() is the word it is at.
  const at = () => Math.min(clk().total, S.u0 + (S.playing ? (performance.now() - S.t0) / 1000 * WPS * S.speed : 0));
  const pos = () => clk().word(at());
  /** Change what the clock depends on without a jump: the position so far is kept as the new start. */
  const rebase = change => { const u = at(); change(); S.u0 = u; S.t0 = performance.now(); };

  // ---- markup
  const root = el('div', 'tp'); root.dataset.mode = 'edit';
  const main = el('div', 'tp-main');
  const meta = el('span', 'tp-meta');
  // buttons that put a section title or a cue tag at the caret
  const tags = el('div', 'tp-tags'); tags.setAttribute('role', 'group'); tags.setAttribute('aria-label', 'Insert');
  const tag = (label, insert, cls = '') => { const b = el('button', 'tp-tag ' + cls, label); b.type = 'button'; b.dataset.insert = insert; tags.append(b); return b; };
  tag('# Section', '#', 'tp-sec'); for (const q of CUES) tag(q, q);
  const importTag = tag('Import', 'import', 'tp-imp');
  const stage = el('div', 'tp-stage idle'), type = el('div', 'tp-type'), ed = el('div', 'tp-ed');
  ed.contentEditable = 'plaintext-only'; ed.spellcheck = false; ed.setAttribute('role', 'textbox'); ed.setAttribute('aria-multiline', 'true'); ed.setAttribute('aria-label', 'Script');
  type.append(ed);
  const caret = el('i', 'tp-caret'), glow = el('i', 'tp-glow'); caret.setAttribute('aria-hidden', 'true'); glow.setAttribute('aria-hidden', 'true');
  // the typewriter's strike bar: a T over the pill that jumps up with each letter
  caret.append(el('b'));
  const lit = el('div', 'tp-lit'); lit.append(glow); stage.append(lit, type, el('div', 'tp-line'), caret);
  const ctl = el('div', 'tp-ctl');
  const btn = (cls, label, html) => { const b = el('button', cls, html); b.type = 'button'; if (label) b.setAttribute('aria-label', label); return b; };
  const playBtn = btn('tp-play', 'Start', svg('play')), stopBtn = btn('tp-opt tp-i tp-stop', 'Stop', svg('stop'));
  const slowerBtn = btn('tp-opt tp-i', 'Slower', '<svg viewBox="0 0 24 24"><path d="M7 12h10"/></svg>'), fasterBtn = btn('tp-opt tp-i', 'Faster', '<svg viewBox="0 0 24 24"><path d="M7 12h10M12 7v10"/></svg>'), wpmEl = btn('tp-opt tp-wpm', 'Speed presets');
  const step = el('span', 'tp-step'); step.setAttribute('role', 'group'); step.setAttribute('aria-label', 'Speed'); step.append(slowerBtn, wpmEl, fasterBtn);
  const seg = el('span', 'tp-seg'); seg.setAttribute('role', 'group'); seg.setAttribute('aria-label', 'Reading style');
  for (const [m, label] of [['scroll', 'Scroll'], ['lines', 'Lines']]) { const b = el('button', '', label); b.type = 'button'; b.dataset.m = m; seg.append(b); }
  const moreBtn = btn('tp-opt tp-i', 'More', svg('more'));
  ctl.append(playBtn, stopBtn, step, seg, el('span', 'tp-grow'), moreBtn);
  // one slim row on top: the insert buttons on the left, the count and the time on the right
  const top = el('div', 'tp-top'); top.append(tags, meta);
  main.append(top, stage, ctl);
  root.append(main);

  // ---- titles and cues look different from what is said: painted over the text (CSS highlights), which stays plain
  function mark() {
    if (!window.Highlight || !CSS.highlights) return;
    const nodes = []; let all = '';
    const walk = document.createTreeWalker(ed, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      if (n.nodeType === 3) { nodes.push([n, all.length]); all += n.data; } else if (n.nodeName === 'BR') all += '\n';
    }
    const point = (i, end) => { const [n, from] = nodes.findLast(([, from]) => end ? from < i : from <= i); return [n, Math.min(n.length, i - from)]; };
    for (const [name, re] of [['tp-sec', /^[ \t]*#.*$/gm], ['tp-cue', /\[[^\]\n]+\]/g]]) {
      CSS.highlights.set(name, new Highlight(...[...all.matchAll(re)].map(m => { const x = new Range(); x.setStart(...point(m.index)); x.setEnd(...point(m.index + m[0].length, true)); return x; })));
    }
  }

  // ---- the pill on the writing line: it follows the caret
  function placeCaret() {
    const st = stage.getBoundingClientRect(); if (!st.width) return;
    const sel = getSelection(); let rc = null;
    if (sel.rangeCount && ed.contains(sel.anchorNode)) { const r = sel.getRangeAt(0).cloneRange(); r.collapse(true); rc = r.getClientRects()[0] || null; }
    else if (ed.lastChild) { const r = document.createRange(); r.selectNodeContents(ed); r.collapse(false); rc = r.getClientRects()[0] || null; }
    const x = rc ? rc.left : ed.getBoundingClientRect().left;
    // The pill stays whole at both ends (half of it is 23px); the light follows it, and .tp-lit fades the light out there.
    // The panel is drawn scaled (--scale): screen distances go back to the stage's own pixels before they place anything.
    const k = st.width / stage.offsetWidth || 1, px = Math.min(Math.max((x - st.left) / k, 23), stage.offsetWidth - 23);
    caret.style.left = glow.style.left = px + 'px';
    // The lamps, by the column the caret is in: a green one for each third of the line, the last turns orange in the
    // final eight characters (where a typewriter's bell rings). A new line starts over.
    const box = ed.getBoundingClientRect(), ch = parseFloat(getComputedStyle(ed).fontSize) * .586, col = (x - box.left) / k / ch, cols = box.width / k / ch;
    caret.dataset.lit = col < .5 ? 0 : Math.min(3, Math.floor(col / cols * 3) + 1);
    caret.dataset.warn = col >= cols - 8;
  }
  const typed = () => { S.text = ed.innerText.replace(/\n$/, ''); if (!S.text.trim() && ed.firstChild) ed.replaceChildren(); /* nothing left: no stray line break, so the prompt shows again */ scripts.find(x => x.id === S.cur).text = S.text; save(); ed.scrollTop = ed.scrollHeight; mark(); showMeta(); placeCaret(); };
  ed.addEventListener('input', typed);
  // each letter strikes: the T jumps and falls back
  ed.addEventListener('input', () => { caret.classList.remove('hit'); void caret.offsetWidth; caret.classList.add('hit'); });
  // Shown again (tab opened, panel resized): the last line sits on the writing line, not cut off below it.
  new ResizeObserver(() => { if (document.activeElement !== ed) { ed.scrollTop = ed.scrollHeight; placeCaret(); } }).observe(ed);
  for (const e of ['keyup', 'click', 'focus']) ed.addEventListener(e, () => { if (!S.run) stage.classList.remove('idle'); placeCaret(); });
  ed.addEventListener('blur', () => stage.classList.add('idle'));
  document.addEventListener('selectionchange', () => { if (!S.run && document.activeElement === ed) placeCaret(); });

  // ---- a file: picked in the system's dialog, or dropped on the panel (the app's drop reaches the page as a path)
  async function load(path) {
    if (!path || S.run) return;
    flash(/\.pdf$/i.test(path) ? 'Reading the PDF…' : 'Reading the file…', 120000);
    try {
      let text = String(await invoke('prompter_import', {path})).replace(/\r\n?/g, '\n');
      // Subtitles: keep only the spoken lines.
      if (/\.(srt|vtt)$/i.test(path)) text = text.split('\n').filter(l => l.trim() && !/^(\d+|WEBVTT.*|[\d:.,]+ --> [\d:.,]+.*)$/.test(l.trim())).join('\n');
      if (!text.trim()) return flash('No text found in that file');
      note = ''; ed.textContent = text; typed();
    } catch (e) { flash(String(e).slice(0, 90), 6000); }
  }
  const pick = () => invoke('prompter_pick').then(load).catch(e => flash(String(e).slice(0, 90), 6000));
  ev?.listen?.('prompter-drop', e => { document.getElementById('notch')?.classList.remove('dragging'); load(e.payload); });

  // ---- insert a title or a cue at the caret (the editor keeps its focus: the buttons do not take it)
  function insert(what) {
    if (S.run) return;
    ed.focus();
    if (!ed.contains(getSelection().anchorNode)) { const r = document.createRange(); r.selectNodeContents(ed); r.collapse(false); const sel = getSelection(); sel.removeAllRanges(); sel.addRange(r); }
    const sel = getSelection(), before = (() => { const r = document.createRange(); r.selectNodeContents(ed); r.setEnd(sel.anchorNode, sel.anchorOffset); return r.toString(); })();
    const atLine = !before || before.endsWith('\n');
    document.execCommand('insertText', false, what === '#' ? (atLine ? '# ' : '\n# ') : (before && !/\s$/.test(before) ? ' ' : '') + '[' + what + '] ');
  }
  tags.addEventListener('mousedown', e => { if (e.target.closest('.tp-tag')) e.preventDefault(); });
  tags.onclick = e => { const b = e.target.closest('.tp-tag'); if (!b) return; if (b === importTag) { if (!S.run) pick(); } else insert(b.dataset.insert); };

  // ---- the script
  function removeScript() {
    if (S.run) return;
    scripts.find(x => x.id === S.cur).text = ''; S.text = ''; ed.textContent = '';
    save(); showMeta();
  }

  // ---- state shown on screen
  let note = '', noteTimer = 0;
  function flash(text, ms = 3000) { note = text; clearTimeout(noteTimer); noteTimer = setTimeout(() => { note = ''; showMeta(); }, ms); showMeta(); }
  function showMeta() {
    ed.classList.toggle('blank', !S.text.trim()); // the prompt to write shows whenever the script is empty, not only the first time
    const n = total(), all = mmss(clk().total / (WPS * S.speed));
    meta.textContent = note || (S.run ? `${S.playing ? 'Reading' : 'Paused'} · ${mmss(at() / (WPS * S.speed))} / ${all}` : n ? `${n} ${n === 1 ? 'word' : 'words'} · ${all}` : '');
  }
  function showControls() {
    root.dataset.mode = S.run ? 'run' : 'edit';
    playBtn.innerHTML = svg(S.playing ? 'pause' : 'play'); playBtn.setAttribute('aria-label', S.playing ? 'Pause' : 'Start');
    wpmEl.innerHTML = `<em>${wpm()}</em> wpm`; slowerBtn.disabled = wpm() <= WPM.min; fasterBtn.disabled = wpm() >= WPM.max;
    for (const b of seg.children) { b.classList.toggle('on', b.dataset.m === S.mode); b.setAttribute('aria-pressed', String(b.dataset.m === S.mode)); }
    stopBtn.hidden = !S.run; tags.hidden = S.run;
    // While it reads under the camera the script is not edited here.
    ed.contentEditable = S.run ? 'false' : 'plaintext-only'; stage.classList.toggle('idle', S.run || document.activeElement !== ed);
    showMeta();
  }
  // While reading: the time in the header, and the end of the script stops it.
  let ticker = 0;
  function tick() {
    clearInterval(ticker); if (!S.run) return;
    ticker = setInterval(() => { if (S.playing && at() >= clk().total) setPlaying(false); else if (root.offsetParent) showMeta(); }, 250);
  }

  // ---- the window under the camera and the keys from any app: both only while reading
  const sync = () => ev?.emit?.('prompter-state', {on: S.run, text: S.text, mode: S.mode, speed: S.speed, playing: S.playing,
    u: at(), at: Date.now(), size: S.size, mirror: S.mirror, opacity: OPACITY[S.opacity]});
  const on = {overlay: null, keys: false};
  function services() {
    const want = S.run ? S.size : null;
    if (want !== on.overlay) { on.overlay = want; invoke('prompter_overlay', {on: want !== null, size: S.size}).catch(() => {}); }
    if (S.run !== on.keys) { on.keys = S.run; invoke('prompter_keys', {on: S.run}).catch(() => {}); }
    sync();
  }
  ev?.listen?.('prompter-hello', () => sync());
  function command(c, d) {
    if (c === 'close') return stop();
    if (!S.run) return;
    const lineWords = 4;
    if (c === 'toggle') setPlaying(!S.playing);
    else if (c === 'restart') restart();
    else if (c === 'back' || c === 'forward' || c === 'wheel') seek(pos() + (c === 'back' ? -lineWords : c === 'forward' ? lineWords : (d || 0) / 25));
    else if (c === 'prev' || c === 'next') { const to = jump(marks(S.text), pos(), c === 'next' ? 1 : -1); if (to !== null) seek(to); }
    else if (c === 'faster' || c === 'slower') stepSpeed(c === 'faster' ? 1 : -1);
  }
  ev?.listen?.('prompter-cmd', e => command(e.payload?.cmd, e.payload?.d));
  function stepSpeed(d) {
    const next = d > 0 ? Math.floor(wpm() / WPM.step) + 1 : Math.ceil(wpm() / WPM.step) - 1;
    setSpeed(next * WPM.step);
  }
  function wpm() { return Math.round(WPS * 60 * S.speed); }
  function setSpeed(n) {
    n = Math.min(WPM.max, Math.max(WPM.min, n));
    if (n !== wpm()) { rebase(() => { S.speed = n / WPS / 60; }); save(); showControls(); sync(); }
  }
  function seek(w) { S.u0 = clk().unit(Math.max(0, Math.min(total(), w))); S.t0 = performance.now(); showMeta(); sync(); }
  // While reading, the keys also work in the panel itself (without Ctrl+Alt).
  document.addEventListener('keydown', e => {
    if (!S.run || !root.offsetParent || e.ctrlKey || e.metaKey || e.altKey || e.target.closest?.('.fx-menu')) return;
    const c = {' ': 'toggle', ArrowUp: 'back', ArrowDown: 'forward', ArrowLeft: 'prev', ArrowRight: 'next', '+': 'faster', '=': 'faster', '-': 'slower'}[e.key];
    if (!c) return;
    e.preventDefault(); command(c);
  });

  // ---- actions
  function setPlaying(play) { rebase(() => { S.playing = play; }); showControls(); services(); }
  /** Play: the script reads under the camera and the notch panel closes, so the dock shows on its own. */
  function play() {
    if (!total()) { ed.classList.remove('shake'); void ed.offsetWidth; ed.classList.add('shake'); return; }
    if (!S.run) { S.run = true; S.u0 = 0; S.t0 = performance.now(); ed.blur(); }
    if (at() >= clk().total) seek(0);
    setPlaying(true); tick();
    invoke('panel_close').catch(() => {});
  }
  function stop() {
    S.run = false; S.playing = false; note = ''; clearInterval(ticker); showControls(); services();
  }
  const restart = () => { seek(0); setPlaying(true); };
  playBtn.onclick = () => S.playing ? setPlaying(false) : play();
  stopBtn.onclick = stop;
  slowerBtn.onclick = () => stepSpeed(-1); fasterBtn.onclick = () => stepSpeed(1);
  wpmEl.onclick = () => menu?.(wpmEl, PRESETS.map(([name, n]) => ({label: `${name} · ${n} wpm`, run: () => setSpeed(n)})));
  seg.onclick = e => { const m = e.target.dataset?.m; if (!m || m === S.mode) return; S.mode = m; save(); showControls(); sync(); };
  moreBtn.onclick = () => menu?.(moreBtn, [
    S.run && {label: 'Restart', run: restart},
    S.run && {label: 'Put screen text under the notch', run: () => invoke('prompter_home').catch(() => {})},
    !S.run && {label: 'Import a file (Word, PDF, text)', run: pick},
    !S.run && {label: 'Clear the script', run: removeScript, danger: true},
    {label: `Text size: ${SIZES[S.size][0]}`, run: () => { S.size = (S.size + 1) % SIZES.length; save(); if (S.run) { on.overlay = null; services(); } }},
    {label: `Mirror: ${S.mirror ? 'On' : 'Off'}`, run: () => { S.mirror = !S.mirror; save(); sync(); }},
    {label: `Opacity: ${Math.round(OPACITY[S.opacity] * 100)}%`, run: () => { S.opacity = (S.opacity + 1) % OPACITY.length; save(); sync(); }},
  ].filter(Boolean));

  ed.textContent = S.text; mark(); showControls();
  return {
    root,
    /** The tab opens: show the time again and put the pill back on the last letter. */
    enter() { showControls(); requestAnimationFrame(() => { ed.scrollTop = ed.scrollHeight; placeCaret(); }); },
  };
}
