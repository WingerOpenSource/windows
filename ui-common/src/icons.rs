//! Vector icon set drawn with egui primitives (crisp at any DPI, no icon font).

use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Gear,
    Close,
    Minimize,
    Download,
    Play,
    Stop,
    Pause,
    Trash,
    Refresh,
    Check,
    Warning,
    Disc,
    Folder,
    ChevronRight,
    ArrowRight,
    ArrowLeft,
    Chat,
    OpenExternal,
    Info,
    Sparkle,
    Rocket,
    User,
    Copy,
    ChevronUp,
}

/// Paints `icon` centered at `center` inside a square of `size` points.
pub fn paint(painter: &Painter, icon: Icon, center: Pos2, size: f32, color: Color32) {
    let s = size;
    let w = (s * 0.095).max(1.4);
    let stroke = Stroke::new(w, color);
    let p = |x: f32, y: f32| pos2(center.x + x * s, center.y + y * s);

    match icon {
        Icon::Close => {
            painter.line_segment([p(-0.26, -0.26), p(0.26, 0.26)], stroke);
            painter.line_segment([p(0.26, -0.26), p(-0.26, 0.26)], stroke);
        }
        Icon::Minimize => {
            painter.line_segment([p(-0.28, 0.0), p(0.28, 0.0)], stroke);
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![p(-0.24, -0.34), p(0.36, 0.0), p(-0.24, 0.34)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Stop => {
            let r = Rect::from_center_size(center, vec2(s * 0.56, s * 0.56));
            painter.rect_filled(r, egui::CornerRadius::same((s * 0.13) as u8), color);
        }
        Icon::Pause => {
            let bw = s * 0.17;
            let bh = s * 0.58;
            for dx in [-0.15_f32, 0.15_f32] {
                let r = Rect::from_center_size(p(dx, 0.0), vec2(bw, bh));
                painter.rect_filled(r, egui::CornerRadius::same((s * 0.06) as u8), color);
            }
        }
        Icon::Download => {
            painter.line_segment([p(0.0, -0.36), p(0.0, 0.14)], stroke);
            painter.line_segment([p(-0.22, -0.08), p(0.0, 0.14)], stroke);
            painter.line_segment([p(0.22, -0.08), p(0.0, 0.14)], stroke);
            painter.line_segment([p(-0.34, 0.34), p(0.34, 0.34)], stroke);
        }
        Icon::Check => {
            painter.line_segment([p(-0.32, 0.02), p(-0.08, 0.26)], stroke);
            painter.line_segment([p(-0.08, 0.26), p(0.34, -0.24)], stroke);
        }
        Icon::Gear => {
            painter.circle_stroke(center, s * 0.25, Stroke::new(w * 1.15, color));
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let (sn, cs) = a.sin_cos();
                let r0 = 0.33;
                let r1 = 0.48;
                painter.line_segment(
                    [p(cs * r0, sn * r0), p(cs * r1, sn * r1)],
                    Stroke::new(w * 1.7, color),
                );
            }
        }
        Icon::Refresh => {
            let r = s * 0.34;
            let start = -0.6_f32;
            let end = start + std::f32::consts::TAU * 0.82;
            let mut pts = Vec::new();
            let steps = 28;
            for i in 0..=steps {
                let a = start + (end - start) * i as f32 / steps as f32;
                pts.push(pos2(center.x + a.cos() * r, center.y + a.sin() * r));
            }
            // Arrow head at the end of the arc.
            let tip = pos2(center.x + end.cos() * r, center.y + end.sin() * r);
            painter.add(Shape::line(pts, stroke));
            let dir = vec2(-end.sin(), end.cos()); // tangent
            let radial = vec2(end.cos(), end.sin());
            let h = s * 0.2;
            let a = tip - dir * h * 0.3 + radial * h;
            let b = tip - dir * h * 0.3 - radial * h;
            painter.line_segment([tip, a], stroke);
            painter.line_segment([tip, b], stroke);
        }
        Icon::Trash => {
            painter.line_segment([p(-0.34, -0.24), p(0.34, -0.24)], stroke);
            painter.line_segment([p(-0.12, -0.24), p(-0.12, -0.34)], stroke);
            painter.line_segment([p(0.12, -0.24), p(0.12, -0.34)], stroke);
            painter.line_segment([p(-0.12, -0.34), p(0.12, -0.34)], stroke);
            let body = Rect::from_min_max(p(-0.26, -0.16), p(0.26, 0.38));
            painter.rect_stroke(
                body,
                egui::CornerRadius::same((s * 0.07) as u8),
                stroke,
                StrokeKind::Inside,
            );
            painter.line_segment([p(-0.09, -0.02), p(-0.09, 0.22)], Stroke::new(w * 0.85, color));
            painter.line_segment([p(0.09, -0.02), p(0.09, 0.22)], Stroke::new(w * 0.85, color));
        }
        Icon::Warning => {
            painter.add(Shape::closed_line(
                vec![p(0.0, -0.38), p(0.42, 0.34), p(-0.42, 0.34)],
                stroke,
            ));
            painter.line_segment([p(0.0, -0.14), p(0.0, 0.1)], stroke);
            painter.circle_filled(p(0.0, 0.23), w * 0.62, color);
        }
        Icon::Disc => {
            painter.circle_stroke(center, s * 0.38, stroke);
            painter.circle_stroke(center, s * 0.2, Stroke::new(w * 0.8, color));
            painter.circle_filled(center, s * 0.055, color);
        }
        Icon::Folder => {
            let r = Rect::from_min_max(p(-0.4, -0.26), p(0.4, 0.32));
            painter.rect_stroke(r, egui::CornerRadius::same((s * 0.08) as u8), stroke, StrokeKind::Inside);
            painter.line_segment([p(-0.4, -0.26), p(-0.14, -0.26)], stroke);
            painter.line_segment([p(-0.14, -0.26), p(-0.04, -0.38)], stroke);
            painter.line_segment([p(-0.04, -0.38), p(0.24, -0.38)], stroke);
            painter.line_segment([p(0.24, -0.38), p(0.4, -0.26)], stroke);
        }
        Icon::ChevronRight => {
            painter.line_segment([p(-0.12, -0.26), p(0.16, 0.0)], stroke);
            painter.line_segment([p(0.16, 0.0), p(-0.12, 0.26)], stroke);
        }
        Icon::ArrowRight => {
            painter.line_segment([p(-0.34, 0.0), p(0.3, 0.0)], stroke);
            painter.line_segment([p(0.06, -0.22), p(0.3, 0.0)], stroke);
            painter.line_segment([p(0.06, 0.22), p(0.3, 0.0)], stroke);
        }
        Icon::ArrowLeft => {
            painter.line_segment([p(0.34, 0.0), p(-0.3, 0.0)], stroke);
            painter.line_segment([p(-0.06, -0.22), p(-0.3, 0.0)], stroke);
            painter.line_segment([p(-0.06, 0.22), p(-0.3, 0.0)], stroke);
        }
        Icon::Chat => {
            let body = Rect::from_min_max(p(-0.38, -0.32), p(0.38, 0.16));
            painter.rect_stroke(
                body,
                egui::CornerRadius::same((s * 0.16) as u8),
                stroke,
                StrokeKind::Inside,
            );
            painter.line_segment([p(-0.18, 0.16), p(-0.24, 0.36)], stroke);
            painter.line_segment([p(-0.24, 0.36), p(0.02, 0.16)], stroke);
        }
        Icon::OpenExternal => {
            let body = Rect::from_min_max(p(-0.34, -0.1), p(0.26, 0.36));
            painter.rect_stroke(
                body,
                egui::CornerRadius::same((s * 0.07) as u8),
                stroke,
                StrokeKind::Inside,
            );
            painter.line_segment([p(0.0, 0.0), p(0.34, -0.34)], stroke);
            painter.line_segment([p(0.06, -0.34), p(0.34, -0.34)], stroke);
            painter.line_segment([p(0.34, -0.34), p(0.34, -0.06)], stroke);
        }
        Icon::Info => {
            painter.circle_stroke(center, s * 0.38, stroke);
            painter.circle_filled(p(0.0, -0.17), w * 0.62, color);
            painter.line_segment([p(0.0, -0.02), p(0.0, 0.22)], stroke);
        }
        Icon::Sparkle => {
            // Four-point sparkle.
            let k = 0.42_f32;
            let i = 0.12_f32;
            let pts = vec![
                p(0.0, -k),
                p(i, -i),
                p(k, 0.0),
                p(i, i),
                p(0.0, k),
                p(-i, i),
                p(-k, 0.0),
                p(-i, -i),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Rocket => {
            // Simple upward arrow inside a rounded square, used for "run".
            painter.circle_stroke(center, s * 0.38, stroke);
            painter.line_segment([p(0.0, 0.22), p(0.0, -0.2)], stroke);
            painter.line_segment([p(-0.16, -0.04), p(0.0, -0.2)], stroke);
            painter.line_segment([p(0.16, -0.04), p(0.0, -0.2)], stroke);
        }
        Icon::User => {
            // Head + shoulders silhouette.
            painter.circle_stroke(p(0.0, -0.18), s * 0.18, stroke);
            let mut pts = Vec::new();
            let steps = 18;
            for i in 0..=steps {
                let a = std::f32::consts::PI + std::f32::consts::PI * i as f32 / steps as f32;
                pts.push(p(a.cos() * 0.38, 0.38 + a.sin() * 0.3));
            }
            painter.add(Shape::line(pts, stroke));
        }
        Icon::Copy => {
            // Two overlapping rounded rectangles (outline style).
            let back = Rect::from_min_max(p(-0.12, -0.38), p(0.36, 0.14));
            let front = Rect::from_min_max(p(-0.36, -0.14), p(0.12, 0.38));
            let cr = egui::CornerRadius::same((s * 0.08) as u8);
            painter.rect_stroke(back, cr, stroke, StrokeKind::Inside);
            painter.rect_stroke(front, cr, stroke, StrokeKind::Inside);
        }
        Icon::ChevronUp => {
            painter.line_segment([p(-0.26, 0.12), p(0.0, -0.16)], stroke);
            painter.line_segment([p(0.0, -0.16), p(0.26, 0.12)], stroke);
        }
    }
}

/// Draws a circular icon button-like tinted disc with the icon centered.
pub fn paint_badge(painter: &Painter, center: Pos2, radius: f32, bg: Color32) -> Rect {
    painter.circle_filled(center, radius, bg);
    Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0))
}
