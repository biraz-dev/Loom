//! Design tokens from the Loom mockup, and the egui look built from them.
//!
//! Given tokens: background #121212, panel #181818, cards #1f1f1f,
//! accent #E2612D, 10px tile radius. The remaining shades are derived to sit
//! between them.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Theme};

/// Main canvas behind the work.
pub const BG: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
/// Sidebar and side panels.
pub const PANEL: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
/// Cards, pills, menus, buttons.
pub const CARD: Color32 = Color32::from_rgb(0x1F, 0x1F, 0x1F);
/// Hovered or active rows, empty tiles.
pub const RAISED: Color32 = Color32::from_rgb(0x27, 0x27, 0x27);
/// Dividers, progress track, dashed outlines.
pub const LINE: Color32 = Color32::from_rgb(0x2E, 0x2E, 0x2E);
/// The one colour in the interface: selection, drag, the main action.
pub const ACCENT: Color32 = Color32::from_rgb(0xE2, 0x61, 0x2D);
/// Text on the accent colour.
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);

pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xEC, 0xEC);
pub const TEXT_2: Color32 = Color32::from_rgb(0x9A, 0x9A, 0x9A);
pub const TEXT_3: Color32 = Color32::from_rgb(0x62, 0x62, 0x62);

/// Corner radius of image tiles.
pub const TILE_RADIUS: u8 = 10;
/// Space between tiles.
pub const TILE_GAP: f32 = 10.0;

/// Font families beyond egui's own (shared with the reel videos, so a
/// caption looks alike on screen and in a video).
pub use loom_reel::fonts::{SERIF, SITE_FONT};

/// Install egui's fonts, the bundled serif, and `site_font` (a TrueType or
/// OpenType file's bytes, already checked with `loom_core::font::inspect`).
pub fn install_fonts(ctx: &egui::Context, site_font: Option<Vec<u8>>) {
    ctx.set_fonts(loom_reel::fonts::definitions(site_font));
}

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(12);
    v.extreme_bg_color = BG;
    v.faint_bg_color = CARD;
    v.code_bg_color = CARD;
    v.override_text_color = Some(TEXT);
    v.weak_text_color = Some(TEXT_2);
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.text_cursor.stroke = Stroke::new(2.0, ACCENT);

    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    for (state, fill) in [
        (&mut w.inactive, CARD),
        (&mut w.hovered, RAISED),
        (&mut w.active, RAISED),
        (&mut w.open, RAISED),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.0, TEXT);
        state.corner_radius = CornerRadius::same(8);
        state.expansion = 0.0;
    }
    // Text fields: a quiet outline that warms to the accent when focused.
    w.inactive.bg_stroke = Stroke::new(1.0, LINE);
    w.hovered.bg_stroke = Stroke::new(1.0, TEXT_3);

    ctx.set_visuals_of(Theme::Dark, v);
    ctx.style_mut_of(Theme::Dark, |s| {
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
    });
    ctx.set_theme(Theme::Dark);
}
