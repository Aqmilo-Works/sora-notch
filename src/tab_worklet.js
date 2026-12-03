// Collects half a second of the tab's sound as interleaved 16-bit stereo. Its own output stays silent.
// shortcut: the last part-filled half second is not sent at Stop; flush it on a message if that ever matters.
registerProcessor('sora-pcm', class extends AudioWorkletProcessor {
  constructor() { super(); this.pcm = new Int16Array(48000); this.at = 0; }
  process([input]) {
    const left = input[0], right = input[1] || left, frames = left ? left.length : 128;
    for (let i = 0; i < frames; i++) {
      for (const channel of [left, right]) this.pcm[this.at++] = channel ? Math.max(-1, Math.min(1, channel[i])) * 32767 : 0;
      if (this.at === this.pcm.length) { this.port.postMessage(this.pcm.buffer, [this.pcm.buffer]); this.pcm = new Int16Array(48000); this.at = 0; }
    }
    return true;
  }
});
