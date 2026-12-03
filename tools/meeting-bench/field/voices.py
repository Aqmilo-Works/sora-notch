"""Speaker-turn accuracy of the installed diarizer at several cluster thresholds, on audio with known speakers."""
import json, os, re, subprocess, sys, tempfile, wave
from pathlib import Path

here = Path(os.environ.get("SORA_BENCH_WORK") or Path(tempfile.gettempdir()) / "sora-meeting-bench") / "field"
root = Path(os.environ["APPDATA"]) / "com.nook.desktop" / "local-ai"
exe = next((root / "speaker-engine").rglob("sherpa-onnx-offline-speaker-diarization.exe"))
ffmpeg = os.environ["SORA_FFMPEG"]

def turns(wav, threshold):
    mono = here / ("_" + wav.stem + ".16k.wav")
    if not mono.exists():
        subprocess.run([ffmpeg, "-loglevel", "error", "-y", "-i", str(wav), "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le", str(mono)], check=True)
    out = subprocess.run([str(exe), f"--segmentation.pyannote-model={root / 'speaker-seg.bin'}", f"--embedding.model={root / 'speaker-voice.bin'}",
                          "--segmentation.num-threads=6", "--embedding.num-threads=6", f"--clustering.cluster-threshold={threshold}", str(mono)],
                         cwd=exe.parent, capture_output=True, text=True).stdout
    return [(float(a), float(b), int(v)) for a, b, v in re.findall(r"([\d.]+) -- ([\d.]+) speaker_(\d+)", out)]

def voice_at(ts, start, end):
    best = (0.0, None)
    for a, b, v in ts:
        o = min(end, b) - max(start, a)
        if o > best[0]: best = (o, v)
    return best[1]

def score(ts, who, times):
    got = [voice_at(ts, a, b) for a, b in times]
    # Each real speaker takes the voice it was heard as most; a voice taken twice only counts once.
    taken, right = set(), 0
    for person in sorted(set(who), key=lambda p: -who.count(p)):
        votes = [g for w, g in zip(who, got) if w == person and g is not None]
        best = max(set(votes) - taken, key=votes.count, default=None)
        if best is not None:
            taken.add(best); right += sum(1 for w, g in zip(who, got) if w == person and g == best)
    return right / len(who), len({v for _, _, v in ts})

sets = []
for lang in ("id", "en"):
    ref = json.loads((here / f"{lang}.ref.json").read_text(encoding="utf-8"))
    sets.append((f"field-{lang} (5)", here / f"{lang}.wav", [w for w, _ in ref["lines"]], ref["times"]))
def length(mp3):
    w = here / "_len.wav"
    subprocess.run([ffmpeg, "-loglevel", "error", "-y", "-i", str(mp3), "-ar", "48000", "-ac", "1", str(w)], check=True)
    with wave.open(str(w)) as f: return f.getnframes() / 48000
# Two-voice calls from an earlier set, when present (WORK/<lang>-NN.mp3 and <lang>-clean.wav): these must not split.
for lang in ("id", "en"):
    if not (here.parent / f"{lang}-clean.wav").exists(): continue
    pos, times, who = 0.0, [], []
    for i in range(14):
        d = length(here.parent / f"{lang}-{i:02}.mp3"); times.append((pos, pos + d)); who.append(i % 2); pos += d + 0.8
    sets.append((f"clean-{lang} (2)", here.parent / f"{lang}-clean.wav", who, times))
    sets.append((f"noisy-{lang} (2)", here.parent / f"{lang}-noisy.wav", who, times))
for t in map(float, sys.argv[1:] or ["0.9", "0.8", "0.7", "0.6", "0.5"]):
    row = []
    for name, wav, who, times in sets:
        acc, n = score(turns(wav, t), who, times)
        row.append(f"{name}: {100 * acc:.0f}% lines, {n} voices")
    print(t, " | ".join(row))
