# Runs as the update that Sora 1.0.0 installed over itself ($1: /Applications/Sora.app, this bridge). On macOS 14.2 and
# later the new Sora inside it takes that place. Older macOS cannot open the new Sora: 1.0.0 goes back where it was.
# All of it is in memory before it runs, so the bridge may move away under it. It only moves, never deletes: what is left
# of the bridge goes to the temporary folder, which macOS empties.
app="$1"; new="$app/Contents/Resources/Sora.app"; old="${app%.app}.app.old"
v="${SORA_MACOS:-$(sw_vers -productVersion)}"; major="${v%%.*}"; minor="${v#*.}"; minor="${minor%%.*}"; [ "$minor" = "$v" ] && minor=0
# put new|old: that Sora takes the bridge's place; when it cannot, everything stays as it was.
put() {
  away="$(mktemp -d)" && mv "$app" "$away/bridge.app" || return 1
  if [ "$1" = new ]; then set -- "$away/bridge.app/Contents/Resources/Sora.app"; else set -- "$old"; fi
  mv "$1" "$app" || { mv "$away/bridge.app" "$app"; return 1; }
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$app" 2>/dev/null
  return 0
}
sleep 2 # Sora 1.0.0 is closing
if [ "$major" -gt 14 ] || { [ "$major" -eq 14 ] && [ "$minor" -ge 2 ]; }; then
  put new && new="$app"
  open -n "$new" --args --updated || { sleep 3; open -n "$new" --args --updated; }
  exit
fi
[ -d "$old" ] && put old && open -n "$app"
case "$(defaults read -g AppleLanguages 2>/dev/null | sed -n 2p)" in
  *id*) text="Versi baru Sora Notch butuh macOS 14.2 atau lebih baru. Mac ini memakai macOS $v, jadi Sora yang lama tetap terpasang.";;
  *) text="The new Sora Notch needs macOS 14.2 or later. This Mac has macOS $v, so your Sora stays as it was.";;
esac
osascript -e "display dialog \"$text\" with title \"Sora Notch\" buttons {\"OK\"} default button 1 with icon note"
