// Labs tabs in the panel (docs/sora): Agents and Meeting. Each tab shows only when its module is on in Settings >
// Labs. Data and every check live in Rust (agents.rs, meeting.rs, local_ai.rs); this file draws and asks.
// Every tab fits the normal panel; only reading a transcript or summary opens the tall one. One main action per screen.
// Pictures carry meaning: the meeting app's own logo, the live sound as a waveform. No classic controls.
import {createAi} from './agents.js';
import {createPrompter} from './prompter.js';
import {MACHINE} from './logic.js';

const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
const ICON = {
  back: '<path d="m14.5 6-6 6 6 6"/>', more: '<circle cx="5" cy="12" r="1.9"/><circle cx="12" cy="12" r="1.9"/><circle cx="19" cy="12" r="1.9"/>',
  mic: '<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>',
  micoff: '<path d="M15 10V6a3 3 0 0 0-5.7-1.3M9 9v2a3 3 0 0 0 4.8 2.4M5.5 11a6.5 6.5 0 0 0 10.8 4.9M18.5 11c0 .9-.2 1.7-.5 2.5M12 17.5V21M4 4l16 16"/>',
  pause: '<path d="M9 6v12M15 6v12"/>', play: '<path d="M8 5.5v13l10-6.5Z"/>',
  plus: '<path d="M12 5v14M5 12h14"/>', copy: '<rect x="8" y="8" width="11" height="11" rx="2"/><path d="M5 15V6a1 1 0 0 1 1-1h9"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>', todo: '<circle cx="12" cy="12" r="7.5"/><path d="m8.8 12.2 2.2 2.2 4.4-4.6"/>', ask: '<path d="M9.2 9.3a3 3 0 1 1 4.3 2.7c-.9.4-1.5 1.1-1.5 2v.6M12 17.6v.2"/>',
  spark: '<path d="M12 3.5l1.7 4.6 4.8 1.9-4.8 1.9L12 16.5l-1.7-4.6-4.8-1.9 4.8-1.9ZM18.5 15l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8Z"/>',
  speaker: '<path d="M5 9.5h3l4.5-3.5v12L8 14.5H5ZM16 9a4 4 0 0 1 0 6M18.5 6.5a7.5 7.5 0 0 1 0 11"/>', eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12Z"/><circle cx="12" cy="12" r="2.8"/>',
  wave: '<path d="M4.5 10v4M8.25 7v10M12 4v16M15.75 7v10M19.5 10v4"/>',
  lock: '<rect x="5" y="10.5" width="14" height="9.5" rx="2.5"/><path d="M8 10.5V8a4 4 0 0 1 8 0v2.5"/>',
  share: '<path d="M12 15V4M7.5 8.5 12 4l4.5 4.5M5 13v5.5a1.5 1.5 0 0 0 1.5 1.5h11a1.5 1.5 0 0 0 1.5-1.5V13"/>',
  eyeoff: '<path d="M3 3l18 18M10.6 6.1A9.6 9.6 0 0 1 12 6c6 0 9.5 6 9.5 6a16.7 16.7 0 0 1-3.2 3.9M6.6 7.6A16.4 16.4 0 0 0 2.5 12S6 18.5 12 18.5a9 9 0 0 0 4.2-1M9.9 9.9a2.8 2.8 0 0 0 4.2 4.2"/>',
  summary: '<path d="M12 3.5l2.1 5.8 5.9 2.2-5.9 2.2L12 19.5l-2.1-5.8L4 11.5l5.9-2.2Z"/>', lines: '<path d="M5 6.5h14M5 10.5h14M5 14.5h14M5 18.5h9"/>',
  person: '<circle cx="12" cy="8.5" r="3.5"/><path d="M5 19.5c1.2-3.3 4-5 7-5s5.8 1.7 7 5"/>',
  calendar: '<rect x="4.5" y="5.5" width="15" height="14" rx="2.5"/><path d="M4.5 10h15M8.5 3.5v4M15.5 3.5v4"/>',
};
const svg = name => `<svg viewBox="0 0 24 24" aria-hidden="true">${ICON[name]}</svg>`;
const icon = (name, cls = '') => { const s = el('span', 'lb-glyph ' + cls); s.innerHTML = svg(name); return s; };
const button = (cls, text, onClick) => { const b = el('button', cls, text); b.type = 'button'; b.onclick = onClick; return b; };
const iconButton = (name, label, onClick, cls = '') => { const b = button('lb-icon ' + cls, null, onClick); b.innerHTML = svg(name); b.setAttribute('aria-label', label); return b; };
const clock = s => { s = Math.max(0, Math.round(s || 0)); const h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), r = s % 60; return (h ? h + ':' + String(m).padStart(2, '0') : m) + ':' + String(r).padStart(2, '0'); };
const mmss = s => { s = Math.max(0, Math.floor(s)); return String(Math.floor(s / 60)).padStart(2, '0') + ':' + String(s % 60).padStart(2, '0'); };
const day = ms => ms ? new Date(ms).toLocaleString('en-GB', {day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit'}) : '';
const msg = e => String(e?.message || e || 'Something went wrong.');
// "me", "others", "p1"… as the name shown above a line, or the name given to that speaker.
const speakerName = (w, names) => names?.[w] || (w === 'me' ? 'You' : w === 'others' ? 'Others' : /^p\d+$/.test(w || '') ? 'Person ' + w.slice(1) : '');
// Brand marks (Simple Icons, CC0; see logos/SOURCES.txt): the mark in white on the brand's own colour.
const BRANDS = {
  zoom: ['#0b5cff', 'zoom'], 'microsoft teams': ['#5b5fc7', 'microsoftteams'], webex: ['#0a7f9c', 'webex'], slack: ['#4a154b', 'slack'], lark: ['#3370ff', ''],
  chrome: ['#1a73e8', 'chrome'], edge: ['#0c6fbf', 'edge'], firefox: ['#e25920', 'firefox'], brave: ['#fb542b', 'brave'], opera: ['#d4141e', 'opera'], vivaldi: ['#d63a3a', 'vivaldi'],
  claude: ['#c96442', 'app:Claude'], openai: ['#0f8f6f', 'openai'], gemini: ['#2f6fdb', 'app:Gemini'], antigravity: ['#2f6fdb', 'app:Gemini'], qwen: ['#615ced', 'app:Qwen'],
  copilot: ['#5b5bd6', 'app:Copilot'],
};
// Meeting apps in their own colours (see logos/SOURCES.txt), not a white mark on a tile.
const LOGOS = {'google meet': 'logos/color/googlemeet.png', zoom: 'logos/color/zoom.png', 'microsoft teams': 'logos/color/teams.png', slack: 'logos/color/slack.png', webex: 'logos/color/webex.png', lark: 'logos/color/lark.png',
  chrome: 'logos/color/chrome.png', edge: 'logos/color/edge.png', firefox: 'logos/color/firefox.png', brave: 'logos/color/brave.png', opera: 'logos/color/opera.png', vivaldi: 'logos/color/vivaldi.png'};
function mark(name, size = 'm', fallbackIcon = '') {
  const key = String(name || '').toLowerCase(), b = BRANDS[key];
  if (LOGOS[key]) { const t = el('span', 'lb-mark logo ' + size); const img = el('img'); img.src = LOGOS[key]; img.alt = ''; img.draggable = false; t.append(img); t.setAttribute('aria-hidden', 'true'); return t; }
  const t = el('span', 'lb-mark ' + size);
  t.style.setProperty('--c', b?.[0] || '#2c2c2e');
  const src = b?.[1]?.startsWith('app:') ? APP_MARKS[b[1].slice(4)] : b?.[1] ? `logos/${b[1]}.svg` : '';
  if (src) { const m = el('i'); m.style.setProperty('--m', `url("${src}")`); t.append(m); }
  else if (fallbackIcon) t.append(icon(fallbackIcon));
  else t.append(el('b', '', (name || '?').replace(/[^A-Za-z0-9]/g, '').slice(0, 1).toUpperCase() || '?'));
  t.setAttribute('aria-hidden', 'true');
  return t;
}
/** Each AI agent shown with its maker's mark, as the chat apps are: Claude Code and Claude with Claude's, Codex with
 * OpenAI's, Gemini CLI and Antigravity with Gemini's. One without a mark here (OpenCode, Cursor, Amp...) shows its initial. */
const AGENT_BRAND = {'claude-code': 'claude', 'claude-desktop': 'claude', codex: 'openai', gemini: 'gemini', antigravity: 'antigravity', copilot: 'copilot', qwen: 'qwen'};
/** Marks Sora already carries for chat and AI apps (notch_ui MARKS), as SVG data for the same tiles. */
const APP_MARKS = {};

export function initLabs({invoke, listen, $, toast, showError, shareDragged}) {
  const notch = $('notch');
  const flags = {agents: false, meeting: false, local_ai: false};
  let current = '';
  function showTabs() { for (const t of ['agents', 'meeting', 'prompter']) { const b = document.querySelector(`nav [data-tab="${t}"]`); if (b) b.hidden = !flags[t === 'prompter' ? 'meeting' : t]; } showRecapButton(); }
  function showRecapButton() { $('recap-button').hidden = !(flags.agents && current === 'agents'); }
  invoke('labs_state').then(f => { Object.assign(flags, f || {}); showTabs(); }).catch(() => {});
  invoke('app_marks').then(list => { for (const m of list || []) APP_MARKS[m.name] = 'data:image/svg+xml,' + encodeURIComponent(`<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><path d='${m.path}'/></svg>`); // The idle card is otherwise kept as drawn, with initials if it came first.
    if (current === 'agents') { delete $('ai-main').dataset.kind; ai.enter(); } }).catch(() => {});
  listen('labs-changed', e => { Object.assign(flags, e.payload || {}); showTabs(); if (current) entered(current); });

  let menuEl = null;
  const closeMenu = () => { menuEl?.remove(); menuEl = null; };
  function menu(anchor, items) {
    closeMenu();
    menuEl = el('div', 'fx-menu'); menuEl.setAttribute('role', 'menu');
    for (const it of items) { if (!it) { menuEl.append(el('hr')); continue; } const b = button(it.danger ? 'danger' : '', it.label, ev => { ev.stopPropagation(); closeMenu(); it.run(); }); b.setAttribute('role', 'menuitem'); menuEl.append(b); }
    notch.append(menuEl);
    const r = notch.getBoundingClientRect(), a = anchor.getBoundingClientRect(), k = r.width / notch.offsetWidth || 1;
    menuEl.style.left = Math.max(6, Math.min(notch.offsetWidth - menuEl.offsetWidth - 6, (a.right - r.left) / k - menuEl.offsetWidth)) + 'px';
    menuEl.style.top = Math.min(notch.offsetHeight - menuEl.offsetHeight - 6, (a.bottom - r.top) / k + 4) + 'px';
    menuEl.querySelector('button')?.focus();
  }
  document.addEventListener('pointerdown', e => { if (menuEl && !menuEl.contains(e.target)) closeMenu(); }, true);
  document.addEventListener('keydown', e => { if (e.key === 'Escape' && menuEl) { closeMenu(); e.stopPropagation(); } }, true);

  let tall = false;
  function setTall(on) {
    tall = on; notch.dataset.view = on ? 'meeting-detail' : (current || 'meeting');
    invoke('panel_view', {name: on ? 'meeting-detail' : (current || 'meeting')}).catch(() => {});
  }
  listen('panel-show', () => { if (tall && current === 'meeting') setTimeout(() => setTall(true), 60); });

  // ================= Agents
  // An agent's question gets a taller panel (agents-question), just as tall as the question needs (normal height up to
  // 384): its card is measured once laid out, and the page and the notch take the same height.
  // RECAP: the weekly recap takes a taller panel so its numbers are easy to read.
  const NORMAL = 234, TALLEST = 580, RECAP = 302;
  let agentsTall = 0;
  function setAgentsTall(kind, card) {
    if (current !== 'agents' || !card) return;
    requestAnimationFrame(() => {
      const px = (css, name) => parseFloat(css[name]) || 0;
      let question = kind === 'recap' ? RECAP : 0, column = 0;
      if (kind === 'question') {
        const css = getComputedStyle(card), kids = [...card.children];
        const need = kids.reduce((h, c) => h + c.offsetHeight, 0) + px(css, 'rowGap') * Math.max(0, kids.length - 1) + px(css, 'paddingTop') + px(css, 'paddingBottom');
        question = notch.offsetHeight - card.offsetHeight + need;
      }
      const side = $('ai-side');
      if (!side.hidden && side.lastElementChild) {
        // What the column holds, plus a little room under its last row.
        const css = getComputedStyle(side), first = side.firstElementChild, last = side.lastElementChild;
        column = notch.offsetHeight - side.offsetHeight + last.offsetTop + last.offsetHeight - first.offsetTop + px(css, 'paddingTop') + px(css, 'paddingBottom') + 8;
      }
      // Neither a question nor a column too long for the normal panel: back to it.
      if (!question && column <= NORMAL) {
        if (!agentsTall) return;
        agentsTall = 0; notch.dataset.view = 'agents'; notch.style.removeProperty('--q-h'); invoke('panel_view', {name: 'agents'}).catch(() => {}); return;
      }
      const h = Math.round(Math.min(TALLEST, Math.max(NORMAL, question, column)));
      // The tab picked again puts the normal view back, so the same height is asked for once more.
      if (h === agentsTall && notch.dataset.view === 'agents-question') return;
      agentsTall = h; notch.style.setProperty('--q-h', h + 'px'); notch.dataset.view = 'agents-question';
      invoke('panel_view', {name: 'agents-question'}).then(() => invoke('panel_tall', {px: h - NORMAL})).catch(() => {});
    });
  }
  listen('panel-show', () => { if (agentsTall && current === 'agents') setTimeout(() => { const h = agentsTall; invoke('panel_view', {name: 'agents-question'}).then(() => invoke('panel_tall', {px: h - NORMAL})).catch(() => {}); }, 60); });
  const ai = createAi({invoke, notify: m => toast(m), onKind: (k, card) => { showRecapOn(current === 'agents' && k === 'recap'); setAgentsTall(k, card); }, mark: agent => mark(AGENT_BRAND[agent] || agent, 's')});
  // The recap button beside the history one, on the Agents tab: opens the weekly recap whatever the agents are doing
  // (an approval still comes first); pressed again, it closes.
  function showRecapOn(on) { const b = $('recap-button'); b.classList.toggle('active', on); b.setAttribute('aria-pressed', String(on)); }
  $('recap-button').onclick = () => ai.recap();
  async function loadAgents() { try { ai.setPending(await invoke('agent_pending')); } catch {} try { ai.setSessions(await invoke('agents_state')); } catch {} try { ai.setConnected(Object.values(await invoke('agent_hooks') || {}).some(v => v === true)); } catch { ai.setConnected(false); } loadUsage(); }
  // Plan usage asks Codex at most once a minute (Rust side); Claude's numbers come with Claude Code's replies.
  async function loadUsage() { try { ai.setUsage(await invoke('agent_usage')); } catch {} }
  listen('agents-usage', () => loadUsage());
  listen('agents-drop', e => ai.drop(e.payload || {}));
  listen('agents-updated', e => ai.setSessions(e.payload || []));
  listen('agents-pending', e => ai.setPending(e.payload || []));

  // ================= Meeting
  const mt = {scan: null, picked: null, mic: false, state: {state: 'idle'}, items: [], open: null, detail: undefined, ai: null, view: 'summary', query: '', confirm: null, consent: true, levels: [], remind: null, sharing: null};
  // The first press on Record only shows the reminder in the card's top; the next press records. It goes away by itself.
  const REMIND_MS = 10000, SECOND_PRESS_MS = 500;
  let remindTimer = 0;
  function remindFor(pid) { clearTimeout(remindTimer); mt.remind = pid == null ? null : {pid, at: Date.now()}; if (pid != null) remindTimer = setTimeout(() => { mt.remind = null; if (current === 'meeting' && !mt.open && !live()) drawMeeting(); }, REMIND_MS); }
  const box = $('meeting');
  const BARS = 44;
  let radarFrom = performance.now();
  const TAB_BROWSERS = ['chrome.exe', 'msedge.exe', 'brave.exe', 'opera.exe', 'vivaldi.exe'];
  async function scanMeetings() {
    try { mt.scan = await invoke('meeting_scan'); if (!mt.scan.candidates.some(c => c.pid === mt.picked)) mt.picked = mt.scan.pick ?? mt.scan.candidates[0]?.pid ?? null; } catch (e) { mt.scan = {error: msg(e), candidates: []}; }
    if (!mt.open && !live()) drawMeeting();
  }
  async function loadMeetings() {
    try { const l = await invoke('meeting_list'); mt.items = l.items || []; mt.consent = !!l.consent_seen; } catch { mt.items = []; }
    try { mt.state = await invoke('meeting_state'); } catch {}
    const item = mt.items.find(i => i.meta.id === mt.open);
    if (item && ((item.transcript && !mt.detail?.transcript) || (item.summary && !mt.detail?.summary))) {
      const id = mt.open;
      const detail = await invoke('ai_transcript',{id}).catch(() => null);
      if (mt.open !== id) return;
      if (detail?.summary && !mt.detail?.summary) mt.view = 'summary';
      if (detail) mt.detail = detail;
    }
    mt.open ? drawDetail() : drawMeeting();
  }
  const live = () => mt.state?.state === 'recording' || mt.state?.state === 'paused';
  // The live sound as a waveform: one bar per reading, newest on the right.
  function wave() { const w = el('div', 'lb-wave'); for (let i = 0; i < BARS; i++) w.append(el('i')); return w; }
  function paintWave() {
    const w = box.querySelector('.lb-wave'); if (!w) return;
    const bars = w.children, pad = BARS - mt.levels.length;
    for (let i = 0; i < BARS; i++) { const v = i < pad ? 0 : mt.levels[i - pad]; bars[i].style.height = Math.max(8, Math.round(Math.sqrt(v) * 100)) + '%'; }
    const caption = box.querySelector('.lb-caption'); if (caption && caption.textContent !== (mt.state.caption || '')) { caption.textContent = mt.state.caption || ''; caption.title = caption.textContent; } 
    const t = box.querySelector('.lb-time'); if (t) t.textContent = clock(mt.state.seconds);
  }
  function drawMeeting() {
    box.replaceChildren();
    const card = el('div', 'lb-card lb-call'), side = el('div', 'lb-side');
    box.append(card, side);
    const s = mt.state || {state: 'idle'};
    if (s.state === 'waiting') {
      // Nothing records yet: the page Sora opened in the browser still has to be given a tab.
      const top = el('div', 'lb-row'); top.append(mark(s.provider, 'l', 'speaker'), el('div', 'lb-name', 'Waiting for your tab'));
      const row = el('div', 'lb-row lb-acts lb-end');
      row.append(button('lb-ghost', 'Cancel', async () => { try { mt.state = await invoke('meeting_tab_cancel'); } catch (e) { showError(e); } drawMeeting(); }));
      card.append(top, el('p', 'lb-text', `Click Choose tab on the page Sora opened in ${s.provider}.`), row);
    } else if (live()) {
      card.classList.add('live');
      const top = el('div', 'lb-row');
      const who = el('div', 'lb-who'); const timing = el('div', 'lb-row');
      // REC / Paused comes first, so it stays where it is while the clock grows.
      timing.append(el('span', 'lb-pill rec' + (s.state === 'paused' ? ' paused' : ''), s.state === 'paused' ? 'Paused' : 'REC'), el('span', 'lb-time', clock(s.seconds)));
      who.append(el('span', 'lb-sub', s.meta?.provider || 'Recording'), timing);
      top.append(mark(s.meta?.provider, 'l', 'speaker'), who);
      const row = el('div', 'lb-row lb-acts');
      row.append(wave(), iconButton(s.state === 'paused' ? 'play' : 'pause', s.state === 'paused' ? 'Resume' : 'Pause', async () => { try { mt.state = await invoke('meeting_pause', {paused: s.state !== 'paused'}); drawMeeting(); } catch (e) { showError(e); } }, 'round'),
        button('lb-stop', null, async () => { try { await invoke('meeting_stop'); } catch (e) { showError(e); } mt.levels = []; loadMeetings(); }));
      row.lastChild.setAttribute('aria-label', 'Stop recording');
      // Stop takes Record's place, so the main button never moves.
      row.prepend(row.lastChild);
      card.append(top, row, el('div','lb-caption',s.caption || ''));
      if (s.warning) card.append(el('div', 'lb-warn', s.warning));
      requestAnimationFrame(paintWave);
    } else if (mt.confirm?.pc) {
      // All PC audio gets its own card: what ends up in the file.
      card.classList.add('pc');
      const top = el('div', 'lb-row'), orb = el('span', 'lb-orb'), who = el('div', 'lb-who'), src = el('div', 'lb-row lb-srcs');
      orb.append(icon('speaker'));
      who.append(el('span', 'lb-name', mt.confirm.title), el('span', 'lb-sub', `Records everything this ${MACHINE} plays`));
      top.append(orb, who);
      for (const [i, n] of [['wave', 'Music'], ['play', 'Videos'], ['speaker', 'Alerts']]) { const c = el('span', 'lb-src'); c.append(icon(i), document.createTextNode(n)); src.append(c); }
      src.append(el('span', 'lb-src etc', 'etc.'));
      const row = el('div', 'lb-row lb-acts lb-end');
      row.append(button('lb-ghost', 'Cancel', () => { mt.confirm = null; drawMeeting(); }), button('lb-primary rec', 'Record', () => { const c = mt.confirm; mt.confirm = null; start(c.req); }));
      card.append(top, src, row);
    } else if (mt.confirm) {
      const top = el('div', 'lb-row'); top.append(mark(mt.confirm.provider, 'l', 'speaker'), el('div', 'lb-name', mt.confirm.title));
      card.append(top, el('p', 'lb-text', mt.confirm.text));
      const row = el('div', 'lb-row lb-acts lb-end');
      row.append(button('lb-ghost', 'Cancel', () => { mt.confirm = null; drawMeeting(); }));
      const tab = mt.confirm.tab;
      row.append(button(tab ? 'lb-ghost lb-all' : 'lb-primary rec', tab ? 'All tabs' : 'Record', () => { const c = mt.confirm; mt.confirm = null; start(c.req); }));
      if (tab) row.append(button('lb-primary rec lb-one', 'One tab', async () => {
        mt.confirm = null;
        try { mt.state = await invoke('meeting_tab_open', tab); } catch (e) { showError(e); }
        drawMeeting();
      }));
      card.append(row);
    } else {
      const sc = mt.scan, list = sc?.candidates || [], pick = list.find(c => c.pid === mt.picked);
      const reminding = !!pick && mt.remind?.pid === pick.pid;
      const recBtn = button('lb-rec', null, () => {
        if (!pick) return;
        if (!reminding) { remindFor(pick.pid); drawMeeting(); return; }
        if (Date.now() - mt.remind.at < SECOND_PRESS_MS) return;
        remindFor(null);
        const req = {pid: pick.pid, mode: pick.browser ? 'browser' : 'app', mic: mt.mic, broad_ok: false, title: pick.title, provider: pick.provider};
        if (pick.browser) {
          // Chromium browsers can hand over one tab; the others only all of their sound.
          const tab = TAB_BROWSERS.includes(pick.exe) ? {pid: pick.pid, mic: mt.mic} : null;
          mt.confirm = {provider: pick.provider, title: tab ? `Record ${pick.provider}` : `All of ${pick.provider}'s sound`, text: tab ? 'One tab records only the tab you pick next. All tabs records everything the browser plays.' : 'A browser plays every tab together, so other tabs are recorded too.', req: {...req, broad_ok: true}, tab};
          drawMeeting(); return;
        }
        start(req);
      });
      recBtn.setAttribute('aria-label', pick ? `Record ${pick.provider}` : 'Record'); recBtn.disabled = !pick || sc?.isolation === false;
      const micBtn = iconButton(mt.mic ? 'mic' : 'micoff', mt.mic ? 'Microphone on' : 'Microphone off', () => { mt.mic = !mt.mic; drawMeeting(); }, 'round' + (mt.mic ? ' on' : ''));
      micBtn.setAttribute('aria-pressed', String(mt.mic));
      const moreBtn = iconButton('more', 'More', e => menu(e.currentTarget, [
        {label: 'Scan again', run: () => { radarFrom = performance.now(); mt.scan = null; drawMeeting(); scanMeetings(); }},
        {label: `Record all ${MACHINE} audio…`, run: () => { const title = `All ${MACHINE} audio`; mt.confirm = {pc: true, title, req: {pid: 0, mode: 'system', mic: mt.mic, broad_ok: true, title, provider: title}}; drawMeeting(); }},
      ]), 'round');
      if (pick) {
        const top = el('div', 'lb-row');
        const who = el('div', 'lb-who'); who.append(el('span', 'lb-name', pick.browser ? pick.title.replace(/ [-–] .*$/, '') || pick.provider : pick.provider));
        const st = el('span', 'lb-sub'); st.append(el('i', 'lb-dot ' + (pick.confidence === 'high' ? 'live' : '')), document.createTextNode(pick.browser ? `In ${pick.provider}` : pick.confidence === 'high' ? 'In a call' : pick.confidence === 'medium' ? 'Maybe a call' : 'App open'));
        who.append(st);
        top.append(mark(pick.provider, 'l'), who);
        card.append(top);
        if (list.length > 1) {
          const others = el('div', 'lb-row lb-chips');
          for (const c of list) { const b = button('lb-chip' + (c.pid === mt.picked ? ' on' : ''), null, () => { mt.picked = c.pid; drawMeeting(); }); b.append(mark(c.provider, 'xs'), el('span', '', c.provider)); b.setAttribute('aria-pressed', String(c.pid === mt.picked)); others.append(b); }
          card.append(others);
        }
      } else {
        // Nothing to record yet: a quiet radar that says Sora is listening for a call.
        const top = el('div', 'lb-row');
        const radar = el('span', 'lb-radar'), sweep = el('span', 'sweep'); radar.append(sweep, icon('wave'));
        // A redraw makes a new element: start it where the old one was.
        sweep.style.animationDelay = -((performance.now() - radarFrom) % 1800) + 'ms';
        const who = el('div', 'lb-who'); who.append(el('span', 'lb-name', sc ? 'No call yet' : 'Looking…'), el('span', 'lb-sub', sc?.isolation === false ? `This Windows can't record one app alone.` : 'Zoom, Teams, Meet and Webex show up here.'));
        top.append(radar, who);
        card.append(top);
      }
      if (reminding) {
        // Only the top changes: the reminder takes its exact place, so Record stays where it was.
        const top = card.firstChild, say = el('div', 'lb-say');
        say.append(el('small', '', 'Before you record'), el('b', '', 'Let everyone know'), el('span', '', 'A quick “I’m recording this” is enough.'));
        say.style.height = top.offsetHeight + 'px'; top.replaceWith(say);
        card.querySelector('.lb-chips')?.classList.add('lb-quiet');
      }
      const row = el('div', 'lb-row lb-acts');
      const label = el('div', 'lb-who');
      if (pick) { label.append(el('span', 'lb-rec-label', 'Record')); label.append(el('span', 'lb-hint', mt.mic ? 'Call sound and your mic' : 'Only the call sound')); }
      if (pick) row.append(recBtn, label); row.append(el('span', 'lb-grow'), micBtn, moreBtn);
      card.append(row);
    }
    // Recent recordings
    const head = el('div', 'lb-side-head'); head.append(el('span', '', 'Recordings'), el('span', 'lb-count', mt.items.length ? String(mt.items.length) : ''));
    side.append(head);
    if (!mt.items.length) { const e = el('div', 'lb-empty'); e.append(icon('wave', 'big'), el('span', '', 'Your recordings appear here.')); side.append(e); }
    for (const it of mt.items) {
      const b = button('lb-item', '', () => openDetail(it.meta.id));
      const txt = el('span', 'lb-item-text'); txt.append(el('span', 'lb-item-name', it.meta.title || it.meta.id), el('span', 'lb-item-sub', `${day(it.meta.started)} · ${clock(it.meta.duration_s)}`));
      b.append(mark(it.meta.provider, 's', 'speaker'), txt);
      if (it.encrypted) { const l = icon('lock', 'lb-tag lb-lock'); l.setAttribute('role', 'img'); l.setAttribute('aria-label', 'Encrypted'); b.append(l); }
      if (it.summary) b.append(icon('spark', 'lb-tag ai')); else if (it.transcript) b.append(icon('wave', 'lb-tag'));
      side.append(b);
    }
  }
  async function start(req) {
    try { if (!mt.consent) { invoke('meeting_consent_seen').catch(() => {}); mt.consent = true; } mt.levels = []; mt.state = await invoke('meeting_start', {req}); }
    catch (e) { showError(e); }
    drawMeeting();
  }
  // While recording on screen: a reading every 150 ms feeds the waveform and the clock (no full redraw).
  let poll = 0;
  function livePoll(on) {
    clearInterval(poll); if (!on) return;
    poll = setInterval(async () => {
      if (current !== 'meeting' || mt.open) return;
      try { const s = await invoke('meeting_state'); const was = live(), waited = mt.state?.state === 'waiting'; mt.state = s; if (!live()) { if (was) loadMeetings(); else if (waited && s.state !== 'waiting') drawMeeting(); return; } mt.levels.push(s.state === 'paused' ? 0 : Math.max(s.level || 0, s.mic_level || 0)); if (mt.levels.length > BARS) mt.levels.shift(); if (!box.querySelector('.lb-wave')) drawMeeting(); else paintWave(); } catch {}
    }, 150);
  }
  // Plays a recording from a line of its transcript: the call's sound and your mic together, read once as bytes (the
  // page gets no file path). The line being heard is lit and follows the sound.
  const player = {id: null, tracks: [], urls: [], at: null, segs: []};
  const markPlaying = at => { player.at = at; for (const r of box.querySelectorAll('.lb-seg')) r.classList.toggle('playing', r.dataset.id === at); };
  function stopPlayer() { for (const a of player.tracks) a.pause(); markPlaying(null); }
  // The play button and the progress bar follow the sound of the open recording.
  function paintPlayer() {
    const a = player.id === mt.open ? player.tracks[0] : null, on = !!a && !a.paused;
    const b = box.querySelector('.lb-playbtn');
    if (b && b.getAttribute('aria-label') !== (on ? 'Pause' : 'Play')) { b.innerHTML = svg(on ? 'pause' : 'play'); b.setAttribute('aria-label', on ? 'Pause' : 'Play'); }
    const row = box.querySelector('.lb-prog'); if (!row) return;
    row.hidden = !a; if (!a) return;
    const total = trackLength(a), t = Math.min(a.currentTime, total), track = row.querySelector('.lb-track');
    row.querySelector('.lb-track i').style.width = (total ? t / total * 100 : 0) + '%';
    row.firstChild.textContent = clock(t); row.lastChild.textContent = clock(total);
    track.setAttribute('aria-valuemax', String(Math.round(total))); track.setAttribute('aria-valuenow', String(Math.round(t))); track.setAttribute('aria-valuetext', clock(t));
  }
  // A blob can report no duration; the recording's own length stands in.
  const trackLength = a => Number.isFinite(a.duration) && a.duration ? a.duration : mt.items.find(i => i.meta.id === player.id)?.meta.duration_s || 0;
  function seek(t) { const a = player.tracks[0]; if (!a) return; const to = Math.max(0, Math.min(t, trackLength(a))); for (const x of player.tracks) x.currentTime = to; paintPlayer(); }
  function progress() {
    const row = el('div', 'lb-row lb-prog'), track = el('div', 'lb-track');
    track.append(el('i')); track.tabIndex = 0; track.setAttribute('role', 'slider'); track.setAttribute('aria-label', 'Position'); track.setAttribute('aria-valuemin', '0');
    const to = e => { const r = track.getBoundingClientRect(), a = player.tracks[0]; if (a && r.width) seek((e.clientX - r.left) / r.width * trackLength(a)); };
    track.onpointerdown = e => { track.setPointerCapture(e.pointerId); to(e); };
    track.onpointermove = e => { if (track.hasPointerCapture(e.pointerId)) to(e); };
    track.onkeydown = e => { const step = e.key === 'ArrowRight' ? 5 : e.key === 'ArrowLeft' ? -5 : 0; if (step && player.tracks[0]) { e.preventDefault(); seek(player.tracks[0].currentTime + step); } };
    row.append(el('span', 'lb-pt'), track, el('span', 'lb-pt'));
    return row;
  }
  function dropPlayer() { stopPlayer(); for (const u of player.urls) URL.revokeObjectURL(u); Object.assign(player, {id: null, tracks: [], urls: [], segs: []}); }
  async function loadPlayer(id) {
    if (player.id === id) return player.tracks.length > 0;
    dropPlayer(); player.id = id;
    const get = async mic => {
      try {
        const b = new Uint8Array(await invoke('meeting_audio', {id, mic}));
        const u = URL.createObjectURL(new Blob([b], {type: b[0] === 0x4f ? 'audio/ogg' : 'audio/wav'})); player.urls.push(u);
        const a = new Audio(u); a.preload = 'auto'; return a;
      } catch (e) { if (!mic) showError(e); return null; }
    };
    const [app, mic] = await Promise.all([get(false), get(true)]);
    if (player.id !== id) return false;
    player.tracks = [app, mic].filter(Boolean);
    if (app) {
      app.onended = () => { stopPlayer(); paintPlayer(); };
      app.onplay = app.onpause = app.onseeked = paintPlayer;
      app.ontimeupdate = () => { paintPlayer(); if (!player.at || app.paused) return; const t = app.currentTime; let at = player.at; for (const s of player.segs) { if (s.start <= t + 0.05) at = s.id; else break; } if (at !== player.at) markPlaying(at); };
    }
    return !!app;
  }
  async function playFrom(id, segs, s) {
    if (player.at === s.id && player.tracks[0] && !player.tracks[0].paused) { stopPlayer(); return; }
    stopPlayer();
    if (!await loadPlayer(id)) return;
    player.segs = segs;
    for (const a of player.tracks) { a.currentTime = s.start; a.play().catch(() => {}); }
    markPlaying(s.id);
  }
  document.addEventListener('visibilitychange', () => { if (document.hidden) stopPlayer(); });
  async function openDetail(id) {
    if (player.id !== id) dropPlayer();
    mt.open = id; mt.detail = undefined; mt.query = ''; setTall(true); drawDetail();
    try { mt.detail = await invoke('ai_transcript', {id}); } catch { mt.detail = null; }
    try { mt.ai = await invoke('ai_status'); } catch { mt.ai = null; }
    mt.view = mt.detail?.summary ? 'summary' : 'transcript';
    drawDetail();
  }
  function closeDetail() { dropPlayer(); mt.open = null; mt.sharing = null; setTall(false); drawMeeting(); }
  // Play in the panel from the start (the recording stays encrypted: the sound is decrypted in memory only).
  async function playAll(id) {
    if (player.id === id && player.tracks[0] && !player.tracks[0].paused) { stopPlayer(); return; }
    stopPlayer();
    if (!await loadPlayer(id)) return;
    const from = player.tracks[0].ended ? 0 : player.tracks[0].currentTime;
    for (const a of player.tracks) { a.currentTime = from; a.play().catch(() => {}); }
  }
  const installed = id => (mt.ai?.parts || []).some(p => p.part.id === id && p.installed);
  function aiPick(group) { const parts = mt.ai?.parts || []; const want = mt.ai?.selected?.[group] || mt.ai?.recommend?.[group]; const got = parts.filter(p => p.part.group === group && p.part.kind === 'model' && p.installed && p.ready !== false); return (got.find(p => p.part.id === want) || got[0])?.part.id; }
  // Sends this transcript to the cloud AI set in Settings > Meeting; the button names where it goes.
  function cloudSummary(it) { toast('Sending the transcript to ' + mt.ai.cloud.label); runAi('cloud_ai_summarize', {id: it.meta.id}); }
  function drawDetail() {
    const it = mt.items.find(i => i.meta.id === mt.open);
    if (!it) return closeDetail();
    if (mt.sharing) return drawShare(it);
    box.replaceChildren();
    const page = el('div', 'lb-detail'); box.append(page);
    const head = el('div', 'lb-row lb-head');
    const who = el('div', 'lb-who'), name = el('div', 'lb-row lb-name-row');
    name.append(el('span', 'lb-title', it.meta.title || it.meta.id));
    if (it.encrypted) name.append(el('span', 'lb-enc', 'Encrypted'));
    who.append(name, el('span', 'lb-sub', `${day(it.meta.started)} · ${clock(it.meta.duration_s)}`));
    head.append(iconButton('back', 'Back', closeDetail), mark(it.meta.provider, 'm', 'speaker'), who, el('span', 'lb-grow'));
    const t = mt.detail?.transcript, sum = mt.detail?.summary?.summary, job = mt.ai?.job, cloud = mt.ai?.cloud;
    const onSummary = !!(t && sum && mt.view === 'summary');
    const aiChat = {label: 'Copy for an AI chat', run: () => invoke('ai_copy', {id: it.meta.id, external: true}).then(() => toast('Copied. Nothing was sent.')).catch(showError)};
    if (job && job.id === it.meta.id) { const j = el('span', 'lb-job'); const bar = el('span', 'lb-bar'); const fill = el('i'); fill.style.width = job.progress + '%'; bar.append(fill); j.append(el('span', '', job.stage), bar, button('lb-ghost', 'Cancel', () => invoke('ai_cancel').catch(() => {}))); head.append(j); }
    else if (it.meta.ai_source === 'cloud' && !t && cloud?.audio_ready && (!it.meta.ai_target || it.meta.ai_target === cloud.audio_target)) head.append(button('lb-primary', 'Resume transcription', () => runAi('cloud_ai_resume', {id:it.meta.id})));
    else if (['cloud','hybrid'].includes(it.meta.ai_source) && t && !sum && cloud?.ready) head.append(button('lb-primary','Summarize with ' + cloud.label, () => cloudSummary(it)));
    else if (it.meta.ai_source !== 'cloud' && flags.local_ai && !t) head.append((installed('speech-engine') || installed('whisper-engine')) && aiPick('transcript') ? button('lb-primary', 'Transcribe', () => runAi('ai_transcribe', {id: it.meta.id, model: aiPick('transcript'), language: 'default', mode: 'balanced'})) : button('lb-ghost', 'Get package', () => invoke('open_settings', {section: 'meeting'}).catch(showError)));
    else if (t && flags.local_ai && !sum && installed('llama-engine') && aiPick('summary')) { const b = button('lb-primary', null, () => runAi('ai_summarize', {id: it.meta.id, model: aiPick('summary'), mode: 'balanced'})); b.append(icon('spark'), el('span', '', 'Summarize')); head.append(b); }
    else if (!sum && t && cloud?.ready) { const b = button('lb-primary', null, () => cloudSummary(it)); b.append(icon('spark'), el('span', '', 'Summarize with ' + cloud.label)); head.append(b); }
    const shareBtn = button('lb-ghost', null, () => { mt.sharing = {parts: new Set(['audio', ...(sum ? ['summary'] : [])]), lock: false, pass: '', show: false, saved: null, busy: false}; dropPlayer(); drawDetail(); });
    shareBtn.append(icon('share'), el('span', '', 'Share'));
    head.append(shareBtn, iconButton('play', 'Play', () => playAll(it.meta.id), 'lb-playbtn'), iconButton('more', 'More', e => menu(e.currentTarget, [
      // The menu follows the open tab: copy, save and redo the summary or the transcript, not both.
      ...(onSummary ? [{label: 'Copy summary', run: () => invoke('ai_copy_summary', {id: it.meta.id}).then(() => toast('Copied')).catch(showError)}, aiChat,
        {label: 'Save as Markdown', run: () => exportSummary(it, 'md')}, null,
        ...(installed('llama-engine') && aiPick('summary') ? [{label: 'Summarize again', run: () => runAi('ai_summarize', {id: it.meta.id, model: aiPick('summary'), mode: 'balanced'})}] : []),
        ...(cloud?.ready ? [{label: 'Summarize again with ' + cloud.label, run: () => cloudSummary(it)}] : []), null]
      : t ? [{label: 'Copy transcript', run: () => invoke('ai_copy', {id: it.meta.id, external: false}).then(() => toast('Copied')).catch(showError)}, aiChat,
        {label: 'Save as Markdown', run: () => exportAs(it, 'md')}, null,
        // The cloud is a second choice beside a local summary (the main button when there is no local one).
        ...(!sum && cloud?.ready && installed('llama-engine') && aiPick('summary') ? [{label: 'Summarize with ' + cloud.label, run: () => cloudSummary(it)}] : []),
        ...((installed('speech-engine') || installed('whisper-engine')) ? [{label: 'Transcribe again', run: () => runAi('ai_transcribe', {id: it.meta.id, model: aiPick('transcript'), language: 'default', mode: 'balanced'})}] : []), null] : []),
      {label: 'Delete', danger: true, run: () => invoke('meeting_delete', {id: it.meta.id}).then(() => { toast('Deleted'); mt.open = null; setTall(false); loadMeetings(); }).catch(showError)},
    ])));
    page.append(head, progress());
    if (it.meta.note) page.append(el('div', 'lb-hint', it.meta.note));
    if (t && sum) {
      const seg = el('div', 'fx-segs lb-switch');
      for (const [v, label] of [['summary', 'Summary'], ['transcript', 'Transcript']]) { const b = button('fx-seg' + (mt.view === v ? ' on' : ''), label, () => { mt.view = v; drawDetail(); }); b.setAttribute('aria-pressed', String(mt.view === v)); seg.append(b); }
      page.append(seg);
    }
    const body = el('div', 'fx-scroll lb-body');
    if (mt.detail === undefined) body.append(el('div', 'lb-empty', 'Loading…'));
    else if (!t) { const e = el('div', 'lb-empty'); e.append(icon('wave', 'big'), el('span', '', it.meta.ai_source === 'cloud' ? 'Cloud transcript pending.' : flags.local_ai ? 'Transcribe it to read and search what was said.' : 'Install the Meeting package in Settings for a transcript.')); body.append(e); }
    else if (mt.view === 'summary' && sum) body.append(summaryView(sum, t, mt.detail.summary.cloud));
    else body.append(transcriptView(it, t));
    page.append(body);
    paintPlayer();
  }
  // New cards fade up, kept ones glide to their place, removed ones fade where they were.
  function moveCards(stack, was) {
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const timing = {duration: 180, easing: 'cubic-bezier(.2,.7,.3,1)'}, zoom = Number(getComputedStyle(document.documentElement).getPropertyValue('--scale')) || 1;
    const now = [...stack.children];
    for (const d of now) {
      const old = was.get(d.dataset.name), r = d.getBoundingClientRect();
      if (!old) { if (was.size) d.animate([{opacity: 0, translate: '0 6px', scale: .94}, {opacity: 1, translate: '0 0', scale: 1}], timing); continue; }
      const dx = (old.x - r.left - r.width / 2) / zoom, dy = (old.y - r.top - r.height / 2) / zoom;
      if (Math.abs(dx) > .5 || Math.abs(dy) > .5 || old.o < 1) d.animate([{opacity: old.o, translate: `${dx}px ${dy}px`}, {opacity: 1, translate: '0 0'}], timing);
    }
    const tile = stack.parentElement, base = tile.getBoundingClientRect();
    for (const [name, old] of was) {
      if (old.o <= .02 || now.some(d => d.dataset.name === name)) continue;
      // Out of the layout, so nothing moves to make room for a card that is leaving.
      const g = old.node; g.getAnimations().forEach(a => a.cancel()); g.classList.add('out'); g.setAttribute('aria-hidden', 'true');
      tile.append(g);
      g.style.left = ((old.x - base.left) / zoom - g.offsetWidth / 2) + 'px'; g.style.top = ((old.y - base.top) / zoom - g.offsetHeight / 2) + 'px';
      g.animate([{opacity: old.o, scale: 1}, {opacity: 0, scale: .94}], {...timing, duration: 140, fill: 'forwards'}).onfinish = () => g.remove();
    }
  }
  async function exportSummary(it, f) { try { await invoke('ai_export_summary', {id: it.meta.id, format: f}); toast('Saved to Downloads\\Sora Shared'); } catch (e) { showError(e); } }
  async function exportAs(it, f) { try { await invoke('ai_export', {id: it.meta.id, format: f}); toast('Saved to Downloads\\Sora Shared'); } catch (e) { showError(e); } }
  // Share: a plain copy for a chat or an e-mail, in Downloads\Sora Shared. With a password, one AES-256 ZIP instead.
  const size = n => n >= 1 << 20 ? Math.round(n / (1 << 20)) + ' MB' : Math.max(1, Math.round(n / 1024)) + ' KB';
  function drawShare(it) {
    const s = mt.sharing, t = mt.detail?.transcript, sum = mt.detail?.summary?.summary;
    const kinds = [['audio', 'Audio', 'The sound of the meeting', 'wave', true, it.size ? size(it.size) : ''], ['summary', 'Summary', 'Decisions and to-dos', 'summary', !!sum, ''], ['transcript', 'Transcript', 'Everything that was said', 'lines', !!t, '']];
    const picked = kinds.filter(k => k[4] && s.parts.has(k[0]));
    // With a password Sora always makes one ZIP, a single PDF too (meeting_share.rs).
    const zip = s.lock;
    const base = it.meta.title || it.meta.id;
    const files = s.saved || (zip ? [{name: base + '.zip'}] : picked.map(k => ({name: base + (k[0] === 'audio' ? '.m4a' : ' ' + k[0] + '.pdf')})));
    const reset = () => { s.saved = null; drawShare(it); };
    // Where each card is right now, mid-animation included.
    const was = new Map([...box.querySelectorAll('.lb-doc')].map(d => { const r = d.getBoundingClientRect(); return [d.dataset.name, {x: r.left + r.width / 2, y: r.top + r.height / 2, o: +getComputedStyle(d).opacity, node: d}]; }));
    box.replaceChildren();
    const page = el('div', 'lb-detail lb-share');
    const head = el('div', 'lb-row lb-head'), who = el('div', 'lb-who');
    who.append(el('span', 'lb-title', 'Share'), el('span', 'lb-sub', it.meta.title || it.meta.id));
    head.append(iconButton('back', 'Back', () => { mt.sharing = null; drawDetail(); }), mark(it.meta.provider, 'm', 'speaker'), who);
    const cols = el('div', 'lb-share-cols'), left = el('div', 'lb-card lb-share-pick'), right = el('div', 'lb-card lb-share-out');
    const list = el('div', 'lb-kinds'); list.setAttribute('role', 'group'); list.setAttribute('aria-label', 'What to share');
    for (const [key, label, about, glyph, ok, extra] of kinds) {
      const on = ok && s.parts.has(key);
      const b = button('lb-kind' + (on ? ' on' : ''), null, () => { if (!s.parts.delete(key)) s.parts.add(key); reset(); });
      b.setAttribute('role', 'checkbox'); b.setAttribute('aria-checked', String(on)); b.disabled = !ok || s.busy;
      const txt = el('span', 'lb-kind-text'); txt.append(el('b', '', label), el('span', '', ok ? about + (extra ? ' · ' + extra : '') : 'Not made yet'));
      const tick = el('i', 'lb-tick'); tick.innerHTML = svg('check');
      b.append(icon(glyph), txt, tick); list.append(b);
    }
    const lock = el('div', 'lb-row lb-lockrow');
    const sw = button('lb-switch-btn' + (s.lock ? ' on' : ''), null, () => { s.lock = !s.lock; reset(); if (s.lock) box.querySelector('.lb-pass input')?.focus(); });
    sw.setAttribute('role', 'switch'); sw.setAttribute('aria-checked', String(s.lock)); sw.setAttribute('aria-label', 'Password'); sw.disabled = s.busy;
    lock.append(sw, el('span', 'lb-lock-label', 'Password'), el('span', 'lb-grow'));
    if (s.lock) {
      const pass = el('label', 'lb-pass'), input = el('input');
      input.type = s.show ? 'text' : 'password'; input.value = s.pass; input.placeholder = 'At least 8 characters'; input.autocomplete = 'off'; input.spellcheck = false; input.setAttribute('aria-label', 'Password');
      input.oninput = () => { s.pass = input.value; s.saved = null; const go = box.querySelector('.lb-save'); if (go) go.disabled = !ready(); };
      const eye = iconButton(s.show ? 'eyeoff' : 'eye', s.show ? 'Hide password' : 'Show password', () => { s.show = !s.show; drawShare(it); box.querySelector('.lb-pass input')?.focus(); }, 'lb-peek');
      pass.append(input, eye); lock.append(pass);
    }
    left.append(list, lock);
    const stack = el('div', 'lb-stack');
    const shown = files.slice(0, 3).map(f => f.name);
    for (const name of shown) { const d = el('span', 'lb-doc', (name.split('.').pop() || '').toUpperCase()); d.dataset.name = name; if (s.lock) d.append(icon('lock', 'lb-doc-lock')); stack.append(d); }
    const tile = el('div', 'lb-tile' + (s.saved ? ' done' : ''));
    const total = (s.saved || []).reduce((n, f) => n + (f.size || 0), 0);
    if (s.saved) {
      // The saved copies drag out onto a chat or a folder; Show in folder does the same without dragging.
      let from = null;
      tile.title = 'Drag to your chat';
      tile.ondragstart = e => e.preventDefault();
      tile.onpointerdown = e => { if (e.button !== 0) return; from = {x: e.clientX, y: e.clientY}; tile.setPointerCapture(e.pointerId); };
      tile.onpointerup = tile.onpointercancel = () => { from = null; };
      tile.onpointermove = e => {
        if (!from || !(e.buttons & 1) || Math.hypot(e.clientX - from.x, e.clientY - from.y) < 6) return;
        from = null;
        const names = s.saved.map(f => f.name);
        invoke('meeting_share_drag', {names}).then(end => shareDragged?.(end, names)).catch(e => { shareDragged?.(null, names); showError(e); });
      };
    }
    tile.append(stack, el('b', '', files.length === 1 ? files[0].name : files.length + ' files'), el('span', '', !files.length ? 'Pick at least one' : s.saved ? size(total) + ' · drag it to your chat' : 'Goes to Downloads\\Sora Shared'));
    const ready = () => picked.length > 0 && !s.busy && (!s.lock || s.pass.length >= 8);
    const go = s.saved ? button('lb-ghost lb-wide', 'Show in folder', () => invoke('meeting_share_show', {name: s.saved[0].name}).catch(showError))
      : button('lb-primary lb-wide lb-save', s.busy ? 'Saving…' : 'Save a copy', async () => {
        s.busy = true; drawShare(it);
        try { const r = await invoke('meeting_share', {id: it.meta.id, parts: picked.map(k => k[0]), password: s.lock ? s.pass : null}); s.saved = r.files; }
        catch (e) { showError(e); }
        s.busy = false; if (mt.sharing === s) drawShare(it);
      });
    if (!s.saved) go.disabled = !ready();
    right.append(tile, go);
    cols.append(left, right);
    const note = !picked.length ? '' : s.lock ? 'Your friend needs 7-Zip, WinRAR or ZArchiver. Send the password separately.'
      : picked.length > 1 ? 'These copies are not encrypted. Delete them when you no longer need them.' : 'This copy is not encrypted. Delete it when you no longer need it.';
    page.append(head, cols, el('p', 'lb-share-note', note));
    box.append(page);
    moveCards(stack, was);
  }
  function transcriptView(it, t) {
    const wrap = el('div', 'lb-tx');
    const q = el('input', 'lb-search'); q.type = 'text'; q.placeholder = 'Search what was said'; q.value = mt.query; q.spellcheck = false; q.setAttribute('aria-label', 'Search transcript');
    const list = el('div', 'lb-segs');
    // Search hides the lines that do not match, and a turn with none left.
    const filter = () => {
      const v = mt.query.trim().toLowerCase();
      for (const turn of list.children) { let any = false; for (const r of turn.querySelectorAll('.lb-seg')) { r.hidden = !!v && !r.querySelector('.lb-st').textContent.toLowerCase().includes(v); any ||= !r.hidden; } turn.hidden = !any; }
    };
    q.oninput = () => { mt.query = q.value; filter(); };
    // One block per turn: who speaks (avatar and name, once), then their lines, each with its time on the right.
    let turn = null, prev = null;
    for (const s of t.segments) {
      const who = s.speaker || '';
      if (!turn || who !== prev) {
        turn = el('div', 'lb-turn'); if (who) turn.dataset.who = who;
        const name = speakerName(who, t.names);
        if (name) { const head = el('div', 'lb-turn-head'), b = el('b', 'lb-spk', name); if (who !== 'me') nameable(b, it, t, who); head.append(el('span', 'lb-av', !t.names?.[who] && /^p\d+$/.test(who) ? who.slice(1) : name.slice(0, 1).toUpperCase()), b); turn.append(head); }
        list.append(turn); prev = who;
      }
      const row = el('div', 'lb-seg'); row.dataset.id = s.id; if (who) row.dataset.who = who;
      const text = el('span', 'lb-st', s.text); text.contentEditable = 'plaintext-only'; text.spellcheck = false; text.title = 'Click to edit';
      text.onblur = () => { const v = text.textContent.trim(); if (v !== s.text) { s.text = v; invoke('ai_transcript_save', {id: it.meta.id, segments: t.segments}).then(() => toast('Saved')).catch(showError); } };
      text.onkeydown = e => { if (e.key === 'Enter') { e.preventDefault(); text.blur(); } };
      const ts = button('lb-ts', mmss(s.start), () => playFrom(it.meta.id, t.segments, s)); ts.title = 'Play from here'; ts.setAttribute('aria-label', 'Play from ' + mmss(s.start));
      if (player.at === s.id) row.classList.add('playing');
      row.append(text, ts); turn.append(row);
    }
    wrap.append(q, list); requestAnimationFrame(filter);
    return wrap;
  }
  // A speaker's name above a line: click it to rename that speaker everywhere in this transcript (Person 1 -> Budi).
  // Enter saves, Esc cancels, an empty name brings back "Person 1".
  function nameable(b, it, t, speaker) {
    b.title = 'Click to rename'; b.tabIndex = 0; b.setAttribute('role', 'button');
    const edit = () => { if (b.isContentEditable) return; b.contentEditable = 'plaintext-only'; b.spellcheck = false; b.focus(); getSelection().selectAllChildren(b); };
    b.onclick = edit;
    b.onkeydown = e => {
      if (!b.isContentEditable) { if (e.key === 'Enter') { e.preventDefault(); edit(); } return; }
      if (e.key === 'Enter') { e.preventDefault(); b.blur(); }
      else if (e.key === 'Escape') { e.preventDefault(); b.textContent = speakerName(speaker, t.names); b.blur(); }
    };
    b.onblur = () => {
      b.contentEditable = 'false';
      const v = b.textContent.trim().slice(0, 40);
      if (v === speakerName(speaker, t.names)) return;
      invoke('ai_speaker_name', {id: it.meta.id, speaker, name: v}).then(() => {
        t.names = {...t.names}; if (v) t.names[speaker] = v; else delete t.names[speaker];
        drawDetail(); toast('Renamed');
      }).catch(e => { showError(e); drawDetail(); });
    };
  }
  function summaryView(s, t, cloudLabel) {
    const wrap = el('div', 'lb-sum');
    if (s.overview) { const o = el('div', 'lb-over'); o.append(icon('spark'), el('p', 'lb-text', s.overview)); wrap.append(o); }
    const jump = id => { mt.view = 'transcript'; drawDetail(); requestAnimationFrame(() => { const r = box.querySelector(`.lb-seg[data-id="${id}"]`); r?.scrollIntoView({block: 'center'}); r?.classList.add('hit'); setTimeout(() => r?.classList.remove('hit'), 1500); }); };
    const first = i => t.segments.find(x => x.id === (i.supportingSegmentIds || [])[0]);
    const pill = (glyph, text) => { const p = el('span', 'lb-pill'); p.append(icon(glyph), el('span', '', text)); return p; };
    // One section per kind of point, one point per row: what, then (for a to-do) who and when, and the time to jump to.
    const section = (title, kind, items, fill) => {
      if (!items?.length) return false;
      const sec = el('section', 'lb-sec ' + kind), h = el('div', 'lb-sec-head');
      h.append(icon(kind === 'dec' ? 'check' : kind === 'todo' ? 'todo' : 'ask'), el('span', '', title), el('span', 'lb-count', String(items.length)));
      sec.append(h);
      for (const i of items) {
        const r = el('div', 'lb-point'), body = el('div', 'lb-ib'); fill(body, i);
        r.append(el('i', 'lb-bullet'), body);
        const seg = first(i); if (seg) r.append(button('lb-cite', mmss(seg.start), () => jump(seg.id)));
        sec.append(r);
      }
      wrap.append(sec); return true;
    };
    const any = [
      section('Decisions', 'dec', s.decisions, (b, d) => b.append(el('p', 'lb-it', d.text))),
      section('To do', 'todo', s.actionItems, (b, a) => {
        b.append(el('p', 'lb-it', a.task));
        if (a.owner || a.deadline) { const m = el('div', 'lb-meta'); if (a.owner) m.append(pill('person', a.owner)); if (a.deadline) m.append(pill('calendar', a.deadline)); b.append(m); }
      }),
      section('Open questions', 'ask', s.openQuestions, (b, q) => b.append(el('p', 'lb-it', q.text))),
    ].some(Boolean);
    if (s.topics?.length) {
      const sec = el('section', 'lb-sec topics'), h = el('div', 'lb-sec-head'); h.append(el('span', '', 'Topics'));
      const row = el('div', 'lb-topics');
      for (const tp of s.topics) { const seg = first(tp); const c = button('lb-topic', tp.title, () => seg && jump(seg.id)); if (seg) c.title = 'Read from ' + mmss(seg.start); row.append(c); }
      sec.append(h, row); wrap.append(sec);
    }
    if (!any && !s.overview) wrap.append(el('div', 'lb-empty', 'Nothing clear came out. Read the transcript.'));
    wrap.append(el('div', 'lb-hint', cloudLabel ? `Made by ${cloudLabel} (cloud AI). Check it against the transcript.` : `Made by AI on this ${MACHINE}. Check it against the transcript.`));
    return wrap;
  }
  async function runAi(cmd, args) {
    try { const run = invoke(cmd, args); setTimeout(async () => { try { mt.ai = await invoke('ai_status'); if (mt.open) drawDetail(); } catch {} }, 300); await run; }
    catch (e) { showError(e); }
    await loadMeetings(); if (mt.open) openDetail(mt.open);
  }
  // While recording, the Meeting tab carries the red dot the closed notch shows.
  function markRecording() {
    const tab = document.querySelector('nav [data-tab=meeting]'), on = live();
    tab?.classList.toggle('recording', on); tab?.setAttribute('aria-label', on ? 'Meeting, recording' : 'Meeting');
  }
  invoke('meeting_state').then(s => { if (s) { mt.state = s; markRecording(); } }).catch(() => {});
  listen('meeting-state', e => { queueMicrotask(markRecording); const before = mt.state?.state, was = live(); mt.state = e.payload || {state: 'idle'}; if (current === 'meeting' && !mt.open && (was !== live() || (before === 'waiting') !== (mt.state.state === 'waiting'))) drawMeeting(); });
  listen('meeting-history', () => { if (current === 'meeting') loadMeetings(); });
  listen('ai-job', e => { if (mt.ai) mt.ai.job = e.payload; if (current === 'meeting' && mt.open) drawDetail(); });

  // ================= Teleprompter: its own tab, a tall panel (the editor, the tags and the scripts need the room)
  const prompter = createPrompter({invoke, menu});
  $('prompter').replaceChildren(prompter.root);

  // ================= tabs
  let ticker = 0;
  function entered(name) {
    if (current === 'agents' && name !== 'agents') { ai.leave(); agentsTall = 0; notch.style.removeProperty('--q-h'); }
    if (name !== 'meeting' && mt.open) { dropPlayer(); mt.open = null; tall = false; }
    current = name;
    showRecapButton();
    if (name !== 'agents') showRecapOn(false);
    clearInterval(ticker); closeMenu(); livePoll(false);
    if (name === 'agents') { ai.enter(); loadAgents().then(() => ai.checkRecap()); }
    if (name === 'prompter') prompter.enter();
    if (name === 'meeting') { mt.open = null; mt.sharing = null; remindFor(null); tall = false; loadMeetings(); scanMeetings(); livePoll(true); ticker = setInterval(() => { if (!mt.open && !live()) scanMeetings(); }, 8000); }
  }
  loadAgents();
  return {entered};
}
