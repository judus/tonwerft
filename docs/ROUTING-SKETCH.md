# Routing UI sketch

Build a monophonic instrument from modules, or play the two sequenced voices in the Bass + Kick jam.

The user wants reusable small modules connected in unconventional ways, including
operator modulation and keyboards controlling parameters other than pitch.
This sketch explores a cable canvas as the main authoring surface.

## Starter patch

```text
Keyboard note → Note to pitch → Saw oscillator → Low-pass → Level / pan → Master output
Keyboard gate → ADSR envelope ────────────────────────────→ Level / pan envelope input
Keyboard Pitch Bend → Oscillator Pitch Offset (±2 semitones)
Keyboard Mod Wheel (CC 1) → Low-pass Cutoff Offset (0 to +2 octaves)
LFO at 0.8 Hz → the same Cutoff Offset input (±1 octave at full Depth)
```

The keyboard's note determines the oscillator pitch. Pressing the key triggers
the amplitude envelope. Releasing the key starts its release stage.
The two wheel outputs use MIDI names so they match the keyboard controls.
Pitch Bend is bipolar and Mod Wheel is unipolar. Both can connect to any
compatible control input through the same cable picker.
Use **Rack → Examples → Starter instrument** to load this layout.
Click and hold a key on the virtual keyboard, or use A W S E D F T G Y H U J
for C4 through B4. Hold a computer key while moving the on-screen wheels.
Pitch Bend returns to centre on release. Mod Wheel retains its position.
The filter's **Cutoff** knob sets the base frequency from 20 Hz to 20 kHz.
**Resonance** raises a peak near that frequency. The starter's Mod Wheel cable
moves the cutoff and peak up to two octaves. The LFO sweeps around that new
centre. Its waveform, Rate, Phase and Depth controls are live. Select the LFO's
cable to adjust the sweep range in octaves. Both offsets are summed and the
resulting cutoff is limited to the audio device's supported range.

The starter connects one oscillator to a two-pole low-pass filter, an
ADSR-controlled Level / pan stage at centre, and Master output. The same Keyboard supplies the gate, note and wheel signals.
Without a pitch cable, the oscillator's Pitch knob supplies its base frequency.
Start Phase sets where the oscillator begins on the next note played from
silence. Held notes and overlapping release tails keep their phase continuous.
The keyboard is disabled when a required connection is missing or the selected
output path uses modules outside this playback profile. Audition uses the shared
oscillator, envelope, controller and audio host.

**Rack → Examples → Modulation study** opens the original example. Its note mapping
drives LFO rate, the envelope scales LFO depth, and the LFO offsets oscillator
phase.

## 2-XM voice

The default **2-XM stack** has two separately editable layers, **XM 1** and
**XM 2**. The keyboard plays both together and their **Level / pan** modules
feed the Stereo mixer. The first layer is brighter and uses a sync sweep.
The second has a softer filter, slower attack, longer release and its own
tuning. With **Stack** selected, every note plays both layers. Choose **Split**
to play XM 1 below the split and XM 2 from the split note up. The default
split is C4. Play the lower octave with **Z X C V B N M** and the upper octave
with **A W S E D F T G Y H U J**. The **Voices** limit applies across both
halves of the keyboard.

Use **Rack → Examples → 2-XM voice** to add the single-layer version or
**File → New Instrument** to start from an empty canvas.

- Both oscillators blend saw and pulse in **Mix** mode. Pulse width,
  transpose and fine tune are editable on each card. The shared **Glide**
  knob sets portamento between held notes.
- The saw oscillator drives hard sync on the pulse oscillator. The pitch
  envelope sweeps up to **+24 st** in 12 ms and falls over 450 ms. Toggle
  **Sync** on the pulse card to compare the timbre sweep with the pitch sweep.
- The LFO sweeps pulse width, and the pitch envelope also opens the filter.
  Select an offset cable to set its amount in semitones, percentage points or
  octaves, according to the destination.
- The mixer sums both oscillators and white noise. Noise starts at zero on
  **Input 3 Gain**. On the **Filter**, sweep **LP ↔ HP** through notch or
  select **Band Pass**. The amplitude envelope, **Level** and **Pan** shape
  the final stereo output.

The **Voices** slider above the keyboard sets the instrument's limit from
1 to 16. The default is 8. At 1, the last-held note takes priority and glide
works between held keys. In polyphonic mode, held notes and release tails
share the limit, with priority given to the newest keys.

**Save Instrument** stores the keyboard layout, voice count, modules, controls and connections.

## Pulse width modulation

Open **Rack → Examples → Pulse width modulation** and hold a key. **Pulse Width**
sets the high portion of the oscillator cycle from 10% to 90%. At 50% the
shape is a square, and the display shows the width set by the knob.

An LFO is already wired to the **Pulse Width** socket. The example uses a
50% base width and a cable amount of 30 percentage points, so the width
sweeps between 20% and 80% at full LFO depth. Change LFO Rate to hear it
speed up or slow down, or select its cable and set the amount to zero to
hear the fixed-width tone. The same LFO can also feed filter cutoff with
its own cable amount.

## Bass + Kick jam

Choose **Rack → Examples → Bass + Kick jam**. Press **Play** in the step sequencer to
hear the bass line and a kick on steps 1, 5, 9 and 13. Both tracks use the same
16-step audio clock. The highlighted column shows the current step. Drag a
bass fader to change its pitch. Each fader moves in semitones from C1 to C3
and displays its note. The **Bass on/off** row toggles each step and retains its
pitch. Step edits take effect the next time that step starts. **Stop** releases
the envelopes and resets the transport to step 1 for the next play.

```text
Sequencer bass note → Note to pitch → Bass oscillator → Low-pass → Bass level
Sequencer bass gate → Bass ADSR ──────────────────────────────────→ Bass level
Sequencer kick gate → Pitch Sweep → Sine oscillator ──────────────→ Kick level
                    └→ Kick ADSR ────────────────────────────────→ Kick level
Bass level + Kick level → Stereo mixer → Master output
```

Try the bass Cutoff, Resonance and Mod Wheel while the sequence runs. Use the
**Start**, **End** and **Time** knobs on the **Pitch Sweep** card to change the
kick. It starts at 120 Hz and falls to 45 Hz over 40 ms by default.
Saving the patch includes the tempo, steps and sweep settings.

## What works in the sketch

- Drag between compatible sockets in either direction. The oscillator's Pitch and
  Phase and the LFO's Rate and Depth knobs have sockets that address the same
  inputs as the card edge ports.
- Drop a socket drag onto empty canvas, or click a socket, to pick a compatible
  port on an existing module or create and connect a compatible new module. Each
  ordinary input takes one connection. Pink modulation inputs accept several
  sources with individual cable amounts. Escape closes the picker.
- Choose **Edit → Add Module** and click the canvas to place an unconnected module.
  Each instance has independent controls.
- Right-click a module to delete it and its attached cables, or right-click a
  cable to disconnect it without deleting the modules.
- Drag a rectangle from empty canvas to select the modules it touches. Drag a
  selected header to move the selection together; cables follow their ports.
- Scroll over the canvas to zoom around the pointer. Middle-drag empty canvas to
  pan, or choose **View → Fit View** to frame the patch.
- Edit module settings on their cards. Hover a card's header for its description,
  or right-click it to focus it.
- Select a cable or click its assignment strip to show its route and amount in
  the routing toolbar. Right-click the cable to select either connected module.
- **Save Instrument** writes a local `.madinstrument` JSON file with the module
  settings, positions, connections, modulation amounts and front-panel layout.
  **Rack → Add Instrument…** validates and adds a slot for a saved instrument.
- Open a device's **Edit Instrument** to access its graph and front-panel layout.
  Save to update the rack or return to the rack and discard the draft.
- **Rack → Examples → Sound Lab routing** adds a three-layer one-shot sketch
  inspired by Atlas Sound Lab. Inspect **Shared effects** to find two LFOs
  connected to its Echo Mix input.

Port labels and colours distinguish note values, gate, control and audio.
The Note to pitch module converts notes to Hz. The oscillator and envelope
controls affect the playable path. The LFO runs on the audio clock and keeps
its phase across notes and wheel movements.

## Playback scope

Keyboard and sequencer voices use the same mono audio graph. Each voice supports
up to 32 connected oscillator, low-pass, mono mixer and LFO stages, followed
by one amplitude envelope and output stage. The compiler rejects audio cycles. The
rack renders each powered device independently and sums their stereo outputs.
Select a powered
keyboard instrument for the virtual keys while sequencers continue running.
The Bass and Kick selectors can each feed a keyboard instrument in the rack
or keep the lane wired inside the current instrument. A rack device's Level
sets its contribution to the stereo master. The playable LFO uses its own
Rate and Depth knobs.

## MIDI integration

The Linux ALSA adapter owns port discovery, one device and channel, and USB
input lifetimes. The audio thread schedules note and performance events on the
render clock. The rack can pin the MIDI destination by device ID or follow the
virtual keyboard target. Changing the MIDI destination releases its held notes
and applies the current hardware wheel positions to the new target.

Velocity scales each note's voice level, including its release. Sustain belongs
to the external keyboard source and defers its note-offs until pedal-up.
Disconnecting releases its notes and restores the virtual wheel values.
Sequenced voices and the virtual keyboard have their own note ownership.

MIDI Learn routes CC messages to the authored controls on the application thread.
The adapter keeps the latest position and preserves button presses between UI
frames. Right-click on a module control to arm that specific parameter.
Rack files preserve bindings by rack slot, module name and parameter. Pitch bend,
modulation and sustain keep their direct performance inputs.

## Review questions

- Can you follow each route and distinguish note, gate, control and audio?
- Are the port labels and units understandable on the canvas?
- Does selecting a cable make connection amounts discoverable enough?
- Is this node density readable, and how should groups/subpatches handle larger patches?

## Verification

Headless pointer tests cover direct knob editing, independent module dragging,
and cable selection. The desktop check confirms that selecting a cable exposes
its amount in the toolbar and the canvas spans the window.

## Oscillator visual treatment — 2026-11-27

Only the oscillator card receives this visual pass. It has a normalized two-cycle
shape display, sine/saw/square selection, and pitch/phase/level knobs. Drag knobs
vertically, hold Shift for precision, or double-click to reset. The phase control
changes the illustrated shape's offset; pitch and level show parameter readouts.
The normalized illustration is not an audio oscilloscope and has no time animation.

The blue phase ring uses the existing LFO→phase cable amount; its clickable
assignment strip selects that cable. There is no duplicate
modulation state. **View → Focus → Oscillator** frames the large card. **View → Fit View**
frames the whole patch.

No DSP, application commands, save formats or audio routing changed. The playable
Generator remains separate. UI state is session-only, not a future public graph
contract. The application gate passes 28 tests, including new interaction tests for
knob bounds and gesture ownership, Shift precision, double-click reset, waveform
selection and connection inspection.

## LFO and envelope visual treatment — 2026-11-27

The LFO card offers sine/triangle/saw/square selectors and rate, phase and depth
knobs. Its bipolar two-cycle graph reflects shape, phase and depth. The displayed
time span follows the rate (0.05–20 Hz). The audio clock runs independently of
the illustration. The blue depth ring reads the existing envelope→depth cable amount. The
assignment strip selects the same cable.

The envelope card offers attack/decay/sustain/release knobs and a proportional,
automatically scaled ADSR time diagram. Attack and decay cover 1–5000 ms, sustain
0–100%, and release 1–10000 ms. A labelled 250 ms sustain hold is used only to
illustrate the sustained stage before release. Graph points indicate stage
boundaries; edit the values with the knobs. The assignment strip selects the
keyboard→gate connection. No gate processing, playback or graph execution exists.

The **View → Focus** menu frames supported module types. All knobs share the same widget and interaction
rules; card-specific UI IDs keep similarly named controls independent. Card
chrome, plots, shape illustrations and connection strips share presentation
primitives with the oscillator. The expanded default layout keeps cards apart.

Verified: the complete ./scripts/check.sh gate passes with 31 tests. New headless
interaction tests cover LFO/oscillator control isolation, envelope knob ownership,
and correct connection selection on all three assignment strips. Native visual
inspection included changing the LFO to triangle and opening its depth assignment.
Snapshots: /tmp/madsynth-lfo-triangle.png and /tmp/madsynth-envelope-ready.png.
All preview state stays session-only. Application, audio, DSP and save contracts
are unchanged. Local changes remain uncommitted on main.
