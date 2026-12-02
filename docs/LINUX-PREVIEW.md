# Tonwerft Linux preview

Run the x86-64 AppImage from a Linux desktop.

```sh
chmod +x Tonwerft-linux-x86_64.AppImage
./Tonwerft-linux-x86_64.AppImage
```

On a system without FUSE, launch it with
`APPIMAGE_EXTRACT_AND_RUN=1 ./Tonwerft-linux-x86_64.AppImage`. If you have the tar
archive, extract it and launch `./Tonwerft/tonwerft`. Both packages use the
system ALSA library and an OpenGL-capable desktop.

On a minimal Ubuntu 24.04 desktop, install the runtime libraries if needed.

```sh
sudo apt install libasound2t64 libegl1 libgl1 libgl1-mesa-dri libxkbcommon-x11-0 zenity
```

1. Choose **Rack → Examples → Add Transport Demo** for a bass sequence and a
   Syncussion drum pattern. The virtual keyboard can play 2-XM while they run.
2. Press **Play Rack**. Open **View → Mixer** to adjust levels, inserts and
   the shared return.
3. Choose **File → Export Portable Rack…** to keep the instruments, patches,
   and rack arrangement together in one file.
4. Choose **File → Open Rack…** to reopen it, then **Export Stereo WAV…** to
   render a range of bars. The render includes a tail for delays, reverbs
   and releases.

**Audio → Reconnect Default Output** opens the current system output, including
after device changes or startup without an output. Playback stops when the
stream closes. Press Play again when the new stream is ready.

If a MIDI controller is unplugged, its held notes and sustain are released.
After reconnecting it, choose the device in **MIDI**. If the MIDI worker stopped,
reconnecting audio also rebuilds the MIDI connection.

If opening a linked rack fails, the status message names the missing instrument
or patch. Restore it at the named path and open the rack again. Portable racks
embed their dependencies and can be moved to another computer.
