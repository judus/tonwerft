# MadSynth modules and routing

Status: proposal for Julien's review. The later 2026-11-27 UI direction explores
lower-level modules on a cable canvas; see [the visual sketch](ROUTING-SKETCH.md).
The instrument/channel views below remain proposals, not settled UI constraints.

This document defines a direction, not an
implemented graph API. The current deliverable is one monophonic sound generator
with oscillator, ADSR and level. No mixer, LFO, effects graph or plugin host is
implemented by this slice.

## Musical model

An instrument produces sound from note events. It can contain an oscillator and
amplitude envelope without making users patch those internals manually. Several
instrument instances can feed mixer channels. Channels can have serial inserts,
parallel sends, returns and a master output. LFOs are independent modulation
sources. None of this requires a cable-based interface.

Example:

```text
Keyboard events ──> Generator A ──> Channel 1 ──> EQ ──> Compressor ──┐
                                                              Master ──> Output
Keyboard events ──> Generator B ──> Channel 2 ──> Chorus ────────────┘
                                     │
                                     └── Send gain ──> Reverb ──> Return ──> Master

LFO 1 ──> Channel 2 pan parameter (depth + mapping)
LFO 2 ──> Generator A pitch parameter (depth + mapping)
```

Connections are authored routing, not permanent ownership. Creating an instrument
may create a channel and connect it by default. Afterwards the user can layer
several instruments into one channel or split a signal into parallel branches.
Parallel routing does not imply parallel execution on CPU threads.

The current generator is a composite DSP system: oscillator × amplitude envelope
× output level. It remains a useful instrument when the graph arrives. Generic
module machinery should be introduced around real requirements, not as an empty
framework now.

## Three layers with distinct ownership

| Layer | Owns | Must not own |
| --- | --- | --- |
| Module definition | Stable type ID, port descriptors, parameter descriptors, processor factory | Instance state, GUI widgets, audio devices |
| Authored patch | Module instances, values, explicit connections, optional layout metadata | Native streams, pointers, prepared buffers |
| Prepared runtime | Resolved processors, buffers, schedules, active DSP state | Editor widgets, patch file I/O, graph discovery in callbacks |

The application owns editing transactions, validation and preparation requests.
Standalone and plugin adapters supply audio configuration and event timing.
Presentation edits the application model. DSP depends on neither host nor UI.

A definition describes a type such as Sound Generator, Gain, Mixer Channel or
LFO. An instance has its own stable ID, parameters and lifecycle. Two generators
share their definition and code, never their oscillator or envelope state.
Labels are editable display text, not reference identities. Ports and parameters
have stable semantic IDs within their module type (for example `note_in`,
`audio_out`, `oscillator.detune`, `envelope.attack`). Connections reference
instance ID plus port/parameter ID. Changing a label cannot break routing.

## One authored graph

Store module instances and explicit typed edges as the authoritative patch.
The UI can present this as channel strips, an ordered insert list, a routing
matrix, send controls and a modulation table. These are projections of the same
graph, not independently stored routing implementations.

Inserting an effect between two processors is one transaction: create the
instance and replace the connecting edge with the two new edges. An ordered
insert list is derived from that chain. Visual grouping is metadata only.
Channel templates may create several nodes, but cannot hide a second execution
path from validation or preparation.

An early UI could expose:

- Instrument list: generator instances and their note source/output assignment.
- Channel strips: gain, pan, insert chain and sends.
- Routing matrix: explicit source → destination connections.
- Modulation table: source, destination parameter, depth and enabled state.

A module's internals can be layered DSP components without being exposed as a
nested patch graph. User-authored composite modules are a later feature.

## Typed connection contracts

### Audio

Audio ports describe channel layout. First graph slice: mono and stereo at the
host's sample rate. One incoming edge per ordinary input; fan-out is allowed.
Fan-in requires an explicit mixer/sum module. Stereo conversion is an explicit
operation, not an inferred fallback. A mixer owns summation and per-input gains.
It must not silently normalize by connection count or insert a limiter.

For example, doubling identical full-level branches can clip the output. That is
visible authoring behavior, with meters and explicit gain/limiter modules as
possible tools. It does not justify undocumented gain changes.

Serial inserts, sends and returns are ordinary audio nodes and edges. A send
has an explicit gain and a pre/post-fader source point. Initial implementation
should choose one supported send position visibly rather than infer it.

### Note and gate events

Instrument event inputs consume ordered note-on/off events. A future MIDI/plugin
adapter must supply offsets within the processing block. Ordering at equal
offsets is deterministic. An instrument's mono/polyphony policy and voice
allocation are separate from channel mixing.

The current desktop UI sends ordered control snapshots through a bounded SPSC
queue. It preserves release/retrigger order but applies commands at audio-block
boundaries: it does not provide sample-accurate MIDI timing. Extremely short
presses entirely between callbacks may have no rendered duration. This explicit
limitation must be replaced by a timed event contract when MIDI/plugin input is
implemented; do not retain a second legacy event route.

### Modulation

Modulation ports describe polarity, rate and scope. An LFO can offer a bipolar
signal (-1 to +1); an envelope can offer unipolar output (0 to 1). Conversion and
range mapping are explicit. Modulation rate and interpolation are part of the
source/destination contract, not an accident of GUI frame rate.

A modulation connection targets a declared modulatable continuous parameter,
not any arbitrary field or graph operation. Several connections can target one
parameter. Proposed initial rule in normalized parameter space:

```text
effective = clamp(base + sum(depth × source), 0, 1)
```

Depth is signed and bounded; the parameter descriptor defines conversion from
normalized space to authored units (for example logarithmic Hz or linear gain).
The clamp is deliberate modulation saturation, not a way to conceal invalid
persisted values. Base values are validated independently at the boundary.

Enumerations, bypass switches and routing edits are not continuous modulation
destinations in the first implementation. Waveform selection remains an explicit
parameter command until a discrete modulation contract is defined.

An instrument-wide LFO and a per-voice LFO are distinct scopes. The initial LFO
would be instrument-wide; per-voice modulators require voice-lifecycle ownership.
No implicit duplication or shared per-voice mutable state.

## Validation before processing

A patch transaction must validate all references, type/port compatibility,
parameter ranges, input cardinality, output reachability and the complete audio
plus modulation dependency graph. Reject accidental feedback cycles. Later
feedback requires an explicit delay-bearing contract and a scheduler that
supports it; a connection must not secretly introduce one.

Preparation checks the host's sample rate, channel layout and block bounds,
resolves IDs, instantiates processors, allocates buffers and calculates a
stable processing schedule outside the render callback. The first executor
should be serial and deterministic even when the authored graph has branches.

A host block larger than the prepared internal block can be processed in bounded
chunks with correctly translated event offsets; it must not trigger allocation
or drop samples. This behavior must be part of the eventual processing contract.
Sample-rate or device changes require explicit preparation/restart.

Broken patches report concrete node/port/parameter errors. Invalid edits cannot
partially mutate the running graph. The editable draft and active runtime are
distinct states whose status must be visible. There are no silent conversions,
missing-module stand-ins or runtime compatibility readers.

## Runtime lifetime and real-time ownership

The render thread exclusively owns active DSP state. It must not allocate, wait
for a GUI lock, rebuild topology, access files or destroy an old graph in the
callback. Control and error handoffs are bounded and nonblocking. Overflow is an
explicit failure; a lost release must never leave a note sounding indefinitely.

For the first graph implementation, stop playback, validate/prepare and explicitly
apply the patch. Resume with newly initialized processor state. This avoids
pretending that arbitrary topology edits preserve sound or tails.

Seamless replacement is deferred. It would need a bounded ownership handoff,
explicit processor-state transfer rules and off-thread reclamation of retired
plans. It must not be implemented by copying an Arc and dropping the last old
reference inside the callback. Effects also require a declared tail/lifecycle
contract. Latency reporting and compensation must be defined before claiming
phase-aligned parallel paths or mature DAW integration.

## Sound Generator 1: implemented scope

One monophonic instrument instance consists of:

```text
ordered note/control input
        │
        ├──> oscillator: sine / PolyBLEP saw / PolyBLEP square
        └──> amplitude ADSR
                    │
            oscillator × envelope × smoothed level ──> mono audio
```

- Octave -3..+3; detune -50..+50 cents; output level -60..0 dB.
- Attack 1..5000 ms; decay 1..5000 ms; sustain 0..1; release 1..10000 ms.
- Linear envelope segments with durations rounded up to whole sample frames.
- Attack rises from the current amplitude to 1; decay moves to sustain.
- Release from any active stage starts at the current amplitude and ends at 0.
- Release → new note retriggers attack from the current amplitude, without a jump.
- A held note changing pitch is legato; it does not restart the envelope.
- A continuously held identical note is not a new trigger. A release followed by
  the same note is a retrigger, even if both controls arrive in one audio block.
- Attack and decay times and decay's sustain target latch on stage entry.
  Release changes adjust an active tail's remaining time from its current
  level. The edit uses a 5 ms smoothing floor, capped by the current
  remaining time so an almost-finished tail can fade out on schedule.
- Sustain edits while sustaining move to the new level over 5 ms. A sustain edit
  during decay takes effect smoothly upon entering sustain.
- Shape/pitch changes and output gain remain smoothed as already implemented.
- Losing focus issues a release. A terminal audio/control failure stops the
  stream and remains visible. Shutdown destroys host resources outside rendering.

The standalone adapter copies mono output to device channels. It does not embed
mixer-channel, MIDI-device, graph or plugin behavior in this generator.

## Proposed implementation order after review

1. Review this model and listen to Sound Generator 1.
2. Add reliable timed MIDI input and define mono note priority/velocity behavior.
3. Introduce one real patch with two generator instances, explicit gain/mixer nodes
   and an output node; validate/prepare one canonical graph.
4. Add serial effects, then an explicit parallel send/return example and metering.
5. Add LFO and modulation assignments with declared parameter mappings/scopes.
6. Implement the plugin host adapter and formalize DAW automation, timing,
   state restore and latency requirements using the same engine contracts.

Patch persistence uses the current schema. Patch schemas, plugin ABI and module
registration contracts can evolve during development. Filters, polyphony,
feedback, arbitrary nested composites,
seamless graph replacement and third-party plugins remain later work.

## Questions for the review

- Does the instrument/channel/insert/send vocabulary match the tool Julien wants?
- Should the first routing UI emphasize channel strips or a routing matrix?
- Is instrument-wide LFO scope sufficient for the first modulation slice?
- Is explicit stop/apply acceptable for initial topology editing?
- Which becomes useful first after this generator: MIDI input or two generators
  routed through a mixer?
