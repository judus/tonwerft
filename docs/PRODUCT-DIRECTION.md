# MadSynth product direction

Working notes from 2026-12-01.

## Build an instrument in MadSynth

Use MadSynth as an instrument forge. An author patches the sound graph, reviews
the generated faceplate, arranges the modules in Edit Panel, and chooses which
controls a player can use. A published instrument has a finished faceplate and
can be played with its graph hidden. Sound presets can later store different
settings for that same instrument definition.

## Give each instrument its own look

The layout generator continues to own the slots, alignment, spacing, minimum
widths, and reflow. A style supplies the faceplate finish, textures, colors,
fonts, knob caps, button styles, and display treatment. Knob and button styles
fit the existing control footprints and show their states. The control system
owns how the controls respond to input and automation.

Start with a small set of complete styles and let authors swap parts from a
curated set. An instrument sets the default style. Individual modules can
inherit that style or override selected parts. For the first visual check, fit a
dark powder-coat style and a cream enamel style to the same instrument and
inspect both at narrow and wide rack widths.

## Publish one instrument in several forms

A publishable instrument package would carry the validated graph, saved
faceplate layout, visual assets, and exposed controls. Its exposed controls need
stable IDs so that styling and label edits can coexist with saved automation.

| Form | How it runs |
| --- | --- |
| Rack instrument | MadSynth Rack loads the package directly and routes its events and audio. |
| VST3 | A plug-in bundles the package with a runtime and receives audio configuration, timed events, and automation from the DAW. It provides a playable panel and restores its state when the DAW reopens the project. |
| Standalone app | A small player application uses the same instrument and manages its own audio and MIDI devices. |

The three forms share graph preparation and playback. MadSynth already reads
`.madinstrument` files and can prepare and render them without a desktop app or
audio device. The export prototype would add host integration and packaging.
[Headless playback](../src/headless.rs) ·
[VST3 plug-in guide](https://steinbergmedia.github.io/vst3_dev_portal/pages/Tutorials/Code%2Byour%2Bfirst%2Bplug-in.html)

## First proof of concept and distribution choices

Publish one bass synth for the rack and a VST3 host. Play the same notes at
matched settings and sample rate in both, automate its cutoff in the DAW, and
reopen the project to verify that the state and automation are restored.

The suggested first release keeps authoring private and sells playable
instruments individually. A purchase could include both the rack instrument and
the VST3. A free rack player with paid instruments, a free or one-time-purchase
editor, and a one-time purchase for the complete product are still options.
Editor access, pricing, source licensing, and supported platforms are open
decisions.
