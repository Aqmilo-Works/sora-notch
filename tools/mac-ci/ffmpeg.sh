#!/bin/bash
# ffmpeg-<arch>: conversions, compressed recordings, transcripts (the encoders of the Windows one). Its libraries are linked
# in. GPL v3 with x264 and x265 (NOTICES.md); it is a program of its own that Sora starts.
#   bash tools/mac-ci/ffmpeg.sh [out folder]      about 15 minutes; needs the Xcode tools and Homebrew
. "$(dirname "$0")/common.sh"
FFMPEG=n9.0.2                 # as on Windows (data/converter/ffmpeg.json)
X265=4.2; VPX=v1.15.0; OPUS=v1.5.2; OGG=v1.3.5; VORBIS=v1.3.7; AOM=v3.13.3
LAME=3.100; LAME_SHA=ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e
P="$W/lib-out"; mkdir -p "$P"
export PKG_CONFIG_LIBDIR="$P/lib/pkgconfig"
command -v nasm >/dev/null || brew install nasm
command -v pkg-config >/dev/null || brew install pkgconf
# A library, static, into $P.
lib() { local src="$1"; shift; echo "${src#"$W/"}"; quiet cmake -S "$src" -B "$src/_b" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$P" -DCMAKE_PREFIX_PATH="$P" -DCMAKE_OSX_DEPLOYMENT_TARGET="$MIN" \
  -DCMAKE_POLICY_VERSION_MINIMUM=3.5 -DBUILD_SHARED_LIBS=OFF "$@"; quiet cmake --build "$src/_b" -j "$JOBS"; quiet cmake --install "$src/_b"; }
# The same for a library with a configure script.
old() { local src="$1"; shift; echo "$(basename "$src")"; cd "$src"; quiet ./configure --prefix="$P" "$@"; quiet make -j "$JOBS"; quiet make install; cd "$W"; }

echo "== encoders"
cd "$W"
get https://code.videolan.org/videolan/x264.git stable x264
get https://bitbucket.org/multicoreware/x265_git.git "$X265" x265
get https://github.com/webmproject/libvpx.git "$VPX" vpx
get https://github.com/xiph/opus.git "$OPUS" opus
get https://github.com/xiph/ogg.git "$OGG" ogg
get https://github.com/xiph/vorbis.git "$VORBIS" vorbis
get https://aomedia.googlesource.com/aom "$AOM" aom
curl -fsSL "https://downloads.sourceforge.net/project/lame/lame/$LAME/lame-$LAME.tar.gz" -o lame.tgz
echo "$LAME_SHA  lame.tgz" | shasum -a 256 -c -
mkdir lame && tar -xzf lame.tgz -C lame --strip-components 1
old "$W/x264" --enable-static --enable-pic --disable-cli
lib "$W/x265/source" -DENABLE_SHARED=OFF -DENABLE_CLI=OFF
# Its target is named: this version does not know the newest macOS and would build without the fast (SIMD) code.
old "$W/vpx" --target="$([ "$ARCH" = arm64 ] && echo arm64 || echo x86_64)-darwin20-gcc" --disable-shared --enable-static --disable-examples --disable-tools --disable-docs --disable-unit-tests --enable-pic
lib "$W/opus" -DOPUS_BUILD_PROGRAMS=OFF -DOPUS_BUILD_TESTING=OFF
lib "$W/ogg" -DINSTALL_DOCS=OFF -DBUILD_TESTING=OFF
lib "$W/vorbis"
lib "$W/aom" -DENABLE_TESTS=OFF -DENABLE_EXAMPLES=OFF -DENABLE_TOOLS=OFF -DENABLE_DOCS=OFF
old "$W/lame" --disable-shared --enable-static --disable-frontend --disable-decoder

echo "== ffmpeg"
get https://github.com/FFmpeg/FFmpeg.git "$FFMPEG" ffmpeg
(cd ffmpeg && ./configure --prefix="$P" --enable-gpl --enable-version3 --disable-shared --enable-static --disable-debug --disable-doc --disable-ffplay --disable-ffprobe --disable-network \
  --disable-autodetect --enable-zlib --enable-libx264 --enable-libx265 --enable-libvpx --enable-libopus --enable-libvorbis --enable-libmp3lame --enable-libaom \
  --pkg-config-flags=--static --extra-cflags="-I$P/include" --extra-ldflags="-L$P/lib" --extra-libs="-lc++" >/dev/null || { tail -40 ffbuild/config.log; exit 1; }
  quiet make -j "$JOBS" ffmpeg)
cp ffmpeg/ffmpeg "$OUT/ffmpeg-$ARCH"
