//! Offline stereo rendering from the same prepared rack used by native audio.

use std::{
    io::{BufWriter, Write},
    path::Path,
};

use anyhow::{Context, Result, ensure};

use crate::{
    application::{Controller, PendingControl},
    generator::SampleRate,
    playback::{
        Command,
        rack::{InputFrame, RackLayout, RackPlayback, effects::EffectLayout},
    },
};

pub(crate) const MAX_BARS: u16 = 128;
pub(crate) const MAX_TAIL: u8 = 12;
const RATE: u32 = 48_000;
const FRAME_BYTES: u32 = 4;

#[derive(Clone, Copy)]
pub(crate) struct Range {
    pub(crate) bars: u16,
    pub(crate) tail: u8,
}

impl Default for Range {
    fn default() -> Self {
        Self { bars: 16, tail: 3 }
    }
}

pub(crate) fn write(path: &Path, frame: InputFrame, range: Range) -> Result<()> {
    ensure!((1..=MAX_BARS).contains(&range.bars), "Choose 1–128 bars");
    ensure!(range.tail <= MAX_TAIL, "Choose up to 12 seconds of tail");
    let rate = SampleRate::new(RATE).map_err(anyhow::Error::msg)?;
    let mut transport = frame.transport.map_err(anyhow::Error::msg)?;
    let frames = (240 * u64::from(RATE) * u64::from(range.bars)).div_ceil(u64::from(transport.bpm));
    let end = frames + u64::from(range.tail) * u64::from(RATE);
    let data_bytes = u32::try_from(end * u64::from(FRAME_BYTES))
        .context("The recording is too long for a WAV file")?;
    let (mut rack, commands) = prepare(frame, rate)?;
    for (id, command) in &commands {
        rack.configure(*id, command);
    }
    transport.playing = true;
    rack.set_transport(&transport);

    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp =
        tempfile::NamedTempFile::new_in(parent).context("Could not create the WAV output")?;
    {
        let mut writer = BufWriter::new(temp.as_file_mut());
        header(&mut writer, data_bytes)?;
        for at in 0..end {
            if at == frames {
                transport.playing = false;
                rack.set_transport(&transport);
                for (id, command) in &commands {
                    if let Command::Sequence(sequence) = command {
                        let mut sequence = *sequence;
                        sequence.playing = false;
                        rack.configure(*id, &Command::Sequence(sequence));
                    }
                }
            }
            for sample in rack.next_frame() {
                writer.write_all(&pcm16(sample).to_le_bytes())?;
            }
        }
        ensure!(
            !rack.note_rejected(),
            "A routed note could not be played at the export sample rate"
        );
        writer.flush()?;
    }
    temp.persist(path)
        .with_context(|| format!("Could not save {}", path.display()))?;
    Ok(())
}

fn prepare(
    mut frame: InputFrame,
    rate: SampleRate,
) -> Result<(RackPlayback, Vec<(usize, Command)>)> {
    frame.devices.sort_unstable_by_key(|device| device.id);
    let mut rack = RackPlayback::new(rate);
    rack.replace_slots(RackLayout::new(
        frame.devices.iter().map(|device| device.id).collect(),
        rate,
        |_| false,
    ));
    rack.replace_effects(EffectLayout::prepare(&frame.inserts, &[], rate));
    rack.set_master_level(frame.master_level);
    rack.set_return_level(frame.return_level);
    let mut controller =
        Controller::new(PendingControl::default(), rate).map_err(anyhow::Error::msg)?;
    let mut commands = Vec::new();
    for device in frame.devices {
        rack.set_channel_mix(device.id, device.mix);
        rack.set_routes(device.id, device.routes);
        if let Some(request) = device.request {
            controller.silence().map_err(anyhow::Error::msg)?;
            controller.submit(&request).map_err(anyhow::Error::msg)?;
            if let Some(command) = controller.sink_mut().take() {
                commands.push((device.id, command));
            }
        }
    }
    // Match a live rack which has settled its faders before Play starts.
    for _ in 0..RATE.div_ceil(200) {
        rack.next_frame();
    }
    Ok((rack, commands))
}

fn header(writer: &mut impl Write, data_bytes: u32) -> std::io::Result<()> {
    writer.write_all(b"RIFF")?;
    writer.write_all(&(data_bytes + 36).to_le_bytes())?;
    writer.write_all(b"WAVEfmt ")?;
    writer.write_all(&16_u32.to_le_bytes())?;
    writer.write_all(&1_u16.to_le_bytes())?; // Linear PCM.
    writer.write_all(&2_u16.to_le_bytes())?;
    writer.write_all(&RATE.to_le_bytes())?;
    writer.write_all(&(RATE * FRAME_BYTES).to_le_bytes())?;
    writer.write_all(&4_u16.to_le_bytes())?;
    writer.write_all(&16_u16.to_le_bytes())?;
    writer.write_all(b"data")?;
    writer.write_all(&data_bytes.to_le_bytes())
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "The normalized stereo sample is clamped to the exact i16 range."
)]
fn pcm16(value: f64) -> i16 {
    (value.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16
}
