# Syncussion reference notes

The built-in instrument covers the Behringer SY-1’s two independent drum voices, six source modes, velocity-dependent Mode D sweep, tuning, width, one-shot decay, and independent LFO and sample & hold modulation. MIDI notes 36 and 38 trigger the two pads.

- **Sound calibration**. Measure the six oscillator modes, the filter response, and the sweep and envelope curves against the hardware. The Behringer’s decay range depends on tuning. Tonwerft currently sets the decay duration independently and already patches Tune and the envelope into filter cutoff.
- **Pitched MIDI mode**. Add note tracking to the Percussion Source and give each voice its own MIDI channel route. The SY-1 uses MIDI notes 21 through 84 in this mode. Existing MIDI Learn can assign the two decay controls to CC 80 and CC 81.
- **External control**. The real trigger sockets accept drum pickups with adjustable sensitivity. A separate footswitch input chokes an active one-shot tail. Tonwerft can use a wheel to modulate tuning through the existing pitch-offset port.
- **Outputs**. The two voices can be panned apart in the stereo mix. Independent rack outputs for external mixing require rack audio routing.

[Behringer SY-1 Quick Start Guide](https://cdn.mediavalet.com/aunsw/musictribe/CmvyR0gJdUeVt3Lmhy0Cjg/SJELHiwjlUSpXeOqZKlV_Q/Original/QSG_BE_0718-ABL_SYNCUSSION-SY-1_WW.pdf)
