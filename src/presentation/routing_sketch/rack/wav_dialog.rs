//! Export controls and completion feedback for the background rack bounce.

use std::{path::PathBuf, sync::mpsc};

use anyhow::{Result, ensure};
use eframe::egui;

use crate::{
    playback::rack::InputFrame,
    presentation::components::button,
    rack_export::{self, Range},
};

#[derive(Default)]
pub(super) struct Export {
    open: bool,
    range: Range,
    pending: Option<mpsc::Receiver<Result<String>>>,
}

impl Export {
    pub(super) fn open(&mut self) {
        self.open = true;
    }

    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn show(&mut self, ui: &egui::Ui) -> Option<(PathBuf, Range)> {
        if !self.open {
            return None;
        }
        let confirmed = egui::Modal::new(egui::Id::unique("rack-wav-export"))
            .show(ui.ctx(), |ui| {
                ui.heading("Export Stereo WAV");
                ui.label("48 kHz · 16-bit PCM");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.range.bars)
                            .range(1..=rack_export::MAX_BARS)
                            .suffix(" bars"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.range.tail)
                            .range(0..=rack_export::MAX_TAIL)
                            .suffix(" s tail"),
                    );
                });
                ui.horizontal(|ui| {
                    let export = ui.add(button("Choose File…")).clicked();
                    if export || ui.add(button("Cancel")).clicked() {
                        self.open = false;
                    }
                    export
                })
                .inner
            })
            .inner;
        confirmed
            .then(|| {
                rfd::FileDialog::new()
                    .set_title("Export Stereo WAV")
                    .add_filter("WAV audio", &["wav"])
                    .set_file_name("MadSynth.wav")
                    .save_file()
            })
            .flatten()
            .map(|path| (path, self.range))
    }

    pub(super) fn launch(&mut self, path: PathBuf, range: Range, frame: InputFrame) {
        let (result, pending) = mpsc::channel();
        std::thread::spawn(move || {
            let written = (|| {
                ensure!(
                    path.extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("wav")),
                    "Use the .wav extension"
                );
                rack_export::write(&path, frame, range)?;
                Ok(format!("Exported {}", path.display()))
            })();
            let _ = result.send(written);
        });
        self.pending = Some(pending);
    }

    pub(super) fn poll(&mut self) -> Option<Result<String>> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("WAV export worker stopped unexpectedly"))
            }
        };
        self.pending = None;
        Some(result)
    }
}
