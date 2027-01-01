//! Material Expressive 3 UI kit shared by the Winger Dash launcher and installer.
//!
//! Everything here is drawn on top of `egui` primitives so both apps look and
//! animate identically: dark tonal palette derived from the brand green,
//! expressive pill buttons with press/hover springs, M3 switches, rounded
//! progress indicators and a vector icon set (no external icon fonts).

#[cfg(not(windows))]
pub mod desktop;
pub mod i18n;
pub mod icons;
pub mod theme;
pub mod widgets;

use std::sync::Arc;

use egui::{ColorImage, Context, FontData, FontDefinitions, FontFamily, TextureHandle, TextureOptions};

pub use icons::Icon;
pub use widgets::{anim_color, lerp, mix, progress_bar, ExpressiveButton, TonalButton};

const FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/GolosText-Regular.ttf");
const FONT_MEDIUM: &[u8] = include_bytes!("../assets/fonts/GolosText-Medium.ttf");
const FONT_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/GolosText-SemiBold.ttf");
const FONT_BOLD: &[u8] = include_bytes!("../assets/fonts/GolosText-Bold.ttf");
const FONT_BLACK: &[u8] = include_bytes!("../assets/fonts/GolosText-Black.ttf");

/// Linux application id: window class, icon and desktop entry name.
pub const APP_ID: &str = "winger-dash-launcher";

/// Rounded 512x512 brand logo (PNG, transparent corners).
pub const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");

pub const FAMILY_MEDIUM: &str = "Golos Medium";
pub const FAMILY_SEMIBOLD: &str = "Golos SemiBold";
pub const FAMILY_BOLD: &str = "Golos Bold";
pub const FAMILY_BLACK: &str = "Golos Black";

/// Font weights used throughout the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    SemiBold,
    Bold,
    Black,
}

impl Weight {
    pub fn family(self) -> FontFamily {
        match self {
            Weight::Regular => FontFamily::Proportional,
            Weight::Medium => FontFamily::Name(FAMILY_MEDIUM.into()),
            Weight::SemiBold => FontFamily::Name(FAMILY_SEMIBOLD.into()),
            Weight::Bold => FontFamily::Name(FAMILY_BOLD.into()),
            Weight::Black => FontFamily::Name(FAMILY_BLACK.into()),
        }
    }

    pub fn font(self, size: f32) -> egui::FontId {
        egui::FontId::new(size, self.family())
    }
}

/// Installs fonts, dark visuals and expressive spacing into the egui context.
pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();

    let families: [(&str, &[u8], Option<&str>); 5] = [
        ("wdps-regular", FONT_REGULAR, None),
        ("wdps-medium", FONT_MEDIUM, Some(FAMILY_MEDIUM)),
        ("wdps-semibold", FONT_SEMIBOLD, Some(FAMILY_SEMIBOLD)),
        ("wdps-bold", FONT_BOLD, Some(FAMILY_BOLD)),
        ("wdps-black", FONT_BLACK, Some(FAMILY_BLACK)),
    ];

    for (key, bytes, _) in &families {
        fonts.font_data.insert(
            (*key).to_owned(),
            Arc::new(FontData::from_static(bytes)),
        );
    }

    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.insert(0, "wdps-regular".to_owned());
    }
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.insert(0, "wdps-regular".to_owned());
    }
    for (_, _, family) in &families {
        if let Some(family) = family {
            fonts
                .families
                .insert(FontFamily::Name((*family).into()), vec![
                    family_key(family).to_owned(),
                ]);
        }
    }

    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals(theme::visuals());

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.button_padding = egui::vec2(16.0, 8.0);
        style.spacing.window_margin = egui::Margin::same(0);
        style.visuals = theme::visuals();
        style.animation_time = 0.18;
        style.text_styles.insert(
            egui::TextStyle::Body,
            Weight::Regular.font(15.0),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            Weight::SemiBold.font(15.0),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            Weight::Regular.font(12.0),
        );
    });
}

fn family_key(family: &str) -> &'static str {
    match family {
        FAMILY_MEDIUM => "wdps-medium",
        FAMILY_SEMIBOLD => "wdps-semibold",
        FAMILY_BOLD => "wdps-bold",
        FAMILY_BLACK => "wdps-black",
        _ => "wdps-regular",
    }
}

/// Decodes the embedded logo into an egui texture.
pub fn logo_texture(ctx: &Context) -> TextureHandle {
    let rgba = decode_logo();
    let size = [rgba.width, rgba.height];
    let image = ColorImage::from_rgba_unmultiplied([size[0] as usize, size[1] as usize], &rgba.rgba);
    ctx.load_texture("wdps-logo", image, TextureOptions::LINEAR)
}

/// Window/taskbar icon built from the embedded logo.
pub fn app_icon() -> egui::IconData {
    let rgba = decode_logo();
    egui::IconData {
        rgba: rgba.rgba,
        width: rgba.width,
        height: rgba.height,
    }
}

struct RawLogo {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

fn decode_logo() -> RawLogo {
    let img = image::load_from_memory(LOGO_PNG)
        .expect("embedded logo is a valid PNG")
        .to_rgba8();
    let (width, height) = img.dimensions();
    RawLogo {
        rgba: img.into_raw(),
        width,
        height,
    }
}
