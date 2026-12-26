#!/bin/bash
# Installs the finished Sora.dmg on this Mac as its owner would, opens Sora, and checks what needs no person: the disk image,
# the app's facts, that it stays open. The pictures are for people. Only for a throwaway Mac: it replaces Sora's settings.
#   bash tools/mac-ci/try.sh <Sora.dmg> <folder for pictures> [plain camera sides drag ask watch bridge]
set -uo pipefail
DMG="$1"; mkdir -p "$2"; OUT="$(cd "$2" && pwd)"; here="$(cd "$(dirname "$0")/../.." && pwd)"; bad=0
wrong() { echo "::error::$1"; bad=1; }
# limit <seconds> <command ...>: nothing may hang here, Mac minutes are dear.
limit() { perl -e 'alarm shift; exec @ARGV' "$@"; }
sw_vers; uname -m
mnt="$(mktemp -d)"; hdiutil attach -nobrowse -readonly -mountpoint "$mnt" "$DMG" >/dev/null || { wrong "the disk image does not open"; exit 1; }
ls -la "$mnt"; [ -L "$mnt/Applications" ] || wrong "no Applications folder in the disk image"
app=/Applications/Sora.app; rm -rf "$app"; ditto "$mnt/Sora.app" "$app"; hdiutil detach "$mnt" >/dev/null
fact() { plutil -extract "$1" raw -o - "$app/Contents/Info.plist"; }
exe="$app/Contents/MacOS/$(fact CFBundleExecutable)"
codesign --verify --deep --strict "$app" || wrong "the signature is broken"
echo "version $(fact CFBundleShortVersionString), macOS $(fact LSMinimumSystemVersion)+, $(lipo -archs "$exe"), $(du -h "$exe" | cut -f1)"
[ "$(fact LSMinimumSystemVersion)" = "$MACOS_MIN" ] || wrong "wrong minimum macOS"
[ "$(fact CFBundleShortVersionString)" = "$(sed -nE 's/^version = "(.*)"/\1/p' "$here/Cargo.toml" | head -1)" ] || wrong "wrong version"
for a in arm64 x86_64; do lipo -archs "$exe" | grep -qw "$a" || wrong "no $a program inside"; done
command -v cliclick >/dev/null || brew install -q cliclick >/dev/null 2>&1
osascript -e 'tell application "System Events" to tell every desktop to set picture to "/System/Library/Desktop Pictures/Solid Colors/Silver.png"' >/dev/null 2>&1   # the notch's outline shows
data="$HOME/Library/Application Support/com.nook.desktop"
width="$(osascript -e 'tell application "Finder" to get item 3 of (get bounds of window of desktop)')"; mid=$((width / 2)); echo "display $width points wide"
# macOS asks once whether Sora may use the local network; the question would cover the panel.
allow() {
  osascript -e 'tell application "System Events" to tell process "UserNotificationCenter" to click button "Allow" of window 1' >/dev/null 2>&1 ||
    cliclick c:$((mid + 60)),$([ "$width" = 1920 ] && echo 392 || echo 330)
  sleep 2
}
# press <x> <y>: the pointer arrives first, as a person's does (Sora takes clicks only where it is drawn).
press() { cliclick m:$1,$2 w:300 c:$1,$2; }
# try <name> <settings as JSON> [KEY=value ...]: opens Sora, takes pictures of the bump, the small notch, and the panel's tabs.
try() {
  local name="$1" prefs="$2"; shift 2; echo "== $name"
  mkdir -p "$data"; echo "$prefs" > "$data/desktop-preferences.json"
  cliclick m:$mid,600; local with=(); for v in "$@"; do with+=(--env "$v"); done
  open -n ${with[@]+"${with[@]}"} --stdout "$OUT/$name.log" --stderr "$OUT/$name.log" "$app"; sleep 12
  [ -n "$asked" ] || { screencapture -x "$OUT/$name-0-question.png"; allow; asked=1; }
  # Beside the housing (left, right) the notch hangs from the menu bar's top as on any screen.
  local at=$mid drop=0; case "$*" in *SORA_CAMERA=*x*) drop="${*##*x}";; esac
  case "$prefs" in *'"left"'*) at=154; drop=0;; *'"right"'*) at=$((width - 155)); drop=0;; esac
  screencapture -x "$OUT/$name-1-bump.png"
  press $at 2; sleep 2; screencapture -x "$OUT/$name-2-notch.png"
  press $at $((drop + 20)); sleep 4; screencapture -x "$OUT/$name-3-panel.png"
  # The tab bar: 760 page points wide at 85 percent, 55 between the tabs; under the housing when there is one.
  if [ $at = $mid ] && [ "$prefs" = '{}' ]; then
    press $((mid - 177)) $((drop + 22)); sleep 2; screencapture -x "$OUT/$name-4-tray.png"
    press $((mid - 130)) $((drop + 22)); sleep 2; screencapture -x "$OUT/$name-5-send.png"
    press $((mid + 278)) $((drop + 22)); sleep 4; screencapture -x "$OUT/$name-6-settings.png"
    # A click in Settings closes the panel over it; then its Notch and Meeting tabs (the window is 900 x 620, centred).
    local top=59; [ "$width" = 1920 ] && top=200
    press $((mid - 420)) $((top + 400)); sleep 1; press $((mid - 102)) $((top + 105)); sleep 2; screencapture -x "$OUT/$name-7-settings-notch.png"
    press $((mid + 102)) $((top + 105)); sleep 2; screencapture -x "$OUT/$name-8-settings-meeting.png"
  fi
  local pid; pid="$(pgrep -f "$exe" | head -1)"
  if [ -z "$pid" ]; then wrong "$name: Sora did not stay open"; else
    cliclick m:$mid,700; sleep 6; echo "after a minute: $(top -l 2 -s 5 -pid "$pid" -stats cpu,mem,threads | tail -1) (cpu %, memory, threads)"; kill "$pid"; sleep 3
  fi
}
# A file dragged from the Desktop onto the resting bump (it opens the Tray), its menu there (Send to), then the arrow (AirDrop).
drag() {
  echo "== drag"; echo '{}' > "$data/desktop-preferences.json"; echo hello > "$HOME/Desktop/Sora test.txt"
  open -n "$app"; sleep 12
  local at x y; at="$(osascript -e 'tell application "Finder" to get desktop position of item "Sora test.txt" of desktop')"; x="${at%%,*}"; y="${at##*, }"; echo "the file is at $x, $y"
  # carry <x> <y>: presses on the file, moves in steps, waits there and lets go; a picture while it waits.
  carry() {
    (sleep 3; screencapture -x "$3") &
    cliclick m:$x,$y w:300 dd:$x,$y w:200 dm:$((x - 12)),$((y + 12)) w:80 dm:$((x - 40)),$((y + 40)) w:80 dm:$(((x + $1) / 2)),200 w:80 dm:$1,160 w:80 dm:$1,$2 w:2500 dm:$1,$(($2 + 80)) w:700 du:$1,$(($2 + 80))
    wait; sleep 2
  }
  carry $mid 6 "$OUT/drag-1-offer.png"; screencapture -x "$OUT/drag-2-tray.png"
  grep -q "Sora test" "$data/shelf.json" 2>/dev/null && echo "the Tray has the file" || echo "::warning::the Tray did not get the file"
  cliclick m:$((mid - 230)),104 w:300 rc:$((mid - 230)),104; sleep 1; screencapture -x "$OUT/drag-3-menu.png"
  press $((mid - 119)) 150; sleep 2; screencapture -x "$OUT/drag-4-send.png"
  press $mid 116; sleep 1; screencapture -x "$OUT/drag-5-arrow.png"; sleep 5; screencapture -x "$OUT/drag-6-airdrop.png"
  pgrep -f "$exe" >/dev/null || wrong "drag: Sora did not stay open"
  tail -20 "$HOME/Library/Logs/Sora/notch.log" 2>/dev/null
  pkill -f "$exe"; sleep 2; rm -f "$HOME/Desktop/Sora test.txt"
}
# What macOS has noted about Sora: service|client|answer (0 refused, 2 allowed).
noted() { { sudo sqlite3 "/Library/Application Support/com.apple.TCC/TCC.db" "select service,client,auth_value from access where client like 'com.nook%'"; sqlite3 "$HOME/Library/Application Support/com.apple.TCC/TCC.db" "select service,client,auth_value from access where client like 'com.nook%'"; } 2>&1; }
# Settings > macOS permissions, found by its search field: each Allow must put Sora in macOS' own list. Then the owner's
# switches are turned on (this Mac lets its administrator write them), and Sora must notice.
ask() {
  echo "== ask"; echo '{}' > "$data/desktop-preferences.json"; cliclick m:$mid,600
  open -n --stdout "$OUT/ask.log" --stderr "$OUT/ask.log" "$app"; sleep 10
  [ -n "$asked" ] || { screencapture -x "$OUT/ask-0-question.png"; allow; asked=1; }
  local top=59; [ "$width" = 1920 ] && top=200
  press $mid 2; sleep 1; press $mid 20; sleep 3; press $((mid + 278)) 22; sleep 4; press $((mid - 420)) $((top + 400)); sleep 1
  press $((mid + 30)) $((top + 24)); cliclick -w 60 t:izin; sleep 1; screencapture -x "$OUT/ask-1-rows.png"
  local what
  for what in disk:460 screen:341 accessibility:520 microphone:401; do
    press $((mid + 264)) $((top + ${what#*:})); sleep 4; screencapture -x "$OUT/ask-2-${what%:*}.png"
    [ ${what%:*} = microphone ] && allow
    pkill -x "System Settings"; pkill universalAccessAuthWarn; sleep 1
  done
  noted | tee "$OUT/ask-noted.txt"
  for what in SystemPolicyAllFiles ScreenCapture Accessibility Microphone; do grep -q "kTCCService$what|com.nook.desktop|" "$OUT/ask-noted.txt" || wrong "ask: macOS does not list Sora under $what"; done
  sudo sqlite3 "/Library/Application Support/com.apple.TCC/TCC.db" "update access set auth_value=2 where client='com.nook.desktop'" && sudo pkill tccd
  sleep 14; screencapture -x "$OUT/ask-3-allowed.png"
  grep -q "reading notifications" "$OUT/ask.log" && echo "Sora reads the notifications" || echo "::warning::Sora does not read the notifications yet"
  pkill -f "$exe"; sleep 2
}
# A film in QuickTime and a page like YouTube's in Safari and Chrome: the mascot must notice each, and that it ended.
watch() {
  echo "== watch"; echo '{}' > "$data/desktop-preferences.json"
  (cd "$here/tools/mac-ci/watch" && exec python3 -m http.server 8123 >/dev/null 2>&1) & local server=$!
  open -n --stdout "$OUT/watch.log" --stderr "$OUT/watch.log" "$app"; sleep 8
  # seen <name> <program to end>
  seen() {
    local n; n="$(grep -c "a film or video" "$OUT/watch.log")"; screencapture -x "$OUT/watch-$1.png"
    pmset -g assertions | sed -n '/Listed by/,$p' | grep -i "display\|video\|play" | head -6
    [ "$n" -gt "$films" ] && echo "$1: noticed" || wrong "watch: a video in $1 was not noticed"
    films="$n"; pkill -x "$2"; sleep 5
  }
  local films=0
  limit 20 open -a "QuickTime Player" "$here/tools/mac-ci/watch/video.mp4"; sleep 5; cliclick kp:space; sleep 6; seen quicktime "QuickTime Player"
  limit 20 open -a Safari http://localhost:8123/yt.html; sleep 8; cliclick m:$mid,420 w:200 c:$mid,420; sleep 6; seen safari Safari
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --no-first-run --no-default-browser-check --autoplay-policy=no-user-gesture-required --user-data-dir=/tmp/chrome http://localhost:8123/yt.html >/dev/null 2>&1 & sleep 14; seen chrome "Google Chrome"
  cat "$OUT/watch.log"; kill $server; pkill -f "$exe"; sleep 2
}
# Sora 1.0.0 as people have it, replaced the way its own update button does it (its src/mac/update.rs), with the bridge
# (bridge.sh). Once as this Mac is, once as a Mac that is too old.
bridge() {
  echo "== bridge"; local one="$OUT/../one.dmg" up="$OUT/../update/SoraNotch-$(fact CFBundleShortVersionString)-macOS-update.dmg" os m was
  mkdir -p "$OUT/../update"; bash "$here/tools/mac-ci/bridge.sh" "$DMG" "$up" || { wrong "bridge: not built"; return; }
  curl -fsSL --max-time 90 -o "$one" https://github.com/Aqmilo-Works/sora-notch/releases/download/v1.2.2/SoraNotch-1.0.0-macOS.dmg || { wrong "bridge: no Sora 1.0.0 to try with"; return; }
  for os in 13.6 ""; do
    pkill -f "$exe"; sleep 1; m="$(mktemp -d)"; hdiutil attach -nobrowse -readonly -mountpoint "$m" "$one" >/dev/null; rm -rf "$app" "$app.old"; ditto "$m/Sora.app" "$app"; hdiutil detach "$m" >/dev/null
    open -n "$app"; sleep 8; was="$(pgrep -f "$app/Contents/MacOS" | head -1)"; echo "Sora $(fact CFBundleShortVersionString) runs as $was"
    local work=/Applications/.sora-update; rm -rf "$work"; mkdir -p "$work"; cp "$up" "$work/update.dmg"
    hdiutil attach -nobrowse -readonly -noautoopen -mountpoint "$work/mnt" "$work/update.dmg" >/dev/null; ditto "$work/mnt/Sora.app" "$work/Sora.app"; hdiutil detach -quiet "$work/mnt"
    mv "$app" "$app.old"; mv "$work/Sora.app" "$app"; rm -rf "$work"
    open -n ${os:+--env SORA_MACOS=$os} "$app" --args --updated; kill "$was"; sleep 16
    screencapture -x "$OUT/bridge-${os:-now}.png"; ls -A /Applications | grep -i sora
    echo "macOS ${os:-as it is}: Sora $(fact CFBundleShortVersionString) ($(fact CFBundleIdentifier))"
    [ "$(fact CFBundleShortVersionString)" = "$([ -n "$os" ] && echo 1.0.0 || sed -nE 's/^version = "(.*)"/\1/p' "$here/Cargo.toml" | head -1)" ] || wrong "bridge ${os:-now}: the wrong Sora is installed"
    [ "$(fact CFBundleIdentifier)" = com.nook.desktop ] || wrong "bridge ${os:-now}: the bridge stayed"
    pgrep -f "$app/Contents/MacOS" >/dev/null || wrong "bridge ${os:-now}: Sora does not run"
    [ -e "$app.old" ] && wrong "bridge ${os:-now}: the old Sora was left behind"
    codesign --verify --strict "$app" || wrong "bridge ${os:-now}: the signature is broken"
    pkill osascript
  done
  pkill -f "$app/Contents/MacOS"; sleep 1
}
sides() {
  try camera-left '{"notch_position":"left"}' SORA_CAMERA=185x32
  try camera-right '{"notch_position":"right"}' SORA_CAMERA=185x32
  try camera-small '{"notch_size":0,"panel_size":0}' SORA_CAMERA=220x38
}
asked=; shift 2; [ $# -gt 0 ] || set -- plain camera drag
for part in "$@"; do
  case "$part" in plain) try plain '{}';; camera) try camera '{}' SORA_CAMERA=185x32;; sides|drag|ask|watch|bridge) "$part";; *) wrong "no such part: $part";; esac
done
cp ~/Library/Logs/DiagnosticReports/*ora* "$OUT/" 2>/dev/null && wrong "Sora crashed: see the report beside the pictures"
for f in "$OUT"/*.log; do [ -s "$f" ] && { echo "== $f"; tail -20 "$f"; }; done
exit $bad
