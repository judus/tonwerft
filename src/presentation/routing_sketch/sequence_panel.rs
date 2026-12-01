//! Editor for the two rows of a sequencer module.

use std::ops::RangeInclusive;

use eframe::egui::{self, RichText};

use super::rack_panel;

use crate::{
    presentation::{
        components::{ButtonIcon, button, icon_button},
        keyboard::note_name,
        theme::{self, DeviceTheme},
    },
    sequencer::{BassStep, MAX_BPM, MIN_BPM, Pattern, STEPS},
};

const STEP_WIDTH: f32 = 36.0;
const FADER_HEIGHT: f32 = 128.0;
const BASS_FADER_RANGE: RangeInclusive<u8> = 24..=48; // C1–C3

const RACK_PATTERNS: [[u8; STEPS]; 2] = [
    [
        36, 31, 36, 39, 33, 36, 43, 31, 36, 31, 36, 46, 33, 43, 39, 31,
    ],
    [
        48, 40, 44, 32, 44, 39, 36, 39, 47, 41, 36, 29, 41, 44, 36, 32,
    ],
];

pub(super) fn show_rack_previews(ui: &mut egui::Ui, device: &DeviceTheme) {
    let fader_height = (ui.available_height() * 0.28).clamp(26.0, 82.0);
    egui::Panel::bottom("instrument-sequencers")
        .frame(egui::Frame::NONE)
        .show_separator_line(false)
        .show(ui, |ui| {
            let gap = rack_panel::GAP;
            let deck_height = fader_height + 64.0;
            let (deck, painter) = ui.allocate_painter(
                egui::vec2(ui.available_width(), deck_height),
                egui::Sense::hover(),
            );
            painter.rect_filled(deck.rect, 0, rack_panel::tray(device));
            let tray = deck.rect.shrink(gap);
            let width = (tray.width() - gap) / 2.0;
            for (index, pattern) in (0_u16..).zip(RACK_PATTERNS) {
                let offset = egui::vec2(f32::from(index) * (width + gap), 0.0);
                let panel =
                    egui::Rect::from_min_size(tray.min + offset, egui::vec2(width, tray.height()));
                let title = format!("Sequencer {}", index + 1);
                let bank = rack_panel::paint(&painter, panel, device, &title);
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(("rack-step-bank", index))
                        .max_rect(bank),
                );
                rack_preview(&mut child, bank, device, pattern, fader_height);
            }
            ui.add_space(gap);
        });
}

fn rack_preview(
    ui: &mut egui::Ui,
    rack: egui::Rect,
    device: &DeviceTheme,
    notes: [u8; STEPS],
    fader_height: f32,
) {
    let step_width = rack.width() / notes.iter().map(|_| 1.0).sum::<f32>();
    ui.spacing_mut().slider_width = fader_height;
    ui.spacing_mut().interact_size.y = step_width.min(22.0);
    let fader_width = ui
        .spacing()
        .interact_size
        .y
        .max(ui.text_style_height(&egui::TextStyle::Body));
    ui.visuals_mut().disabled_alpha = 1.0;
    rack_panel::style_faders(ui, device);
    ui.disable();
    let fader_top = rack.top() + 2.0;
    for (step, mut note) in (0_u16..).zip(notes) {
        let on_beat = step % 4 == 0;
        if on_beat {
            let left = rack.left() + f32::from(step) * step_width;
            let group = egui::Rect::from_min_size(
                egui::pos2(left, rack.top()),
                egui::vec2(step_width * 4.0 - 2.0, rack.height()),
            );
            ui.painter().rect_filled(group, 2, rack_panel::tray(device));
        }
        let center = rack.left() + (f32::from(step) + 0.5) * step_width;
        let slot = egui::Rect::from_min_size(
            egui::pos2(center - fader_width * 0.5, fader_top),
            egui::vec2(fader_width, fader_height),
        );
        ui.put(slot, pitch_slider(&mut note));
        ui.painter().text(
            egui::pos2(center, rack.bottom() - 5.0),
            egui::Align2::CENTER_CENTER,
            (step + 1).to_string(),
            egui::FontId::monospace(9.0),
            if on_beat { device.accent } else { theme::MUTED },
        );
    }
}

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

fn pitch_fader(ui: &mut egui::Ui, index: usize, step: &mut BassStep) {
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

fn step_toggle(ui: &mut egui::Ui, lane: &str, index: usize, enabled: &mut bool) {
    let label = RichText::new(if *enabled { "●" } else { "·" }).monospace();
    if ui
        .add_sized([STEP_WIDTH, 22.0], button(label).selected(*enabled))
        .on_hover_text(format!("Toggle {lane} on step {}", index + 1))
        .clicked()
    {
        *enabled = !*enabled;
    }
}
