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

rust_target="$out/rust"
validator=validator
case "$(uname -s)" in
    MINGW*|MSYS*)
        sdk=$(cygpath -m "$sdk")
        out=$(cygpath -m "$out")
        rust_target="$out/rust"
        validator=validator.exe
        # MSVC needs the OS libraries that rustc would normally link for a Rust binary.
        if ! link_log=$(CARGO_TARGET_DIR="$rust_target" cargo rustc --color never --locked --release \
            -p tonwerft-bass-bridge -- --print=native-static-libs 2>&1); then
            printf '%s\n' "$link_log" >&2
            exit 1
        fi
        printf '%s\n' "$link_log"
        native_libs=$(printf '%s\n' "$link_log" | sed -n 's/^note: native-static-libs: //p' | tr -d '\r' | tr ' ' ';')
        if [ -z "$native_libs" ]; then
            echo "rustc did not report the native libraries for the VST3 bridge" >&2
            exit 1
        fi
        set -- -A x64 "-DRUST_NATIVE_LIBS=$native_libs"
        ;;
    *)
        CARGO_TARGET_DIR="$rust_target" cargo build --locked --release -p tonwerft-bass-bridge
        set --
        ;;
esac

# Run the SDK checks outside MSBuild, which treats sample-rate diagnostics as build errors.
cmake -S forge/vst3 -B "$out/vst3" -DCMAKE_BUILD_TYPE=Release -DSMTG_RUN_VST_VALIDATOR=OFF \
    -DVST3_SDK="$sdk" -DRUST_TARGET="$rust_target" "$@"
cmake --build "$out/vst3" --config Release --target TonwerftBass validator --parallel
"$out/vst3/bin/Release/$validator" -selftest
"$out/vst3/bin/Release/$validator" "$out/vst3/VST3/Release/Forge Bass.vst3"
