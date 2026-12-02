//! Prepare and render existing instruments without a window or audio device.

use anyhow::{Context, Result, ensure};

use crate::{
    application::{Controller, PlaybackRequest},
    effects::Processor,
    generator::{Note, SampleRate},
    instrument::{InstrumentGraph, ModuleSettings, Prepared, document::InstrumentFile},
    performance::{Velocity, Wheels},
    playback::{LIVE_KEYS, Playback},
};

/// A validated musical graph loaded from a `MadSynth` instrument document.
pub struct Instrument {
    graph: InstrumentGraph,
}

impl Instrument {
    /// Load the musical graph from a current `.madinstrument` JSON document.
    ///
    /// # Errors
    ///
    /// Returns an error for an unsupported document or invalid musical settings or connections.
    pub fn from_json(json: &[u8]) -> Result<Self> {
        let document: InstrumentFile =
            serde_json::from_slice(json).context("Invalid instrument JSON")?;
        Ok(Self {
            graph: document.graph()?,
        })
    }

    /// Return the authored cutoff of a filter module, in Hz.
    #[must_use]
    pub fn filter_cutoff(&self, module: usize) -> Option<f64> {
        match self.graph.modules.get(module) {
            Some(ModuleSettings::Filter(settings)) => Some(settings.cutoff_hz()),
            _ => None,
        }
    }

    /// Prepare the instrument for stereo rendering at the given sample rate.
    ///
    /// # Errors
    ///
    /// Returns an error if the graph cannot play or the sample rate is unsupported.
    pub fn prepare(&self, sample_rate: u32) -> Result<InstrumentPlayer<'_>> {
        let rate = SampleRate::new(sample_rate).map_err(anyhow::Error::msg)?;
        let prepared = self.graph.prepare();
        match &prepared {
            Prepared::Invalid(error)
            | Prepared::Sequence {
                jam: Err(error), ..
            } => anyhow::bail!(*error),
            _ => {}
        }
        let controller = Controller::new(Playback::new(rate), rate).map_err(anyhow::Error::msg)?;
        let effects = prepared
            .effects()
            .iter()
            .map(|effect| Processor::new(effect.settings, rate, true))
            .collect();
        let mut player = InstrumentPlayer {
            effects,
            instrument: self,
            prepared,
            controller,
        };
        if matches!(player.prepared, Prepared::Keyboard(_)) {
            player.play_notes(&[], 0.0, 0.0)?;
        }
        Ok(player)
    }
}

/// A prepared instrument with independent voice and transport state.
pub struct InstrumentPlayer<'a> {
    instrument: &'a Instrument,
    prepared: Prepared,
    effects: Vec<Processor>,
    controller: Controller<Playback>,
}

impl InstrumentPlayer<'_> {
    /// Play the given held notes, with the newest note last. An empty list releases all notes.
    ///
    /// Pitch bend spans `-1..=1` and the modulation wheel spans `0..=1`.
    ///
    /// # Errors
    ///
    /// Returns an error for a sequenced instrument, invalid notes or out-of-range control values.
    pub fn play_notes(&mut self, notes: &[u8], pitch_bend: f32, modulation: f32) -> Result<()> {
        ensure!(notes.len() <= LIVE_KEYS, "Too many held notes");
        for (index, &note) in notes.iter().enumerate() {
            Note::new(note).map_err(anyhow::Error::msg)?;
            ensure!(!notes[..index].contains(&note), "Duplicate held note");
        }
        ensure!(
            (-1.0..=1.0).contains(&pitch_bend),
            "Pitch bend outside -1–1"
        );
        ensure!((0.0..=1.0).contains(&modulation), "Mod wheel outside 0–1");
        let Prepared::Keyboard(program) = &self.prepared else {
            anyhow::bail!("This instrument is sequenced");
        };
        let graph = &self.instrument.graph;
        let request = program
            .live_request(
                notes,
                notes.last().copied(),
                graph.voices,
                graph.keyboard,
                Wheels {
                    bend: pitch_bend,
                    modulation,
                },
            )
            .map_err(anyhow::Error::msg)?;
        self.controller.submit(&request).map_err(anyhow::Error::msg)
    }

    /// Start a keyboard note at the next render frame.
    ///
    /// # Errors
    ///
    /// Returns an error for a sequenced instrument or an invalid MIDI note number.
    pub fn note_on(&mut self, note: u8) -> Result<()> {
        self.note(note, crate::playback::Edge::press)
    }

    /// Start a keyboard note with MIDI strike velocity at the next render frame.
    ///
    /// # Errors
    ///
    /// Returns an error for a sequenced instrument, an invalid note, or a velocity outside 1–127.
    pub fn note_on_with_velocity(&mut self, note: u8, velocity: u8) -> Result<()> {
        let velocity =
            Velocity::from_midi(velocity).context("Velocity must be between 1 and 127")?;
        self.note(note, |note| {
            crate::playback::Edge::with_velocity(note, velocity)
        })
    }

    /// Set a live filter's cutoff in Hz, using its index in the instrument document.
    ///
    /// The setting applies to current and future voices until the live configuration is reset.
    ///
    /// # Errors
    ///
    /// Returns an error for a missing filter, a sequenced instrument, or an invalid frequency.
    pub fn set_filter_cutoff(&mut self, module: usize, hz: f64) -> Result<()> {
        self.controller
            .set_filter_cutoff(module, hz)
            .map_err(anyhow::Error::msg)
    }

    /// Release a note started with [`Self::note_on`] at the next render frame.
    ///
    /// # Errors
    ///
    /// Returns an error for a sequenced instrument or an invalid MIDI note number.
    pub fn note_off(&mut self, note: u8) -> Result<()> {
        self.note(note, crate::playback::Edge::Off)
    }

    fn note(&mut self, note: u8, edge: impl FnOnce(Note) -> crate::playback::Edge) -> Result<()> {
        ensure!(
            matches!(self.prepared, Prepared::Keyboard(_)),
            "This instrument is sequenced"
        );
        if self.controller.is_silent() {
            self.play_notes(&[], 0.0, 0.0)?;
        }
        self.controller
            .note(edge(Note::new(note).map_err(anyhow::Error::msg)?))
            .map_err(anyhow::Error::msg)
    }

    /// Start or stop the authored sequencer pattern.
    ///
    /// # Errors
    ///
    /// Returns an error if the instrument expects a keyboard or its settings cannot be played.
    pub fn set_sequence_playing(&mut self, playing: bool) -> Result<()> {
        let Prepared::Sequence {
            index,
            jam: Ok(program),
        } = &self.prepared
        else {
            anyhow::bail!("This instrument expects keyboard notes");
        };
        let ModuleSettings::Sequencer(pattern) = self.instrument.graph.modules[*index] else {
            unreachable!("A sequencer program references its pattern module");
        };
        self.controller
            .submit(&PlaybackRequest::Sequence(
                program
                    .request(pattern, playing, Wheels::default())
                    .map_err(anyhow::Error::msg)?,
            ))
            .map_err(anyhow::Error::msg)
    }

    /// Silence the instrument and reset its active voice and transport state.
    ///
    /// # Errors
    ///
    /// Returns an error if the stop command cannot be applied.
    pub fn stop(&mut self) -> Result<()> {
        self.controller.silence().map_err(anyhow::Error::msg)?;
        for effect in &mut self.effects {
            effect.reset();
        }
        Ok(())
    }

    /// Return the current zero-based step while the sequencer is playing.
    #[must_use]
    pub fn sequence_step(&self) -> Option<u8> {
        self.controller.playhead()
    }

    /// Render the next left and right sample pair.
    pub fn render_frame(&mut self) -> [f64; 2] {
        let frame = self.controller.render_frame();
        self.effects
            .iter_mut()
            .fold(frame, |input, effect| effect.next_frame(input))
    }
}
