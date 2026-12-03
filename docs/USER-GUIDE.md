# Tonwerft user guide

[Back to Tonwerft](../README.md)

## Install and launch

Download the build for your platform. [Public releases](https://github.com/judus/tonwerft/releases)

| Download | How to start |
| --- | --- |
| Windows x64 installer | Run `Tonwerft-windows-x64-setup.exe`. Setup requires administrator permission, registers `.twf` racks for double-click opening, and installs the bundled Microsoft Visual C++ runtime when needed. |
| Windows x64 portable ZIP | Extract the archive and run `Tonwerft.exe`. To open a rack at launch, pass its path, for example `Tonwerft.exe "My Rack.twf"`. |
| Linux x86-64 AppImage | Make `Tonwerft-linux-x86_64.AppImage` executable and run it. |

The Windows executable and installer are unsigned. If the portable build needs
the VC++ runtime, install the x64 redistributable. [Microsoft Visual C++ runtime](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170)

For Linux runtime libraries, running without FUSE, and audio recovery, see
the [Linux preview guide](LINUX-PREVIEW.md).

### Install Forge Bass in a DAW

Download the separate Forge Bass VST3 archive for your platform and extract it.
Copy the entire `Forge Bass.vst3` bundle to your DAW’s plug-in location, then
rescan for plug-ins if needed. The DAW can play Forge Bass from MIDI notes and
automate **Filter cutoff**. The cutoff setting is recalled with the DAW project.
[Steinberg VST3 locations](https://steinbergmedia.github.io/vst3_dev_portal/pages/Technical%2BDocumentation/Locations%2BFormat/Plugin%2BLocations.html)

The bundle also contains the Tonwerft instrument definition and two patches in
`Contents/Resources`. To use them in the rack, open the definition with
**Rack → Add Instrument…**, then choose **Open Patch File…** in the instrument’s menu.

## Play your first rack

1. Launch Tonwerft. The rack opens with **2-XM** loaded.
2. Click an instrument’s keyboard icon to select it for the shared keys, pitch
   bend, and mod wheel. Click and hold the on-screen keys, or play C4 through B4
   with `A W S E D F T G Y H U J` on your computer keyboard.
3. Choose **Rack → Examples → Add Transport Demo**, then press **Play Rack**.
   The demo sequences Syncussion and bass while you play 2-XM.
4. Open **View → Mixer** to balance the instruments.

**Rack → Examples** also includes the **2-XM voice**, **Bass + Kick jam**, and
**Step sequencer**. The **Bass + Kick jam** has its own Play button and Bass and
Kick destination selectors. **Step sequencer** sends notes to another device
in the rack.

## Build and edit instruments

Choose **File → New Instrument**, then use **Edit → Add Module** and drag
between ports to connect modules. The editor toolbar switches between the
module graph and the generated front panel. Drag module headings in the front
panel to rearrange them. The inspector lets you edit appearance and review the
route and amount of a selected cable. **Edit → Undo** and **Redo** cover edits
in the open draft.

**Save Instrument** writes the graph, settings, and panel layout to a `.twi`
file. Add it to the rack with **Rack → Add Instrument…** or choose it from
**Saved This Session**. Open the instrument’s gear menu to edit it or remove
its slot from the rack. Saving an instrument updates every slot that uses
that definition. Removing a slot leaves the instrument file on disk.

Drag an instrument header to reorder the rack. Use the power button to switch
the instrument on or off, and double-click the header to collapse or expand it.

### Save and recall sounds

Click the **PATCH** display to browse the instrument’s **Factory** and **User**
patches. Use the pencil to rename a user patch and the reset arrow to recall
the instrument’s authored defaults. Use **Save Patch As…** to save a new
sound and **Save Patch** to update a writable patch. Saved racks keep their
reference when you rename a user patch. Each rack slot can play a different
patch of the same instrument.

A patch stores control values, modulation amounts, voicing, keyboard mode,
and instrument sequencer settings. It belongs to a compatible instrument
definition. **Open Patch File…** and **Export Patch File…** let you share
patches as `.twp` files.

2-XM, the PRO-800-inspired synth, and Syncussion have factory banks and their
own finishes. Choose **Finish** in the instrument or module inspector to set
its style or inherit the parent’s finish.

User patches are saved in `tonwerft/patches/<instrument-id>/` under
`%APPDATA%` on Windows or `$XDG_DATA_HOME` on Linux. Linux uses
`~/.local/share` when `$XDG_DATA_HOME` is unset. Moving or renaming an
instrument preserves its library.

### Save and share racks

**File → Save Rack…** saves the device order, power states, patch selections,
live sound edits, mixer settings, and arrangement to a `.twf` file. The rack
embeds built-in instruments and links to instruments added from files.
**File → Open Rack…** replaces the current rack after all required
instruments and patches load.

Use **File → Export Portable Rack…** to move a project to another computer.
The exported `.twf` embeds its instrument definitions and each slot’s
current sound, including live edits. Open it with **File → Open Rack…**.

## Sequence, mix, and export

### Rack sequencer

Set the tempo in **Rack Sequencer**. Add melodic or fixed-note drum tracks
and choose a destination instrument for each track. Each track has four
16-step patterns. Selecting a pattern cues it for the next bar. Use **Chain**
to arrange which pattern plays in each bar. The rack saves the tempo, patterns,
chains, and destinations.

### Mixer and effects

Open **View → Mixer** for per-instrument level, stereo balance, mute, and
solo. Muting a channel leaves its notes and sequences running. Channels show
post-fader stereo levels, and the master has its own fader and clip indicator.

- **Inside an instrument** — Add **Stereo Delay**, **Stereo Reverb**,
  **Stereo Chorus**, or **Stereo Compressor** in the node editor. Route the
  stereo signal through the effect before **Master output**.
- **In the rack** — Use **Rack → Add Effect**. Set **Insert on** to an
  instrument channel or **Master**. Inserts run in rack effect order before
  the destination’s fader. The effect’s power button bypasses processing.
- **Shared return** — Set an effect to **Shared Return**, then use the
  mixer’s post-fader **SEND** sliders. The return has its own fader and meter
  and contributes the wet signal.

Chorus widens and thickens a sound. Use **Rate** and **Depth** to set its
motion, **Spread** to vary the left and right modulation, and **Mix** to blend
the result. The compressor applies one gain envelope to both channels. Set
**Threshold**, **Ratio**, **Attack**, and **Release** and watch the gain-reduction
meter to see how much level it takes off.

Choose **File → Export Stereo WAV…** to render the rack transport offline as
48 kHz, 16-bit stereo PCM. Choose how many bars to render from bar 1 and how
long to leave for instrument releases and effect tails. The render uses the
rack’s patterns and current mixer settings.

## Connect a USB MIDI controller on Linux

Choose the controller’s performance port in **MIDI** and match its MIDI
channel. For the Oxygen Pro 49, choose **Oxygen Pro 49 USB MIDI**. The initial
channel is 1.

Under **MIDI → Destination**, choose **Follow selection** or pin the controller
to a rack instrument. The virtual keyboard follows the instrument selected in
the rack. Note velocity controls level, sustain uses CC 64, and the Keyboard
node routes pitch bend and mod wheel through its patch cables.

To assign hardware controls, right-click a knob or switch and choose
**MIDI Learn…**, then move the hardware control. Faders set knob positions,
and CC buttons select modes or toggle switches. **MIDI → MIDI Learn** lists
assignments. Saving the rack keeps the destination and bindings.
CC 1 and CC 64 remain dedicated to mod wheel and sustain.

## Get help

When reporting a problem, include your platform, Tonwerft version, and the
steps to reproduce it. [GitHub Issues](https://github.com/judus/tonwerft/issues)
