#!/bin/bash
# The update Sora 1.0.0 for Mac gets through its own update button. 1.0.0 opens on macOS 12 and 13 too, asks nobody whether
# the new Sora does, and always replaces itself. So it gets this small app with the new Sora inside, which opens on all of
# them and decides (bridge/swap.sh). The signed list names it "macos"; from 1.2.2 on Sora reads "macos14", the normal .dmg.
#   bash tools/mac-ci/bridge.sh <Sora.dmg> <update.dmg>
set -euo pipefail
dmg="$1"; out="$2"; here="$(cd "$(dirname "$0")" && pwd)"; tmp="$(mktemp -d)"
hdiutil attach -nobrowse -readonly -mountpoint "$tmp/mnt" "$dmg" >/dev/null
app="$tmp/image/Sora.app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
ditto "$tmp/mnt/Sora.app" "$app/Contents/Resources/Sora.app"; hdiutil detach "$tmp/mnt" >/dev/null
info="$app/Contents/Resources/Sora.app/Contents"; icon="$(plutil -extract CFBundleIconFile raw -o - "$info/Info.plist")"
cp "$info/Resources/${icon%.icns}.icns" "$app/Contents/Resources/icon.icns"
(cat "$here/bridge/swap.sh"; printf '\0') > "$tmp/swap"; (cd "$tmp" && xxd -i swap > swap.h)
clang -Os -Wall -Werror -arch arm64 -arch x86_64 -mmacosx-version-min=12.0 -I "$tmp" -o "$app/Contents/MacOS/update" "$here/bridge/main.c"
cat > "$app/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.nook.desktop.update</string>
<key>CFBundleName</key><string>Sora</string>
<key>CFBundleExecutable</key><string>update</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$(plutil -extract CFBundleShortVersionString raw -o - "$info/Info.plist")</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSMinimumSystemVersion</key><string>12.0</string>
<key>LSUIElement</key><true/>
</dict></plist>
P
codesign --force --sign - "$app"; codesign --verify --strict "$app"
hdiutil create -quiet -ov -volname Sora -srcfolder "$tmp/image" -format UDZO -imagekey zlib-level=9 "$out"
ls -l "$out"
