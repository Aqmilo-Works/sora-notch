"""How often a speech region holds more than one speaker, for several VAD silence settings."""
import json, os, subprocess, sys, tempfile
from pathlib import Path

here = Path(os.environ.get("SORA_BENCH_WORK") or Path(tempfile.gettempdir()) / "sora-meeting-bench") / "field"
root = Path(os.environ["APPDATA"]) / "com.nook.desktop" / "local-ai"
speech = next((root / "speech-engine").rglob("speech.exe"))
for ms in sys.argv[1:]:
    row = []
    for lang in ("id", "en"):
        ref = json.loads((here / f"{lang}.ref.json").read_text(encoding="utf-8"))
        with tempfile.TemporaryDirectory() as clips:
            out = subprocess.run([str(speech), "vad", str(root / "speech-vad.gguf"), "--format", "json", "--device", "cpu", "--min-silence-duration-ms", ms,
                                  "--max-speech-duration-s", "28", "--split", clips, str(here / f"_{lang}.16k.wav")], capture_output=True, text=True).stdout
        regions = json.loads(out)["regions"]
        mixed = 0
        for r in regions:
            who = {w for (w, _), (a, b) in zip(ref["lines"], ref["times"]) if min(b, r["end"]) - max(a, r["start"]) > 0.6}
            mixed += len(who) > 1
        row.append(f"{lang}: {len(regions)} regions, {mixed} with 2+ speakers")
    print(ms, "ms |", " | ".join(row))
