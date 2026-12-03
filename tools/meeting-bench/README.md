# Meeting AI benchmark

Measures the local meeting AI (Qwen3-ASR transcript, voice separation, Qwen3.5 summary) on meetings with a known answer key. Every run writes its output to `%TEMP%\sora-meeting-bench` (or `SORA_BENCH_WORK`), never into the project, because `tools` is copied to the public editions.

Needs: the local AI packs installed in Sora (`%APPDATA%\com.nook.desktop\local-ai`), Python with `edge-tts`, Node, an `ffmpeg.exe`, and an NVIDIA GPU for the memory numbers (`nvidia-smi`).

## Summary rules (text in, no audio)

`cases.py` holds 14 short meetings (7 Indonesian, 7 English) with the decisions, tasks, owners, deadlines and open questions a summary must have.

Run from `Sora-Full`:

```
node tools/meeting-bench/patch_bench.cjs
python tools/meeting-bench/eval.py NAME abcdefghijklmn
node tools/meeting-bench/unpatch.cjs
```

`patch_bench.cjs` adds a temporary test and two hooks to `src/local_ai.rs` (`SORA_BENCH_RULES` swaps the rules text, `SORA_BENCH_ARGS` adds llama arguments). Always run `unpatch.cjs` afterwards, and never build a release while the patch is in.

## Field audio (accents, five voices, noise)

`field/make.py FFMPEG` writes `id.wav` and `en.wav`: five voices each (Javanese and Sundanese accents for Indonesian; Indian, British, Australian, Nigerian and Indonesian-accented English), uneven loudness, overlapping turns, "yeah" over speech, room echo, babble, pink noise and a 16 kbit/s call codec. Run it twice: the second run adds the other meeting as babble.

- `field/run.py id|en`: runs the real pipeline (VAD, voices, transcript, summary) and samples RAM and VRAM.
- `field/score.py id|en`: word error rate, voices found, summary key score.
- `field/voices.py 0.9 0.8 …` (env `SORA_FFMPEG`): speaker accuracy per clustering threshold, including two-voice calls, which must not split.
- `field/vad.py 500 300 …`: speech regions that hold two speakers per VAD silence setting.

## One-hour meeting

`long/make.py FFMPEG` builds an hour of Indonesian small talk with points planted at known places; `long/run.py` runs the whole pipeline on it.

## Results 2026-12-02

See `docs/HANDOFF-MEETING-2026-11-24.md`, section "Field readiness".
