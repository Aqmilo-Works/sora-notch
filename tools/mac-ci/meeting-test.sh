#!/bin/bash
# What Sora's Meeting asks of its engines, on this Mac, with the small package's real models: a spoken sentence, its
# transcript, its summary. The models are the ones src/local_ai.rs names, checked by the SHA-256 written there.
#   bash tools/mac-ci/meeting-test.sh <folder with the programs>
. "$(dirname "$0")/common.sh"
model() { # id, file
  local line; line="$(grep "id: \"$1\"" src/local_ai.rs | head -1)"
  curl -fsSL --retry 3 "$(sed -E 's/.*url: "([^"]+)".*/\1/' <<<"$line")" -o "$W/$2"
  echo "$(sed -E 's/.*sha256: "([^"]+)".*/\1/' <<<"$line")  $W/$2" | shasum -a 256 -c -
}
model speech-vad vad.gguf & model asr-0.6b asr.gguf & model qwen35-2b sum.gguf & wait
chmod +x "$OUT"/*-"$ARCH"; F="$OUT/ffmpeg-$ARCH"; T="$OUT/speech-$ARCH"; L="$OUT/llama-completion-$ARCH"
say -o "$W/said.aiff" "Good morning everyone. The budget for the new website is five thousand dollars. [[slnc 1200]] Daniel will send the design to the client before Friday."
"$F" -nostdin -loglevel error -y -i "$W/said.aiff" -vn -ar 16000 -ac 1 -c:a pcm_s16le "$W/in.wav"
echo "== where speech is"
mkdir "$W/clips"; "$T" vad "$W/vad.gguf" --format json --device cpu --min-silence-duration-ms 500 --max-speech-duration-s 28 --split "$W/clips" "$W/in.wav"
ls "$W/clips"
N=$((JOBS / 2)); [ "$N" -gt 0 ] || N=1   # as Sora's "balanced" (threads_for in src/local_ai.rs)
hear() { echo "== transcript on the $1, ${2:-$N} threads"; time "$T" asr "$W/asr.gguf" --device "$1" --format json --threads "${2:-$N}" "$W/clips"/*.wav | tee "$W/$1.json"; grep -qi budget "$W/$1.json" && grep -qi friday "$W/$1.json"; }
hear cpu
# Sora falls back to the processor when the graphics chip fails (DeviceChoice), so a virtual Mac may fail here.
if [ "$ARCH" = arm64 ]; then hear gpu || echo "::warning::no transcript on this Mac's graphics chip"; fi
echo "== summary"
echo '{"type":"object","properties":{"summary":{"type":"string"},"tasks":{"type":"array","items":{"type":"string"}}},"required":["summary","tasks"]}' > "$W/schema.json"
printf '<|im_start|>user\nSummarize this meeting as JSON. Transcript: Good morning everyone. The budget for the new website is five thousand dollars. Daniel will send the design to the client before Friday.<|im_end|>\n<|im_start|>assistant\n' > "$W/prompt.txt"
sum() { "$L" -m "$W/sum.gguf" -f "$W/prompt.txt" -n 300 -c 8192 --temp 0 --repeat-penalty 1.15 -t "$N" --no-display-prompt -no-cnv -jf "$W/schema.json" -nr "$@" 2>"$W/sum.log" | tee "$W/sum.json"; echo; grep -qi '"summary"' "$W/sum.json"; }
time sum -ngl 0 || { tail -30 "$W/sum.log"; exit 1; }
if [ "$ARCH" = arm64 ]; then time sum -ngl auto || echo "::warning::no summary on this Mac's graphics chip"; fi
