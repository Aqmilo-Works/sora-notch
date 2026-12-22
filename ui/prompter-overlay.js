// The window under the camera. It draws what the panel (prompter.js) tells it and sends back commands: toggle (pause /
// play), close, and the wheel. The panel keeps the position; this window moves on its own clock between messages.
// Drag the dock to move it; a double click puts it back under the notch.
import {WPS, DOCK, clock, count, fill, paint} from './prompter-core.js';

const {listen, emit} = window.__TAURI__.event;
const {invoke} = window.__TAURI__.core;
const $ = id => document.getElementById(id);
const dock = $('dock'), view = $('view'), scroll = $('scroll'), win = $('win'), sl = $('sl'), toggle = $('toggle'), wpm = $('wpm'), left = $('left');
let S = null, text = null, base = 0, at = 0, n = 0, C = null;
const pause = '<path d="M8 5.5h2.6v13H8zM13.4 5.5H16v13h-2.6z"/>', play = '<path d="M8 5.5v13l10-6.5Z"/>';

listen('prompter-state', e => {
  const p = e.payload; if (!p) return;
  const [fs, lh] = DOCK[p.size ?? 1] || DOCK[1];
  dock.style.setProperty('--fs', fs + 'px'); dock.style.setProperty('--lh', lh + 'px');
  if (p.text !== text) { text = p.text; n = count(text); C = clock(text); fill(scroll, text); fill(sl, text); }
  S = p; base = p.u + (p.playing ? Math.max(0, Date.now() - p.at) / 1000 * WPS * p.speed : 0); at = performance.now();
  scroll.hidden = p.mode !== 'scroll'; win.hidden = p.mode !== 'lines'; dock.classList.toggle('lines', p.mode === 'lines');
  wpm.textContent = Math.round(WPS * 60 * p.speed) + ' wpm';
  view.classList.toggle('mirror', !!p.mirror); dock.style.opacity = p.opacity ?? 1;
  toggle.innerHTML = `<svg viewBox="0 0 24 24" class="on">${p.playing ? pause : play}</svg>`; toggle.setAttribute('aria-label', p.playing ? 'Pause' : 'Play');
});
toggle.onclick = () => emit('prompter-cmd', {cmd: 'toggle'});
$('close').onclick = () => emit('prompter-cmd', {cmd: 'close'});
$('restart').onclick = () => emit('prompter-cmd', {cmd: 'restart'});
$('slower').onclick = () => emit('prompter-cmd', {cmd: 'slower'});
$('faster').onclick = () => emit('prompter-cmd', {cmd: 'faster'});
dock.addEventListener('mousedown', e => { if (e.button === 0 && !e.target.closest('button') && e.detail === 1) { invoke('prompter_dragged').catch(() => {}); window.__TAURI__.window?.getCurrentWindow?.().startDragging().catch(() => {}); } });
dock.addEventListener('dblclick', e => { if (!e.target.closest('button')) invoke('prompter_home').catch(() => {}); });
dock.addEventListener('wheel', e => { e.preventDefault(); emit('prompter-cmd', {cmd: 'wheel', d: e.deltaY}); }, {passive: false});
(function frame() {
  if (S) {
    const lh = DOCK[S.size ?? 1]?.[1] || 28, u = Math.min(C.total, base + (S.playing ? (performance.now() - at) / 1000 * WPS * S.speed : 0)), goal = Math.min(n, C.word(u));
    if (S.mode === 'scroll') paint(scroll, 'scroll', goal, view.clientHeight, lh); else paint(sl, 'lines', goal, 0, lh);
    const t = Math.max(0, Math.ceil((C.total - u) / (WPS * S.speed))), s = Math.floor(t / 60) + ':' + String(t % 60).padStart(2, '0');
    if (left.textContent !== s) left.textContent = s;
  }
  requestAnimationFrame(frame);
})();
emit('prompter-hello', {});
