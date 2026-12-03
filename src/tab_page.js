'use strict';
const $ = id => document.getElementById(id);
const say = (title, text) => { $('title').textContent = title; $('text').textContent = text; };
const post = (name, body) => fetch(name, {method: 'POST', headers: {'X-Sora': '1'}, body});
let stream = null, context = null, recording = false, queue = [], sending = null;

const release = () => { stream?.getTracks().forEach(t => t.stop()); context?.close(); stream = context = null; };
const retry = text => { release(); say('Record one tab', text); $('go').hidden = false; $('go').disabled = false; };

function over(title, text) {
  recording = false; queue = []; release(); say(title, text); $('go').hidden = true; document.title = 'Sora recorder';
}

// One request at a time keeps the sound in order.
async function pump() {
  while (queue.length) {
    let answer;
    try { answer = await post('audio', queue[0]); } catch { return over('Recording ended', 'Sora is not reachable. What it received is kept.'); }
    if (!answer.ok) return over('Recording ended', 'Sora saved the recording. You can close this tab.');
    queue.shift();
    const paused = await answer.text() === 'paused';
    if (recording) say(paused ? 'Paused' : 'Recording this tab', 'Keep this page open. Stop in Sora, or press “Stop sharing”.');
  }
}
const flush = () => sending ||= pump().finally(() => { sending = null; });

async function stop() {
  if (!recording) return;
  recording = false;
  stream?.getTracks().forEach(t => t.stop());
  await flush();
  try { await post('stop'); } catch {}
  over('Recording ended', 'Sora saved the recording. You can close this tab.');
}

$('go').onclick = async () => {
  $('go').disabled = true;
  if (!navigator.mediaDevices?.getDisplayMedia) return retry('This browser cannot share a tab. Use Chrome or Edge.');
  try {
    stream = await navigator.mediaDevices.getDisplayMedia({
      video: {displaySurface: 'browser', frameRate: 1},
      audio: {echoCancellation: false, noiseSuppression: false, autoGainControl: false, suppressLocalAudioPlayback: false},
      selfBrowserSurface: 'exclude', surfaceSwitching: 'exclude', systemAudio: 'exclude', monitorTypeSurfaces: 'exclude',
    });
  } catch { return retry('Nothing was shared, so nothing is recorded.'); }
  const video = stream.getVideoTracks()[0], sound = stream.getAudioTracks()[0];
  if (video?.getSettings().displaySurface !== 'browser') return retry('That was not a tab. Pick a browser tab, not a window or the screen.');
  if (!sound) return retry('That tab came without sound. Choose it again with “Also share tab audio” on.');
  let node;
  try {
    context = new AudioContext({sampleRate: 48000});
    await context.audioWorklet.addModule('w.js');
    node = new AudioWorkletNode(context, 'sora-pcm', {outputChannelCount: [2], channelCount: 2, channelCountMode: 'explicit'});
    const started = await post('start');
    if (!started.ok) return retry(await started.text() || 'Sora is not waiting any more. Press Record in Sora again.');
  } catch { return retry('Sora is not reachable. Press Record in Sora again.'); }
  recording = true; $('go').hidden = true; document.title = '● Sora recorder';
  say('Recording this tab', 'Keep this page open. Stop in Sora, or press “Stop sharing”.');
  node.port.onmessage = e => { if (recording) { queue.push(e.data); flush(); } };
  context.createMediaStreamSource(new MediaStream([sound])).connect(node).connect(context.destination);
  sound.onended = video.onended = stop;
};
addEventListener('beforeunload', e => { if (recording) e.preventDefault(); });
