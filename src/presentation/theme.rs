use eframe::egui::{self, Color32, FontId, Stroke, TextStyle};

pub(super) const ACCENT: Color32 = Color32::from_rgb(103, 211, 193);
pub(super) const MUTED: Color32 = Color32::from_rgb(137, 151, 166);
pub(super) const PANEL: Color32 = Color32::from_rgb(25, 32, 40);
pub(super) const EDGE: Color32 = Color32::from_rgb(48, 60, 73);

// Native widget and custom component appearance share the same palette.
pub(super) const TEXT: Color32 = Color32::from_rgb(223, 232, 240);
pub(super) const WORKSPACE: Color32 = Color32::from_rgb(17, 23, 30);
pub(super) const CANVAS: Color32 = Color32::from_rgb(13, 19, 26);
pub(super) const CANVAS_GRID: Color32 = Color32::from_rgb(33, 43, 54);
pub(super) const NOTE: Color32 = Color32::from_rgb(237, 188, 112);
pub(super) const GATE: Color32 = Color32::from_rgb(187, 151, 238);
pub(super) const SYNC: Color32 = Color32::from_rgb(240, 146, 111);
pub(super) const AUDIO: Color32 = Color32::from_rgb(115, 177, 241);
pub(super) const MODULATION: Color32 = Color32::from_rgb(98, 183, 255);
pub(super) const MOD_ROUTE: Color32 = Color32::from_rgb(237, 150, 215);

pub(super) const BUTTON_BORDER: Stroke = Stroke {
    width: 1.0,
    color: EDGE,
};
pub(super) const BUTTON_RADIUS: u8 = 2;
pub(super) const CARD_RADIUS: u8 = 6;
pub(super) const CARD_SHADOW: egui::epaint::Shadow = egui::epaint::Shadow {
    offset: [0, 4],
    blur: 6,
    spread: 0,
    color: Color32::from_black_alpha(51),
};
pub(super) const DISPLAY_BORDER: Color32 = EDGE;
pub(super) const DISPLAY_RADIUS: u8 = 2;
pub(super) const KNOB_TRACK: Color32 = Color32::from_rgb(40, 53, 63);
pub(super) const KNOB_BASE: Color32 = Color32::from_rgb(13, 20, 26);
pub(super) const KNOB_BEVEL: Color32 = Color32::from_rgb(69, 86, 98);
pub(super) const KNOB_HIGHLIGHT: Color32 = Color32::from_rgb(89, 108, 120);
pub(super) const KNOB_SHADOW: Color32 = Color32::from_black_alpha(140);
pub(super) const KEY_LIGHT: Color32 = Color32::from_rgb(96, 111, 126);
pub(super) const KEY_DARK: Color32 = Color32::from_rgb(16, 22, 29);

pub(super) fn panel_divider(face: Color32) -> Stroke {
    Stroke::new(2.0, face.lerp_to_gamma(Color32::BLACK, 0.60))
}

const INSTRUMENT_TITLE_FACE: &str = "Noto Sans Bold";

pub(super) fn instrument_title_font() -> FontId {
    FontId::new(21.0, egui::FontFamily::Name(INSTRUMENT_TITLE_FACE.into()))
}

pub(crate) fn configure(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        INSTRUMENT_TITLE_FACE.into(),
        egui::FontData::from_static(include_bytes!("fonts/NotoSans-Bold.ttf")).into(),
    );
    let mut title_faces = fonts.families[&egui::FontFamily::Proportional].clone();
    title_faces.insert(0, INSTRUMENT_TITLE_FACE.into());
    fonts
        .families
        .insert(instrument_title_font().family, title_faces);
    ctx.set_fonts(fonts);

    let mut style = (*ctx.global_style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = WORKSPACE;
    style.visuals.window_fill = PANEL;
    style.visuals.extreme_bg_color = CANVAS;
    style.visuals.selection.bg_fill = Color32::from_rgb(37, 84, 82);
    style.visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(35, 45, 56);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(48, 66, 77);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(48, 86, 85);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, ACCENT);
    for state in [
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
    ] {
        state.weak_bg_fill = state.bg_fill;
    }
    style.spacing.item_spacing = egui::vec2(12.0, 12.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.interact_size.y = 30.0;
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(13.0));
    ctx.set_global_style(style);
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Finish {
    #[default]
    FlightDeck,
    FieldUnit,
    LabTerminal,
}

impl Finish {
    pub(super) const ALL: [Self; 3] = [Self::FlightDeck, Self::FieldUnit, Self::LabTerminal];

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::FlightDeck => "Flight Deck",
            Self::FieldUnit => "Field Unit",
            Self::LabTerminal => "Lab Terminal",
        }
    }

    pub(super) const fn device(self) -> &'static DeviceTheme {
        match self {
            Self::FlightDeck => &FLIGHT_DECK,
            Self::FieldUnit => &FIELD_UNIT,
            Self::LabTerminal => &LAB_TERMINAL,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Hardware {
    SlottedScrews,
    HexBolts,
    VentSlots,
}

#[derive(Clone, Copy)]
pub(super) struct DeviceTheme {
    pub(super) shell: Color32,
    pub(super) shell_edge: Color32,
    pub(super) plate: [Color32; 2],
    pub(super) header: [Color32; 2],
    pub(super) engraving: Color32,
    pub(super) accent: Color32,
    pub(super) screen: Color32,
    pub(super) screen_grid: Color32,
    pub(super) knob: Color32,
    pub(super) hardware: Hardware,
}

const FLIGHT_DECK: DeviceTheme = DeviceTheme {
    shell: Color32::from_rgb(67, 83, 96),
    shell_edge: Color32::from_rgb(120, 140, 153),
    plate: [Color32::from_rgb(40, 52, 63), Color32::from_rgb(23, 31, 41)],
    header: [
        Color32::from_rgb(159, 184, 199),
        Color32::from_rgb(98, 124, 143),
    ],
    engraving: Color32::from_rgb(9, 24, 33),
    accent: Color32::from_rgb(113, 222, 255),
    screen: Color32::from_rgb(5, 20, 29),
    screen_grid: Color32::from_rgb(23, 50, 62),
    knob: Color32::from_rgb(62, 83, 101),
    hardware: Hardware::SlottedScrews,
};

const FIELD_UNIT: DeviceTheme = DeviceTheme {
    shell: Color32::from_rgb(69, 70, 46),
    shell_edge: Color32::from_rgb(127, 128, 84),
    plate: [Color32::from_rgb(55, 55, 36), Color32::from_rgb(31, 32, 24)],
    header: [
        Color32::from_rgb(115, 113, 74),
        Color32::from_rgb(78, 78, 47),
    ],
    engraving: Color32::from_rgb(255, 245, 211),
    accent: Color32::from_rgb(255, 190, 87),
    screen: Color32::from_rgb(28, 18, 8),
    screen_grid: Color32::from_rgb(67, 47, 21),
    knob: Color32::from_rgb(89, 78, 48),
    hardware: Hardware::HexBolts,
};

const LAB_TERMINAL: DeviceTheme = DeviceTheme {
    shell: Color32::from_rgb(173, 181, 164),
    shell_edge: Color32::from_rgb(227, 236, 217),
    plate: [Color32::from_rgb(38, 50, 47), Color32::from_rgb(19, 28, 27)],
    header: [
        Color32::from_rgb(230, 237, 221),
        Color32::from_rgb(173, 191, 178),
    ],
    engraving: Color32::from_rgb(19, 40, 32),
    accent: Color32::from_rgb(159, 249, 170),
    screen: Color32::from_rgb(7, 23, 13),
    screen_grid: Color32::from_rgb(25, 57, 34),
    knob: Color32::from_rgb(81, 95, 89),
    hardware: Hardware::VentSlots,
};

impl DeviceTheme {
    pub(super) fn tinted(self, color: Option<[u8; 3]>) -> Self {
        let Some([red, green, blue]) = color else {
            return self;
        };
        let tint = Color32::from_rgb(red, green, blue);
        let tint_surface = |surface: Color32| surface.lerp_to_gamma(tint, 0.30);
        Self {
            shell: tint_surface(self.shell),
            shell_edge: tint_surface(self.shell_edge),
            plate: self.plate.map(tint_surface),
            header: self.header.map(tint_surface),
            ..self
        }
    }

    pub(super) fn apply(&self, ui: &mut egui::Ui) {
        let visuals = &mut ui.style_mut().visuals;
        visuals.window_fill = self.plate[0];
        visuals.selection.bg_fill = self.plate[0].lerp_to_gamma(self.accent, 0.19);
        visuals.selection.stroke.color = self.accent;
        for (widget, mix) in [
            (&mut visuals.widgets.inactive, 0.0),
            (&mut visuals.widgets.hovered, 0.12),
            (&mut visuals.widgets.active, 0.20),
        ] {
            widget.bg_fill = self.plate[0].lerp_to_gamma(self.accent, mix);
            widget.weak_bg_fill = widget.bg_fill;
        }
        visuals.widgets.active.fg_stroke.color = self.accent;
    }
}
