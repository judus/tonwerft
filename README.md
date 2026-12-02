# Tonwerft

A native Rust synthesizer workbench built with eframe/egui and CPAL. The
monophonic starter patch includes a sine/saw/pulse oscillator, low-pass filter,
amplitude ADSR and output level.

Start the design review with [the short handoff](docs/REVIEW.md), then the
[module and routing proposal](docs/MODULES-AND-ROUTING.md). The proposal covers
the broader graph, mixer, modulation and plugin design.

## Download

Open the latest successful [Build packages run](https://github.com/judus/tonwerft/actions/workflows/build-packages.yml)
and download the artifact for your OS.

| Platform | Standalone app | Forge Bass plug-in |
| --- | --- | --- |
| Windows x64 | `Tonwerft-windows-x64.zip` | `Forge-Bass-windows-x64-vst3.zip` |
| Linux x86-64 | `Tonwerft-linux-x86_64.AppImage` | `Forge-Bass-linux-x86_64-vst3.tar.gz` |

On Windows, run the optional `Tonwerft-windows-x64-setup.exe` to install Tonwerft,
set up double-click opening of `.twf` racks, and install the bundled Microsoft
Visual C++ x64 runtime if needed. Setup requires administrator permission. The ZIP
is also available. Extract it and run `Tonwerft.exe`, or pass a rack path to open it.

On Linux, make the AppImage executable and run it. See the
[Linux preview instructions](docs/LINUX-PREVIEW.md) for runtime setup.
To use Forge Bass in a DAW, extract the separate plug-in
archive and put the entire `Forge Bass.vst3` bundle in the host's
[VST3 folder](https://steinbergmedia.github.io/vst3_dev_portal/pages/Technical%2BDocumentation/Locations%2BFormat/Plugin%2BLocations.html).

## Build from source

Install Rust with [rustup](https://rustup.rs/), then run from this directory:

```sh
source "$HOME/.cargo/env"
cargo run --locked
```

The app opens in the **Rack** with **2-XM** loaded. Click an instrument's keyboard
icon to route the shared keyboard and wheels to it. Click and hold a key, or play C4 through
B4 with A W S E D F T G Y H U J. Closing the window releases the audio device.
Build a release executable with `cargo build --release --locked`. On Linux,
use `scripts/package-appimage.sh /path/to/Tonwerft-linux-x86_64.AppImage`
with `desktop-file-utils` and `curl` installed. The existing
`scripts/package-linux.sh` builds a tar archive.

## Forge Bass VST3

Forge Bass is a working example of one instrument definition running in both
the Tonwerft rack and a DAW. The bundle has the rack faceplate definition and
two Tonwerft patches in `Contents/Resources`. Open the definition with
**Rack → Add Instrument…** and choose **Open Patch File…** from the instrument’s
settings menu to load either patch. A DAW can use its standard plug-in controls to play the same
engine, automate **Filter cutoff**, and save the cutoff with the DAW project.

Build with the [Steinberg VST3 SDK](https://github.com/steinbergmedia/vst3sdk)
at commit `3cdf9ca5d1f5b1b21e0a86832aa4abe55607bd96` and its submodules,
CMake 3.25 or newer, C++17 and the pinned Rust toolchain. On Windows, use Git Bash
and Visual Studio with the Desktop Development with C++ workload.

```sh
scripts/build-forge-bass.sh /path/to/vst3sdk /path/to/build
scripts/check-forge-reaper.sh /path/to/reaper "/path/to/build/vst3/VST3/Release/Forge Bass.vst3" /tmp/forge-reaper-check
```

The build runs Steinberg's validator. The optional REAPER test uses a new DAW
profile on the current display, renders using Dummy Audio and checks MIDI,
cutoff automation and session recall. It requires Linux, REAPER and Python 3.

## Instruments

Choose **File → New Instrument** to start with an empty canvas. Use
**Edit → Add Module** to place modules and drag between their ports to connect
them. The editor toolbar's view icon switches between the module graph and
the front panel. Drag module headings in the front panel to rearrange it. **Edit → Undo** and
**Redo** cover cable, module, faceplate, and appearance edits for the open draft.
The inspector shows instrument and module appearance settings, or the route
and amount for a selected cable.

**Save Instrument** writes the modules, settings, wiring and panel layout to a
`.twi` file and returns to the rack. Use **Rack → Add Instrument…**
to open a saved file or **Saved This Session** to add one you just saved.
Each instrument header has a power button and a gear menu with
**Edit Instrument…** and **Remove from Rack**. Saving an instrument updates every slot that uses it.
Removing a slot leaves its instrument file on disk.

Drag an instrument by its header to move it up or down in the rack.
**File → Save Rack…** saves the current device order, power states, mixer settings,
and sequencer destinations to a `.twf` file. **File → Open Rack…** replaces the current rack
after all its instruments and patches load successfully. Built-in instruments
travel with the rack. File-backed instruments stay linked to their
`.twi` definitions.

## Instrument patches

Click the **PATCH** display to open a dropdown of **Factory** and **User**
patches for the instrument. The pencil edits the selected user patch’s name in
place. Press **Enter** to confirm or **Esc** to cancel. Racks keep their links to
renamed patches. The reset arrow recalls the instrument’s authored defaults
for that slot.

Use **Save Patch As…** in the instrument menu to save the current sound to the
user library. **Save Patch** updates a writable patch. Each rack slot can play a
different patch of the same instrument.

2-XM, the PRO-800-inspired synth, and Syncussion each ship with a small
read-only factory bank. Their default finishes are Flight Deck, Lab Terminal,
and Field Unit. Change **Finish** in the instrument or module inspector to
pick a palette or inherit its parent’s appearance.

User patches live
under `tonwerft/patches/<instrument-id>/` in the user data directory. On Linux,
that directory is `$XDG_DATA_HOME` or `~/.local/share`. Renaming or moving
an instrument preserves its library. **Open Patch File…** and **Export Patch
File…** support separate `.twp` files for sharing and earlier projects.

Save the rack to recall each slot's patch and any sound changes made in the
rack. Factory and user selections use library references. To move a project
with all of its instruments and sounds, use **File → Export Portable Rack…**.
The exported rack embeds instrument definitions and the effective sound of each
slot, including named patch selections and live edits. Open it with **Open
Rack…**. Patch settings
include module controls, modulation amounts, voicing, keyboard mode, and
sequencer patterns. The instrument definition owns the connections and panel
layout. A patch must match the instrument's circuit.

**Rack → Examples** adds playable examples, including **2-XM voice** and
**Bass + Kick jam**. Press **Play** on that device, then select **2-XM** and play
the virtual keyboard over the sequence. Choose a destination in the **Bass** or **Kick** selector to send
that lane to another keyboard instrument. The **Step sequencer** example is
a source-only device for building your own rack routing. See the [routing
notes](docs/ROUTING-SKETCH.md) for signal flow.

## Rack sequencer

The **Rack Sequencer** has a single BPM setting and Play/Stop. Add melodic
or fixed-note drum tracks and choose an instrument for each track. Each
track has four 16-step patterns (A–D). Select a pattern to cue it for the
next bar, or use **Chain** to choose the sequence of bars for that track.
The rack saves the tempo, patterns, chains, and destinations.

**Rack → Examples → Add Transport Demo** creates Syncussion and bass tracks
and targets 2-XM for live playing. Play the rack to hear both sequenced
instruments while the keyboard or MIDI controller plays the live part.

## Rack mixer

Open **View → Mixer** to balance the instruments while they play. Each audio
device has a level fader, stereo balance, mute and solo. Muted channels keep
their notes and sequencers running. A source-only sequencer sends notes to the
destination’s channel strip. The stereo master has its own fader, peak meters
and a clip indicator.

## Stereo effects

Use **Edit → Add Module** to add **Stereo Delay** or **Stereo Reverb** inside an
instrument. Connect the stereo mixer or Level / pan through the effect to
Master output. You can chain both effects. Their settings are recalled with
the instrument and its patches.

Use **Rack → Add Effect** for a rack insert. Pick an instrument channel or
**Master** in the card’s **Insert on** selector. Effects on the same destination
run in rack effect order. Channel inserts run before the channel fader, and
master inserts run before the master fader. Pick **Shared Return** on one
effect to feed it from the mixer’s post-fader **SEND** sliders. The return
has its own stereo meter and fader, and contributes only the wet signal.
Channel meters show each channel's post-fader stereo level. Rack effects pair side by side
when there is room and stack in narrower windows. The power button bypasses
the effect while passing the original audio.

**File → Export Stereo WAV…** renders the rack transport offline at 48 kHz,
16-bit stereo PCM. Choose a bar range starting from bar 1 and the time to leave
for release and effect tails. Export uses the saved patterns and the current
mixer. The live keyboard is available for playing along in real time.

Rack format version 7 saves the arrangement, effects, and sends alongside
the mixer and patch selections. Racks saved in versions 2–6 still open.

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
`all`/`pedantic` findings are errors. Unsafe code is forbidden in Tonwerft.
Selected restriction lints reject unchecked unwrap/expect, explicit panics,
unfinished placeholders, debug macros, console printing and forced process exit.
Lint exceptions must be narrow and justified; conflicting restriction or
experimental nursery groups are not enabled wholesale.

The Rust toolchain and dependency lockfile are pinned. Tests run without audio
hardware and cover oscillator spectra/tuning, ADSR stage timing and edits,
release/retrigger, command validation/overflow, stereo/sample-format conversion,
draft reset and keyboard interaction. Native Linux playback is checked
separately using only Tonwerft's own PipeWire stream. Windows output remains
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
