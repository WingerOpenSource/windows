//! Expressive Material 3 widgets painted directly on egui painters.

use egui::{
    pos2, vec2, Align2, Color32, Context, CornerRadius, Id, Painter, Pos2, Rect, Response, Sense,
    Shape, Stroke, StrokeKind, TextureHandle, Ui, Vec2, ViewportCommand,
};
use egui::epaint::RectShape;

use crate::icons::{self, Icon};
use crate::theme;
use crate::Weight;

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        lerp(a.r() as f32, b.r() as f32, t).round() as u8,
        lerp(a.g() as f32, b.g() as f32, t).round() as u8,
        lerp(a.b() as f32, b.b() as f32, t).round() as u8,
    )
}

/// Smoothly animates a color towards `target` (channels animated separately).
pub fn anim_color(ctx: &Context, id: Id, target: Color32, duration: f32) -> Color32 {
    let r = ctx.animate_value_with_time(id.with("r"), target.r() as f32, duration);
    let g = ctx.animate_value_with_time(id.with("g"), target.g() as f32, duration);
    let b = ctx.animate_value_with_time(id.with("b"), target.b() as f32, duration);
    Color32::from_rgb(r.round() as u8, g.round() as u8, b.round() as u8)
}

/// Filled pill button with hover lift and press spring.
pub struct ExpressiveButton<'a> {
    id: Id,
    label: &'a str,
    icon: Option<Icon>,
    size: Vec2,
    bg: Color32,
    fg: Color32,
    font_size: f32,
    weight: Weight,
    enabled: bool,
    shadow: bool,
}

impl<'a> ExpressiveButton<'a> {
    pub fn new(id: impl std::hash::Hash, label: &'a str) -> Self {
        Self {
            id: Id::new(id),
            label,
            icon: None,
            size: vec2(160.0, 48.0),
            bg: theme::PRIMARY,
            fg: theme::ON_PRIMARY,
            font_size: 16.0,
            weight: Weight::SemiBold,
            enabled: true,
            shadow: true,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn size(mut self, w: f32, h: f32) -> Self {
        self.size = vec2(w, h);
        self
    }

    pub fn colors(mut self, bg: Color32, fg: Color32) -> Self {
        self.bg = bg;
        self.fg = fg;
        self
    }

    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = size;
        self
    }

    pub fn weight(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn no_shadow(mut self) -> Self {
        self.shadow = false;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let ctx = ui.ctx().clone();
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(self.size, sense);
        if !ui.is_rect_visible(rect) {
            return response;
        }

        let hovered = self.enabled && response.hovered();
        let pressed = self.enabled && response.is_pointer_button_down_on();
        let h = ctx.animate_bool_with_time(self.id.with("hover"), hovered, 0.16);
        let p = ctx.animate_bool_with_time(self.id.with("press"), pressed, 0.08);
        let scale = 1.0 + 0.022 * h - 0.05 * p;
        let r = Rect::from_center_size(rect.center(), self.size * scale);
        let radius = CornerRadius::same((r.height() * 0.5).min(255.0).round() as u8);

        let mut bg = mix(self.bg, Color32::WHITE, 0.10 * h);
        bg = mix(bg, Color32::BLACK, 0.14 * p);
        let mut fg = self.fg;
        let mut shadow_alpha = 70.0 + 45.0 * h;
        if !self.enabled {
            bg = bg.gamma_multiply(0.38);
            fg = fg.gamma_multiply(0.45);
            shadow_alpha = 0.0;
        }

        let painter = ui.painter_at(rect.expand(28.0));
        if self.shadow && shadow_alpha > 1.0 {
            let sh = RectShape::filled(
                r.translate(vec2(0.0, 4.0 + 4.0 * h)),
                radius,
                Color32::from_black_alpha(shadow_alpha as u8),
            )
            .with_blur_width(16.0 + 8.0 * h);
            painter.add(sh);
        }
        painter.rect_filled(r, radius, bg);

        let font = self.weight.font(self.font_size);
        let galley = painter.layout_no_wrap(self.label.to_owned(), font, fg);
        let icon_size = (r.height() * 0.4).min(24.0);
        let gap = icon_size * 0.42;
        let icons_w = if self.icon.is_some() { icon_size + gap } else { 0.0 };
        let total = galley.size().x + icons_w;
        let start_x = r.center().x - total * 0.5;
        if let Some(ic) = self.icon {
            icons::paint(
                &painter,
                ic,
                pos2(start_x + icon_size * 0.5, r.center().y),
                icon_size,
                fg,
            );
        }
        painter.galley(
            pos2(start_x + icons_w, r.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );

        response
    }
}

/// Outlined tonal pill button (secondary action).
pub struct TonalButton<'a> {
    id: Id,
    label: &'a str,
    icon: Option<Icon>,
    size: Vec2,
    accent: Color32,
    font_size: f32,
    enabled: bool,
}

impl<'a> TonalButton<'a> {
    pub fn new(id: impl std::hash::Hash, label: &'a str) -> Self {
        Self {
            id: Id::new(id),
            label,
            icon: None,
            size: vec2(160.0, 40.0),
            accent: theme::TEXT,
            font_size: 14.5,
            enabled: true,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn size(mut self, w: f32, h: f32) -> Self {
        self.size = vec2(w, h);
        self
    }

    pub fn accent(mut self, accent: Color32) -> Self {
        self.accent = accent;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let ctx = ui.ctx().clone();
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(self.size, sense);
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let hovered = self.enabled && response.hovered();
        let pressed = self.enabled && response.is_pointer_button_down_on();
        let h = ctx.animate_bool_with_time(self.id.with("h"), hovered, 0.16);
        let p = ctx.animate_bool_with_time(self.id.with("p"), pressed, 0.08);
        let scale = 1.0 + 0.02 * h - 0.045 * p;
        let r = Rect::from_center_size(rect.center(), self.size * scale);
        let radius = CornerRadius::same((r.height() * 0.5).min(255.0).round() as u8);

        let mut bg = mix(theme::SURFACE_3, theme::SURFACE_5, h);
        bg = mix(bg, self.accent, 0.10 * h);
        bg = mix(bg, Color32::BLACK, 0.12 * p);
        let mut fg = mix(theme::TEXT_DIM, self.accent, 0.35 + 0.65 * h);
        let mut stroke_color = mix(theme::OUTLINE_VARIANT, theme::OUTLINE, h);
        if !self.enabled {
            bg = bg.gamma_multiply(0.5);
            fg = fg.gamma_multiply(0.45);
            stroke_color = stroke_color.gamma_multiply(0.5);
        }

        let painter = ui.painter_at(rect.expand(6.0));
        painter.rect_filled(r, radius, bg);
        painter.rect_stroke(
            r,
            radius,
            Stroke::new(1.2_f32, stroke_color),
            StrokeKind::Inside,
        );

        let font = Weight::SemiBold.font(self.font_size);
        let galley = painter.layout_no_wrap(self.label.to_owned(), font, fg);
        let icon_size = (r.height() * 0.44).min(20.0);
        let gap = icon_size * 0.42;
        let icons_w = if self.icon.is_some() { icon_size + gap } else { 0.0 };
        let total = galley.size().x + icons_w;
        let start_x = r.center().x - total * 0.5;
        if let Some(ic) = self.icon {
            icons::paint(
                &painter,
                ic,
                pos2(start_x + icon_size * 0.5, r.center().y),
                icon_size,
                fg,
            );
        }
        painter.galley(
            pos2(start_x + icons_w, r.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
        response
    }
}

/// Square/circular icon-only tonal button.
pub fn icon_button(
    ui: &mut Ui,
    id: Id,
    icon: Icon,
    size: f32,
    fill: Color32,
    tint: Color32,
) -> Response {
    let ctx = ui.ctx().clone();
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let h = ctx.animate_bool_with_time(id.with("h"), response.hovered(), 0.15);
    let p = ctx.animate_bool_with_time(id.with("p"), response.is_pointer_button_down_on(), 0.08);
    let scale = 1.0 + 0.06 * h - 0.10 * p;
    let r = Rect::from_center_size(rect.center(), vec2(size, size) * scale);
    let cr = CornerRadius::same((size * 0.5).round() as u8);
    let painter = ui.painter();
    let bg = mix(fill, Color32::WHITE, 0.09 * h);
    painter.rect_filled(r, cr, bg);
    let icon_color = mix(tint, Color32::WHITE, 0.25 * h);
    icons::paint(painter, icon, r.center(), size * 0.46, icon_color);
    response
}

/// Icon-only tonal button placed at an explicit rect (absolute layout).
pub fn icon_button_at(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    icon: Icon,
    fill: Color32,
    tint: Color32,
) -> Response {
    let ctx = ui.ctx().clone();
    let response = ui.interact(rect, id, Sense::click());
    let h = ctx.animate_bool_with_time(id.with("h"), response.hovered(), 0.15);
    let p = ctx.animate_bool_with_time(id.with("p"), response.is_pointer_button_down_on(), 0.08);
    let scale = 1.0 + 0.06 * h - 0.10 * p;
    let r = Rect::from_center_size(rect.center(), rect.size() * scale);
    let cr = CornerRadius::same((rect.height() * 0.5).round() as u8);
    let painter = ui.painter_at(r.expand(8.0));
    painter.rect_filled(r, cr, mix(fill, Color32::WHITE, 0.09 * h));
    icons::paint(
        &painter,
        icon,
        r.center(),
        rect.height() * 0.46,
        mix(tint, Color32::WHITE, 0.25 * h),
    );
    response
}

/// Material 3 switch with springy knob.
pub fn switch(ui: &mut Ui, id: Id, value: &mut bool) -> Response {
    let ctx = ui.ctx().clone();
    let size = vec2(54.0, 32.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let t = ctx.animate_bool_with_time(id.with("t"), *value, 0.20);
    let hover = ctx.animate_bool_with_time(id.with("h"), response.hovered(), 0.12);
    let press = ctx.animate_bool_with_time(id.with("p"), response.is_pointer_button_down_on(), 0.08);
    let painter = ui.painter();
    let cr = CornerRadius::same(16);
    let track = mix(theme::SURFACE_5, theme::PRIMARY, t);
    let track = mix(track, Color32::WHITE, 0.06 * hover);
    painter.rect_filled(rect, cr, track);
    if *value {
        let glow = (56.0 * t) as u8;
        painter.rect_stroke(
            rect,
            cr,
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(0x5C, 0xDD, 0xB4, glow)),
            StrokeKind::Inside,
        );
    }
    let knob_r = 9.5 + 1.5 * hover + 2.5 * (t * (1.0 - t) * 4.0) + 1.5 * press;
    let x = lerp(rect.left() + 15.0, rect.right() - 15.0, t);
    let knob_color = mix(theme::TEXT_DIM, theme::ON_PRIMARY, t);
    painter.circle_filled(pos2(x, rect.center().y), knob_r, knob_color);
    response
}

/// Rounded determinate progress bar.
pub fn progress_bar(painter: &Painter, rect: Rect, fraction: f32, color: Color32) {
    let cr = CornerRadius::same((rect.height() * 0.5).round() as u8);
    painter.rect_filled(rect, cr, theme::SURFACE_4);
    let f = fraction.clamp(0.0, 1.0);
    if f > 0.0 {
        let w = (rect.width() * f).max(rect.height());
        let fill = Rect::from_min_size(rect.min, vec2(w, rect.height()));
        painter.rect_filled(fill, cr, color);
    }
}

/// Sliding indeterminate segment (for stages without a known total).
pub fn indeterminate_bar(painter: &Painter, rect: Rect, color: Color32, time: f32) {
    let cr = CornerRadius::same((rect.height() * 0.5).round() as u8);
    painter.rect_filled(rect, cr, theme::SURFACE_4);
    let seg = rect.width() * 0.34;
    let t = (time * 0.8).fract();
    let ease = 1.0 - (1.0 - t).powi(2);
    let x0 = rect.left() - seg + (rect.width() + seg) * ease;
    let seg_rect = Rect::from_min_size(pos2(x0, rect.top()), vec2(seg, rect.height()))
        .intersect(rect.shrink(0.0));
    if seg_rect.width() > 0.0 {
        let clipper = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        clipper.rect_filled(seg_rect, cr, color);
    }
}

/// Circular spinner.
pub fn spinner(painter: &Painter, center: Pos2, radius: f32, time: f32, color: Color32, track: Color32) {
    let w = (radius * 0.28).max(2.0);
    painter.circle_stroke(center, radius, Stroke::new(w, track));
    let start = time * 4.0;
    let mut pts = Vec::new();
    let steps = 20;
    for i in 0..=steps {
        let a = start + (std::f32::consts::TAU * 0.62) * (i as f32 / steps as f32);
        pts.push(pos2(center.x + a.cos() * radius, center.y + a.sin() * radius));
    }
    painter.add(Shape::line(pts, Stroke::new(w, color)));
}

/// Logo image drawn with rounded corners already baked into the PNG.
pub fn paint_logo(painter: &Painter, tex: &TextureHandle, rect: Rect, opacity: f32) {
    painter.image(
        tex.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::from_white_alpha((255.0 * opacity.clamp(0.0, 1.0)) as u8),
    );
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TitleBarAction {
    pub close: bool,
    pub minimize: bool,
}

/// Custom frameless title bar: drag area, brand mark and window controls.
pub fn title_bar(
    ctx: &Context,
    ui: &mut Ui,
    logo: &TextureHandle,
    title: &str,
    height: f32,
    show_minimize: bool,
) -> TitleBarAction {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    if resp.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let painter = ui.painter();
    let logo_rect = Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(24.0, 24.0));
    paint_logo(painter, logo, logo_rect, 0.95);
    painter.text(
        pos2(rect.left() + 48.0, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        Weight::Medium.font(14.0),
        theme::TEXT_DIM,
    );

    let mut action = TitleBarAction::default();
    let btn = 34.0;
    let close_center = pos2(rect.right() - 12.0 - btn * 0.5, rect.center().y);

    // Close
    let close_rect = Rect::from_center_size(close_center, vec2(btn, btn));
    let close_resp = ui.interact(
        close_rect,
        ui.id().with("wdps-titlebar-close"),
        Sense::click(),
    );
    let ch = ctx.animate_bool_with_time(Id::new("wdps-tb-close-h"), close_resp.hovered(), 0.12);
    if ch > 0.01 {
        ui.painter().circle_filled(
            close_center,
            15.0,
            mix(Color32::TRANSPARENT, theme::RED, ch * 0.9),
        );
    }
    icons::paint(
        ui.painter(),
        Icon::Close,
        close_center,
        15.0,
        mix(theme::TEXT_DIM, Color32::from_rgb(0x2B, 0x02, 0x00), ch),
    );
    action.close = close_resp.clicked();

    if show_minimize {
        let min_center = pos2(close_center.x - btn - 2.0, rect.center().y);
        let min_rect = Rect::from_center_size(min_center, vec2(btn, btn));
        let min_resp = ui.interact(
            min_rect,
            ui.id().with("wdps-titlebar-min"),
            Sense::click(),
        );
        let mh = ctx.animate_bool_with_time(Id::new("wdps-tb-min-h"), min_resp.hovered(), 0.12);
        if mh > 0.01 {
            ui.painter().circle_filled(
                min_center,
                15.0,
                mix(Color32::TRANSPARENT, theme::SURFACE_4, mh),
            );
        }
        icons::paint(
            ui.painter(),
            Icon::Minimize,
            min_center,
            15.0,
            mix(theme::TEXT_DIM, theme::TEXT, mh),
        );
        action.minimize = min_resp.clicked();
    }

    action
}
