//! The rack sequencer edits arrangement data and displays the audio playhead.

use eframe::egui::{self, RichText};

use super::{
    super::{
        rack_panel::{self, RackFrame},
        sequence_panel::{STEP_WIDTH, step_toggle},
    },
    session::Session,
};
use crate::{
    playback::rack::Playhead,
    presentation::{
        components::{ButtonIcon, button, icon_button},
        keyboard::note_name,
        theme::{self, Finish},
    },
    sequencer::{
        MAX_BPM, MIN_BPM, STEPS,
        arrangement::{Bank, CHAIN_LIMIT, TRACK_LIMIT, Track, Voice},
    },
};

#[derive(Default)]
pub(super) struct Panel {
    pub(super) playing: bool,
    collapsed: bool,
}

impl Panel {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut Session,
        targets: &[(usize, String)],
        position: Option<Playhead>,
        finish: Finish,
    ) {
        let max_height = (ui.available_height() * 0.4).max(130.0);
        let playing = &mut self.playing;
        RackFrame::new(finish, None).show_collapsible(
            ui,
            "Rack Sequencer",
            &mut self.collapsed,
            |ui| {
                egui::Frame::new()
                    .inner_margin(rack_panel::GAP)
                    .show(ui, |ui| {
                        show_transport(ui, session, targets, playing, position);
                        let mut removed = None;
                        egui::ScrollArea::vertical()
                            .id_salt("rack-tracks")
                            .max_height(max_height)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for track in &mut session.arrangement.tracks {
                                    ui.push_id(track.id, |ui| {
                                        if show_track(ui, track, targets, position) {
                                            removed = Some(track.id);
                                        }
                                    });
                                    ui.separator();
                                }
                            });
                        if let Some(id) = removed {
                            session.arrangement.tracks.retain(|track| track.id != id);
                        }
                    });
            },
        );
        ui.add_space(rack_panel::GAP);
    }
}

fn show_transport(
    ui: &mut egui::Ui,
    session: &mut Session,
    targets: &[(usize, String)],
    playing: &mut bool,
    position: Option<Playhead>,
) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                !session.arrangement.tracks.is_empty(),
                icon_button(ButtonIcon::Play).selected(*playing),
            )
            .accessible_name("Play Rack")
            .on_hover_text("Play Rack")
            .clicked()
        {
            *playing = true;
        }
        if ui
            .add_enabled(*playing, icon_button(ButtonIcon::Stop))
            .accessible_name("Stop Rack")
            .on_hover_text("Stop Rack")
            .clicked()
        {
            *playing = false;
        }
        ui.add(
            egui::DragValue::new(&mut session.arrangement.bpm)
                .range(MIN_BPM..=MAX_BPM)
                .suffix(" BPM"),
        )
        .accessible_name("Rack tempo");
        let readout = position.map_or_else(
            || "Stopped".into(),
            |head| {
                format!(
                    "Bar {} · Step {:02}",
                    u64::from(head.bar) + 1,
                    head.step + 1
                )
            },
        );
        ui.monospace(readout);
        ui.separator();
        let target = session
            .selected
            .filter(|id| targets.iter().any(|(target, _)| target == id));
        ui.add_enabled_ui(session.arrangement.tracks.len() < TRACK_LIMIT, |ui| {
            for (label, voice) in [
                ("Add Melody", Voice::Melodic),
                ("Add Drum", Voice::Drum { note: 36 }),
            ] {
                if ui.add(button(label)).clicked() {
                    session.add_track(voice, target);
                }
            }
        });
    });
}

fn show_track(
    ui: &mut egui::Ui,
    track: &mut Track,
    targets: &[(usize, String)],
    position: Option<Playhead>,
) -> bool {
    let removed = ui
        .horizontal_wrapped(|ui| {
            let mut name = track.name.clone();
            let response = ui.add(
                egui::TextEdit::singleline(&mut name)
                    .desired_width(112.0)
                    .char_limit(48),
            );
            if response.changed() && !name.trim().is_empty() && !name.chars().any(char::is_control)
            {
                track.name = name;
            }
            let target = display_target(track.destination, targets);
            egui::ComboBox::from_id_salt("target")
                .selected_text(target)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut track.destination, None, "No destination");
                    for (id, title) in targets {
                        ui.selectable_value(&mut track.destination, Some(*id), title);
                    }
                });
            if let Voice::Drum { note } = &mut track.voice {
                note_picker(ui, note).accessible_name("Drum trigger note");
            }
            ui.separator();
            for bank in Bank::ALL {
                if ui
                    .add(button(bank.label()).selected(track.selected == bank))
                    .on_hover_text(
                        "Select pattern. Playback changes on the next bar outside a chain.",
                    )
                    .clicked()
                {
                    track.selected = bank;
                }
            }
            show_chain(ui, track);
            ui.add(icon_button(ButtonIcon::Close))
                .accessible_name(format!("Remove {}", track.name))
                .on_hover_text("Remove track")
                .clicked()
        })
        .inner;
    let pattern = &mut track.banks[track.selected as usize];
    egui::ScrollArea::horizontal()
        .id_salt("pattern")
        .show(ui, |ui| {
            egui::Grid::new("steps").spacing([4.0, 2.0]).show(ui, |ui| {
                for index in 0..STEPS {
                    let label = RichText::new(format!("{:02}", index + 1))
                        .monospace()
                        .color(
                            if position.is_some_and(|head| usize::from(head.step) == index) {
                                theme::ACCENT
                            } else if index % 4 == 0 {
                                theme::TEXT
                            } else {
                                theme::MUTED
                            },
                        );
                    ui.add_sized([STEP_WIDTH, 16.0], egui::Label::new(label));
                }
                ui.end_row();
                for (index, step) in pattern.iter_mut().enumerate() {
                    step_toggle(ui, &track.name, index, &mut step.enabled);
                }
                ui.end_row();
                if track.voice == Voice::Melodic {
                    for (index, step) in pattern.iter_mut().enumerate() {
                        ui.push_id(index, |ui| note_picker(ui, &mut step.note))
                            .inner
                            .accessible_name(format!("Pitch for step {}", index + 1));
                    }
                    ui.end_row();
                }
            });
        });
    removed
}

fn note_picker(ui: &mut egui::Ui, note: &mut u8) -> egui::Response {
    let name = note_name(*note);
    ui.add_sized(
        [STEP_WIDTH, 18.0],
        egui::DragValue::new(note).range(0..=127),
    )
    .on_hover_text(format!("{name} · drag to set the MIDI note"))
}

fn show_chain(ui: &mut egui::Ui, track: &mut Track) {
    let chain = if track.chain.is_empty() {
        "Chain".to_owned()
    } else {
        let banks = track
            .chain
            .iter()
            .map(|bank| bank.label())
            .collect::<Vec<_>>()
            .join(" ");
        format!("Chain · {banks}")
    };
    ui.menu_button(chain, |ui| {
        for (bar, bank) in track.chain.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("Bar {}", bar + 1));
                egui::ComboBox::from_id_salt(("chain-bar", bar))
                    .selected_text(bank.label())
                    .show_ui(ui, |ui| {
                        for choice in Bank::ALL {
                            ui.selectable_value(bank, choice, choice.label());
                        }
                    });
            });
        }
        if ui
            .add_enabled(track.chain.len() < CHAIN_LIMIT, button("Add bar"))
            .clicked()
        {
            track.chain.push(track.selected);
        }
        if ui
            .add_enabled(!track.chain.is_empty(), button("Remove last bar"))
            .clicked()
        {
            track.chain.pop();
        }
        if !track.chain.is_empty() && ui.add(button("Clear chain")).clicked() {
            track.chain.clear();
        }
    });
}

fn display_target(destination: Option<usize>, targets: &[(usize, String)]) -> &str {
    destination.map_or("No destination", |id| {
        targets
            .iter()
            .find_map(|(target, name)| (*target == id).then_some(name.as_str()))
            .unwrap_or("Unavailable destination")
    })
}
