// Live preview of the Meeting tab with the teleprompter, made of the real panel page and the real overlay page.
// Only the Tauri backend is faked (window.__TAURI__): candidates, recordings and the overlay window.
//   node tests/tools/live-preview.cjs [port]      then open http://127.0.0.1:<port>/
const http = require('node:http'), fs = require('node:fs'), path = require('node:path');
const root = path.resolve(__dirname, '../../ui'), port = Number(process.argv[2]) || 18800;
const type = n => n.endsWith('.js') ? 'text/javascript' : n.endsWith('.css') ? 'text/css' : n.endsWith('.svg') ? 'image/svg+xml' : n.endsWith('.woff2') ? 'font/woff2' : n.endsWith('.png') ? 'image/png' : 'text/html';
const HARNESS = `<!doctype html><meta charset="utf-8"><title>Meeting + teleprompter (live preview)</title>
<style>body{margin:0;background:#26262a;color:#8e8e93;font:12px Inter,Segoe UI,sans-serif;display:flex;flex-direction:column;align-items:center;gap:10px;padding:18px}
iframe{border:0;display:block;background:#000}#panel{width:760px;height:300px;border-radius:26px}
#screen{position:relative;width:760px;height:190px;background:#1b1b1f;border-radius:14px;overflow:hidden}
#over{position:absolute;top:0;left:50%;margin-left:-142px;width:284px;height:140px;display:none;background:transparent}</style>
<div>The notch panel (real page, real files)</div><iframe id="panel" src="/index.html?panel=1&scale=1&tab=home"></iframe>
<div>The screen: the teleprompter window appears here while it reads and "screen" is on</div>
<div id="screen"><iframe id="over" src="about:blank"></iframe></div>
<script>
const frames = [];
const now = Date.now();
const cands = [{pid: 100, provider: 'Zoom', title: 'Zoom Meeting', exe: 'zoom.exe', confidence: 'high', score: 5, reasons: ['App is running'], isolated: true, browser: false},
  {pid: 200, provider: 'Google Meet', title: 'Meet - Weekly sync', exe: 'chrome.exe', confidence: 'medium', score: 3, reasons: ['App is running'], isolated: false, browser: true}];
const items = [['Zoom Meeting', 'Zoom', 3600000, 1830, true, true], ['Weekly sync', 'Google Meet', 90000000, 728, true, false], ['Design review', 'Zoom', 180000000, 2712, true, true]]
  .map(([title, provider, ago, d, encrypted, summary], i) => ({meta: {id: 'r' + i, title, provider, started: now - ago, duration_s: d, mode: 'app', isolated: true, mic: false, recovered: false, note: ''}, encrypted, size: 3e8, mic: false, transcript: true, summary}));
let rec = null;
const emitAll = (n, p) => { for (const o of frames) (o[n] || []).forEach(f => f({payload: p})); };
function invoke(name, a) {
  switch (name) {
    case 'labs_state': return {agents: false, meeting: true, local_ai: false};
    case 'meeting_scan': return {candidates: cands, pick: 100, build: 26300, isolation: true, recording: false};
    case 'meeting_list': return {items, folder: 'C:\\\\Sora Recordings', consent_seen: true};
    case 'meeting_state': return rec ? {...rec, seconds: (rec.seconds += .15), level: Math.random() * .5} : {state: 'idle'};
    case 'meeting_start': rec = {state: 'recording', meta: {provider: a.req.provider, isolated: true, mic: a.req.mic}, seconds: 3, level: .3, mic_level: 0, warning: ''}; return rec;
    case 'meeting_stop': rec = null; return null;
    case 'prompter_overlay': { const f = document.getElementById('over'), [w, h] = [[264, 130], [284, 140], [340, 160]][a.size ?? 1];
      f.style.width = w + 'px'; f.style.height = h + 'px'; f.style.marginLeft = -w / 2 + 'px';
      if (a.on) { f.style.display = 'block'; if (!f.src.endsWith('/prompter-overlay.html')) f.src = '/prompter-overlay.html'; } else { f.style.display = 'none'; f.src = 'about:blank'; } return null; }
    case 'prompter_keys': case 'prompter_home': return null;
    case 'monitors': case 'shelf_list': case 'board_list': case 'history_list': case 'app_marks': return [];
    case 'desktop_preferences': return {preferences: {}, shortcut_active: true};
    default: return null;
  }
}
window.__mk = () => {
  const L = {}; frames.push(L);
  return {event: {listen: async (n, f) => { (L[n] ||= []).push(f); return () => {}; }, emit: async (n, p) => { for (const o of frames) (o[n] || []).forEach(f => f({payload: p})); }},
    core: {invoke: async (n, a) => invoke(n, a || {})}};
};
document.getElementById('panel').onload = () => { const w = document.getElementById('panel').contentWindow; setTimeout(() => { for (const o of frames) (o['panel-show'] || []).forEach(f => f({payload: null})); }, 300); setTimeout(() => { w.document.querySelector('[data-tab=meeting]')?.click(); }, 700); };
</script>`;
http.createServer((req, res) => {
  const url = req.url.split('?')[0];
  if (url === '/') return res.writeHead(200, {'content-type': 'text/html'}).end(HARNESS);
  const file = path.join(root, url.slice(1));
  if (!file.startsWith(root) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) return res.writeHead(404).end();
  let body = fs.readFileSync(file);
  if (url === '/index.html' || url === '/prompter-overlay.html') body = Buffer.from(body.toString('utf8').replace('<head>', '<head><script>window.__TAURI__=parent.__mk()</script>'));
  res.writeHead(200, {'content-type': type(url)}).end(body);
}).listen(port, '127.0.0.1', () => console.log('http://127.0.0.1:' + port + '/'));
