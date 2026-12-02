# Tonwerft development guide

[Back to Tonwerft](../README.md)

## Build from source

Install Rust with rustup and use the toolchain pinned by the repository.
[Install rustup](https://rustup.rs/) · [Pinned toolchain](../rust-toolchain.toml)

- **Linux** — Install ALSA development headers, for example
  `sudo apt install libasound2-dev` on Ubuntu. Running the desktop app also
  requires a graphical session and OpenGL drivers.
- **Windows x64** — Install the Rust MSVC toolchain and Visual Studio with
  the Desktop Development with C++ workload. Use Git Bash for the shell scripts.

Run from the repository root.

```sh
rustup toolchain install --no-self-update
cargo run --locked
```

Build the release executable with `cargo build --release --locked --bin tonwerft`.

## Check the workspace

```sh
./scripts/check.sh
```

The fail-fast gate runs formatting, strict Clippy checks across workspace
targets and features, tests, documentation checks, and a build. It also
runs the headless playback suite with desktop features disabled.
[Quality gate script](../scripts/check.sh)

Tests exercise graph validation, oscillator spectra and tuning, envelope timing,
ordered control delivery, playback and routing, audio format conversion, rack
recall, and editor interactions without audio hardware. Workspace rules cover
dependency boundaries, lint exceptions, and the local Git workflow.
[Engineering rules](../AGENTS.md)

## Architecture

The desktop workbench uses eframe/egui and CPAL. Instrument graphs and DSP
can also run headlessly. The Forge Bass VST3 adapter prepares and plays the same
instrument model with the DAW’s events and audio configuration.

| Area | Responsibility |
| --- | --- |
| [Desktop entry point](../src/desktop.rs) and [app composition](../src/app.rs) | Start the native window, connect the workbench to audio, and report stream failures. |
| [Presentation](../src/presentation/) | Render the rack, node editor, and reusable controls. Own editable layout and appearance. |
| [Application](../src/application/) | Validate input and issue ordered commands. Prepare instrument signal paths for playback. |
| [Instrument model](../src/instrument/) | Own the authored graph, port contracts, and module parameters. |
| [Voice graph](../src/voice_graph/) and [DSP modules](../src/oscillator.rs) | Render prepared voices. Oscillators, envelopes, filters, and effects are independent of desktop and host APIs. |
| [Playback](../src/playback.rs) and [rack playback](../src/playback/rack.rs) | Own timed note events, active voices, rack mix, and effects processing. |
| [Native audio](../src/audio.rs) and [Linux MIDI](../src/midi.rs) | Adapt device I/O to the runtime and transfer commands and errors through bounded queues. |
| [Headless API](../src/headless.rs) and [Forge Bass bridge](../forge/vst3/bridge/) | Prepare and play instruments for non-desktop callers and the VST3 host. |

### Real-time processing

The audio callback processes prepared signal paths. Ordered commands pass
through bounded, preallocated queues. Rack control messages have a 256-entry
queue and a per-block processing budget. A queue overflow rejects the failed
update. A terminal device failure stops the stream and is surfaced by the app.

The audio clock places sequencer events on their exact step or gate frames.
Desktop key transitions retain their order within incoming batches. The
Linux ALSA MIDI worker delivers controller events to the audio thread
independently of the UI refresh rate.

The desktop uses the default output configuration. The audio adapter supports
`f32`, `f64`, `i16`, and `u16` sample formats. Sample rates range from 32 kHz
to 384 kHz. Pitch validation enforces the Nyquist limit.

### Starter instrument

The starter instrument pairs sine, saw, or pulse with a low-pass filter and
a linear ADSR. It exposes octave, detune, and smoothed output level. Waveform
changes crossfade, tuning changes ramp, and the saw and pulse use PolyBLEP
edge correction. [Oscillator implementation](../src/oscillator.rs)

Held-note pitch changes preserve oscillator phase. Release and retrigger
begin at the current envelope level. Attack and decay time changes take effect
on entry to the corresponding stage. Sustain edits ramp, and changing release
updates an active tail. [Envelope implementation](../src/envelope.rs)

### Rack persistence

The current rack format is version 7. It stores arrangements, effects,
sends, mix settings, and patch selections. The reader also accepts racks
saved in versions 2–6. [Rack format](../src/presentation/routing_sketch/rack/rack_file.rs)

### Headless playback

Load a saved instrument with `Instrument::from_json`, call
`prepare(sample_rate)` to create a player, and use `render_frame` to read stereo
samples after sending notes or starting its sequencer. Build with
`--no-default-features` for headless use. The integration suite checks captured
audio, invalid connections, and playback independence from presentation edits.
[Headless playback tests](../tests/headless_playback.rs)

## Packaging

The **Build packages** workflow runs the workspace gate on Windows x64
and Linux x86-64. It builds the Windows installer and ZIP, Linux AppImage,
and separate Forge Bass VST3 archives. CI validates Forge Bass with
Steinberg’s validator and tests Windows setup, file registration, and uninstall.
[GitHub Actions workflow](../.github/workflows/build-packages.yml)

### Linux standalone

Install `desktop-file-utils` and `curl` as well as the normal build
dependencies. The AppImage packager takes an output path in an existing
directory. `scripts/package-linux.sh` builds the tar archive.

```sh
mkdir -p dist
./scripts/package-appimage.sh dist/Tonwerft-linux-x86_64.AppImage
```

### Windows installer

The installer uses Inno Setup 6 and the Visual C++ x64 redistributable supplied
with Visual Studio. Stage the release executable as `Tonwerft.exe` alongside
`NotoSans-OFL.txt`, then run the packaging script in PowerShell and pass the
staging directory and output directory.
[Windows installer script](../scripts/package-windows-installer.ps1)

### Forge Bass VST3

Check out the Steinberg VST3 SDK at commit
`3cdf9ca5d1f5b1b21e0a86832aa4abe55607bd96` with its submodules. Use CMake
3.25 or newer, a C++17 compiler, and the pinned Rust toolchain.
[Steinberg VST3 SDK](https://github.com/steinbergmedia/vst3sdk)

```sh
./scripts/build-forge-bass.sh /path/to/vst3sdk /path/to/build
```

The optional REAPER check uses a fresh DAW profile and Dummy Audio to test
MIDI playback, cutoff automation, and session recall. It requires Linux,
REAPER, Python 3, and a graphical session.

```sh
./scripts/check-forge-reaper.sh /path/to/reaper \
  "/path/to/build/vst3/VST3/Release/Forge Bass.vst3" /tmp/forge-reaper-check
```

## Design notes and earlier prototypes

- [Modules and routing proposal](MODULES-AND-ROUTING.md)
- [Routing sketch and example signal paths](ROUTING-SKETCH.md)
- [Product direction and instrument publishing](PRODUCT-DIRECTION.md)
- [Syncussion hardware comparison](SYNCUSSION.md)
- [Early design review and verification notes](REVIEW.md)
