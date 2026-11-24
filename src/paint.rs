//! Vlakken, lijnen en bolletjes tekenen met tiny-skia.

#![allow(clippy::too_many_arguments)]

use tiny_skia::{Color, FillRule, LineCap, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform};

pub type Rgb = [u8; 3];

fn paint(color: Rgb) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], 255);
    paint.anti_alias = true;
    paint
}

/// Mengt twee kleuren: `t = 0` geeft `a`, `t = 1` geeft `b`.
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let one = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    [one(a[0], b[0]), one(a[1], b[1]), one(a[2], b[2])]
}

/// Zwart of wit, wat het best leesbaar is op deze kleur.
pub fn ink_on(color: Rgb) -> Rgb {
    let light = 0.299 * f32::from(color[0]) + 0.587 * f32::from(color[1]) + 0.114 * f32::from(color[2]);
    if light > 160.0 {
        [24, 24, 28]
    } else {
        [255, 255, 255]
    }
}

pub fn fill(pix: &mut Pixmap, color: Rgb) {
    pix.fill(Color::from_rgba8(color[0], color[1], color[2], 255));
}

pub fn rect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Rgb) {
    if let Some(rect) = Rect::from_xywh(x, y, w, h) {
        pix.fill_rect(rect, &paint(color), Transform::identity(), None);
    }
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    // Afstand van het controlepunt tot de hoek, voor een kwartcirkel als Bézier-kromme.
    let k = r * 0.4477;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - k, y, x + w, y + k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - k, x + w - k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + k, y + h, x, y + h - k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + k, x + k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn round(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgb) {
    if let Some(path) = rounded(x, y, w, h, r) {
        pix.fill_path(&path, &paint(color), FillRule::Winding, Transform::identity(), None);
    }
}

pub fn outline(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: Rgb) {
    if let Some(path) = rounded(x, y, w, h, r) {
        let stroke = Stroke { width, ..Stroke::default() };
        pix.stroke_path(&path, &paint(color), &stroke, Transform::identity(), None);
    }
}

pub fn circle(pix: &mut Pixmap, cx: f32, cy: f32, r: f32, color: Rgb) {
    if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
        pix.fill_path(&path, &paint(color), FillRule::Winding, Transform::identity(), None);
    }
}

pub fn line(pix: &mut Pixmap, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Rgb) {
    let mut pb = PathBuilder::new();
    pb.move_to(x1, y1);
    pb.line_to(x2, y2);
    if let Some(path) = pb.finish() {
        let stroke = Stroke { width, line_cap: LineCap::Round, ..Stroke::default() };
        pix.stroke_path(&path, &paint(color), &stroke, Transform::identity(), None);
    }
}
