#!/bin/bash
# speech-<arch>: Meeting transcripts (speech.cpp, the engine of the Windows one); llama-completion-<arch>: their summaries.
# Metal on Apple silicon; the processor (AVX2) on Intel, whose graphics these engines do not support well.
#   bash tools/mac-ci/meeting.sh [out folder]     about 10 minutes; needs the Xcode tools
. "$(dirname "$0")/common.sh"
SPEECH=v0.11.2; LLAMA=b12318  # as in src/local_ai.rs
[ "$ARCH" = arm64 ] && CPU="-DGGML_METAL=ON -DGGML_METAL_EMBED_LIBRARY=ON" || CPU="-DGGML_METAL=OFF -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON"

cd "$W"
echo "== meeting engines"
get https://github.com/nyosegawa/speech.cpp.git "$SPEECH" speech
git -C speech submodule update -q --init --recursive --depth 1
get https://github.com/ggml-org/llama.cpp.git "$LLAMA" llama
COMMON="-DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_DEPLOYMENT_TARGET=$MIN -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=OFF -DGGML_OPENMP=OFF $CPU"
quiet cmake -S speech -B sb $COMMON
quiet cmake --build sb --target speech-cli -j "$JOBS"
cp "$(find sb -type f -name speech -perm -u+x | head -1)" "$OUT/speech-$ARCH"
quiet cmake -S llama -B lb $COMMON -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_SERVER=OFF -DLLAMA_BUILD_EXAMPLES=OFF
quiet cmake --build lb --target llama-completion -j "$JOBS"
cp lb/bin/llama-completion "$OUT/llama-completion-$ARCH"
