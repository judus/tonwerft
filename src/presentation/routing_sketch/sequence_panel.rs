//! Editor for the two rows of a sequencer module.

use std::ops::RangeInclusive;

use eframe::egui::{self, RichText};

use crate::{
    presentation::{
        components::{ButtonIcon, button, icon_button},
        keyboard::note_name,
        theme,
    },
    sequencer::{MAX_BPM, MIN_BPM, NoteStep, Pattern, STEPS},
};

pub(super) const STEP_WIDTH: f32 = 36.0;
const FADER_HEIGHT: f32 = 128.0;
const BASS_FADER_RANGE: RangeInclusive<u8> = 24..=48; // C1–C3

pub(super) fn show(
    ui: &mut egui::Ui,
    pattern: &mut Pattern,
    playing: &mut bool,
    playable: bool,
    playhead: Option<u8>,
) {
    ui.horizontal(|ui| {
        ui.strong("Step sequencer");
        if ui
            .add_enabled(playable, icon_button(ButtonIcon::Play).selected(*playing))
            .accessible_name("Play sequence")
            .on_hover_text("Play sequence")
            .clicked()
        {
            *playing = true;
        }
        if ui
            .add_enabled(*playing, icon_button(ButtonIcon::Stop))
            .accessible_name("Stop sequence")
            .on_hover_text("Stop sequence")
            .clicked()
        {
            *playing = false;
        }
        ui.add(
            egui::DragValue::new(&mut pattern.bpm)
                .range(MIN_BPM..=MAX_BPM)
                .suffix(" BPM"),
        );
    });
    egui::ScrollArea::horizontal()
        .id_salt("sequence-steps")
        .show(ui, |ui| {
            egui::Grid::new("sequence-lanes")
                .spacing([5.0, 4.0])
                .show(ui, |ui| {
                    ui.label("");
                    for index in 0..STEPS {
                        let mut label = RichText::new(format!("{:02}", index + 1)).monospace();
                        if playhead.is_some_and(|step| index == usize::from(step)) {
                            label = label.color(theme::ACCENT).strong();
                        } else if index % 4 == 0 {
                            label = label.strong();
                        } else {
                            label = label.color(theme::MUTED);
                        }
                        ui.add_sized([STEP_WIDTH, 18.0], egui::Label::new(label));
                    }
                    ui.end_row();
                    ui.strong("Bass pitch");
                    for (index, step) in pattern.bass.iter_mut().enumerate() {
                        pitch_fader(ui, index, step);
                    }
                    ui.end_row();
                    ui.label("");
                    for step in &pattern.bass {
                        let label = RichText::new(note_name(step.note)).monospace().color(
                            if step.enabled {
                                theme::TEXT
                            } else {
                                theme::MUTED
                            },
                        );
                        ui.add_sized([STEP_WIDTH, 18.0], egui::Label::new(label));
                    }
                    ui.end_row();
                    ui.strong("Bass on/off");
                    for (index, step) in pattern.bass.iter_mut().enumerate() {
                        step_toggle(ui, "bass", index, &mut step.enabled);
                    }
                    ui.end_row();
                    ui.strong("Kick");
                    for (index, hit) in pattern.kick.iter_mut().enumerate() {
                        step_toggle(ui, "kick", index, hit);
                    }
                    ui.end_row();
                });
        });
}

fn pitch_fader(ui: &mut egui::Ui, index: usize, step: &mut NoteStep) {
    ui.allocate_ui_with_layout(
        egui::vec2(STEP_WIDTH, FADER_HEIGHT),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            ui.spacing_mut().slider_width = FADER_HEIGHT;
            let fader = ui.add(pitch_slider(&mut step.note));
            let note = note_name(step.note);
            fader
                .accessible_name(format!("Bass pitch for step {}", index + 1))
                .on_hover_text(format!("Step {} · {note}", index + 1));
        },
    );
}

fn pitch_slider(note: &mut u8) -> egui::Slider<'_> {
    egui::Slider::new(note, BASS_FADER_RANGE)
        .vertical()
        .clamping(egui::SliderClamping::Edits)
        .show_value(false)
        .smart_aim(false)
        .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 0.45 })
}

pub(super) fn step_toggle(ui: &mut egui::Ui, lane: &str, index: usize, enabled: &mut bool) {
    let label = RichText::new(if *enabled { "●" } else { "·" }).monospace();
    if ui
        .add_sized([STEP_WIDTH, 22.0], button(label).selected(*enabled))
        .on_hover_text(format!("Toggle {lane} on step {}", index + 1))
        .clicked()
    {
        *enabled = !*enabled;
    }
}
