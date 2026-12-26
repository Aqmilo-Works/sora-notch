#!/bin/bash
# The programs of ffmpeg.sh and meeting.sh, on this Mac: they need nothing a Mac does not have, and do what Sora asks of them.
#   bash tools/mac-ci/check.sh [folder]
. "$(dirname "$0")/common.sh"
cd "$OUT"
for f in "ffmpeg-$ARCH" "speech-$ARCH" "llama-completion-$ARCH"; do
  [ -f "$f" ] || { echo "$f is missing"; exit 1; }
  chmod +x "$f"; strip -x "$f"; codesign -f -s - "$f"
  # Only the system's own libraries, and nothing newer than the oldest macOS Sora runs on.
  if otool -L "$f" | tail -n +2 | grep -vE '^[[:space:]]+(/usr/lib/|/System/)'; then echo "$f needs a library a Mac does not have"; exit 1; fi
  minos="$(vtool -show-build "$f" | awk '/minos/{print $2; exit}')"
  [ "$(printf '%s\n%s\n' "$minos" "$MIN" | sort -V | tail -1)" = "$MIN" ] || { echo "$f needs macOS $minos"; exit 1; }
done
# Every encoder Sora asks for (src/converter_engines.rs, src/meeting.rs) makes a file.
try() { "./ffmpeg-$ARCH" -hide_banner -loglevel error -y -f lavfi -i testsrc=size=128x96:rate=10:duration=1 -f lavfi -i sine=duration=1 "$@"; }
try -c:v libx264 -c:a aac "$W/a.mp4"
try -c:v libx265 -x265-params log-level=error -tag:v hvc1 -c:a aac "$W/a.mov"
try -c:v libvpx-vp9 -c:a libopus "$W/a.webm"
try -c:v wmv2 -c:a wmav2 "$W/a.wmv"
try -map 1 -c:a libmp3lame "$W/a.mp3"
try -map 1 -c:a libvorbis "$W/a.ogg"
try -map 1 -c:a flac "$W/a.flac"
try -map 1 -c:a pcm_s16le "$W/a.wav"
try -map 1 -ac 1 -c:a libopus -application voip -f opus "$W/a.opus"
# A picture with transparency, as src/mac/converter_engines.rs writes it; macOS itself must read it back.
"./ffmpeg-$ARCH" -hide_banner -loglevel error -y -f lavfi -i color=red@0.5:size=65x33,format=rgba -filter_complex "[0:v]format=rgba,split[c][m];[c]scale=out_color_matrix=bt709:out_range=pc,format=yuv420p[color];[m]alphaextract,format=gray,setparams=colorspace=bt709:range=pc[alpha]" \
  -map "[color]" -map "[alpha]" -frames:v 1 -c:v libaom-av1 -still-picture 1 -crf 18 -cpu-used 6 -f avif "$W/a.avif"
sips -g pixelWidth -g hasAlpha "$W/a.avif" | tee "$W/avif.txt"; grep -q "pixelWidth: 65" "$W/avif.txt"
# A Mac that decodes its own AVIF must decode both kinds FFmpeg writes; a virtual Mac may decode none.
try -map 0 -frames:v 1 "$W/t.png"; sips -s format avif "$W/t.png" --out "$W/own.avif" >/dev/null 2>&1 || true
"./ffmpeg-$ARCH" -hide_banner -loglevel error -y -i "$W/t.png" -vf "scale=out_color_matrix=bt709:out_range=pc,format=yuv420p" -frames:v 1 -c:v libaom-av1 -still-picture 1 -crf 18 -cpu-used 6 -f avif "$W/plain.avif"
for f in own plain a; do rm -f "$W/back.png"; sips -s format png "$W/$f.avif" --out "$W/back.png" 2>&1 | tail -1 || true; [ -s "$W/back.png" ] && { echo "AVIF $f: decoded"; decoded="${decoded:-}$f "; } || echo "::warning::AVIF $f: not decoded"; done
case "${decoded:-}" in ""|"own plain a ") ;; own*) echo "macOS does not decode Sora's AVIF"; exit 1;; esac
"./speech-$ARCH" devices --json | tee "$W/devices.json"; grep -q '"devices"' "$W/devices.json"
"./llama-completion-$ARCH" --version >/dev/null 2>&1
ls -la "$OUT"
