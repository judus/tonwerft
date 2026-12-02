# Tonwerft engineering rules

## Non-negotiable principles

1. **Clean boundaries.** Every responsibility has an explicit owner. Keep contracts, dependencies and lifecycle ownership clear.
2. **Nothing is ad hoc.** Implement behavior through the system that owns it. No one-off shortcuts, duplicated logic, speculative fallbacks or downstream workarounds. If a contract is missing, define it before implementing its consumers.
3. **Build layered systems.** Separate responsibilities into cohesive systems with explicit interfaces. Dependencies point inward; implementation details stay behind their boundaries.
4. **One authoritative path.** No parallel implementations of the same behavior, legacy aliases or backward-compatibility branches. Update contracts and consumers together. Persisted data uses the current format only. Update the schema, its reader and its writer together.
5. **Recheck the boundaries.** Before accepting a change, verify that behavior lives in its owning system and that no dependency crosses a boundary incorrectly.

## Responsibility and dependency boundaries

- **Domain / DSP:** owns synthesis algorithms and musical state. Independent of GUI frameworks, audio devices, MIDI device APIs and plugin hosts.
- **Application:** owns use cases, commands and coordination through domain contracts. Independent of concrete presentation and host adapters.
- **Host adapters:** translate standalone audio/MIDI or DAW host interactions into application and DSP contracts. Host-specific details remain here.
- **Presentation:** renders exposed state and issues commands. Widgets do not implement synthesis, device management or application behavior.
- **Composition root:** constructs and connects concrete systems. It owns startup and shutdown wiring, not business or synthesis behavior.

Keep the same synthesis implementation usable by standalone and plugin hosts. Neither host nor presentation details may become dependencies of the synthesis core.

Introduce layers and interfaces when their responsibilities become real. Do not create empty abstractions, generic frameworks or placeholder systems in anticipation of hypothetical needs.

## Contract and lifecycle discipline

- Validate external input at its entry boundary; trust established internal contracts.
- Fail explicitly on broken contracts. Do not swallow errors, silently substitute defaults or report partial success as success.
- Make state ownership and resource lifetimes explicit. Correct defects in their owning component.
- Keep allocation, blocking operations and GUI work out of real-time audio callbacks when audio is introduced.

## Working agreement

- Keep changes within the requested scope. The current instrument is a monophonic sound generator with sine/saw/square, octave/detune, amplitude ADSR and output level. Routing and modulation are design proposals; filter, MIDI device, mixer/graph and plugin implementation require separate authorization.
- The routing sketch is presentation-only. Keep its layout, cable selection and fixture data separate from audio/DSP; no graph execution or persistence is authorized by the sketch.
- Run `./scripts/check.sh` as the single mandatory gate for code changes: formatting, strict compiler/Clippy analysis, tests, documentation and build. All steps must pass.
- Keep the toolchain pinned. Compiler warnings and Clippy `all`/`pedantic` findings are errors. Unsafe code is forbidden in Tonwerft.
- Do not bypass checks with broad lint suppressions. Any necessary exception must be local, name the specific lint, and include an explicit reason.
- Add tests for meaningful behavior, contracts and failure cases as those are introduced. Do not create dummy tests or claim a green empty test suite proves behavior.
- Use the local Git repository on `main`. Leave changes uncommitted unless Julien requests a commit. Do not add a remote or push without authorization.
