#!/bin/sh
set -eu

if [ "$#" -ne 3 ]; then
    echo "Usage: $0 PATH_TO_REAPER FORGE_BASS_VST3 NEW_TEST_DIR" >&2
    exit 2
fi
reaper="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
bundle="$(cd "$(dirname "$2")" && pwd)/$(basename "$2")"
script="$(cd "$(dirname "$0")/.." && pwd)/tests/host/forge_bass_reaper.lua"
test -x "$reaper"
test -d "$bundle"
mkdir "$3"
out=$(cd "$3" && pwd)
mkdir "$out/config" "$out/plugins" "$out/xdg"
cp -R "$bundle" "$out/plugins/"
ini="$out/config/reaper.ini"
printf '[reaper]\nlinux_audio_mode=2\nvstpath=%s\nloadlastproj=0\n' "$out/plugins" > "$ini"

export XDG_CONFIG_HOME="$out/xdg" MADSYNTH_REAPER_TEST_DIR="$out"
run() {
    timeout 40 "$reaper" -newinst -cfgfile "$ini" -nosplash "$@"
}

MADSYNTH_REAPER_TEST_PHASE=create run -new "$script" > "$out/create.log" 2>&1
cat "$out/create.txt"
grep -qx PASS "$out/create.txt"
MADSYNTH_REAPER_TEST_PHASE=recall run "$out/Forge Bass.rpp" "$script" > "$out/recall.log" 2>&1
cat "$out/recall.txt"
grep -qx PASS "$out/recall.txt"
run -renderproject "$out/Forge Bass.rpp" > "$out/render.log" 2>&1
python3 - "$out/Forge Bass render.wav" <<'PY'
import math
import struct
import sys
import wave

with wave.open(sys.argv[1], "rb") as render:
    assert (render.getnchannels(), render.getsampwidth(), render.getframerate()) == (2, 2, 48000)
    assert render.getnframes() == 96000
    frames = [left for left, right in struct.iter_unpack("<hh", render.readframes(96000))]

def measure(start, end):
    segment = frames[round(start * 48000):round(end * 48000)]
    power = sum(sample * sample for sample in segment)
    assert power > 0, "The VST3 render is silent"
    difference = sum((a - b) ** 2 for a, b in zip(segment, segment[1:]))
    return math.sqrt(power / len(segment)) / 32768, math.sqrt(difference / power)

dark, bright = measure(0.18, 0.35), measure(1.05, 1.22)
assert dark[0] > 0.001 and bright[0] > 0.001, (dark, bright)
assert bright[1] > 2 * dark[1], "Cutoff automation did not audibly brighten the render"
print(f"Rendered two seconds of stereo audio. Relative high-frequency energy: {dark[1]:.4f} → {bright[1]:.4f}.")
PY
