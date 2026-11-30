# Start here when you're back

## Try the patch and instrument views

The app opens the 2-XM stack in **Patch** view. Open **View → Instrument**
for its playable faceplate. **File → Examples** lists the bundled patches.
See [sketch notes](ROUTING-SKETCH.md) for the active patch controls.

## Concept to review

[Modules and routing](MODULES-AND-ROUTING.md) is a proposal, not a frozen API.

The central idea: one authored graph, several useful editing views. Instruments,
mixer channels, serial inserts, parallel sends/returns and LFO assignments can be
edited through lists, channel strips and routing/modulation tables without cables.

Keep module definitions, authored instances/connections and prepared runtime state
separate. Audio, ordered note events and modulation have different contracts.
The render callback executes prepared DSP; it does not discover or rebuild routing.
Start with acyclic routing and explicit stop/apply for topology edits. Feedback,
seamless plan replacement, latency compensation and polyphony need later contracts.

Questions worth discussing first:

1. Does this instrument/channel model match the desired tool?
2. Channel strips or routing matrix as the primary routing view?
3. MIDI input next, or two generators routed through a mixer?

## What is implemented now

One monophonic Sound Generator:

```text
ordered controls → oscillator × amplitude ADSR × smoothed output level → mono output
```

Sine/saw/square, octave, detune, attack, decay, sustain, release and output level
are connected. Filter remains disabled. No graph, mixer, LFO, preset-file format,
MIDI device input or VST code has been added.

The envelope is independent DSP, not widget behavior. Release and retrigger start
from the current amplitude. Held-note pitch changes are legato. Stage times latch
on entry; sustain edits ramp smoothly. See the main concept for exact contracts.

The old latest-state transport was removed. A single bounded ordered control
queue now preserves release/retrigger order. Overflow is explicit and stops the
native stream. Commands are still block-quantized, not sample-accurate MIDI.

## Try it

```sh
cd ~/workspace/madsynth
source "$HOME/.cargo/env"
cargo run --locked
```

- Hold a key, listen to the decay and sustain; release to hear the tail.
- Try attack around 500 ms and release around 1000 ms for obvious contours.
- Release during attack; then press the same key again while the tail is active.
- Compare the waveforms and octave/detune settings.
- Reset to Init returns all parameters to their defaults. Nothing is persisted yet.

## Verification

`./scripts/check.sh` passes: formatting, strict compiler/Clippy checks,
**25 behavior tests**, documentation and build.

Coverage includes stage timing at 32/44.1/48/96/384 kHz, early release,
retrigger, sustain/time edits, invalid settings, queue overflow and same-note
release/retrigger order, plus the previous oscillator and presentation tests.
The routing sketch also has gesture regressions for node dragging without
canvas panning and selecting a connection by clicking its cable.
These tests do not access audio hardware.

Native Linux playback was separately measured from only MadSynth's own PipeWire
stream at 48 kHz. With attack 100 ms, decay 150 ms, sustain 0.25, release 200 ms
and level -12 dB, recorded peaks were approximately 0.138 at 50 ms, 0.250 at
100 ms, 0.162 at 175 ms and 0.063 during sustain. Output settled to exact silence
after release. The app is reset to Init after this test.

Windows, a DAW host, physical MIDI input, device unplug/recovery and hard
real-time deadline/allocation instrumentation remain unverified.

Everything is local on `main`, uncommitted. No remote or pushes. Atlas and Rocket
were not changed by this work.

## Oscillator visual pass — 2026-11-27

The routing sketch oscillator now has a large normalized waveform illustration,
sine/saw/square selection, interactive pitch/phase/level knobs, and a phase-depth
ring tied to the existing cable amount. Focus oscillator frames its card. This is
presentation-only; no synthesis/routing/persistence contract changed. Other
module cards and the playable Generator retain their existing behavior.

Verified: ./scripts/check.sh passes all stages, 28 tests. New headless interaction
coverage checks bounded knob drags without canvas movement, Shift precision,
double-click reset, shape selection and connection inspection. Native window
visually inspected; final preview: /tmp/madsynth-oscillator-ready.png. Application
left open with the oscillator focused. Changes remain uncommitted on main.

## LFO and envelope UI pass — 2026-11-27

Both routing-sketch cards now match the oscillator's knob/graph treatment. LFO:
four shapes, rate/phase/depth and cable-owned depth indication. Envelope: four
ADSR knobs and an auto-scaled time diagram with a labelled illustrative sustain
hold. Focus buttons frame each card. Shared presentation helpers and scoped widget
IDs prevent separate implementations and cross-module control collisions.

Verified ./scripts/check.sh: formatting, strict Clippy, 31 tests, rustdoc and build.
Native LFO waveform/assignment interactions and both focused card layouts checked.
This remains a silent UI-only sketch; no routing, clock, DSP or persistence added.
Generator behavior remains separate. Changes are uncommitted on main.
