// Settings window. Notch and general options talk to src/desktop.rs.
import { startI18n, setLang, getLang, t } from './i18n.js';
const $ = id => document.getElementById(id);
const native = !!window.__TAURI__;
const invoke = (command, args = {}) => native ? window.__TAURI__.core.invoke(command, args) : Promise.reject(new Error('Run Sora.exe to change settings'));
const message = e => String(e?.message || e || 'Something went wrong.');
const SECTIONS = ['general', 'notch', 'agent', 'meeting', 'chats'];

// ---- window chrome and sections ----
$('w-close').onclick = () => invoke('window_close').catch(() => window.close());
$('w-min').onclick = () => invoke('window_minimize').catch(() => {});
$('quit-button').onclick = () => invoke('quit').catch(() => {});
function head(title, sub = '', advanced = false) { $('pane-title').textContent = title; $('pane-sub').textContent = sub; $('pane-badge').hidden = !advanced; }
function show(name) {
  if (!SECTIONS.includes(name)) name = 'general';
  document.querySelectorAll('.tab').forEach(b => { const on = b.dataset.section === name; b.classList.toggle('active', on); b.setAttribute('aria-current', on ? 'page' : 'false'); });
  document.querySelectorAll('.panel').forEach(p => p.classList.toggle('active', p.id === 'panel-' + name));
  const panel = $('panel-' + name);
  head(panel.dataset.title, panel.dataset.sub, panel.hasAttribute('data-advanced'));
  $('content').scrollTop = 0;
}
document.querySelectorAll('.tab').forEach(b => b.onclick = () => { $('filter').value = ''; applyFilter(); show(b.dataset.section); });
show(new URLSearchParams(location.search).get('section') || 'general');
// The Microsoft Store edition has every feature; only updating is the Store's job.
if (native) invoke('labs_state').then(f => {
  if (!f?.store) return;
  $('updates-title')?.remove(); $('updates-group')?.remove();
  show(document.querySelector('.tab.active')?.dataset.section || 'general');
}).catch(() => {});
if (native) window.__TAURI__.event.listen('settings-section', e => { $('filter').value = ''; applyFilter(); show(e.payload); });
document.addEventListener('keydown', e => { if (e.key === 'Escape' && !recording) { if ($('filter').value) { $('filter').value = ''; applyFilter(); } else invoke('window_close').catch(() => {}); } });
document.addEventListener('contextmenu', e => e.preventDefault());
$('content').addEventListener('scroll', () => $('tabs').classList.toggle('scrolled', $('content').scrollTop > 0), { passive: true });

// ---- search across every section ----
function applyFilter() {
  const q = $('filter').value.trim().toLowerCase();
  document.body.classList.toggle('filtering', !!q);
  if (!q) {
    document.querySelectorAll('.row,.group,.group-title,.tab').forEach(el => el.classList.remove('hidden'));
    $('no-match').hidden = true;
    show(document.querySelector('.tab.active')?.dataset.section || 'general');
    return;
  }
  let total = 0;
  document.querySelectorAll('.panel').forEach(panel => {
    const item = document.querySelector(`.tab[data-section="${panel.id.slice(6)}"]`);
    if (!item) { panel.classList.remove('active'); return; }
    let found = 0;
    panel.querySelectorAll('.row').forEach(row => { const hit = (row.dataset.find + ' ' + row.textContent).toLowerCase().includes(q); row.classList.toggle('hidden', !hit); if (hit) found++; });
    panel.querySelectorAll('.group').forEach(g => { g.classList.toggle('hidden', !g.querySelector('.row:not(.hidden)')); });
    panel.querySelectorAll('.group-title').forEach(t => { let next = t.nextElementSibling; t.classList.toggle('hidden', !next || next.classList.contains('hidden')); });
    panel.classList.toggle('active', found > 0);
    item.classList.toggle('hidden', found === 0);
    total += found;
  });
  $('no-match').hidden = total > 0;
  head('Search results');
}
$('filter').addEventListener('input', applyFilter);

// ---- shortcut recorder ----
let recording = null;
const KEYNAMES = { ' ': 'Space', ArrowLeft: 'Left', ArrowRight: 'Right', ArrowUp: 'Up', ArrowDown: 'Down' };
const NAMED = ['Space', 'Enter', 'Tab', 'Backspace', 'Delete', 'Insert', 'Home', 'End', 'PageUp', 'PageDown', 'Left', 'Right', 'Up', 'Down'];
const MAC = /Macintosh|Mac OS X/.test(navigator.userAgent);
// A Mac names its modifiers with symbols, in its own order (Control, Option, Shift, Command), without plus signs.
const SYMBOL = { Ctrl: '⌃', Alt: '⌥', Shift: '⇧', Cmd: '⌘' };
const MAC_ORDER = ['Ctrl', 'Alt', 'Shift', 'Cmd'];
const keysLabel = value => {
  if (!MAC || value === 'None') return value;
  const parts = value.split('+'), key = parts.pop();
  return parts.sort((a, b) => MAC_ORDER.indexOf(a) - MAC_ORDER.indexOf(b)).map(p => SYMBOL[p] || p).join('') + key;
};
const modsLabel = mods => MAC ? mods.map(m => SYMBOL[m]).join('') : mods.join(' + ');
// Settings on a Mac: the same options as on Windows. Only the window buttons (traffic lights on the left) and what macOS
// itself calls things differ (the words for "this PC" are in i18n.js).
if (MAC) {
  document.documentElement.classList.add('mac');
  $('startup-toggle').closest('.row').querySelector('strong').textContent = 'Open at login';
  $('startup-toggle').setAttribute('aria-label', 'Open at login');
  $('shortcut-record').textContent = keysLabel($('shortcut-record').textContent);
  $('meeting-folder').textContent = 'Documents/Sora Recordings';
  // What macOS lets an app do only after you allow it: all of it here, and where a feature needs it (src/mac/permissions.rs).
  const allow = (group, what, name, why) => {
    group.insertAdjacentHTML('beforeend', `<div class="row" data-find="macos permission privacy izin ${name.toLowerCase()}"><span class="row-text"><strong>${name}</strong><small>${why}</small></span><button class="button" type="button" data-allow="${what}" aria-label="Allow ${name}">Allow</button></div>`);
    group.lastElementChild.querySelector('button').onclick = () => invoke('permission_ask', { what }).then(showAllowed).catch(() => {});
  };
  const SCREEN = ['screen', 'Screen & System Audio Recording'], MIC = ['microphone', 'Microphone', 'Records your voice in a call.'], DISK = ['disk', 'Full Disk Access', 'Shows chats from other apps. Not in the list? Press + and choose Sora.'];
  $('general-status').insertAdjacentHTML('afterend', '<h2 class="group-title">macOS permissions</h2><div class="group" id="permissions"></div><p class="status">Switched on, but not Allowed here? Quit Sora and open it again.</p>');
  allow($('permissions'), ...SCREEN, 'Knows the film, video or call you are in, and records calls.');
  allow($('permissions'), ...MIC);
  allow($('permissions'), ...DISK);
  allow($('permissions'), 'accessibility', 'Accessibility', 'Types a dropped file’s path into Terminal.');
  allow($('permissions'), 'network', 'Local Network', 'Finds phones and computers for Send.');
  allow($('history-seg').closest('.group'), ...DISK);
  allow($('meeting-folder-pick').closest('.group'), ...SCREEN, 'Records the sound of the call app.');
  allow($('meeting-folder-pick').closest('.group'), ...MIC);
  // macOS does not tell an app whether it may use the local network: that one only opens its page.
  document.querySelectorAll('[data-allow=network]').forEach(b => { b.textContent = 'Open'; b.setAttribute('aria-label', 'Open Local Network'); });
  const showAllowed = () => invoke('permissions_state').then(now => {
    document.querySelectorAll('[data-allow]').forEach(b => { if (b.dataset.allow in now) { b.disabled = !!now[b.dataset.allow]; b.textContent = b.disabled ? 'Allowed' : 'Allow'; } });
  }).catch(() => {});
  showAllowed();
  // Allowed in System Settings, seen here.
  setInterval(() => { if (!document.hidden && document.querySelector('[data-allow]:not([data-allow=network]):not(:disabled)')) showAllowed(); }, 2000);
}
// kind "notch": Ctrl first, optionally Alt or Shift (a Mac: Command or Control, Option and Shift as wished).
function startRecording(button, kind, capture, done, statusEl, current) {
  if (recording) return;
  capture(true).then(() => {
    recording = { button, kind, capture, done, statusEl, current };
    button.classList.add('recording');
    button.textContent = kind === 'notch' ? (MAC ? 'Press ⌘ or ⌃ first…' : 'Press Ctrl first…') : 'Press a shortcut…';
    statusEl.textContent = MAC ? (kind === 'notch' ? 'Hold ⌘ or ⌃, optionally ⌥ or ⇧, then a key. Esc cancels.' : 'Hold ⌘, ⌃, ⌥ or ⇧, then a key. Esc cancels.')
      : kind === 'notch' ? 'Hold Ctrl, optionally Alt or Shift, then a key. Esc cancels.' : 'Hold Ctrl, Alt, Shift or Win, then a key. Esc cancels.';
  }).catch(() => { statusEl.textContent = 'Could not record a shortcut. Try again.'; });
}
function stopRecording() {
  if (!recording) return;
  const { button, capture, statusEl, current } = recording;
  recording = null; button.classList.remove('recording'); button.textContent = keysLabel(current()); statusEl.textContent = '';
  capture(false).catch(() => {});
}
document.addEventListener('keydown', e => {
  if (!recording) return;
  e.preventDefault(); e.stopImmediatePropagation();
  const { kind, statusEl, button } = recording;
  if (e.key === 'Escape') { stopRecording(); return; }
  const mods = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && (MAC ? 'Cmd' : 'Win')].filter(Boolean);
  if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) { button.textContent = mods.length ? modsLabel(mods) + (MAC ? '…' : ' + …') : 'Press a shortcut…'; return; }
  if (kind === 'notch' && MAC) {
    if (!e.ctrlKey && !e.metaKey) { statusEl.textContent = 'Press and hold ⌘ or ⌃ first.'; return; }
    if (mods.length > 3) { statusEl.textContent = 'Use at most three of ⌘ ⌃ ⌥ ⇧.'; return; }
  } else if (kind === 'notch') {
    if (!e.ctrlKey) { statusEl.textContent = 'Press and hold Ctrl first.'; return; }
    if (e.metaKey || (e.altKey && e.shiftKey)) { statusEl.textContent = 'Use Ctrl + key, with either Alt or Shift.'; return; }
  } else if (!mods.length) { statusEl.textContent = 'Hold Ctrl, Alt, Shift or Win first.'; return; }
  // The key itself, not what it types: Option+K types a symbol on a Mac.
  // (macOS hotkeys are physical keys, as e.code is; Windows keeps the typed letter, its hotkeys follow the layout.)
  const key = !MAC ? KEYNAMES[e.key] || e.key : e.code === 'Space' ? 'Space' : KEYNAMES[e.key] || (/^Key[A-Z]$/.test(e.code) ? e.code.slice(3) : /^Digit\d$/.test(e.code) ? e.code.slice(5) : e.key);
  if (!(/^[a-z0-9]$/i.test(key) || /^F([1-9]|1[0-9]|2[0-4])$/.test(key) || NAMED.includes(key))) { statusEl.textContent = 'Use a letter, number, F-key, or navigation key.'; return; }
  const value = mods.join('+') + '+' + (key.length === 1 ? key.toUpperCase() : key);
  const { done, capture } = recording;
  recording = null; button.classList.remove('recording');
  capture(false).catch(() => {}).then(() => done(value));
}, true);
window.addEventListener('blur', stopRecording);

// ---- segmented controls ----
function setSeg(seg, value) { seg.querySelectorAll('button').forEach(b => { const on = b.dataset.v === String(value); b.classList.toggle('on', on); b.setAttribute('aria-pressed', String(on)); }); }

// ---- General: language, start with Windows, updates ----
setSeg($('lang-seg'), getLang());
$('lang-seg').onclick = e => { const b = e.target.closest('button[data-v]'); if (b) { setLang(b.dataset.v); setSeg($('lang-seg'), getLang()); } };
startI18n();
let startupBusy = false;
async function loadStartup() {
  const toggle = $('startup-toggle');
  try { toggle.checked = !!(await invoke('startup_enabled')); toggle.disabled = false; $('general-status').textContent = ''; }
  catch { $('general-status').textContent = 'Startup preference unavailable. Reopen Settings to retry.'; }
}
$('startup-toggle').onchange = async () => {
  const toggle = $('startup-toggle'), wanted = toggle.checked;
  startupBusy = true; toggle.disabled = true;
  try { toggle.checked = await invoke('set_startup', { enabled: wanted }); $('general-status').textContent = ''; }
  catch { toggle.checked = !wanted; $('general-status').textContent = 'Could not save. Please try again.'; }
  finally { startupBusy = false; toggle.disabled = false; }
};
let updateInfo = null, updateBusy = false;
function showUpdate(note, { label = 'Check for updates', primary = false, disabled = false } = {}) {
  if (note) $('update-note').textContent = note;
  const b = $('update-button'); b.textContent = label; b.classList.toggle('primary', primary); b.disabled = disabled;
}
function fileSize(bytes) { return bytes >= 1048576 ? (bytes / 1048576).toFixed(1) + ' MB' : Math.round(bytes / 1024) + ' KB'; }
async function checkUpdate() {
  if (updateBusy) return;
  updateBusy = true; showUpdate('', { label: 'Checking…', disabled: true });
  try {
    const info = await invoke('check_update');
    if (!info) throw Error('No answer');
    updateInfo = info;
    if (!info.configured) showUpdate('Updates are not set up for this build.');
    else if (info.available) showUpdate('Version ' + info.latest + (info.size ? ' (' + fileSize(info.size) + ')' : '') + ' is ready.', { label: 'Update to v' + info.latest, primary: true });
    else showUpdate('You are up to date.', { label: 'Check again' });
  } catch (e) { updateInfo = null; showUpdate(message(e) || 'Could not check for updates.'); }
  finally { updateBusy = false; }
}
async function applyUpdate() {
  if (updateBusy) return;
  updateBusy = true; showUpdate('Sora will restart when the download finishes.', { label: 'Downloading 0%', disabled: true, primary: true });
  try { await invoke('apply_update'); }
  catch (e) { updateBusy = false; showUpdate(message(e), { label: 'Update to v' + (updateInfo?.latest || ''), primary: true }); }
}
$('update-button').onclick = () => updateInfo?.available ? applyUpdate() : checkUpdate();
// Uninstall: only for a copy no installer manages (the portable Sora.exe, Sora.app); the rest go through Settings > Apps.
if (native) invoke('uninstall_kind').then(k => { $('uninstall-row').hidden = k !== 'self'; }).catch(() => {});
const closeUninstall = () => { $('uninstall-dialog').hidden = true; $('uninstall-button').focus(); };
$('uninstall-button').onclick = () => { $('un-status').textContent = ''; $('uninstall-dialog').hidden = false; $('un-cancel').focus(); };
$('un-cancel').onclick = closeUninstall;
$('uninstall-dialog').addEventListener('keydown', e => { if (e.key === 'Escape') { e.stopPropagation(); closeUninstall(); } });
$('uninstall-dialog').addEventListener('mousedown', e => { if (e.target === $('uninstall-dialog')) closeUninstall(); });
$('un-ok').onclick = async () => {
  $('un-ok').disabled = true; $('un-cancel').disabled = true;
  try { await invoke('uninstall_sora'); } catch (e) { $('un-status').textContent = message(e); $('un-ok').disabled = false; $('un-cancel').disabled = false; }
};
if (native) {
  window.__TAURI__.event.listen('update-progress', e => { if (updateBusy) $('update-button').textContent = 'Downloading ' + e.payload + '%'; });
  invoke('app_version').then(v => { if (v) $('brand-version').textContent = 'v' + v; }).catch(() => {});
}

// ---- Notch preferences ----
let desktop = null, desktopBusy = false;
// The Size sliders, in the order preview_notch_size counts them.
const SIZES = [['size', 'notch_size'], ['panel-size', 'panel_size'], ['notice-size', 'notification_size']];
// Settings → Mascot: the saved name of each switch, and how it starts.
const mascotNow = () => ({ head: 'circle', sleep: 3, ...desktop?.mascot });
const desktopControls = ['shortcut-record', 'maximize-toggle', 'edge-toggle', 'hide-chat-toggle', ...SIZES.map(([id]) => id + '-input')];
function showMeetingTiming() {
  const live = !!desktop?.meeting_realtime;
  const local = !!desktop?.feature_local_ai && aiSeen?.parts.some(x => x.part.group === 'transcript' && x.part.kind === 'model' && x.installed && x.ready !== false);
  const approved = !!desktop?.meeting_cloud_audio && (desktop.meeting_cloud_target ? desktop.meeting_cloud_target === cloud?.audio_target : cloud?.provider === 'openai' && (!cloud.audio_target || cloud.audio_target === 'openai|https://api.openai.com/v1|openai|https://api.openai.com/v1'));
  const online = !!(cloud?.audio_ready && approved);
  const speech = desktop?.meeting_speech_service || 'auto';
  setSeg($('speech-service'), speech);
  $('separate-speech').hidden = speech !== 'separate';
  $('speech-model-field').hidden = !(speech === 'other' || (speech === 'auto' && cloud?.provider === 'other'));
  if (document.activeElement !== $('speech-model')) $('speech-model').value = desktop?.meeting_speech_model || '';
  const routeNote = cloud?.audio_local ? 'Local transcript · ' + cloud.label + ' summary' : (cloud?.audio_label || cloud?.label || '') + ' transcript · ' + (cloud?.label || '') + ' summary';
  const source = online && (!local || desktop?.meeting_source === 'cloud') ? 'cloud' : local ? 'local' : '';
  $('meeting-timing-row').hidden = !desktop?.feature_meeting;
  $('meeting-source-row').hidden = !desktop?.feature_meeting;
  setSeg($('meeting-source'), source);
  $('meeting-source').querySelectorAll('button').forEach(b => { b.disabled = !(local && online); });
  $('meeting-source-note').textContent = source === 'cloud' ? routeNote : source === 'local' ? 'Runs on this device.' : 'Set up a transcript model or Cloud AI.';
  $('cloud-audio').checked = approved && !!cloud?.audio_ready;
  $('cloud-audio').disabled = !cloud?.audio_ready;
  $('cloud-audio-note').textContent = !cloud?.audio_ready ? 'Verify the summary service and set up speech to text.' : cloud.audio_local ? 'Only the transcript goes to ' + cloud.label + '.' : !cloud.audio_label || cloud.audio_label === cloud.label ? cloud.label + ' receives audio and transcripts.' : 'Audio to ' + cloud.audio_label + ' · transcript to ' + cloud.label;
  showCloudSetup();
  setSeg($('meeting-timing'), live ? 'live' : 'after');
  const note = $('meeting-timing-note');
  note.textContent = live ? (source === 'cloud' && !cloud?.audio_local ? 'Uploads audio during the meeting.' : 'Higher CPU and RAM use.') : 'Starts after recording.';
  note.classList.toggle('timing-warning', live);
}
function showMascot() {
  const m = mascotNow();
  setSeg($('mascot-head'), m.head); setSeg($('mascot-sleep'), String(m.sleep));
}
function showDesktop(snapshot) {
  desktop = snapshot.preferences;
  $('shortcut-record').textContent = keysLabel(desktop.shortcut);
  $('maximize-toggle').checked = desktop.hide_maximized;
  $('edge-toggle').checked = desktop.edge_handle !== false;
  $('hide-chat-toggle').checked = !!desktop.hide_chat_text;
  setSeg($('game-mode-seg'), desktop.game_mode);
  setSeg($('position-seg'), desktop.notch_position || 'center');
  for (const [id, key] of SIZES) if (!heldSliders.has(id + '-input')) { $(id + '-input').value = desktop[key] ?? desktop.notch_size ?? 100; $(id + '-out').textContent = $(id + '-input').value + '%'; }
  setSeg($('display-seg'), desktop.notch_display || 'primary');
  setSeg($('meeting-lang-seg'), desktop.meeting_language || 'auto');
  showMascot();
  showMeetingTiming();
  showLabs(desktop);
  $('desktop-status').textContent = !snapshot.shortcut_active && desktop.shortcut !== 'None' ? 'Shortcut unavailable. Record another combination.' : '';
}
const desktopSegs = ['mascot-head', 'mascot-sleep', 'meeting-timing','meeting-source','game-mode-seg', 'position-seg', 'display-seg', ...SIZES.map(([id]) => id + '-range'), 'meeting-lang-seg'];
// A Size slider held down is never locked: disabling it would end the drag under the pointer.
const heldSliders = new Set();
function lockDesktop(on) { desktopControls.forEach(id => { if (!heldSliders.has(id)) $(id).disabled = on; }); desktopSegs.forEach(id => $(id).classList.toggle('disabled', on)); }
// One button per connected display; with a single display the row is not needed.
async function loadDisplays() {
  let displays = [];
  try { displays = await invoke('notch_displays'); } catch {}
  $('display-row').hidden = displays.length < 2;
  $('display-seg').replaceChildren(...displays.map((d, i) => {
    const b = document.createElement('button'); b.type = 'button'; b.dataset.v = d.id; b.title = d.label;
    b.textContent = d.primary ? 'Primary' : 'Display ' + (i + 1); return b;
  }));
}
async function loadDesktop() {
  lockDesktop(true);
  try { await loadDisplays(); showDesktop(await invoke('desktop_preferences')); lockDesktop(false); }
  catch { $('desktop-status').textContent = 'Could not load preferences. Reopen Settings to retry.'; }
}
async function saveDesktop(change = {}) {
  if (desktopBusy || !desktop) return;
  const previous = { ...desktop };
  // Every saved field goes back (Labs switches included), then the ones this page edits.
  const wanted = { ...desktop, shortcut: desktop.shortcut, hide_maximized: $('maximize-toggle').checked, game_mode: desktop.game_mode, edge_handle: $('edge-toggle').checked, hide_chat_text: $('hide-chat-toggle').checked, notch_position: desktop.notch_position || 'center', notch_display: desktop.notch_display || 'primary', notch_size: desktop.notch_size ?? 100, ...change };
  desktopBusy = true; lockDesktop(true);
  try { showDesktop(await invoke('set_desktop_preferences', { preferences: wanted })); }
  catch (e) { showDesktop({ preferences: previous, shortcut_active: previous.shortcut !== 'None' }); $('desktop-status').textContent = message(e); }
  finally { desktopBusy = false; lockDesktop(false); }
}
['maximize-toggle', 'edge-toggle', 'hide-chat-toggle'].forEach(id => $(id).addEventListener('change', () => saveDesktop()));
['head', 'sleep'].forEach(k => $('mascot-' + k).onclick = e => { const b = e.target.closest('button[data-v]'); if (b && desktop) saveDesktop({ mascot: { ...mascotNow(), [k]: k === 'sleep' ? Number(b.dataset.v) : b.dataset.v } }); });
$('meeting-lang-seg').onclick = e => { const b = e.target.closest('button[data-v]'); if (b && desktop) saveDesktop({ meeting_language: b.dataset.v }); };
$('game-mode-seg').onclick = e => { const b = e.target.closest('button[data-v]'); if (b && desktop) saveDesktop({ game_mode: b.dataset.v }); };
[['position-seg', 'notch_position'], ['display-seg', 'notch_display']].forEach(([id, key]) =>
  $(id).onclick = e => { const b = e.target.closest('button[data-v]'); if (b && desktop) saveDesktop({ [key]: b.dataset.v }); });
$('shortcut-record').onclick = () => startRecording($('shortcut-record'), 'notch', on => invoke('set_shortcut_capture', { capturing: on }), value => saveDesktop({ shortcut: value }), $('desktop-status'), () => desktop?.shortcut || '');

// While a slider is held, the notch, the panel's outline or a sample notification shows its size live, for as long as it is
// held. Let go, the size is saved and the preview ends.
SIZES.forEach(([id, key], part) => {
  const input = $(id + '-input');
  let live = false;
  const preview = size => { live = size !== null; if (native) invoke('preview_notch_size', { part, size }).catch(() => {}); };
  input.addEventListener('input', () => { $(id + '-out').textContent = input.value + '%'; preview(Number(input.value)); });
  input.addEventListener('pointerdown', () => heldSliders.add(input.id));
  input.addEventListener('change', async () => {
    // Another save (Settings makes some by itself) may still run: this size waits for it instead of being dropped.
    while (desktopBusy) await new Promise(r => setTimeout(r, 50));
    await saveDesktop({ [key]: Number(input.value) });
    // Held again meanwhile: that preview stays.
    if (!heldSliders.has(input.id)) preview(null);
  });
  // Let go where it started: no change event comes.
  addEventListener('pointerup', () => { heldSliders.delete(input.id); if (live && Number(input.value) === desktop?.[key]) preview(null); });
  addEventListener('pointercancel', () => { heldSliders.delete(input.id); if (live) preview(null); });
});


if (native) { loadStartup(); loadDesktop(); }

// ---- Labs (docs/sora): each module is off until switched on here; saved with the other preferences.
const LABS = { 'lab-agents': 'feature_agents', 'lab-meeting': 'feature_meeting', 'agy-approvals': 'agy_approvals', 'agent-usage': 'agent_usage', 'agent-sounds': 'agent_sounds', 'lab-whatsapp': 'feature_whatsapp' };
function showLabs(p) {
  for (const [id, key] of Object.entries(LABS)) $(id).checked = key === 'agent_sounds' ? p[key] !== false : !!p[key];
  $('labs-agents').hidden = !p.feature_agents; $('labs-meeting').hidden = !p.feature_meeting;
  if (p.feature_agents) { loadHooks(); loadRecapSwitch(); }
  if (p.feature_meeting) { loadMeeting(); loadAi(); loadCloud(); }
  $('labs-whatsapp').hidden = !p.feature_whatsapp;
  if (p.feature_whatsapp) loadWa();
}
// "More options" style folds: a plain text button that opens the block below it (search opens them all).
document.querySelectorAll('.fold-btn').forEach(b => b.onclick = () => { const f = $(b.dataset.fold), open = !f.classList.contains('open'); f.classList.toggle('open', open); b.setAttribute('aria-expanded', String(open)); });
for (const [id, key] of Object.entries(LABS)) $(id).addEventListener('change', () => { if (id === 'lab-meeting' && $(id).checked) autoTranscript = true; saveDesktop({ [key]: $(id).checked }); });

// Connect/Disconnect first shows the exact change and the backup path; nothing is written until Install/Remove.
function showHooks(st) {
  for (const b of document.querySelectorAll('#agent-rows button[data-agent]')) {
    // Stale: hooks of ours are there but cannot reach this Sora, so a click installs them again.
    const id = b.dataset.agent, on = !!st[id.replace('-', '_')], stale = !!st.stale?.includes(id);
    b.textContent = on ? 'Disconnect' : stale ? 'Reconnect' : 'Connect'; b.dataset.on = String(on);
    document.querySelector('.agent-dot[data-agent="' + id + '"]').classList.toggle('on', on);
  }
  $('agent-status').textContent = st.stale?.length ? 'Reconnect: some hooks no longer reach this Sora.' : '';
}
async function loadHooks() {
  try { showHooks(await invoke('agent_hooks')); } catch {}
  try { const s = await invoke('agent_pipe_status'); if (s.error) $('agent-status').textContent = s.error; } catch {}
}
if ($('agent-sounds-folder')) $('agent-sounds-folder').onclick = () => invoke('agent_sounds_folder').catch(e => { $('agent-status').textContent = message(e); });
if ($('agent-recap')) $('agent-recap').addEventListener('change', () => invoke('agent_recap_set', { on: $('agent-recap').checked }).catch(() => {}));
async function loadRecapSwitch() { try { const r = await invoke('agent_recap', { current: false }); $('agent-recap').checked = r?.on !== false; } catch {} }
let pendingAgent = null;
const closeDialog = () => { $('agent-dialog').hidden = true; if (pendingAgent) pendingAgent.btn.focus(); pendingAgent = null; };
function diffLines(el, removed, added) {
  el.replaceChildren();
  const add = (cls, sign, t) => { const s = document.createElement('div'); s.className = cls; s.textContent = sign + ' ' + t; el.append(s); };
  removed.forEach(t => add('del', '-', t)); added.forEach(t => add('add', '+', t));
  if (!removed.length && !added.length) add('none', '', 'No change.');
}
document.querySelectorAll('#agent-rows button[data-agent]').forEach(b => b.onclick = async () => {
  const on = b.dataset.on !== 'true', name = b.closest('.row').querySelector('strong').textContent;
  b.disabled = true;
  try {
    const p = await invoke('agent_hooks_preview', { agent: b.dataset.agent, on });
    pendingAgent = { agent: b.dataset.agent, on, btn: b };
    $('ad-title').textContent = (on ? 'Install hooks for ' : 'Remove hooks from ') + name;
    $('ad-path').textContent = p.path;
    $('ad-backup').textContent = p.backup || 'None (the file is new)';
    $('ad-ok').textContent = on ? 'Install' : 'Remove';
    diffLines($('ad-diff'), p.removed, p.added);
    $('agent-status').textContent = '';
    $('agent-dialog').hidden = false; $('ad-ok').focus();
  } catch (e) { $('agent-status').textContent = message(e); }
  finally { b.disabled = false; }
});
$('ad-cancel').onclick = closeDialog;
$('agent-dialog').addEventListener('keydown', e => { if (e.key === 'Escape') { e.stopPropagation(); closeDialog(); } });
$('agent-dialog').addEventListener('mousedown', e => { if (e.target === $('agent-dialog')) closeDialog(); });
$('ad-ok').onclick = async () => {
  const p = pendingAgent; if (!p) return;
  $('ad-ok').disabled = true;
  try { showHooks(await invoke('agent_hooks_set', { agent: p.agent, on: p.on })); }
  catch (e) { $('agent-status').textContent = message(e); }
  finally { $('ad-ok').disabled = false; closeDialog(); }
};
// Through Sora's own clipboard code: navigator.clipboard would raise a WebView2 permission prompt.
$('agent-copy').onclick = async () => {
  try { const exe = await invoke('sora_exe'); await invoke('board_put_text', { text: '"' + exe + '" --hook --agent my-agent' }); $('agent-status').textContent = "Copied. Replace my-agent with the tool's name."; }
  catch (e) { $('agent-status').textContent = message(e); }
};

// Meeting recorder: where recordings go, and what this Windows can isolate.
async function loadMeeting() {
  try { const l = await invoke('meeting_list'); $('meeting-folder').textContent = l.folder; } catch {}
}
$('meeting-folder-pick').onclick = async () => { try { const f = await invoke('meeting_pick_folder'); if (f) $('meeting-folder').textContent = f; } catch (e) { $('desktop-status').textContent = message(e); } };

// Meeting packages. The transcript comes with the recorder: switching the recorder on installs the transcript size
// recommended for this PC (that click is the opt-in), and another size can be picked here. The summary is optional,
// on its own cards. A package installs or removes as a whole, one at a time; each shows its size before the click.
// Engines (and the voice detection) stay while another package of the same kind still has its model. Every transcript
// package also brings the voice separation (the call's side as Person 1, 2…); the GPU library ships with Sora.
const gbOf = b => (b / 1073741824 >= 1 ? (b / 1073741824).toFixed(1) + ' GB' : Math.round(b / 1048576) + ' MB');
const BUNDLES = [
  { group: 'transcript', key: 'Lite', model: 'asr-0.6b', summary: 'qwen35-2b' },
  { group: 'transcript', key: 'Pro', model: 'asr-1.7b', summary: 'qwen35-4b' },
];
const PACKAGES = [
  { group: 'transcript', key: 'Lite', model: 'whisper-base-q5' },
  { group: 'transcript', key: 'Balanced', model: 'whisper-small' },
  { group: 'transcript', key: 'Powerful', model: 'whisper-turbo' },
  { group: 'summary', key: 'Short', model: 'qwen35-0.8b' },
  { group: 'summary', key: 'Standard', model: 'qwen35-2b' },
  { group: 'summary', key: 'Deep', model: 'qwen35-4b' },
];
const SINGLE = BUNDLES.flatMap(p => [
  { group: 'transcript', key: 'Qwen3-ASR ' + (p.key === 'Lite' ? '0.6B' : '1.7B'), model: p.model, single: true },
  { group: 'summary', key: 'Qwen3.5 ' + (p.key === 'Lite' ? '2B' : '4B'), model: p.summary, single: true },
]);
const componentIds = (group, model) => group === 'summary' ? ['llama-engine','llama-vulkan',model] : ['speech-engine','speech-vad','speaker-engine','speaker-seg','speaker-voice',model];
const activateModel = p => ({meeting_package:p.key,meeting_asr:p.model,meeting_summary:p.summary});
const SHARED = { transcript: ['whisper-engine', 'whisper-vad', 'speaker-engine', 'speaker-seg', 'speaker-voice'], summary: ['llama-engine'] };
let pkgRunning = null, pkgCancel = false, aiSeen = null, autoTranscript = false;
const pkgIds = p => p.summary ? [...componentIds('transcript',p.model), ...componentIds('summary',p.summary)] : p.single ? componentIds(p.group,p.model) : [...SHARED[p.group], p.model];
async function loadAi() {
  let s; try { s = await invoke('ai_status'); } catch (e) { $('ai-status').textContent = message(e); return; }
  aiSeen = s;
  const r = s.recommend, byId = Object.fromEntries(s.parts.map(x => [x.part.id, x]));
  const anyBusy = s.parts.some(x => x.progress?.state === 'downloading') || !!pkgRunning;
  const packages = byId['speech-engine'] ? BUNDLES : PACKAGES;
  const card = p => {
    const items = pkgIds(p).map(id => byId[id]).filter(Boolean), missing = items.filter(x => !x.installed), m = byId[p.model];
    // Engines are shared by every package of a kind, so only the package being installed (or whose model is downloading) is busy.
    const busy = pkgRunning ? pkgRunning === p : m?.progress?.state === 'downloading';
    const total = items.reduce((n, x) => n + (x.progress?.total || x.part.size), 0);
    const got = items.reduce((n, x) => n + (x.installed ? (x.progress?.total || x.part.size) : x.progress?.state === 'downloading' ? x.progress.got : 0), 0);
    const el = document.createElement('div'); el.className = 'row pkg-card'; el.dataset.find = 'meeting ' + p.group + ' ' + p.key.toLowerCase() + ' ' + (m?.part.name || '').toLowerCase();
    // Every card has the same parts in the same places, so nothing shifts while one downloads.
    const active = p.summary && desktop?.meeting_package === p.key;
    const head = document.createElement('div'); head.className = 'pkg-head';
    const name = document.createElement('strong'); name.textContent = p.key; head.append(name);
    if (p.model === r[p.group]) { const rec = document.createElement('span'); rec.className = 'pkg-rec'; rec.textContent = 'Recommended'; head.append(rec); }
    const what = document.createElement('small'); what.className = 'pkg-model'; what.textContent = p.summary ? [m.part.name, byId[p.summary].part.name].join(' + ') : m?.part.name || p.model;
    const note = document.createElement('small'); note.className = 'pkg-note'; note.textContent = p.summary ? (active ? 'In use' : 'Transcript and summary') : m?.part.detail || '';
    const size = document.createElement('span'); size.className = 'pkg-size'; size.textContent = gbOf(total);
    const btn = document.createElement('button'); btn.type = 'button'; btn.className = 'button';
    btn.textContent = busy ? 'Cancel' : missing.length ? 'Install' : 'Remove';
    // Progress fills the button itself, so the card keeps its height while downloading.
    if (busy) { const pct = Math.round(100 * got / Math.max(1, total)); btn.classList.add('progress'); btn.style.setProperty('--p', pct + '%'); const n = document.createElement('b'); n.textContent = pct + '%'; btn.append(n); }
    btn.disabled = anyBusy && !busy;
    btn.onclick = () => runPackage(p);
    const foot = document.createElement('div'); foot.className = 'pkg-foot'; foot.append(size);
    const grouped = p.summary;
    const actions = grouped ? document.createElement('div') : foot;
    if (grouped) { actions.className = 'pkg-actions'; foot.append(actions); }
    if (grouped && !missing.length && !active) {
      const use = document.createElement('button'); use.type = 'button'; use.className = 'button'; use.textContent = 'Use';
      use.disabled = anyBusy; use.onclick = async () => { await saveDesktop(activateModel(p)); await loadAi(); };
      actions.append(use);
    }
    actions.append(btn);
    el.append(head, what, note, foot);
    el.classList.toggle('on', missing.length === 0);
    return el;
  };
  $('meeting-bundles').hidden = !byId['speech-engine'];
  showMeetingTiming();
  $('meeting-legacy').hidden = !!byId['speech-engine'];
  $('pkgs-bundles').replaceChildren(...packages.filter(p => p.summary).map(card));
  $('pkgs').replaceChildren(...packages.filter(p => !p.summary && p.group === 'transcript').map(card));
  $('pkgs-sum').replaceChildren(...packages.filter(p => !p.summary && p.group === 'summary').map(card));
  // Local AI is on exactly while something of it is installed.
  const any = s.parts.some(x => x.installed);
  if (desktop && !desktopBusy && any !== !!desktop.feature_local_ai) saveDesktop({ feature_local_ai: any });
  // The recorder was just switched on: its transcript comes with it.
  if (autoTranscript) {
    autoTranscript = false;
    const has = packages.some(p => p.group === 'transcript' && byId[p.model]?.installed);
    const want = PACKAGES.find(p => p.group === 'transcript' && p.model === r.transcript) || PACKAGES[0];
    if (!has && !anyBusy && !byId['speech-engine']) runPackage(want);
  }
}
$('meeting-source').onclick = e => {
  const b = e.target.closest('button[data-v]');
  if (b && !b.disabled && !desktopBusy) saveDesktop({meeting_source:b.dataset.v});
};
$('cloud-audio').onchange = () => saveDesktop({meeting_cloud_audio:$('cloud-audio').checked,meeting_cloud_target:cloud?.audio_target || ''});
$('speech-service').onclick = e => {
  const b=e.target.closest('button[data-v]');
  if (b && !desktopBusy) saveDesktop({meeting_speech_service:b.dataset.v,meeting_cloud_audio:false,meeting_cloud_target:''});
};
$('speech-model').onchange = () => saveDesktop({meeting_speech_model:$('speech-model').value.trim(),meeting_cloud_audio:false,meeting_cloud_target:''});
$('meeting-timing').onclick = async e => {
  const button = e.target.closest('button[data-v]');
  if (button && !desktopBusy) await saveDesktop({meeting_realtime:button.dataset.v === 'live'});
};
async function runPackage(p) {
  if (!aiSeen) return;
  const items = pkgIds(p).map(id => aiSeen.parts.find(x => x.part.id === id)).filter(Boolean);
  $('ai-status').textContent = '';
  if (pkgRunning || items.some(x => x.progress?.state === 'downloading')) { pkgCancel = true; for (const x of items) if (x.progress?.state === 'downloading') invoke('ai_cancel_download', { id: x.part.id }).catch(() => {}); return; }
  const missing = items.filter(x => !x.installed);
  try {
    if (!missing.length) {
      const stay = id => (p.summary ? BUNDLES : PACKAGES).some(o => o !== p && pkgIds(o).includes(id) &&
        (o.summary ? (o.model !== p.model && aiSeen.parts.some(x => x.part.id === o.model && x.installed)) :
          (o.model !== id && aiSeen.parts.some(x => x.part.id === o.model && x.installed))));
      const removed = [p.model, p.summary];
      const needed = id => p.summary
        ? SINGLE.some(o => !removed.includes(o.model) && aiSeen.parts.some(x => x.part.id === o.model && x.installed) && pkgIds(o).includes(id))
        : stay(id);
      for (const x of items) if (!needed(x.part.id)) await invoke('ai_remove', { id: x.part.id });
      if (p.summary) {
        const prefs = {};
        const bundle = BUNDLES.find(b => b.key === desktop?.meeting_package);
        if (bundle && [bundle.model,bundle.summary].some(id => removed.includes(id))) prefs.meeting_package = '';
        if (removed.includes(desktop?.meeting_asr)) prefs.meeting_asr = '';
        if (removed.includes(desktop?.meeting_summary)) prefs.meeting_summary = '';
        if (Object.keys(prefs).length) await saveDesktop(prefs);
      }
    } else {
      pkgRunning = p; pkgCancel = false; loadAi();
      for (const x of missing) { if (pkgCancel) break; const run = invoke('ai_download', { id: x.part.id }); setTimeout(loadAi, 300); await run; }
      if (p.summary && !pkgCancel) await saveDesktop({...activateModel(p), feature_local_ai:true});
    }
  } catch (e) { if (!pkgCancel && !/cancel/i.test(message(e))) $('ai-status').textContent = message(e); }
  finally { pkgRunning = null; pkgCancel = false; loadAi(); }
}
// ---- Cloud AI summaries (src/cloud_ai.rs): off by default. The key goes to Windows' Credential Manager and never
// comes back to this page; only "a key is saved" does.
let cloud = null, editingConnection = false, savingConnection = false;
// The Model menu: the service's own list (Claude's, OpenAI's, or the models Ollama / LM Studio have), fetched once per
// service, address and key. Other… (or a service without a list) switches to typing the name.
let cloudModels = null, cloudModelsFor = '', cloudTyping = false;
// Asking for the model list is also how a saved key is checked: a key the service turns down turns the field red.
let cloudKeyBad = false;
function showCloudSetup() {
  if (!cloud) return;
  const configured = cloud.provider === 'other' ? !!cloud.url : cloud.has_key;
  const canPick = configured && !cloudKeyBad;
  const compact = canPick && (cloud.has_key || cloud.ready) && !editingConnection;
  $('cloud-credentials').hidden = compact;
  $('cloud-account').hidden = !compact;
  $('cloud-account-label').textContent = cloud.has_key ? 'API key saved' : 'Using server address';
  $('cloud-save-key').textContent = cloud.has_key ? 'Save' : 'Connect';
  const modelSet = compact && cloud.audio_ready && !!cloud.model;
  $('cloud-current-model').textContent = modelSet ? cloud.model : '';
  $('cloud-current-model').hidden = !modelSet;
  $('cloud-model-field').hidden = !canPick || modelSet;
  $('cloud-save-model').hidden = !canPick || $('cloud-model').hidden;
  $('cloud-audio-row').hidden = !cloud.on || !canPick || !cloud.audio_ready;
  $('speech-routing').hidden = !canPick || !cloud.ready;
  const service = desktop?.meeting_speech_service || 'auto';
  const labels = {auto:'Automatic', openai:'OpenAI', gemini:'Gemini', local:'Local', other:'Other', separate:'Separate API'};
  $('speech-choice').textContent = !cloud.audio_ready && service === 'auto' ? 'Choose a source' : labels[service];
}
$('cloud-edit').onclick = () => {
  editingConnection = true;
  showCloudSetup();
  $('cloud-key').focus();
};
function markKey() {
  const bad = cloudKeyBad && cloud.has_key, k = $('cloud-key');
  k.classList.toggle('bad', bad); k.setAttribute('aria-invalid', String(bad));
  k.placeholder = bad ? 'Key not accepted' : cloud.has_key ? 'Saved. Type to replace' : { claude: 'sk-ant-…', openai: 'sk-…', gemini: 'Gemini API key' }[cloud.provider] || 'Not needed for Ollama or LM Studio';
}
$('cloud-key').addEventListener('input', () => $('cloud-key').classList.remove('bad'));
async function loadModels(force) {
  const k = [cloud.provider, cloud.url, cloud.has_key].join('|');
  if (!force && cloudModelsFor === k) return drawModels();
  cloudModelsFor = k; cloudModels = null; cloudKeyBad = false; drawModels();
  $('cloud-model-refresh').classList.add('spin');
  try {
    const models = await invoke('cloud_ai_models');
    if (cloudModelsFor !== k) return;
    cloudModels = models;
  } catch (e) {
    if (cloudModelsFor !== k) return;
    cloudModels = [];
    cloudKeyBad = /did not accept the API key/.test(message(e));
  }
  if (cloud) {
    const current = await invoke('cloud_ai_get');
    if (cloudModelsFor !== k) return;
    Object.assign(cloud,{audio_ready:current.audio_ready,audio_label:current.audio_label,audio_target:current.audio_target,audio_local:current.audio_local});
    if (!current.model && cloudModels.length && ['openai','gemini'].includes(current.provider)) {
      const standard = current.provider === 'gemini' ? cloudModels.find(m=>/^gemini-[\d.]+-flash$/.test(m)) : ['gpt-5.4-mini','gpt-4.1-mini','gpt-4o-mini'].find(m => cloudModels.includes(m))
        || cloudModels.find(m => /^gpt-[0-9.]+-mini$/.test(m));
      if (standard) await cloudSet({model:standard});
    }
    showMeetingTiming();
  } // no list: the field switches to typing the name
  markKey();
  $('cloud-model-refresh').classList.remove('spin');
  drawModels();
}
function drawModels() {
  const list = cloudModels || [], typing = cloudTyping || (cloudModels !== null && !list.length);
  $('cloud-model').hidden = !typing; $('cloud-model-btn').hidden = typing;
  showCloudSetup();
  $('cloud-model-name').textContent = cloud.model || (cloudModels === null && cloudModelsFor ? 'Loading…' : 'Pick a model');
  const menu = $('cloud-menu'), item = (text, cls, run) => { const b = document.createElement('button'); b.type = 'button'; b.className = cls; b.textContent = text; b.onclick = run; return b; };
  menu.replaceChildren(...list.map(m => { const b = item(m, '', () => { showModelMenu(false); cloudSet({ model: m }); }); b.setAttribute('role', 'option'); b.setAttribute('aria-selected', String(m === cloud.model)); return b; }));
  if (cloudModels === null && cloudModelsFor) { const s = document.createElement('small'); s.textContent = 'Loading the list…'; menu.append(s); }
  menu.append(item('Other…', 'cloud-other', () => { showModelMenu(false); cloudTyping = true; drawModels(); $('cloud-model').focus(); }));
}
function showModelMenu(on) { $('cloud-menu').hidden = !on; $('cloud-model-btn').setAttribute('aria-expanded', String(on)); if (on) $('cloud-menu').querySelector('[aria-selected=true], button')?.focus(); }
$('cloud-model-btn').onclick = () => showModelMenu($('cloud-menu').hidden);
$('cloud-model-refresh').onclick = () => { cloudTyping = false; loadModels(true); };
$('cloud-menu').addEventListener('keydown', e => {
  const items = [...$('cloud-menu').querySelectorAll('button')], i = items.indexOf(document.activeElement);
  if (e.key === 'Escape') { e.preventDefault(); showModelMenu(false); $('cloud-model-btn').focus(); }
  else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); items[(i + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length]?.focus(); }
});
document.addEventListener('click', e => { if (!e.target.closest('.cloud-pick')) showModelMenu(false); });
async function saveSpeech(remove) {
  const status=$('speech-status'), verify=$('speech-verify'), discard=$('speech-remove');
  verify.disabled=discard.disabled=true;
  status.textContent=remove ? '' : 'Checking speech API…';
  try {
    const url=$('speech-url').value.trim();
    if (!remove && !url) throw Error('Enter the speech API base URL.');
    const s=await invoke('cloud_speech_setup',{url:remove?'':url,model:$('speech-id').value.trim(),key:$('speech-key').value.trim(),chat:$('speech-chat').checked});
    drawCloud(s);status.textContent=remove?'Removed.':'Speech API verified.';
  } catch(e) {status.textContent=message(e);}
  finally {$('speech-key').value='';verify.disabled=discard.disabled=false;}
}
$('speech-verify').onclick=()=>saveSpeech(false);
$('speech-remove').onclick=()=>saveSpeech(true);
function drawCloud(s) {
  if (JSON.stringify(cloud?.speech_api)!==JSON.stringify(s.speech_api) || !cloud) {
    $('speech-url').value=s.speech_api?.url || '';
    $('speech-id').value=s.speech_api?.model || '';
    $('speech-key').value='';
    $('speech-chat').checked=s.speech_api?.provider==='audio-chat';
    $('speech-remove').hidden=!s.speech_api;
  }
  const changed = !cloud || s.provider !== cloud.provider;
  if (changed || !s.on) { editingConnection = false; cloudTyping = false; cloudKeyBad = false; $('speech-routing').open = false; showModelMenu(false); }
  cloud = s;
  showCloudSetup();
  showMeetingTiming();
  $('cloud-on').checked = s.on; $('cloud-more').hidden = !s.on;
  setSeg($('cloud-provider-seg'), s.provider);
  $('cloud-url-field').hidden = s.provider !== 'other';
  if (changed || document.activeElement !== $('cloud-url')) $('cloud-url').value = s.url;
  if (changed || document.activeElement !== $('cloud-model')) $('cloud-model').value = s.model;
  if (changed || !s.on) $('cloud-key').value = '';
  $('cloud-model').placeholder = s.provider === 'claude' ? 'claude-opus-5-5' : 'gpt-4.1-mini, llama3.1…';
  $('cloud-key-remove').hidden = !s.has_key;
  markKey();
  // No note under the form: only a failed Save writes one here.
  $('cloud-status').textContent = '';
  // A list needs a Claude key, or an OpenAI-compatible address (a server on this PC needs no key).
  if (s.on && (s.provider === 'other' ? !!s.url : s.has_key)) loadModels(false); else { cloudModels = null; cloudModelsFor = ''; drawModels(); }
}
async function loadCloud() { try { drawCloud(await invoke('cloud_ai_get')); } catch (e) { $('cloud-status').textContent = message(e); } }
const cloudSet = async over => { try { drawCloud(await invoke('cloud_ai_set', { config: { on: cloud.on, provider: cloud.provider, model: cloud.model, url: cloud.url, ...over } })); } catch (e) { $('cloud-status').textContent = message(e); } };
$('cloud-on').addEventListener('change', () => { if (cloud) cloudSet({ on: $('cloud-on').checked }); else $('cloud-on').checked = false; });
$('cloud-provider-seg').onclick = e => { const b = e.target.closest('button[data-v]'); if (b && cloud && !savingConnection && b.dataset.v !== cloud.provider) cloudSet({ provider: b.dataset.v, model: b.dataset.v === 'claude' ? 'claude-opus-5-5' : '' }); };
$('cloud-form').addEventListener('submit', async e => {
  e.preventDefault(); if (!cloud || savingConnection) return;
  savingConnection = true; $('cloud-save-key').disabled = $('cloud-save-model').disabled = true;
  const provider = cloud.provider, key = $('cloud-key').value.trim();
  try {
    const model = $('cloud-model').hidden ? cloud.model : $('cloud-model').value.trim();
    let s = await invoke('cloud_ai_set', { config: { on: cloud.on, provider: cloud.provider, model, url: $('cloud-url').value.trim() } });
    if (key) { s = await invoke('cloud_ai_key', { provider: s.provider, key }); cloudModelsFor = ''; } // a new key is checked again
    if (cloud.provider !== provider) return;
    editingConnection = false; $('cloud-key').value = ''; drawCloud(s);
  } catch (err) { $('cloud-key').value = ''; $('cloud-status').textContent = message(err); }
  finally { savingConnection = false; $('cloud-save-key').disabled = $('cloud-save-model').disabled = false; }
});
$('cloud-key-remove').onclick = async () => { try { drawCloud(await invoke('cloud_ai_key', { provider: cloud.provider, key: '' })); } catch (e) { $('cloud-status').textContent = message(e); } };
if (native) window.__TAURI__.event.listen('ai-progress', () => { if (!$('labs-meeting').hidden) loadAiSoon(); });
let aiTimer = 0; function loadAiSoon() { clearTimeout(aiTimer); aiTimer = setTimeout(loadAi, 200); }

// ---- WhatsApp (src/whatsapp.rs): Sora's own linked-device helper. Link shows a QR code; Unlink logs out and deletes the session.
const WA_TEXT = { off: 'Off', missing: 'Helper missing: modules\\sora-wa.exe', starting: 'Connecting…', unlinked: 'Not linked', qr: 'Scan the code below', linked: 'Linked', offline: 'Linked, offline', error: 'Not connected' };
function drawWa(st) {
  const linkedish = st.state === 'linked' || st.state === 'offline';
  $('wa-status').textContent = (WA_TEXT[st.state] || st.state) + (linkedish && st.me ? ' as ' + st.me : '');
  const b = $('wa-link');
  b.textContent = linkedish ? 'Unlink' : st.state === 'qr' ? 'New code' : 'Link';
  b.disabled = st.state === 'missing' || st.state === 'starting';
  b.dataset.unlink = String(linkedish);
  $('wa-error').textContent = st.error || '';
  const box = $('wa-qr'); box.hidden = !(st.state === 'qr' && st.qr);
  if (!box.hidden) {
    const { width, modules } = st.qr, c = $('wa-code'), g = c.getContext('2d'), quiet = 3, px = Math.floor(c.width / (width + quiet * 2)), off = Math.floor((c.width - px * (width + quiet * 2)) / 2);
    g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height); g.fillStyle = '#000';
    for (let y = 0; y < width; y++) for (let x = 0; x < width; x++) if (modules[y * width + x] === '1') g.fillRect(off + (x + quiet) * px, off + (y + quiet) * px, px, px);
  }
}
async function loadWa() { try { drawWa(await invoke('wa_state')); } catch (e) { $('wa-error').textContent = message(e); } }
$('wa-link').onclick = async () => {
  const b = $('wa-link'), unlink = b.dataset.unlink === 'true';
  b.disabled = true; $('wa-error').textContent = '';
  try { await invoke(unlink ? 'wa_unlink' : 'wa_link'); } catch (e) { $('wa-error').textContent = message(e); }
  loadWa();
};
if (native) window.__TAURI__.event.listen('wa-state', e => drawWa(e.payload));

// ---- Chats. Brand marks come from the notch (notch_ui.rs MARKS).
// How long the History tab keeps what was said (history.rs).
invoke('history_keep').then(days => setSeg($('history-seg'), days)).catch(() => {});
$('history-seg').onclick = e => { const b = e.target.closest('button[data-v]'); if (b) invoke('history_set_keep', { days: Number(b.dataset.v) }).then(() => setSeg($('history-seg'), b.dataset.v)).catch(() => {}); };
invoke('app_marks').then(list => {
  const hex = n => '#' + Number(n).toString(16).padStart(6, '0');
  for (const node of document.querySelectorAll('.chat-logo[data-mark]')) {
    const m = (list || []).find(x => x.name === node.dataset.mark); if (!m) { node.textContent = node.dataset.mark[0]; continue; }
    node.style.setProperty('--bg', hex(m.color)); node.style.setProperty('--fg', hex(m.fg));
    node.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="' + m.path + '"/></svg>';
  }
}).catch(() => { for (const node of document.querySelectorAll('.chat-logo[data-mark]')) node.textContent = node.dataset.mark[0]; });
