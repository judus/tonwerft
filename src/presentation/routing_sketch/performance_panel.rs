//! Layout and input widgets for the keyboard, voicing and wheels.

use eframe::egui::{self, Align2, FontId, Rect, RichText, Sense, UiBuilder};

use super::rack_panel;
use crate::{
    performance::Wheels,
    playback::{KeyboardLayout, KeyboardMode, NotePriority, VoiceCount},
    presentation::{
        components::{button, control_button},
        keyboard,
        theme::{self, DeviceTheme, Finish},
    },
};

pub(super) const DECK_HEIGHT: f32 = 158.0;
const FADER_HEIGHT: f32 = 44.0;
const FADER_ROW_HEIGHT: f32 = 72.0;
const VOICE_BUTTON_HEIGHT: f32 = 20.0;

#[derive(Clone, Copy)]
enum FaderStyle<'a> {
    Inline,
    Rack(&'a DeviceTheme),
}

pub(super) fn show(
    ui: &mut egui::Ui,
    deck: Option<Finish>,
    voices: &mut VoiceCount,
    wheels: &mut Wheels,
    layout: &mut KeyboardLayout,
    stacked: bool,
    held: &[u8],
) -> keyboard::KeysView {
    let show_modes = stacked || layout.mode != KeyboardMode::Stack;
    if let Some(finish) = deck {
        return show_deck(ui, finish, voices, wheels, layout, show_modes, held);
    }
    ui.horizontal(|ui| {
        if layout.active_pads().is_none() {
            voice_control(ui, voices, FaderStyle::Inline);
            voice_mode(ui, layout, None);
        }
        if show_modes {
            ui.separator();
            mode_buttons(ui, layout, None);
            if layout.mode == KeyboardMode::Split {
                split_control(ui, layout);
                ui.label(format!("Split at {}", keyboard::note_name(layout.split_at)));
            }
        }
    });
    let pads = layout.active_pads();
    wheel_controls(ui, wheels, pads.is_none());
    if let Some(notes) = pads {
        keyboard::show_pads(ui, notes, held, 104.0, theme::ACCENT)
    } else {
        keyboard::show(ui, held, voices.get() > 1)
    }
}

fn show_deck(
    ui: &mut egui::Ui,
    finish: Finish,
    voices: &mut VoiceCount,
    wheels: &mut Wheels,
    layout: &mut KeyboardLayout,
    show_modes: bool,
    held: &[u8],
) -> keyboard::KeysView {
    let device = finish.device();
    let gaps = rack_panel::GAP;
    let (deck, painter) = ui.allocate_painter(
        egui::vec2(ui.available_width(), DECK_HEIGHT),
        Sense::hover(),
    );
    painter.rect_filled(deck.rect, 0, rack_panel::instrument_tray(finish));
    let inner = deck.rect.shrink(gaps);
    let left_width = (inner.width() * 0.23).clamp(124.0, 192.0);
    let left = Rect::from_min_size(inner.min, egui::vec2(left_width, inner.height()));
    let sliders = rack_panel::paint(&painter, left, device, "Performance");
    let fader_row = Rect::from_min_size(sliders.min, egui::vec2(sliders.width(), FADER_ROW_HEIGHT));
    let mut sliders_ui = ui.new_child(UiBuilder::new().id_salt("rack-faders").max_rect(fader_row));
    sliders_ui.spacing_mut().item_spacing.x = 4.0;
    let pads = layout.active_pads().is_some();
    sliders_ui.columns(if pads { 2 } else { 3 }, |columns| {
        let style = FaderStyle::Rack(device);
        let offset = usize::from(!pads);
        if !pads {
            voice_control(&mut columns[0], voices, style);
        }
        pitch_bend(&mut columns[offset], wheels, style);
        modulation(&mut columns[offset + 1], wheels, style);
    });
    if !pads {
        let footer = Rect::from_min_max(
            egui::pos2(sliders.left(), sliders.bottom() - VOICE_BUTTON_HEIGHT),
            sliders.max,
        );
        let mut footer_ui = ui.new_child(
            UiBuilder::new()
                .id_salt("rack-voice-buttons")
                .max_rect(footer),
        );
        footer_ui.spacing_mut().item_spacing.x = gaps;
        footer_ui.spacing_mut().interact_size.y = VOICE_BUTTON_HEIGHT;
        voice_mode(&mut footer_ui, layout, Some((footer.width() - gaps) * 0.5));
    }

    let mut key_bed = inner;
    key_bed.min.x = left.right() + gaps;
    if show_modes {
        let right_width = (inner.width() * 0.18).clamp(96.0, 140.0);
        let right = Rect::from_min_max(
            egui::pos2(inner.right() - right_width, inner.top()),
            inner.max,
        );
        key_bed.max.x = right.left() - gaps;
        let options = rack_panel::paint(&painter, right, device, "Key mode");
        let mut mode_ui = ui.new_child(
            UiBuilder::new()
                .id_salt("rack-keyboard-mode")
                .max_rect(options),
        );
        mode_ui.spacing_mut().item_spacing.y = 3.0;
        mode_ui.spacing_mut().interact_size.y = 18.0;
        mode_buttons(&mut mode_ui, layout, Some(options.width()));
        if layout.mode == KeyboardMode::Split {
            mode_ui.spacing_mut().slider_width = (options.width() - 4.0).max(0.0);
            split_control(&mut mode_ui, layout);
            mode_ui.colored_label(
                theme::MODULATION,
                RichText::new(format!("Split {}", keyboard::note_name(layout.split_at)))
                    .monospace()
                    .size(10.0),
            );
        }
    }
    let keys = rack_panel::paint_body(&painter, key_bed, device);
    let mut key_ui = ui.new_child(UiBuilder::new().id_salt("rack-keys").max_rect(keys));
    if let Some(notes) = layout.active_pads() {
        keyboard::show_pads(&mut key_ui, notes, held, keys.height(), device.accent)
    } else {
        keyboard::show_rack(&mut key_ui, held, voices.get() > 1, keys.height(), device)
    }
}

fn voice_control(ui: &mut egui::Ui, voices: &mut VoiceCount, style: FaderStyle<'_>) {
    let mut count = voices.get();
    let label = match style {
        FaderStyle::Inline => Some(ui.label("Voices").id),
        FaderStyle::Rack(_) => None,
    };
    let readout = count.to_string();
    let slider = egui::Slider::new(&mut count, VoiceCount::RANGE).step_by(1.0);
    let mut response = fader(ui, slider, "Voices", &readout, style);
    if let Some(id) = label {
        response = response.labelled_by(id);
    }
    if response
        .on_hover_text("1–16 voices. One voice enables monophonic glide.")
        .changed()
    {
        let Ok(limit) = VoiceCount::new(count) else {
            unreachable!("The voice count control enforces the supported range");
        };
        *voices = limit;
    }
    if matches!(style, FaderStyle::Inline) {
        let mode = if count == 1 { "Mono" } else { "Poly" };
        ui.label(format!("{count} · {mode}"));
    }
}

fn voice_mode(ui: &mut egui::Ui, layout: &mut KeyboardLayout, width: Option<f32>) {
    let control = |label| match width {
        Some(width) => control_button(label, 10.0)
            .small()
            .min_size(egui::vec2(width, VOICE_BUTTON_HEIGHT)),
        None => button(label).small(),
    };
    ui.horizontal(|ui| {
        if ui.add(control("Unison").selected(layout.unison)).clicked() {
            layout.unison = !layout.unison;
        }
        let voices = ui.add(control("Voices"));
        egui::Popup::menu(&voices).show(|ui| {
            ui.checkbox(&mut layout.spread, "Spread polyphonic tuning");
            ui.add(
                egui::Slider::new(&mut layout.detune, KeyboardLayout::DETUNE_RANGE)
                    .suffix(" cents")
                    .text("Detune"),
            );
            ui.horizontal(|ui| {
                ui.label("Priority");
                for (label, priority) in [
                    ("Low", NotePriority::Lowest),
                    ("High", NotePriority::Highest),
                    ("Last", NotePriority::Latest),
                ] {
                    ui.selectable_value(&mut layout.priority, priority, label);
                }
            });
        });
    });
}

fn pitch_bend(ui: &mut egui::Ui, wheels: &mut Wheels, style: FaderStyle<'_>) {
    let value = format!("{:+.0}%", wheels.bend * 100.0);
    let mut slider = egui::Slider::new(&mut wheels.bend, -1.0..=1.0);
    if matches!(style, FaderStyle::Inline) {
        slider = slider.text("Pitch Bend");
    }
    let bend = fader(ui, slider, "Bend", &value, style).on_hover_text("Pitch Bend");
    if !bend.dragged_by(egui::PointerButton::Primary) || !ui.input(|input| input.focused) {
        wheels.bend = 0.0;
    }
}

fn modulation(ui: &mut egui::Ui, wheels: &mut Wheels, style: FaderStyle<'_>) {
    let value = format!("{:.0}%", wheels.modulation * 100.0);
    let mut slider = egui::Slider::new(&mut wheels.modulation, 0.0..=1.0);
    if matches!(style, FaderStyle::Inline) {
        slider = slider.text("Mod Wheel");
    }
    fader(ui, slider, "Mod", &value, style).on_hover_text("Mod Wheel");
}

fn fader(
    ui: &mut egui::Ui,
    slider: egui::Slider<'_>,
    title: &str,
    readout: &str,
    style: FaderStyle<'_>,
) -> egui::Response {
    let slider = slider.show_value(false);
    let FaderStyle::Rack(device) = style else {
        return ui.add(slider);
    };
    let (cell, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), FADER_ROW_HEIGHT),
        Sense::hover(),
    );
    let top = cell.center_top();
    let display = Rect::from_center_size(
        top + egui::vec2(0.0, 7.0),
        egui::vec2(cell.width().min(50.0), 14.0),
    );
    let painter = ui.painter();
    painter.rect_filled(display, 2, device.screen);
    painter.text(
        display.center(),
        Align2::CENTER_CENTER,
        readout,
        FontId::monospace(10.0),
        theme::MODULATION,
    );
    painter.text(
        cell.center_bottom() - egui::vec2(0.0, 5.0),
        Align2::CENTER_CENTER,
        title,
        FontId::monospace(10.0),
        theme::TEXT,
    );
    rack_panel::style_faders(ui, device);
    ui.spacing_mut().slider_width = FADER_HEIGHT;
    ui.spacing_mut().interact_size.y = 21.0;
    let rail = Rect::from_min_size(
        top + egui::vec2(-10.5, 16.0),
        egui::vec2(21.0, FADER_HEIGHT),
    );
    ui.put(
        rail,
        slider
            .vertical()
            .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 0.45 }),
    )
    .accessible_name(title)
}

fn mode_buttons(ui: &mut egui::Ui, layout: &mut KeyboardLayout, width: Option<f32>) {
    for (label, mode) in [
        ("Stack", KeyboardMode::Stack),
        ("Split", KeyboardMode::Split),
        ("Pads", KeyboardMode::Pads),
    ] {
        let choice = button(label).selected(layout.mode == mode);
        let response = if let Some(width) = width {
            ui.add_sized([width, 20.0], choice.small())
        } else {
            ui.add(choice)
        };
        if response.clicked() {
            layout.mode = mode;
        }
    }
}

fn split_control(ui: &mut egui::Ui, layout: &mut KeyboardLayout) {
    ui.add(
        egui::Slider::new(&mut layout.split_at, KeyboardLayout::SPLIT_RANGE)
            .step_by(1.0)
            .show_value(false),
    )
    .on_hover_text("Mixer input 1 plays below the split. Input 2 starts at the split.");
}

pub(super) fn wheel_controls(ui: &mut egui::Ui, wheels: &mut Wheels, show_key_hint: bool) {
    ui.horizontal_wrapped(|ui| {
        pitch_bend(ui, wheels, FaderStyle::Inline);
        modulation(ui, wheels, FaderStyle::Inline);
        if show_key_hint {
            ui.label(
                RichText::new("Lower octave Z X C V B N M · Upper octave A W S E D F T G Y H U J")
                    .small()
                    .color(theme::MUTED),
            );
        }
    });
}
