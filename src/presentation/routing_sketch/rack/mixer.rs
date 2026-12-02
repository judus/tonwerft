//! Mixer strips for rack devices and the stereo master.

use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense};
use std::{collections::HashMap, time::Duration};

use super::super::rack_panel::{self, GAP, RackFrame};
use super::{Device, Performance, Session};
use crate::playback::rack::{effects::Target, mix::Meters};
use crate::presentation::{
    components::{PanelBody, PanelSlots, control_button, readout},
    theme::{self, DeviceTheme, Finish},
};

const MIN_STRIP_WIDTH: f32 = 123.0;
const SILENCE_DB: f64 = -60.0;

#[derive(Default)]
pub(super) struct Panel {
    visible: bool,
    collapsed: bool,
    clip_until: f64,
}

impl Panel {
    pub(super) fn menu(&mut self, ui: &mut egui::Ui) {
        if ui.selectable_label(self.visible, "Mixer").clicked() {
            self.visible = !self.visible;
            ui.close();
        }
    }

    pub(super) fn dock(
        &mut self,
        ui: &mut egui::Ui,
        session: &mut Session,
        performance: &mut HashMap<usize, Performance>,
        finish: Finish,
        meters: &Meters,
    ) {
        if !self.visible {
            return;
        }

        let frame = RackFrame::new(finish, None);
        let dock = RackFrame::dock("rack-mixer");
        if self.collapsed {
            dock.exact_size(RackFrame::DOCK_OVERHEAD).show(ui, |ui| {
                frame.show_collapsible(ui, "Mixer", &mut self.collapsed, |_| {});
            });
            return;
        }

        let theme = finish.device();
        let master_width = PanelSlots::minimum_width(ui.painter(), "Master", MIN_STRIP_WIDTH, 0.0);
        let show_return = session
            .effects
            .iter()
            .any(|fx| fx.target == Some(Target::Return));
        let return_width = if show_return { master_width + GAP } else { 0.0 };
        let channel_width = (ui.available_width()
            - RackFrame::RAILS_WIDTH
            - 3.0 * GAP
            - master_width
            - return_width)
            .max(0.0);
        let channels: Vec<_> = session
            .devices
            .iter_mut()
            .filter_map(|channel| {
                let instrument = &session.instruments[channel.instrument];
                performance
                    .entry(channel.id)
                    .or_default()
                    .has_audio_output(&channel.diagram.graph, channel.routes)
                    .then(|| {
                        let name = instrument.label();
                        let width =
                            PanelSlots::minimum_width(ui.painter(), name, MIN_STRIP_WIDTH, 0.0)
                                .min(channel_width.max(MIN_STRIP_WIDTH));
                        (channel, name, width)
                    })
            })
            .collect();
        ui.ctx().request_repaint_after(Duration::from_millis(33));
        let now = ui.input(|input| input.time);
        if meters.master.into_iter().any(|peak| peak > 1.0) {
            self.clip_until = now + 1.0;
        }
        let scroll = egui::style::ScrollStyle::solid();
        let scrollbar = scrollbar_height(&channels, channel_width, &scroll);
        let overhead = RackFrame::DOCK_OVERHEAD + 2.0 * GAP + scrollbar;
        let height = (ui.available_height() - overhead).clamp(0.0, PanelSlots::HEIGHT);
        dock.exact_size(height + overhead).show(ui, |ui| {
            frame.show_collapsible(ui, "Mixer", &mut self.collapsed, |ui| {
                egui::Frame::new()
                    .fill(rack_panel::instrument_tray(finish))
                    .inner_margin(GAP)
                    .show(ui, |ui| {
                        ui.spacing_mut().scroll = scroll;
                        let width = ui.available_width();
                        let (row, _) = ui.allocate_exact_size(
                            egui::vec2(width, height + scrollbar),
                            Sense::hover(),
                        );
                        let master_bounds = Rect::from_min_size(
                            row.right_top() - egui::vec2(master_width, 0.0),
                            egui::vec2(master_width, height),
                        );
                        let bank = Rect::from_min_max(
                            row.min,
                            egui::pos2(master_bounds.left() - GAP - return_width, row.bottom()),
                        );
                        channel_bank(ui, bank, height, channels, theme, meters);
                        if show_return {
                            return_strip(
                                ui,
                                master_bounds.translate(egui::vec2(-return_width, 0.0)),
                                &mut session.return_level,
                                theme,
                                meters.aux,
                            );
                        }
                        let slots = PanelSlots::new(master_bounds);
                        let mut master = strip(ui, slots, "Master", theme, "master");
                        master_controls(
                            &mut master,
                            slots,
                            &mut session.master_level,
                            theme,
                            meters.master,
                            now < self.clip_until,
                        );
                    });
            });
        });
    }
}

fn scrollbar_height(
    channels: &[(&mut Device, &str, f32)],
    channel_width: f32,
    scroll: &egui::style::ScrollStyle,
) -> f32 {
    let content = channels
        .iter()
        .fold(-GAP, |total, (_, _, width)| total + width + GAP);
    if content > channel_width {
        scroll.allocated_width()
    } else {
        0.0
    }
}

fn return_strip(
    ui: &mut egui::Ui,
    bounds: Rect,
    level: &mut f64,
    theme: &DeviceTheme,
    peaks: [f64; 2],
) {
    let slots = PanelSlots::new(bounds);
    let mut aux = strip(ui, slots, "Return", theme, "aux-return");
    metered_fader(&mut aux, slots, level, theme, peaks, "Return level");
}

fn channel_bank(
    ui: &mut egui::Ui,
    bank: Rect,
    height: f32,
    channels: Vec<(&mut Device, &str, f32)>,
    theme: &DeviceTheme,
    meters: &Meters,
) {
    if bank.width() <= 0.0 || channels.is_empty() {
        return;
    }
    let mut bank_ui = ui.new_child(egui::UiBuilder::new().max_rect(bank));
    bank_ui.set_clip_rect(ui.clip_rect().intersect(bank));
    egui::ScrollArea::horizontal()
        .id_salt("mixer-channels")
        .max_width(bank.width())
        .min_scrolled_width(0.0)
        .auto_shrink([false, true])
        .show(&mut bank_ui, |ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            ui.horizontal_top(|ui| {
                for (channel, name, width) in channels {
                    let (bounds, _) =
                        ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
                    let slots = PanelSlots::new(bounds);
                    let mut controls = strip(ui, slots, name, theme, channel.id);
                    let peaks = meters
                        .channels
                        .get(&channel.id)
                        .copied()
                        .unwrap_or_default();
                    channel_controls(&mut controls, slots, channel, theme, peaks);
                }
            });
        });
}

fn strip(
    ui: &mut egui::Ui,
    slots: PanelSlots,
    title: &str,
    theme: &DeviceTheme,
    id: impl egui::AsIdSalt + Copy,
) -> egui::Ui {
    slots.paint(ui.painter(), theme, title, 0.0, PanelBody::Continuous);
    ui.interact(
        slots.header(),
        ui.scope_id().with(("mixer-title", id)),
        Sense::hover(),
    )
    .on_hover_text(title);
    let mut controls = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(slots.bounds()));
    controls.set_clip_rect(ui.clip_rect().intersect(slots.bounds()));
    controls
}

fn channel_controls(
    ui: &mut egui::Ui,
    slots: PanelSlots,
    channel: &mut Device,
    theme: &DeviceTheme,
    peaks: [f64; 2],
) {
    let mix = &mut channel.mix;
    balance(
        ui,
        slots.control_content(slots.top_controls()),
        &mut mix.balance,
    );
    let (send, body) = send_and_fader(slots);
    if send.is_positive() {
        send_control(ui, send, &mut mix.send);
    }
    let rail = fader(ui, body, -13.0, &mut mix.level, "Channel level", theme);
    stereo_meter(ui, rail, theme, peaks);

    let buttons = slots.bottom_controls();
    if ui
        .put(
            slots.button(buttons, 0, 2),
            control_button("M", 9.0).small().selected(mix.muted),
        )
        .accessible_name("Mute")
        .on_hover_text("Mute")
        .clicked()
    {
        mix.muted = !mix.muted;
    }
    if ui
        .add_enabled_ui(channel.powered, |ui| {
            ui.put(
                slots.button(buttons, 1, 2),
                control_button("S", 9.0).small().selected(mix.solo),
            )
            .accessible_name("Solo")
            .on_hover_text("Solo")
        })
        .inner
        .clicked()
    {
        mix.solo = !mix.solo;
    }
}

fn send_and_fader(slots: PanelSlots) -> (Rect, Rect) {
    let mut body = slots.control_content(slots.body());
    let height = (body.height() * 0.22).min(26.0);
    let height = if height >= 10.0 { height } else { 0.0 };
    let send = Rect::from_min_size(body.min, egui::vec2(body.width(), height));
    body.set_top(send.bottom());
    (send, body)
}

fn send_control(ui: &mut egui::Ui, row: Rect, level: &mut f64) {
    let row = row.shrink2(egui::vec2(PanelSlots::INSET, 1.0));
    let rail = Rect::from_min_max(row.min + egui::vec2(32.0, 0.0), row.max);
    ui.painter().text(
        row.left_center(),
        Align2::LEFT_CENTER,
        "SEND",
        FontId::monospace(9.0),
        theme::TEXT,
    );
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = rail.width();
        ui.spacing_mut().interact_size.y = rail.height().min(20.0);
        ui.put(
            rail,
            egui::Slider::new(level, 0.0..=1.0)
                .show_value(false)
                .step_by(0.01),
        )
        .accessible_name("Shared return send")
        .on_hover_text(format!("Post-fader send · {}", level_label(*level)));
    });
}

fn balance(ui: &mut egui::Ui, slot: Rect, balance: &mut f64) {
    let row = slot.shrink2(egui::vec2(PanelSlots::INSET, 2.0));
    let label_width = 18.0;
    let rail = row.shrink2(egui::vec2(label_width, 0.0));
    for (label, x) in [
        ("L", row.left() + label_width * 0.5),
        ("R", row.right() - label_width * 0.5),
    ] {
        ui.painter().text(
            egui::pos2(x, row.center().y),
            Align2::CENTER_CENTER,
            label,
            FontId::monospace(9.0),
            theme::TEXT,
        );
    }
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = rail.width();
        ui.spacing_mut().interact_size.y = rail.height().min(20.0);
        ui.put(
            rail,
            egui::Slider::new(balance, -1.0..=1.0)
                .show_value(false)
                .step_by(0.01),
        )
        .accessible_name("Stereo balance")
        .on_hover_text(balance_label(*balance));
    });
}

fn master_controls(
    ui: &mut egui::Ui,
    slots: PanelSlots,
    level: &mut f64,
    theme: &DeviceTheme,
    peaks: [f64; 2],
    clipping: bool,
) {
    if clipping {
        let label = egui::Label::new(RichText::new("CLIP").color(ui.visuals().error_fg_color));
        ui.put(slots.control_content(slots.top_controls()), label);
    }
    metered_fader(ui, slots, level, theme, peaks, "Master level");
}

fn metered_fader(
    ui: &mut egui::Ui,
    slots: PanelSlots,
    level: &mut f64,
    theme: &DeviceTheme,
    peaks: [f64; 2],
    name: &str,
) {
    let (_, body) = send_and_fader(slots);
    let rail = fader(ui, body, -13.0, level, name, theme);
    stereo_meter(ui, rail, theme, peaks);
}

fn fader(
    ui: &mut egui::Ui,
    body: Rect,
    offset: f32,
    level: &mut f64,
    name: &str,
    theme: &DeviceTheme,
) -> Rect {
    let padding = GAP.min(body.height() * 0.1);
    let display_height = 18.0_f32.min(body.height() * 0.3);
    let display = Rect::from_center_size(
        body.center_bottom() - egui::vec2(0.0, padding + display_height / 2.0),
        egui::vec2(70.0, display_height),
    );
    let height = display.top() - body.top() - 2.0 * padding;
    let rail = Rect::from_min_size(
        body.center_top() + egui::vec2(offset - 11.0, padding),
        egui::vec2(22.0, height),
    );
    ui.scope(|ui| {
        rack_panel::style_faders(ui, theme);
        ui.spacing_mut().slider_width = rail.height();
        ui.spacing_mut().interact_size.y = rail.width();
        ui.put(
            rail,
            egui::Slider::new(level, 0.0..=1.0)
                .logarithmic(true)
                .smallest_positive(0.001)
                .vertical()
                .show_value(false)
                .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 0.45 }),
        )
        .accessible_name(name)
        .on_hover_text(level_label(*level));
    });
    readout(
        ui.painter(),
        display,
        theme,
        &level_label(*level),
        10.0,
        1.0,
    );
    rail
}

fn stereo_meter(ui: &mut egui::Ui, fader: Rect, theme: &DeviceTheme, peaks: [f64; 2]) {
    let mut top = fader.right_top() + egui::vec2(GAP, 0.0);
    for (name, peak) in ["Left", "Right"].into_iter().zip(peaks) {
        let rail = Rect::from_min_size(top, egui::vec2(8.0, fader.height()));
        ui.interact(rail, ui.scope_id().with(name), Sense::hover())
            .on_hover_text(format!("{name} peak · {}", level_label(peak)));
        let painter = ui.painter();
        let color = if peak > 1.0 {
            Color32::from_rgb(220, 90, 80)
        } else {
            theme.accent
        };
        let height = meter_fraction(peak) * rail.height();
        painter.rect_filled(rail, 1, theme.screen);
        let filled = Rect::from_min_max(
            egui::pos2(rail.left(), rail.bottom() - height),
            rail.right_bottom(),
        );
        painter.rect_filled(filled, 1, color);
        top.x += 11.0;
    }
}

fn level_label(level: f64) -> String {
    if level <= 0.0 {
        "−∞ dB".into()
    } else {
        format!("{:.1} dB", 20.0 * level.log10())
    }
}

fn balance_label(balance: f64) -> String {
    if balance == 0.0 {
        "Centered".into()
    } else {
        let side = if balance < 0.0 { "Left" } else { "Right" };
        format!("{side} {:.0}%", balance.abs() * 100.0)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Normalized display coordinates fit in f32."
)]
fn meter_fraction(peak: f64) -> f32 {
    ((20.0 * peak.log10() - SILENCE_DB) / -SILENCE_DB).clamp(0.0, 1.0) as f32
}
