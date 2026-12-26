# What the scripts beside this one share (sourced; $1: the folder the programs go to).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
OUT="${1:-$PWD/modules/macos}"; mkdir -p "$OUT"; OUT="$(cd "$OUT" && pwd)"
MIN="${MACOS_MIN:-14.2}"
case "$(uname -m)" in arm64) ARCH=arm64;; *) ARCH=amd64;; esac
JOBS="$(sysctl -n hw.ncpu)"
W="$(mktemp -d)"; trap 'rm -rf "$W"' EXIT
export MACOSX_DEPLOYMENT_TARGET="$MIN"
command -v cmake >/dev/null || brew install cmake
get() { git -c advice.detachedHead=false clone -q --depth 1 --branch "$2" "$1" "$W/$3"; }
# Output only when it fails: the last lines of it.
quiet() { "$@" >"$W/log.txt" 2>&1 || { echo "FAILED: $*"; tail -60 "$W/log.txt"; exit 1; }; }
