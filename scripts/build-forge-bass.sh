#!/bin/sh
set -eu

if [ "$#" -ne 2 ]; then
    echo "Usage: $0 VST3_SDK BUILD_DIR" >&2
    exit 2
fi
sdk=$(cd "$1" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
cd "$(dirname "$0")/.."

cargo build --locked --release -p madsynth-bass-bridge --target-dir "$out/rust"
cmake -S forge/vst3 -B "$out/vst3" -DCMAKE_BUILD_TYPE=Release     -DVST3_SDK="$sdk" -DRUST_TARGET="$out/rust"
cmake --build "$out/vst3" --config Release --target MadSynthBass --parallel
