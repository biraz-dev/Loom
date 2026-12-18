//! Small hand-drawn controls in the mockup's style: pills, round icon
//! buttons, a segmented switch, menu rows and the page progress ring.

use crate::icons::{self, Icon};
use crate::theme::*;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, pos2, text::LayoutJob, text::TextFormat, vec2,
};

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

fn text_width(ui: &Ui, text: &str, size: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_string(), font(size), TEXT)
        .size()
        .x
}

/// A round button with an icon. `fill` is its resting colour.
pub fn icon_button(ui: &mut Ui, icon: Icon, diameter: f32, fill: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    let enabled = ui.is_enabled();
    let fill = if resp.hovered() && enabled {
        lighten(fill)
    } else {
        fill
    };
    ui.painter()
        .circle_filled(rect.center(), diameter / 2.0, fill);
    let color = if enabled { TEXT } else { TEXT_3 };
    icons::paint(
        ui.painter(),
        icon,
        Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
        color,
    );
    resp
}

/// A rounded pill with text.
pub fn pill(ui: &mut Ui, text: &str, fill: Color32, color: Color32, height: f32) -> Response {
    let size = vec2(text_width(ui, text, 14.0) + 32.0, height);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    let fill = if resp.hovered() && enabled {
        lighten(fill)
    } else {
        fill
    };
    let color = if enabled { color } else { TEXT_3 };
    ui.painter()
        .rect_filled(rect, CornerRadius::same((height / 2.0) as u8), fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font(14.0),
        color,
    );
    resp
}

/// The main action: an accent-coloured button of a given size.
pub fn accent_button(ui: &mut Ui, text: &str, size: Vec2, radius: u8) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    let fill = match (enabled, resp.hovered()) {
        (false, _) => ACCENT.gamma_multiply(0.45),
        (true, true) => Color32::from_rgb(0xEA, 0x72, 0x40),
        (true, false) => ACCENT,
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(radius), fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font(14.5),
        ON_ACCENT,
    );
    resp
}

/// A pill-shaped switch between options. Returns true if it changed.
pub fn segmented(ui: &mut Ui, options: &[&str], selected: &mut usize, height: f32) -> bool {
    let pad = 4.0;
    let widths: Vec<f32> = options
        .iter()
        .map(|o| text_width(ui, o, 14.0) + 32.0)
        .collect();
    let total = widths.iter().sum::<f32>() + 2.0 * pad;
    let (rect, _) = ui.allocate_exact_size(vec2(total, height), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same((height / 2.0) as u8), CARD);
    let mut x = rect.min.x + pad;
    let mut changed = false;
    for (i, (label, w)) in options.iter().zip(&widths).enumerate() {
        let seg = Rect::from_min_size(pos2(x, rect.min.y + pad), vec2(*w, height - 2.0 * pad));
        // The labels make the id, so several switches can share a parent.
        let resp = ui.interact(
            seg,
            ui.scope_id().with(("segment", options, i)),
            Sense::click(),
        );
        if resp.clicked() && *selected != i {
            *selected = i;
            changed = true;
        }
        let active = *selected == i;
        if active {
            painter.rect_filled(seg, CornerRadius::same((seg.height() / 2.0) as u8), RAISED);
        }
        let color = if active || resp.hovered() {
            TEXT
        } else {
            TEXT_2
        };
        painter.text(
            seg.center(),
            Align2::CENTER_CENTER,
            *label,
            font(14.0),
            color,
        );
        x += w;
    }
    changed
}

/// What sits at the right end of a menu row.
pub enum Trailing {
    None,
    Check(bool),
    Chevron {
        open: bool,
    },
    /// A keyboard shortcut, shown quietly.
    Shortcut(&'static str),
}

/// A full-width menu row: icon, label, and a check mark or chevron.
pub fn menu_row(ui: &mut Ui, icon: Option<Icon>, label: &str, trailing: Trailing) -> Response {
    let size = vec2(ui.available_width(), 38.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    let painter = ui.painter();
    if resp.hovered() && enabled {
        painter.rect_filled(rect, CornerRadius::same(8), RAISED);
    }
    let color = if enabled { TEXT } else { TEXT_3 };
    let mut x = rect.min.x + 10.0;
    if let Some(icon) = icon {
        let r = Rect::from_center_size(pos2(x + 8.0, rect.center().y), Vec2::splat(16.0));
        icons::paint(painter, icon, r, if enabled { TEXT_2 } else { TEXT_3 });
        x += 28.0;
    }
    painter.text(
        pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font(14.0),
        color,
    );
    let end = Rect::from_center_size(pos2(rect.max.x - 18.0, rect.center().y), Vec2::splat(16.0));
    match trailing {
        Trailing::None | Trailing::Check(false) => {}
        Trailing::Check(true) => icons::paint(painter, Icon::Check, end, ACCENT),
        Trailing::Chevron { open } => {
            let icon = if open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            };
            icons::paint(painter, icon, end, TEXT_2);
        }
        Trailing::Shortcut(keys) => {
            let at = pos2(rect.max.x - 12.0, rect.center().y);
            painter.text(at, Align2::RIGHT_CENTER, keys, font(12.5), TEXT_3);
        }
    }
    resp
}

/// Small spaced-out capitals: "SEQUENCES · 5".
pub fn caps(text: &str, size: f32, color: Color32) -> LayoutJob {
    LayoutJob::single_section(
        text.to_uppercase(),
        TextFormat {
            font_id: font(size),
            color,
            extra_letter_spacing: 1.2,
            ..Default::default()
        },
    )
}

pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, LINE));
}

/// Progress ring with the percentage in the middle.
pub fn ring(painter: &egui::Painter, center: Pos2, radius: f32, fraction: f32) {
    let width = 5.0;
    painter.circle_stroke(center, radius, Stroke::new(width, LINE));
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction > 0.0 {
        let steps = (64.0 * fraction).ceil().max(2.0) as usize;
        let pts: Vec<Pos2> = (0..=steps)
            .map(|i| {
                let a = (-90.0 + 360.0 * fraction * i as f32 / steps as f32).to_radians();
                center + vec2(a.cos(), a.sin()) * radius
            })
            .collect();
        // Round ends.
        painter.circle_filled(pts[0], width / 2.0, ACCENT);
        painter.circle_filled(*pts.last().unwrap(), width / 2.0, ACCENT);
        painter.add(Shape::line(pts, Stroke::new(width, ACCENT)));
    }
    let pct = format!("{}%", (fraction * 100.0).round() as u32);
    painter.text(center, Align2::CENTER_CENTER, pct, font(12.5), TEXT);
}

/// A tiny rounded label, e.g. a tile's sequence number.
pub fn badge(
    painter: &egui::Painter,
    anchor: Pos2,
    text: &str,
    fill: Color32,
    color: Color32,
) -> Rect {
    let galley = painter.layout_no_wrap(text.to_string(), font(11.5), color);
    let size = galley.size() + vec2(12.0, 5.0);
    let rect = Rect::from_min_size(anchor - vec2(0.0, size.y), size);
    painter.rect_filled(rect, CornerRadius::same(6), fill);
    painter.galley(rect.min + vec2(6.0, 2.5), galley, color);
    rect
}

pub fn lighten(c: Color32) -> Color32 {
    let f = |v: u8| v.saturating_add(10);
    Color32::from_rgba_premultiplied(f(c.r()), f(c.g()), f(c.b()), c.a())
}

/// Thin outline used to show an empty slot.
pub fn dashed_rounded_rect(painter: &egui::Painter, rect: Rect, radius: f32, color: Color32) {
    let mut pts = icons::rounded_rect_points(rect, radius, 6);
    pts.push(pts[0]);
    painter.extend(Shape::dashed_line(&pts, Stroke::new(1.5, color), 6.0, 5.0));
}

/// A solid outline around a rounded rectangle.
pub fn outline(painter: &egui::Painter, rect: Rect, radius: u8, stroke: Stroke) {
    painter.rect_stroke(rect, CornerRadius::same(radius), stroke, StrokeKind::Inside);
}
