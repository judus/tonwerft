use eframe::egui::{self, Align2, FontId, Sense, Stroke, StrokeKind};

use super::theme::{self, DeviceTheme};
use crate::{generator::Note, playback::Edge};

const PITCH_CLASSES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

pub(super) fn note_name(note: u8) -> String {
    format!(
        "{}{}",
        PITCH_CLASSES[usize::from(note % 12)],
        i16::from(note / 12) - 1
    )
}

const OCTAVES: [(u8, &str); 3] = [(48, "C3"), (60, "C4"), (72, "C5")];
const PAD_KEYS: [egui::Key; 2] = [egui::Key::Z, egui::Key::X];
const WHITE_NOTES: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const BLACK_NOTES: [(u8, u16); 5] = [(1, 1), (3, 2), (6, 4), (8, 5), (10, 6)];

/// Held computer keys in press order, with the newest key driving the voice.
#[derive(Default)]
pub(super) struct ComputerKeys {
    held: Vec<u8>,
    edges: Vec<Edge>,
    pad_notes: Option<[u8; 2]>,
}

impl ComputerKeys {
    pub(super) fn clear(&mut self) {
        self.edges.extend(
            self.held
                .drain(..)
                .filter_map(|note| Note::new(note).ok().map(Edge::Off)),
        );
    }

    pub(super) fn take_edges(&mut self) -> Vec<Edge> {
        std::mem::take(&mut self.edges)
    }

    pub(super) fn held(&mut self, ui: &egui::Ui, pad_notes: Option<[u8; 2]>) -> &[u8] {
        use egui::Key::{A, B, C, D, E, F, G, H, J, M, N, S, T, U, V, W, X, Y, Z};

        if self.pad_notes != pad_notes {
            self.clear();
            self.pad_notes = pad_notes;
        }

        let available = ui.is_enabled() && !ui.ctx().text_edit_focused();
        ui.input(|input| {
            if !available || !input.focused || Self::shortcut(input.modifiers) {
                self.clear();
                return;
            }
            for event in &input.events {
                match event {
                    egui::Event::Key {
                        key,
                        pressed,
                        repeat,
                        modifiers,
                        ..
                    } => {
                        let pitch = if let Some(notes) = pad_notes {
                            PAD_KEYS
                                .into_iter()
                                .zip(notes)
                                .find_map(|(binding, note)| (binding == *key).then_some(note))
                        } else {
                            (60_u8..=71)
                                .zip([A, W, S, E, D, F, T, G, Y, H, U, J])
                                .chain(
                                    [48, 50, 52, 53, 55, 57, 59]
                                        .into_iter()
                                        .zip([Z, X, C, V, B, N, M]),
                                )
                                .find_map(|(note, mapped)| (mapped == *key).then_some(note))
                        };
                        let Some(note) = pitch else {
                            continue;
                        };
                        if !pressed {
                            if self.held.contains(&note) {
                                self.held.retain(|&held| held != note);
                                if let Ok(note) = Note::new(note) {
                                    self.edges.push(Edge::Off(note));
                                }
                            }
                        } else if !repeat
                            && !Self::shortcut(*modifiers)
                            && !self.held.contains(&note)
                        {
                            self.held.push(note);
                            if let Ok(note) = Note::new(note) {
                                self.edges.push(Edge::press(note));
                            }
                        }
                    }
                    egui::Event::WindowFocused(false) => self.clear(),
                    _ => {}
                }
            }
        });
        &self.held
    }

    fn shortcut(modifiers: egui::Modifiers) -> bool {
        modifiers.command || modifiers.alt || modifiers.ctrl
    }
}

pub(super) struct KeysView {
    #[cfg(test)]
    pub(super) primary: Option<u8>,
    pub(super) pointer: Option<Note>,
    pub(super) changes: Vec<Option<Note>>,
}

/// Draws sounding keys and reports ordered mouse clicks and the current pointer note.
pub(super) fn show(ui: &mut egui::Ui, held: &[u8], polyphonic: bool) -> KeysView {
    show_keys(
        ui,
        held,
        polyphonic,
        &OCTAVES[..2],
        104.0,
        theme::KEY_LIGHT,
        theme::ACCENT,
    )
}

pub(super) fn show_rack(
    ui: &mut egui::Ui,
    held: &[u8],
    polyphonic: bool,
    height: f32,
    device: &DeviceTheme,
) -> KeysView {
    show_keys(
        ui,
        held,
        polyphonic,
        &OCTAVES,
        height,
        theme::TEXT.lerp_to_gamma(theme::KEY_LIGHT, 0.28),
        device.accent,
    )
}

pub(super) fn show_pads(
    ui: &mut egui::Ui,
    notes: [u8; 2],
    held: &[u8],
    height: f32,
    accent: egui::Color32,
) -> KeysView {
    let (response, painter) = ui.allocate_painter(
        egui::vec2(ui.available_width(), height),
        Sense::click_and_drag(),
    );
    let rect = response.rect;
    let pads = [
        egui::Rect::from_min_max(rect.min, egui::pos2(rect.center().x - 2.0, rect.bottom())),
        egui::Rect::from_min_max(egui::pos2(rect.center().x + 2.0, rect.top()), rect.max),
    ];
    let note_at = |pos| {
        pads.into_iter()
            .zip(notes)
            .find_map(|(pad, note)| pad.contains(pos).then_some(note))
    };
    let enabled = ui.is_enabled() && ui.input(|input| input.focused);
    let presses = ui.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| match event {
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    ..
                } if enabled && response.interact_rect.contains(*pos) => Some(*pos),
                _ => None,
            })
            .collect::<Vec<_>>()
    });
    let hits = presses
        .into_iter()
        .filter(|&pos| ui.ctx().layer_id_at(pos) == Some(response.layer_id))
        .filter_map(note_at)
        .collect::<Vec<_>>();
    for (channel, ((pad, note), shortcut)) in (1..).zip(pads.into_iter().zip(notes).zip(PAD_KEYS)) {
        let active = hits.contains(&note)
            || held.contains(&note)
            || (enabled
                && response.is_pointer_button_down_on()
                && response
                    .interact_pointer_pos()
                    .is_some_and(|pos| pad.contains(pos)));
        let glow = ui
            .ctx()
            .animate_bool_with_time(response.id.with(note), active, 0.12);
        painter.rect_filled(pad, 3, theme::KEY_DARK.lerp_to_gamma(accent, glow));
        painter.rect_stroke(pad, 3, Stroke::new(1.0, theme::EDGE), StrokeKind::Inside);
        painter.text(
            pad.center(),
            Align2::CENTER_CENTER,
            format!("CHANNEL {channel} · {} / MIDI {note}", shortcut.name()),
            FontId::monospace(14.0),
            if active {
                theme::WORKSPACE
            } else {
                theme::TEXT
            },
        );
    }
    KeysView {
        #[cfg(test)]
        primary: hits.last().copied(),
        pointer: None,
        changes: hits
            .into_iter()
            .filter_map(|note| Note::new(note).ok())
            .flat_map(|note| [Some(note), None])
            .collect(),
    }
}

fn show_keys(
    ui: &mut egui::Ui,
    held: &[u8],
    polyphonic: bool,
    octaves: &[(u8, &str)],
    height: f32,
    white: egui::Color32,
    active: egui::Color32,
) -> KeysView {
    let (response, painter) = ui.allocate_painter(
        egui::vec2(ui.available_width(), height),
        Sense::click_and_drag(),
    );
    let rect = response.rect;
    let white_count = octaves.iter().map(|_| 7.0).sum::<f32>();
    let width = rect.width() / white_count;
    let octave_positions = || (0_u16..).zip(octaves.iter().copied());
    let cursor = response.interact_pointer_pos().filter(|_| {
        response.is_pointer_button_down_on() && ui.input(|input| input.pointer.primary_down())
    });
    let black_key = |boundary: u16| {
        egui::Rect::from_min_size(
            egui::pos2(
                rect.left() + f32::from(boundary) * width - width * 0.3,
                rect.top(),
            ),
            egui::vec2(width * 0.6, height * 0.625),
        )
    };
    let black_keys = octave_positions().flat_map(|(number, (base, _))| {
        BLACK_NOTES
            .into_iter()
            .map(move |(pitch, boundary)| (base + pitch, black_key(number * 7 + boundary)))
    });
    // Black keys take precedence in the overlapping hit region.
    let white_keys = octave_positions().flat_map(|(number, (base, c_label))| {
        (0_u16..).zip(WHITE_NOTES).map(move |(column, pitch)| {
            let key = egui::Rect::from_min_size(
                egui::pos2(
                    rect.left() + f32::from(number * 7 + column) * width,
                    rect.top(),
                ),
                egui::vec2(width - 2.0, rect.height()),
            );
            let label = if pitch == 0 {
                c_label
            } else {
                PITCH_CLASSES[usize::from(pitch)]
            };
            (base + pitch, label, key)
        })
    });
    let note_at = |pos| {
        black_keys
            .clone()
            .find_map(|(note, key)| key.contains(pos).then_some(note))
            .or_else(|| {
                white_keys
                    .clone()
                    .find_map(|(note, _, key)| key.contains(pos).then_some(note))
            })
    };
    let enabled = ui.is_enabled() && ui.input(|input| input.focused);
    let pressed = cursor.filter(|_| enabled).and_then(note_at);
    let changes = pointer_changes(ui, &response, enabled, note_at);
    let primary = pressed.or_else(|| held.last().copied());
    let sounding = |note| primary == Some(note) || (polyphonic && held.contains(&note));
    for (note, label, key) in white_keys {
        painter.rect_filled(key, 3, if sounding(note) { active } else { white });
        painter.text(
            key.center_bottom() - egui::vec2(0.0, 14.0),
            Align2::CENTER_CENTER,
            label,
            FontId::monospace(11.0),
            theme::WORKSPACE,
        );
    }
    for (note, key) in black_keys {
        painter.rect_filled(
            key,
            2,
            if sounding(note) {
                active
            } else {
                theme::KEY_DARK
            },
        );
        painter.rect_stroke(key, 2, Stroke::new(1.0, theme::EDGE), StrokeKind::Inside);
    }
    response.on_hover_text("Click and hold to play a note.");
    KeysView {
        #[cfg(test)]
        primary,
        pointer: pressed.and_then(|note| Note::new(note).ok()),
        changes,
    }
}

fn pointer_changes(
    ui: &egui::Ui,
    response: &egui::Response,
    enabled: bool,
    note_at: impl Fn(egui::Pos2) -> Option<u8>,
) -> Vec<Option<Note>> {
    let mut changes = Vec::new();
    if enabled {
        let accepts_press = response.is_pointer_button_down_on() || response.clicked();
        ui.input(|input| {
            for event in &input.events {
                if let egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    ..
                } = event
                {
                    if *pressed {
                        if accepts_press && response.interact_rect.contains(*pos) {
                            changes.push(note_at(*pos).and_then(|note| Note::new(note).ok()));
                        }
                    } else {
                        changes.push(None);
                    }
                }
            }
        });
    }
    changes
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, Event, Modifiers, PointerButton};

    fn frame(
        ctx: &egui::Context,
        keys: &mut super::ComputerKeys,
        events: Vec<Event>,
        focused: bool,
    ) -> Option<u8> {
        key_frame(ctx, keys, events, focused, false)
    }

    fn key_frame(
        ctx: &egui::Context,
        keys: &mut super::ComputerKeys,
        events: Vec<Event>,
        focused: bool,
        rack: bool,
    ) -> Option<u8> {
        let mut note = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1400.0, 200.0),
                )),
                events,
                focused,
                ..Default::default()
            },
            |ui| {
                let held = keys.held(ui, None);
                note = if rack {
                    super::show_rack(
                        ui,
                        held,
                        false,
                        104.0,
                        super::theme::Finish::default().device(),
                    )
                } else {
                    super::show(ui, held, false)
                }
                .primary;
            },
        );
        output.textures_delta.clear();
        note
    }

    fn button(pos: egui::Pos2, pressed: bool) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]
    }

    fn key_event(key: egui::Key, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn computer_notes_follow_press_order_and_restore_the_last_held_note() {
        use egui::Key::{A, D, G, Z};

        let ctx = egui::Context::default();
        let mut keys = super::ComputerKeys::default();
        let mut play = |key, pressed| frame(&ctx, &mut keys, vec![key_event(key, pressed)], true);

        assert_eq!(play(G, true), Some(67));
        assert_eq!(play(A, true), Some(60));
        assert_eq!(play(D, true), Some(64));
        assert_eq!(play(G, true), Some(64)); // Auto-repeat of an already held key.
        assert_eq!(play(D, false), Some(60));
        assert_eq!(play(A, false), Some(67));
        assert_eq!(play(G, false), None);
        assert_eq!(play(Z, true), Some(48));
        assert_eq!(play(Z, false), None);
    }

    #[test]
    fn focus_loss_clears_held_computer_keys() {
        let ctx = egui::Context::default();
        let mut keys = super::ComputerKeys::default();
        assert_eq!(
            frame(&ctx, &mut keys, vec![key_event(egui::Key::A, true)], true),
            Some(60)
        );
        assert_eq!(frame(&ctx, &mut keys, vec![], false), None);
        assert_eq!(frame(&ctx, &mut keys, vec![], true), None);
    }

    #[test]
    fn computer_pad_keys_use_the_authored_midi_notes() -> Result<(), &'static str> {
        use crate::{generator::Note, playback::Edge};
        let ctx = egui::Context::default();
        let mut keys = super::ComputerKeys::default();
        let mut press = |events, pads| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    keys.held(ui, pads);
                },
            );
            output.textures_delta.clear();
            keys.take_edges()
        };
        assert_eq!(
            press(
                vec![key_event(egui::Key::Z, true), key_event(egui::Key::X, true)],
                Some([36, 38])
            ),
            [Edge::press(Note::new(36)?), Edge::press(Note::new(38)?)]
        );
        assert_eq!(
            press(vec![key_event(egui::Key::A, true)], Some([36, 38])),
            []
        );
        assert_eq!(
            press(vec![], None),
            [Edge::Off(Note::new(36)?), Edge::Off(Note::new(38)?)]
        );
        Ok(())
    }

    #[test]
    fn pad_strikes_survive_batched_mouse_motion_and_release() -> Result<(), &'static str> {
        use crate::generator::Note;
        let ctx = egui::Context::default();
        let render = |events| {
            let mut changes = Vec::new();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 200.0),
                    )),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    changes =
                        super::show_pads(ui, [36, 38], &[], 105.0, super::theme::ACCENT).changes;
                },
            );
            output.textures_delta.clear();
            changes
        };
        let left = egui::pos2(200.0, 60.0);
        let right = egui::pos2(750.0, 60.0);
        let outside = egui::pos2(750.0, 155.0);
        render(vec![Event::PointerMoved(left)]);
        let mut hits = button(left, true);
        hits.extend(button(outside, false));
        hits.extend(button(right, true));
        hits.extend(button(right, false));
        let changes = render(hits);
        let states = changes.into_iter().flatten().collect::<Vec<_>>();
        assert_eq!(states, [Note::new(36)?, Note::new(38)?]);
        Ok(())
    }

    #[test]
    fn keyboard_prioritizes_black_keys_and_clears_note_on_release() {
        let ctx = egui::Context::default();
        let mut keys = super::ComputerKeys::default();
        let mut frame = |events| frame(&ctx, &mut keys, events, true);
        assert_eq!(frame(vec![]), None);
        let black = egui::pos2(100.0, 25.0);
        assert_eq!(frame(button(black, true)), Some(49));
        assert_eq!(frame(button(black, false)), None);
        let white = egui::pos2(110.0, 90.0);
        assert_eq!(frame(button(white, true)), Some(50));
        assert_eq!(frame(button(white, false)), None);
        let outside = egui::pos2(1450.0, 25.0);
        assert_eq!(frame(button(outside, true)), None);
    }
    #[test]
    fn rack_keyboard_plays_white_and_black_keys_in_the_third_octave() {
        let ctx = egui::Context::default();
        let mut keys = super::ComputerKeys::default();
        let mut frame = |events| key_frame(&ctx, &mut keys, events, true, true);
        assert_eq!(frame(vec![]), None);
        let c_sharp = egui::pos2(1000.0, 25.0);
        assert_eq!(frame(button(c_sharp, true)), Some(73));
        assert_eq!(frame(button(c_sharp, false)), None);
        let b = egui::pos2(1375.0, 90.0);
        assert_eq!(frame(button(b, true)), Some(83));
        assert_eq!(frame(button(b, false)), None);
    }
}
