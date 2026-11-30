# MadSynth

A native Rust synthesizer workbench built with eframe/egui and CPAL. The
monophonic starter patch includes a sine/saw/pulse oscillator, low-pass filter,
amplitude ADSR and output level.

Start the design review with [the short handoff](docs/REVIEW.md), then the
[module and routing proposal](docs/MODULES-AND-ROUTING.md). The proposal covers
the broader graph, mixer, modulation and plugin design.

## Run

Install Rust with [rustup](https://rustup.rs/), then run from this directory:

```sh
source "$HOME/.cargo/env"
cargo run --locked
```

The app opens in the **Rack** with **2-XM** loaded. Click a device name to select
it for the shared keyboard and wheels. Click and hold a key, or play C4 through
B4 with A W S E D F T G Y H U J. Closing the window releases the audio device.
Build a release executable with `cargo build --release --locked`.

## Instruments

Choose **File → New Instrument** to start with an empty canvas. Use
**Edit → Add Module** to place modules and drag between their ports to connect
them. **Front Panel** shows the generated controls and lets you rearrange
modules by dragging their headings.

**Save Instrument** writes the modules, settings, wiring and panel layout to a
`.madinstrument` file and returns to the rack. Use **Rack → Add Instrument…**
to open a saved file or **Saved This Session** to add one you just saved.
Each device header has **Edit Instrument**, power, and a **...** menu with
**Remove from Rack**. Saving an instrument updates every slot that uses it.
Removing a slot leaves its instrument file on disk.

Drag an instrument by its header to move it up or down in the rack.
**File → Save Rack…** saves the current device order and individual power
states, mixer settings and sequencer destinations to a `.madrack` file. **File → Open Rack…** replaces the current rack
after all its instruments load successfully. Built-in instruments and their
current settings travel with the rack. File-backed instruments stay linked to
their `.madinstrument` files, so save their settings with **Edit Instrument →
Save Instrument**.

**Rack → Examples** adds playable examples, including **2-XM voice** and
**Bass + Kick jam**. Press **Play** on that device, then select **2-XM** and play
the virtual keyboard over the sequence. Choose a destination in the **Bass** or **Kick** selector to send
that lane to another keyboard instrument. The **Step sequencer** example is
a source-only device for building your own rack routing. See the [routing
notes](docs/ROUTING-SKETCH.md) for signal flow.

## Rack mixer

Open **View → Mixer** to balance the instruments while they play. Each audio
device has a level fader, stereo balance, mute and solo. Muted channels keep
their notes and sequencers running. A source-only sequencer sends notes to the
destination’s channel strip. The stereo master has its own fader, peak meters
and a clip indicator.

The mixer is saved in rack format version 2. Instrument files use their
existing format.

[Syncussion reference notes](docs/SYNCUSSION.md)

## USB MIDI on Linux

Connect a controller, pick its performance port in the **MIDI** menu, then
select a playable instrument in the rack. For the Oxygen Pro 49, choose
**Oxygen Pro 49 USB MIDI** and set the channel to match the keyboard. The
initial channel is 1.

Under **MIDI → Destination**, pick **Follow selection** or pin the controller
to a rack instrument. The virtual keyboard continues to follow the selected
instrument. A powered-off pinned instrument stays assigned and silent.

Strike velocity sets each note's level. A sustain pedal (CC 64) holds released
MIDI keys until the pedal comes up. Pitch bend and the modulation wheel use the
Keyboard node's patch cables. Changing the MIDI destination or disconnecting
releases its held notes while other inputs and sequences keep playing.

Right-click a synth knob or switch and choose **MIDI Learn…**, then move the
hardware control to assign it. Faders set a knob position. A MIDI CC button
press selects a waveform or filter mode, or toggles sync. **MIDI → MIDI Learn**
also lists the assignments. Save the rack to keep its destination and bindings.
Mod wheel (CC 1) and sustain (CC 64) keep their dedicated functions.

## Current generator

- Sine, saw and pulse; octave -3..+3; detune -50..+50 cents.
- Attack 1..5000 ms, decay 1..5000 ms, sustain 0..1, release 1..10000 ms.
- Output level -60..0 dB with smoothing.
- Linear ADSR; release/retrigger starts from the current amplitude without a jump.
- Held-note pitch changes are legato and preserve oscillator phase.
- Attack and decay edits take effect on the next entry into their stage.
  Sustain edits while sustaining ramp over 5 ms. Release edits adjust an active
  tail from its current level, with a short fade when turned to minimum.

Waveform changes crossfade and tuning changes ramp over about 5 ms. Saw and
pulse use PolyBLEP edge correction to suppress aliasing, not to guarantee zero
aliasing. See the [Faust oscillator reference](https://faustlibraries.grame.fr/libs/oscillators/).
The starter instrument uses a low-pass filter. Plugin hosting remains future work.

## Boundaries and processing

- `src/main.rs`: desktop startup.
- `src/app.rs`: composition root and stream-failure handling.
- `src/application.rs`: atomic input validation and ordered command output port.
- `src/instrument/`: musical graph, module parameters and port definitions.
- `src/application/audition.rs`: prepares the active instrument signal paths.
- `src/headless.rs`: prepares and renders saved instruments without a desktop or audio device.
- `src/voice_graph/`: renders the prepared oscillator, filter and mono mixer stages.
- `src/playback.rs`: renders keyboard or sequencer playback under one audio clock.
- `src/generator.rs`: Sound Generator composition and shared musical values.
- `src/oscillator.rs`: oscillator settings, phase, tuning and waveform DSP.
- `src/envelope.rs`: validated ADSR settings and envelope state machine.
- `src/filter.rs`: smoothed resonant multimode filter.
- `src/audio.rs`: native stream, bounded control/error queues and sample conversion.
- `src/presentation/`: workbench, theme and reusable visual controls.

The generator, oscillator and envelope do not depend on GUI, device or plugin
APIs. The render callback owns playback and the active voices. Controls travel through one
preallocated 256-entry SPSC queue. The callback processes at most 256 controls
per block, preserving release/retrigger order without locks or allocation in our
render path. There is no latest-state fallback or duplicate parameter route.

The audio clock stamps sequencer events at the exact step or gate frame.
The desktop sends ordered keyboard transitions for the earliest available
output buffer. Events that arrive together still reach distinct sample
frames, because desktop input batches carry order but have no individual
source timestamps. On Linux, the ALSA worker sends USB MIDI events directly to
the audio thread for the next available output block, independently of the
window's refresh rate. The sequencer retains its sample-clock scheduling.

Queue overflow returns an error without committing the failed application
update. The app stops the stream and shows the error. A terminal backend failure
is retained through a bounded error queue; rendering goes silent and the UI
stops the stream. Neither failure automatically reconnects. Losing focus sends
a normal note release through ADSR.

The host uses the default output device/configuration. Supported rates are
32–384 kHz; formats are f32, f64, i16 and u16. Unsupported configurations fail
explicitly. Tuned pitches at or above Nyquist are rejected before publishing.
Mono samples are copied to all device output channels.

## Headless playback

The library loads a saved instrument with `Instrument::from_json`. Call
`prepare(sample_rate)` to create an independent player, send notes or start
the authored sequencer, and read stereo samples with `render_frame`.
The desktop uses the same graph and preparation code. Headless builds use
`--no-default-features`.

The separate integration suite compares rendered audio against samples
captured before the extraction, covers invalid connections, and checks that
editing an instrument's presentation leaves its audio identical.

## Quality gate

```sh
./scripts/check.sh
```

One fail-fast gate runs rustfmt, compiler/Clippy checks for all workspace targets
and features, Cargo tests, documentation checks and a build. Warnings and Clippy
`all`/`pedantic` findings are errors. Unsafe code is forbidden in MadSynth.
Selected restriction lints reject unchecked unwrap/expect, explicit panics,
unfinished placeholders, debug macros, console printing and forced process exit.
Lint exceptions must be narrow and justified; conflicting restriction or
experimental nursery groups are not enabled wholesale.

The Rust toolchain and dependency lockfile are pinned. Tests run without audio
hardware and cover oscillator spectra/tuning, ADSR stage timing and edits,
release/retrigger, command validation/overflow, stereo/sample-format conversion,
draft reset and keyboard interaction. Native Linux playback is checked
separately using only MadSynth's own PipeWire stream. Windows output remains
unverified. No vulnerability audit, coverage threshold, platform CI or automatic
real-time allocation instrumentation is configured yet. These checks do not
prove architectural boundaries automatically.

Linux needs a desktop session, OpenGL drivers and ALSA headers
(`sudo apt install libasound2-dev`). Windows builds need Rust's platform linker
tools. eframe provides the current native window; a future VST editor integration
still needs an explicit host adapter decision.

## Git

Local repository on `main`. Leave changes uncommitted until Julien requests a
commit. No remote or pushing without authorization.
