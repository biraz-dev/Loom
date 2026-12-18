//! Flip: one image at a time, large, to feel the sequence the way a visitor
//! will move through it. Arrow keys (or the round buttons) turn the page.
//!
//! Zoom into a picture by scrolling (mouse wheel or two fingers) or with a
//! trackpad pinch, drag to look around, double-click to jump in or out, F to
//! fit it again.

use super::{LoomApp, grid};
use crate::icons::Icon;
use crate::theme::*;
use crate::widgets::{font, icon_button};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Event, Id, Key, MouseWheelUnit, Pos2, Rect, Sense, Ui,
    UiBuilder, Vec2, pos2, vec2,
};
use loom_core::PAGE_SIZE;

/// Furthest the picture can be zoomed (8× the fitted size).
pub(crate) const MAX_ZOOM: f32 = 8.0;
/// Zoom level reached by double-clicking.
const DOUBLE_CLICK_ZOOM: f32 = 2.5;
/// Past this, a sharper close-up is loaded.
const DETAIL_FROM: f32 = 1.6;

impl LoomApp {
    pub(crate) fn flip_view(&mut self, ui: &mut Ui) {
        let names: Vec<String> = self
            .view_entries()
            .iter()
            .map(|e| e.filename.clone())
            .collect();
        if names.is_empty() {
            self.empty_state(ui);
            return;
        }
        let n = names.len();
        self.flip_at = self.flip_at.min(n - 1);

        let ctx = ui.ctx().clone();
        if !ctx.text_edit_focused() && self.dialog.is_none() && !self.busy() {
            ctx.input(|i| {
                if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowUp) {
                    self.flip_at = self.flip_at.saturating_sub(1);
                }
                if i.key_pressed(Key::ArrowRight)
                    || i.key_pressed(Key::ArrowDown)
                    || i.key_pressed(Key::Space)
                {
                    self.flip_at = (self.flip_at + 1).min(n - 1);
                }
                if i.key_pressed(Key::Home) {
                    self.flip_at = 0;
                }
                if i.key_pressed(Key::End) {
                    self.flip_at = n - 1;
                }
            });
        }
        // A new picture starts fitted.
        if self.flip_zoom_at != self.flip_at {
            self.flip_zoom_at = self.flip_at;
            self.flip_zoom = 1.0;
            self.flip_pan = Vec2::ZERO;
        }
        let at = self.flip_at;
        let name = &names[at];

        let area = ui.available_rect_before_wrap();
        let side = 80.0;
        let caption_height = 124.0; // room for a three-line title
        let stage = Rect::from_min_max(
            area.min + vec2(side, 4.0),
            pos2(area.max.x - side, area.max.y - caption_height),
        );
        let aspect = self.images.aspect(name);
        let fitted = grid::fit(stage, aspect);

        // Zoom and pan.
        let resp = ui.interact(
            stage,
            Id::unique("loom-flip-stage"),
            Sense::click_and_drag(),
        );
        self.flip_input(ui, &resp, stage, fitted.size());
        let shown = Rect::from_center_size(
            stage.center() + self.flip_pan,
            fitted.size() * self.flip_zoom,
        );
        if self.flip_zoom > 1.0 {
            let icon = if resp.dragged() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            };
            if resp.hovered() || resp.dragged() {
                ctx.set_cursor_icon(icon);
            }
        }

        // The sharpest picture available for this size.
        let thumb = self.images.thumb(&ctx, name);
        let large = self.images.large(name);
        let detail = if self.flip_zoom > DETAIL_FROM {
            self.images.detail(name)
        } else {
            None
        };
        let tex = detail.or(large).or(thumb);
        let status = self.images.status(name);
        let painter = ui.painter().with_clip_rect(stage.intersect(ui.clip_rect()));
        grid::paint_picture(&painter, shown, tex.as_ref(), status, aspect, false, 1.0);
        for neighbour in [at.checked_sub(1), Some(at + 1)].into_iter().flatten() {
            if let Some(next) = names.get(neighbour) {
                self.images.thumb(&ctx, next);
                self.images.request_large(next);
            }
        }

        if self.flip_zoom > 1.0 {
            let label = format!("{:.0}%  ·  F to fit", self.flip_zoom * 100.0);
            let galley = ui.painter().layout_no_wrap(label, font(12.0), TEXT_2);
            let pill = Rect::from_min_size(
                pos2(stage.max.x - galley.size().x - 24.0, stage.min.y + 10.0),
                galley.size() + vec2(16.0, 8.0),
            );
            ui.painter()
                .rect_filled(pill, CornerRadius::same(10), Color32::from_black_alpha(170));
            ui.painter()
                .galley(pill.min + vec2(8.0, 4.0), galley, TEXT_2);
        }

        // Turn the page.
        let button = 46.0;
        let prev = Rect::from_center_size(
            pos2(area.min.x + side / 2.0 - 10.0, stage.center().y),
            Vec2::splat(button),
        );
        let next = Rect::from_center_size(
            pos2(area.max.x - side / 2.0 + 10.0, stage.center().y),
            Vec2::splat(button),
        );
        ui.scope_builder(UiBuilder::new().max_rect(prev), |ui| {
            ui.add_enabled_ui(at > 0, |ui| {
                if icon_button(ui, Icon::Back, button, CARD).clicked() {
                    self.flip_at = at - 1;
                }
            });
        });
        ui.scope_builder(UiBuilder::new().max_rect(next), |ui| {
            ui.add_enabled_ui(at + 1 < n, |ui| {
                if icon_button(ui, Icon::Forward, button, CARD).clicked() {
                    self.flip_at = at + 1;
                }
            });
        });

        // The label underneath (hidden while zoomed in, so it never sits on
        // the picture).
        if self.flip_zoom <= 1.0 {
            let width = (stage.width() * 0.8).min(680.0);
            let area = Rect::from_min_size(
                pos2(stage.center().x - width / 2.0, fitted.max.y + 18.0),
                vec2(width, caption_height),
            );
            self.flip_caption(ui, name, (at, n), area);
        }

        self.page = self.flip_at / PAGE_SIZE;
    }

    /// The label under the picture, centred in `area` (its top and width).
    fn flip_caption(&self, ui: &Ui, name: &str, (at, n): (usize, usize), area: Rect) {
        let (x, width) = (area.center().x, area.width());
        let entry = self.lib.entry(name).cloned().unwrap_or_default();
        let painter = ui.painter();
        let mut y = area.min.y;
        let position = if self.is_sequence() {
            format!("{:02} of {n}", at + 1)
        } else {
            format!("{} of {n}", at + 1)
        };
        painter.text(pos2(x, y), Align2::CENTER_TOP, position, font(12.5), TEXT_3);
        y += 20.0;
        let (title, color) = if entry.title.is_empty() {
            ("Untitled", TEXT_3)
        } else {
            (entry.title.as_str(), TEXT)
        };
        // Up to three centred lines: room for a line of story.
        let mut job = egui::text::LayoutJob::simple(title.to_string(), font(16.0), color, width);
        job.halign = egui::Align::Center;
        job.wrap.max_rows = 3;
        job.wrap.overflow_character = Some('…');
        let galley = painter.layout_job(job);
        let height = galley.size().y;
        painter.galley(pos2(x, y), galley, color);
        y += height + 6.0;
        let details: Vec<String> = entry
            .year
            .map(|y| y.to_string())
            .into_iter()
            .chain((!entry.material.is_empty()).then(|| entry.material.clone()))
            .collect();
        if !details.is_empty() {
            painter.text(
                pos2(x, y),
                Align2::CENTER_TOP,
                details.join(" · "),
                font(13.0),
                TEXT_2,
            );
        }
    }

    /// Wheel, pinch, drag and double-click on the picture.
    fn flip_input(&mut self, ui: &Ui, resp: &egui::Response, stage: Rect, fitted: Vec2) {
        if self.dialog.is_some() {
            return;
        }
        let pointer = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| stage.contains(*p));
        if let Some(p) = pointer {
            // Pinch, or ⌘/Ctrl + wheel (egui reports both as zoom) …
            let mut factor = ui.input(|i| i.zoom_delta());
            // … and, here where there's nothing to scroll, plain scrolling
            // too: a mouse wheel, or two fingers on a trackpad. (Browsers
            // report wheels in pixels like trackpads, so both are counted.)
            // Dragging moves around a close-up.
            ui.input(|i| {
                for event in &i.raw.events {
                    if let Event::MouseWheel {
                        unit,
                        delta,
                        modifiers,
                        ..
                    } = event
                    {
                        if modifiers.command {
                            continue; // already counted as zoom
                        }
                        factor *= match unit {
                            MouseWheelUnit::Line | MouseWheelUnit::Page => (delta.y * 0.12).exp(),
                            MouseWheelUnit::Point => (delta.y * 0.0015).exp(),
                        };
                    }
                }
            });
            if factor != 1.0 {
                self.zoom_flip_at(factor, p, stage.center());
            }
            if resp.double_clicked() {
                if self.flip_zoom > 1.0 {
                    self.flip_zoom = 1.0;
                    self.flip_pan = Vec2::ZERO;
                } else {
                    self.zoom_flip_at(DOUBLE_CLICK_ZOOM, p, stage.center());
                }
            }
        }
        if resp.dragged() && self.flip_zoom > 1.0 {
            self.flip_pan += resp.drag_delta();
        }
        // Don't let the picture wander off the stage.
        let shown = fitted * self.flip_zoom;
        let room = ((shown - stage.size()) / 2.0).max(Vec2::ZERO);
        self.flip_pan = self.flip_pan.clamp(-room, room);
    }

    /// Zoom by `factor`, keeping the spot under `p` where it is.
    fn zoom_flip_at(&mut self, factor: f32, p: Pos2, center: Pos2) {
        let old = self.flip_zoom;
        let new = (old * factor).clamp(1.0, MAX_ZOOM);
        if new == old {
            return;
        }
        let spot = p - center - self.flip_pan;
        self.flip_pan = p - center - spot * (new / old);
        self.flip_zoom = new;
        if new == 1.0 {
            self.flip_pan = Vec2::ZERO;
        }
    }
}
