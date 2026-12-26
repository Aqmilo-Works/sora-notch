#!/bin/bash
# Builds the programs Sora carries inside itself on a Mac, for the kind of Mac this runs on, into modules/macos, and checks
# them; build.rs packs whatever is there. Everything is linked in, so a Mac needs nothing from Homebrew.
#   bash tools/mac-ci/engines.sh [out folder]      about 25 minutes; needs the Xcode tools and Homebrew
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
for part in ffmpeg meeting check; do bash "$here/$part.sh" "$@"; done
