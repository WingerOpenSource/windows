//! Dark Material Expressive 3 tonal palette built around the Winger Dash green.

use egui::{Color32, CornerRadius, Margin, Stroke, Visuals};

pub const BG: Color32 = Color32::from_rgb(0x0B, 0x11, 0x10);
pub const SURFACE_1: Color32 = Color32::from_rgb(0x12, 0x1A, 0x18);
pub const SURFACE_2: Color32 = Color32::from_rgb(0x17, 0x21, 0x1E);
pub const SURFACE_3: Color32 = Color32::from_rgb(0x1D, 0x28, 0x25);
pub const SURFACE_4: Color32 = Color32::from_rgb(0x25, 0x31, 0x2D);
pub const SURFACE_5: Color32 = Color32::from_rgb(0x2E, 0x3B, 0x37);

pub const OUTLINE: Color32 = Color32::from_rgb(0x3D, 0x4C, 0x47);
pub const OUTLINE_VARIANT: Color32 = Color32::from_rgb(0x2A, 0x36, 0x32);

pub const TEXT: Color32 = Color32::from_rgb(0xE2, 0xED, 0xE8);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0xA6, 0xB8, 0xB1);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x74, 0x86, 0x7F);

pub const PRIMARY: Color32 = Color32::from_rgb(0x5C, 0xDD, 0xB4);
pub const ON_PRIMARY: Color32 = Color32::from_rgb(0x00, 0x38, 0x28);
pub const PRIMARY_CONTAINER: Color32 = Color32::from_rgb(0x00, 0x51, 0x3F);
pub const ON_PRIMARY_CONTAINER: Color32 = Color32::from_rgb(0x9E, 0xF7, 0xD8);

pub const ERROR: Color32 = Color32::from_rgb(0xFF, 0xB4, 0xAB);
pub const ON_ERROR: Color32 = Color32::from_rgb(0x69, 0x00, 0x03);
pub const ERROR_CONTAINER: Color32 = Color32::from_rgb(0x93, 0x00, 0x0A);
pub const ON_ERROR_CONTAINER: Color32 = Color32::from_rgb(0xFF, 0xDA, 0xD5);

/// Status-button colors.
pub const BLUE: Color32 = Color32::from_rgb(0x4C, 0x8D, 0xFF);
pub const ON_BLUE: Color32 = Color32::from_rgb(0x02, 0x1A, 0x3D);
pub const GREEN: Color32 = Color32::from_rgb(0x4B, 0xD8, 0x87);
pub const ON_GREEN: Color32 = Color32::from_rgb(0x00, 0x38, 0x1B);
pub const RED: Color32 = Color32::from_rgb(0xFF, 0x62, 0x58);
pub const ON_RED: Color32 = Color32::from_rgb(0x3F, 0x06, 0x03);
pub const YELLOW: Color32 = Color32::from_rgb(0xFF, 0xC8, 0x45);
pub const ON_YELLOW: Color32 = Color32::from_rgb(0x2E, 0x20, 0x00);

pub const DISCORD_BLURPLE: Color32 = Color32::from_rgb(0x58, 0x65, 0xF2);

pub fn visuals() -> Visuals {
    let mut v = Visuals::dark();
    v.override_text_color = Some(TEXT);
    v.panel_fill = BG;
    v.window_fill = SURFACE_3;
    v.window_stroke = Stroke::new(1.0, OUTLINE_VARIANT);
    v.window_corner_radius = CornerRadius::same(28);
    v.extreme_bg_color = SURFACE_1;
    v.faint_bg_color = SURFACE_2;
    v.code_bg_color = SURFACE_2;
    v.hyperlink_color = PRIMARY;
    v.warn_fg_color = YELLOW;
    v.error_fg_color = ERROR;

    v.widgets.noninteractive.bg_fill = SURFACE_2;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_DIM);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(16);

    v.widgets.inactive.bg_fill = SURFACE_4;
    v.widgets.inactive.weak_bg_fill = SURFACE_3;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.corner_radius = CornerRadius::same(16);

    v.widgets.hovered.bg_fill = SURFACE_5;
    v.widgets.hovered.weak_bg_fill = SURFACE_4;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.corner_radius = CornerRadius::same(16);

    v.widgets.active.bg_fill = OUTLINE;
    v.widgets.active.weak_bg_fill = OUTLINE_VARIANT;
    v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.active.corner_radius = CornerRadius::same(16);

    v.widgets.open.bg_fill = SURFACE_4;
    v.widgets.open.weak_bg_fill = SURFACE_3;
    v.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.open.corner_radius = CornerRadius::same(16);

    v.selection.bg_fill = PRIMARY_CONTAINER;
    v.selection.stroke = Stroke::new(1.0, ON_PRIMARY_CONTAINER);
    v.text_edit_bg_color = Some(SURFACE_1);
    v
}

/// Margin helper (M3-style 24dp screen padding).
pub fn pad(all: i8) -> Margin {
    Margin::same(all)
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE_3)
        .corner_radius(CornerRadius::same(22))
        .inner_margin(Margin::same(18))
}

pub fn dialog_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE_3)
        .corner_radius(CornerRadius::same(28))
        .inner_margin(Margin::same(28))
        .shadow(egui::epaint::Shadow {
            offset: [0, 10],
            blur: 48,
            spread: 0,
            color: Color32::from_black_alpha(150),
        })
}

/// Soft exponential ease-out used for enter animations.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}
