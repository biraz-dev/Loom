//! The grid: tiles with sequence numbers, selection, and drag to reorder
//! (or drag onto a sequence in the sidebar).

use super::{
    Drag, LoomApp, MAIN_MARGIN, MAX_SCALE, MIN_SCALE, SelectOp, Sweep, SweepKind, TOP_BAR_GAP,
    TileShape, count,
};
use crate::icons::{self, Icon};
use crate::images::Status;
use crate::theme::*;
use crate::widgets::{self, badge, font};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Id, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, TextureHandle, Ui, UiBuilder, Vec2,
    emath::Rot2,
    epaint::{Mesh, RectShape, Vertex},
    pos2, vec2,
};
use loom_core::ListId;
use loom_core::layout::{Flow, columns_for, flow, grid_sized};
use std::collections::HashSet;

/// Height of one caption line under a tile.
const CAPTION_LINE: f32 = 17.0;
/// Room left under the grid so the floating bar never covers the last row.
const BOTTOM_ROOM: f32 = 96.0;
/// How far the picked-up tile tilts.
const GHOST_TILT_DEGREES: f32 = -3.0;

impl LoomApp {
    pub(crate) fn grid_view(&mut self, ui: &mut Ui) {
        let range = self.page_range();
        // Only names are needed for hit testing. Borrow labels and copy
        // records by index when a tile is actually visible.
        let names: Vec<String> = self.view_entries()[range.clone()]
            .iter()
            .map(|e| e.filename.clone())
            .collect();
        if names.is_empty() {
            if let Some(scale) = self.scale_target.take() {
                self.scale = scale;
            }
            self.empty_state(ui);
            return;
        }
        let width = ui.available_width();
        let layout = self.grid_layout(&names, width);
        // The grid and the margins around it: either side, and the strip
        // under the top bar. A selection box can start out there, so tiles
        // right at the edge are easy to catch.
        let content = ui.available_rect_before_wrap();
        let margin = f32::from(MAIN_MARGIN);
        let bounds = Rect::from_min_max(
            content.min - vec2(margin, f32::from(TOP_BAR_GAP)),
            pos2(content.max.x + margin, content.max.y),
        );
        let mut area = egui::ScrollArea::vertical()
            .id_salt(("grid", self.view.label().to_string(), self.page))
            .auto_shrink(false);
        if let Some(offset) = self.pending_scroll.take() {
            area = area.vertical_scroll_offset(offset);
        }
        let out = area.show(ui, |ui| {
            self.tiles(ui, &names, range.start, &layout, bounds)
        });
        self.grid_margins(ui, content, bounds, out.inner);
        self.grid_zoom(
            ui,
            &names,
            width,
            &layout,
            out.state.clamped_offset().y,
            out.inner_rect,
        );
    }

    /// Where every tile goes at the current size.
    fn grid_layout(&self, names: &[String], width: f32) -> Flow {
        let below = if self.show_titles {
            6.0 + CAPTION_LINE
        } else {
            0.0
        };
        // Scale 1.0 is five across, as in the design.
        let five = (width - TILE_GAP * 4.0) / 5.0;
        let tile = (five * self.scale).clamp(40.0, width.max(40.0));
        let cols = columns_for(width, tile, TILE_GAP);
        match self.shape {
            TileShape::Portrait => grid_sized(names.len(), cols, tile, 0.8, TILE_GAP, below),
            TileShape::Square => grid_sized(names.len(), cols, tile, 1.0, TILE_GAP, below),
            TileShape::Original => {
                let aspects: Vec<f32> = names.iter().map(|n| self.images.aspect(n)).collect();
                flow(&aspects, width, tile / 0.8, TILE_GAP, below)
            }
        }
    }

    /// Pinch on a trackpad, or ⌘/Ctrl + mouse wheel, scales the tiles. The
    /// picture under the pointer stays where it is.
    fn grid_zoom(
        &mut self,
        ui: &Ui,
        names: &[String],
        width: f32,
        layout: &Flow,
        offset: f32,
        viewport: Rect,
    ) {
        let (zoom, pointer) = ui.input(|i| (i.zoom_delta(), i.pointer.hover_pos()));
        let over_grid = pointer.filter(|p| viewport.contains(*p));
        let gesture = (zoom != 1.0 && self.drag.is_none() && self.dialog.is_none())
            .then_some(over_grid)
            .flatten()
            .map(|_| (self.scale * zoom).clamp(MIN_SCALE, MAX_SCALE));
        // A pinch or ⌘-wheel over the grid, or a key / menu choice.
        let Some(new_scale) = gesture.or(self.scale_target.take()) else {
            return;
        };
        if new_scale == self.scale {
            return;
        }
        // Keep the spot under the pointer (or the middle of the view) still.
        let p = over_grid.unwrap_or(viewport.center());
        // The point under the pointer, in grid coordinates.
        let (cx, cy) = (p.x - viewport.min.x, p.y - viewport.min.y + offset);
        let anchor = layout.nearest(cx, cy).map(|k| {
            let it = layout.items[k];
            (k, ((cy - it.y) / it.h).clamp(0.0, 1.0))
        });
        self.scale = new_scale;
        if let Some((k, along)) = anchor {
            let after = self.grid_layout(names, width);
            if let Some(it) = after.items.get(k) {
                let y = it.y + along * it.h;
                self.pending_scroll = Some((y - (p.y - viewport.min.y)).max(0.0));
            }
        }
        ui.ctx().request_repaint();
    }

    /// The margins around the grid work like its background: click to clear
    /// the selection, drag to draw a selection box.
    fn grid_margins(&mut self, ui: &mut Ui, content: Rect, bounds: Rect, origin: Pos2) {
        let strips = [
            Rect::from_min_max(bounds.min, pos2(content.min.x, bounds.max.y)),
            Rect::from_min_max(pos2(content.max.x, bounds.min.y), bounds.max),
            Rect::from_min_max(
                pos2(content.min.x, bounds.min.y),
                pos2(content.max.x, content.min.y),
            ),
        ];
        // The strip under the top bar is outside the main area's clipping.
        let mut ui = ui.new_child(UiBuilder::new().max_rect(bounds));
        ui.set_clip_rect(bounds);
        for (i, strip) in strips.into_iter().enumerate() {
            let resp = ui.interact(
                strip,
                Id::unique(("loom-grid-margin", i)),
                Sense::click_and_drag(),
            );
            if resp.clicked() && !self.select_mode {
                self.clear_selection();
            }
            if resp.drag_started() && self.drag.is_none() && self.sweep.is_none() {
                let at = press_point(&ui, &resp).unwrap_or(strip.center()) - origin;
                let op = self.sweep_op(&ui, SelectOp::Replace);
                self.start_sweep(SweepKind::Marquee, op, at, None);
            }
        }
    }

    /// The tiles; returns where the grid starts on screen.
    fn tiles(
        &mut self,
        ui: &mut Ui,
        names: &[String],
        first: usize,
        layout: &Flow,
        bounds: Rect,
    ) -> Pos2 {
        let ctx = ui.ctx().clone();
        let width = ui.available_width();
        let below = if self.show_titles {
            6.0 + CAPTION_LINE
        } else {
            0.0
        };
        let height = (layout.height + BOTTOM_ROOM).max(ui.available_height());
        // The background: click to clear, drag to draw a selection box.
        let (area, wall) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
        let origin = area.min;
        if wall.clicked() && !self.select_mode {
            self.clear_selection();
        }
        if wall.drag_started() && self.drag.is_none() && self.sweep.is_none() {
            let at = press_point(ui, &wall).unwrap_or(origin) - origin;
            let op = self.sweep_op(ui, SelectOp::Replace);
            self.start_sweep(SweepKind::Marquee, op, at, None);
        }
        let numbered = self.show_numbers && self.is_sequence();
        let cover = self.shape != TileShape::Original;

        for (k, name) in names.iter().enumerate() {
            let p = layout.items[k];
            let rect = Rect::from_min_size(origin + vec2(p.x, p.y), vec2(p.w, p.h));
            if self.scroll_to.as_deref() == Some(name.as_str()) {
                ui.scroll_to_rect(rect.expand(TILE_GAP), Some(egui::Align::Center));
                self.scroll_to = None;
            }
            let resp = ui.interact(
                rect,
                Id::unique(("loom-tile", name)),
                Sense::click_and_drag(),
            );
            self.tile_clicked(ui, &resp, name);
            if resp.drag_started() && self.drag.is_none() && self.sweep.is_none() {
                let at = resp.interact_pointer_pos().unwrap_or(rect.center());
                self.tile_drag_started(ui, name, at - origin, at - rect.min, rect.size());
            }
            if !ui.is_rect_visible(rect.expand(below)) {
                continue; // off screen: nothing drawn, nothing loaded
            }
            let painter = ui.painter();
            if self.drag.as_ref().is_some_and(|d| d.names.contains(name)) {
                // The empty slot it was lifted from.
                widgets::dashed_rounded_rect(
                    painter,
                    rect.shrink(1.0),
                    TILE_RADIUS as f32,
                    Color32::from_gray(0x4A),
                );
            } else {
                let selected = self.selection.contains(name);
                let tex = self.images.thumb(&ctx, name);
                let status = self.images.status(name);
                let aspect = self.images.aspect(name);
                paint_picture(painter, rect, tex.as_ref(), status, aspect, cover, 1.0);
                if resp.hovered() && self.drag.is_none() && self.sweep.is_none() {
                    painter.rect_filled(
                        rect,
                        CornerRadius::same(TILE_RADIUS),
                        Color32::from_white_alpha(7),
                    );
                }
                if selected {
                    widgets::outline(painter, rect, TILE_RADIUS, Stroke::new(2.0, ACCENT));
                    check_mark(painter, rect, true);
                } else if self.select_mode {
                    check_mark(painter, rect, false);
                }
                if numbered {
                    number(painter, rect, first + k, selected);
                }
                let entry = &self.view_entries()[first + k];
                let copies = &entry.copies;
                if !copies.is_empty() && rect.width() >= 76. && rect.height() >= 62. {
                    badge(
                        painter,
                        pos2(rect.min.x + 8., rect.min.y + 27.),
                        &format!("+{}", copies.len()),
                        Color32::from_black_alpha(170),
                        TEXT,
                    );
                    if resp.hovered() && self.drag.is_none() {
                        let formats: Vec<_> = copies.iter().map(|c| c.format.label()).collect();
                        resp.clone().on_hover_text(format!(
                            "Linked copies · {}\nDouble-click for details",
                            formats.join(", ")
                        ));
                    }
                }
                if self.show_years
                    && let Some(year) = entry.year
                {
                    year_badge(painter, rect, year);
                }
            }
            if self.show_titles {
                caption(painter, rect, &self.view_entries()[first + k].title);
            }
        }
        self.sweep_feedback(ui, layout, origin, names, bounds);
        self.drag_feedback(ui, layout, origin, first, numbered, cover);
        origin
    }

    /// What a sweep should do, from the keys held: ⌘/Ctrl unselects, Shift
    /// (or Select mode) adds.
    fn sweep_op(&self, ui: &Ui, plain: SelectOp) -> SelectOp {
        let m = ui.input(|i| i.modifiers);
        if m.command || m.ctrl {
            SelectOp::Remove
        } else if m.shift || self.select_mode {
            SelectOp::Add
        } else {
            plain
        }
    }

    fn start_sweep(&mut self, kind: SweepKind, op: SelectOp, at: Vec2, first: Option<&str>) {
        let painted: Vec<String> = first.map(|n| vec![n.to_string()]).unwrap_or_default();
        let base = self.selection.clone();
        self.selection = op.apply(&base, &painted);
        self.sweep = Some(Sweep {
            kind,
            op,
            base,
            start: at,
            last: at,
            painted,
        });
        self.move_menu_open = false;
    }

    /// A drag that starts on a tile either moves tiles or paints a selection.
    fn tile_drag_started(&mut self, ui: &Ui, name: &str, at: Vec2, grab: Vec2, size: Vec2) {
        let m = ui.input(|i| i.modifiers);
        let selected = self.selection.iter().any(|s| s == name);
        if m.command || m.ctrl {
            // ⌘/Ctrl: paint to unselect.
            self.start_sweep(SweepKind::Paint, SelectOp::Remove, at, Some(name));
        } else if selected {
            // Grabbing a selected tile picks up the whole selection.
            let names = self.selection_in_order();
            self.drag = Some(Drag {
                name: name.to_string(),
                names,
                grab,
                size,
            });
        } else if m.shift || self.select_mode {
            // Shift (or Select mode): paint to select.
            self.start_sweep(SweepKind::Paint, SelectOp::Add, at, Some(name));
        } else {
            // A tile on its own.
            self.drag = Some(Drag {
                name: name.to_string(),
                names: vec![name.to_string()],
                grab,
                size,
            });
        }
    }

    fn tile_clicked(&mut self, ui: &Ui, resp: &Response, name: &str) {
        if resp.double_clicked() {
            self.selection = vec![name.to_string()];
            self.details_open = true;
            return;
        }
        if !resp.clicked() {
            return;
        }
        let m = ui.input(|i| i.modifiers);
        let order = self.view_entries();
        let range = m.shift.then(|| {
            let a = self
                .anchor
                .as_ref()
                .and_then(|a| order.iter().position(|e| &e.filename == a))?;
            let b = order.iter().position(|e| e.filename == name)?;
            Some((a.min(b), a.max(b)))
        });
        if let Some(Some((from, to))) = range {
            // Shift: everything between the last click and this one.
            let span: Vec<String> = order[from..=to]
                .iter()
                .map(|e| e.filename.clone())
                .collect();
            self.selection = SelectOp::Add.apply(&self.selection, &span);
        } else if self.select_mode || m.command || m.ctrl || m.shift {
            match self.selection.iter().position(|s| s == name) {
                Some(i) => {
                    self.selection.remove(i);
                }
                None => self.selection.push(name.to_string()),
            }
            self.anchor = Some(name.to_string());
        } else {
            self.selection = vec![name.to_string()];
            self.anchor = Some(name.to_string());
        }
        self.move_menu_open = false;
    }

    /// While sweeping: grow the box or the painted trail, update the
    /// selection live, and finish when the button comes up.
    fn sweep_feedback(
        &mut self,
        ui: &mut Ui,
        layout: &Flow,
        origin: Pos2,
        names: &[String],
        bounds: Rect,
    ) {
        let Some(pointer) = ui.ctx().pointer_latest_pos() else {
            return;
        };
        let Some(sweep) = &mut self.sweep else { return };
        let here = pointer - origin;
        let clip = ui.clip_rect();
        let swept: Vec<String> = match sweep.kind {
            SweepKind::Marquee => {
                let rect = Rect::from_two_pos(sweep.start.to_pos2(), here.to_pos2());
                // Drawn into the margins too, when it starts out there.
                let mut painter = ui.painter().clone();
                painter.set_clip_rect(bounds);
                let screen = rect.translate(origin.to_vec2());
                painter.rect_filled(screen, CornerRadius::same(4), ACCENT.gamma_multiply(0.12));
                painter.rect_stroke(
                    screen,
                    CornerRadius::same(4),
                    Stroke::new(1.0, ACCENT),
                    StrokeKind::Inside,
                );
                layout
                    .items
                    .iter()
                    .zip(names)
                    .filter(|(p, _)| {
                        rect.intersects(Rect::from_min_size(pos2(p.x, p.y), vec2(p.w, p.h)))
                    })
                    .map(|(_, n)| n.clone())
                    .collect()
            }
            SweepKind::Paint => {
                // Sample the path since last frame so fast strokes don't skip tiles.
                let steps = ((here - sweep.last).length() / 6.0).ceil().max(1.0) as usize;
                for s in 0..=steps {
                    let at = sweep.last + (here - sweep.last) * (s as f32 / steps as f32);
                    let hit = layout.items.iter().position(|p| {
                        at.x >= p.x && at.x <= p.x + p.w && at.y >= p.y && at.y <= p.y + p.h
                    });
                    if let Some(k) = hit
                        && !sweep.painted.contains(&names[k])
                    {
                        sweep.painted.push(names[k].clone());
                    }
                }
                sweep.painted.clone()
            }
        };
        sweep.last = here;
        let selection = sweep.op.apply(&sweep.base, &swept);
        let last_painted = sweep.painted.last().cloned();
        self.selection = selection;
        // Scrolls at the top and bottom, with the pointer over the grid or
        // its margins.
        self.edge_scroll(
            ui,
            pointer,
            Rect::from_x_y_ranges(bounds.x_range(), clip.y_range()),
        );
        if !ui.input(|i| i.pointer.any_down()) {
            self.sweep = None;
            if last_painted.is_some() {
                self.anchor = last_painted;
            }
        }
    }

    /// Scroll when the pointer is held near the top or bottom edge.
    fn edge_scroll(&self, ui: &mut Ui, pointer: Pos2, clip: Rect) {
        if pointer.x <= clip.min.x || pointer.x >= clip.max.x {
            return;
        }
        let step = if pointer.y < clip.min.y + 48.0 {
            12.0
        } else if pointer.y > clip.max.y - 48.0 {
            -12.0
        } else {
            return;
        };
        ui.scroll_with_delta_animation(vec2(0.0, step), egui::style::ScrollAnimation::none());
        ui.ctx().request_repaint();
    }

    /// While dragging: the insertion line, the lifted tiles, scrolling at the
    /// edges, and the drop itself.
    fn drag_feedback(
        &mut self,
        ui: &mut Ui,
        layout: &Flow,
        origin: Pos2,
        first: usize,
        numbered: bool,
        cover: bool,
    ) {
        let Some(drag) = &self.drag else { return };
        let name = &drag.name;
        let ctx = ui.ctx().clone();
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let Some(pointer) = ctx.pointer_latest_pos() else {
            return;
        };

        let onto = self
            .drop_targets
            .iter()
            .find(|(r, id)| r.contains(pointer) && *id != self.view)
            .map(|(_, id)| id.clone());
        let clip = ui.clip_rect();
        let instagram = self.instagram.drop_target.contains(pointer);
        let over_grid = !instagram && onto.is_none() && pointer.x >= clip.min.x - 20.0;
        let target = over_grid
            .then(|| layout.drop_target(pointer.x - origin.x, pointer.y - origin.y))
            .flatten();
        // The tiles follow the pointer, tilted, on top of everything; the
        // line showing where they will land is drawn over them.
        let ghost = Rect::from_min_size(pointer - drag.grab, drag.size);
        let layer = egui::LayerId::new(egui::Order::Tooltip, Id::unique("loom-drag-ghost"));
        let painter = ctx.layer_painter(layer);
        let tex = self.images.thumb(&ctx, name);
        let aspect = self.images.aspect(name);
        let label = numbered
            .then(|| self.view_entries().iter().position(|e| &e.filename == name))
            .flatten()
            .map(|i| format!("{:02}", i + 1));
        paint_ghost(
            &painter,
            ghost,
            tex.as_ref(),
            aspect,
            cover,
            label.as_deref(),
            drag.names.len(),
        );
        if let Some(t) = target {
            let x = origin.x + t.marker_x;
            let y = origin.y + t.row as f32 * layout.row_pitch;
            let line = Rect::from_min_max(pos2(x - 1.5, y), pos2(x + 1.5, y + layout.row_height));
            painter.rect_filled(line.intersect(clip), CornerRadius::same(2), ACCENT);
        }
        self.edge_scroll(ui, pointer, clip);

        if ui.input(|i| i.pointer.any_down()) {
            return;
        }
        // Dropped.
        let names = self.drag.take().expect("active drag").names;
        if instagram {
            self.assign_instagram(&ctx, &names);
        } else if let Some(to) = onto {
            let moved = self.lib.move_to(&names, &to, 0);
            if moved > 0 {
                let moved_names: HashSet<_> = names.iter().collect();
                self.selection.retain(|s| !moved_names.contains(s));
                self.changed();
                let what = if moved == 1 {
                    "Moved".to_string()
                } else {
                    format!("Moved {}", count(moved))
                };
                self.toast(&ctx, format!("{what} to {}", to.label()));
            }
        } else if let Some(t) = target {
            let before: Vec<String> = self
                .view_entries()
                .iter()
                .map(|e| e.filename.clone())
                .collect();
            let view = self.view.clone();
            self.lib.move_to(&names, &view, first + t.slot);
            if self.view_entries().iter().map(|e| &e.filename).ne(&before) {
                self.changed();
            }
        }
    }

    pub(crate) fn empty_state(&self, ui: &mut Ui) {
        let (title, hint) = if self.lib.image_count() == 0 {
            (
                "Drop images here to begin.",
                format!(
                    "They'll go into {}. Loom saves as you work.",
                    self.view.label()
                ),
            )
        } else {
            match &self.view {
                ListId::Sequence(_) => (
                    "This page is empty.",
                    "Drop images here, or move some in from the Inbox.".to_string(),
                ),
                ListId::Inbox => ("Nothing new.", "Drop images here to add them.".to_string()),
                ListId::Unplaced => (
                    "Nothing set aside.",
                    "Images you remove from a sequence wait here.".to_string(),
                ),
            }
        };
        let rect = ui.available_rect_before_wrap();
        let zone = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y - 22.0));
        let painter = ui.painter();
        widgets::dashed_rounded_rect(painter, zone, 16.0, LINE);
        painter.text(
            zone.center() - vec2(0.0, 12.0),
            Align2::CENTER_CENTER,
            title,
            font(18.0),
            TEXT,
        );
        painter.text(
            zone.center() + vec2(0.0, 16.0),
            Align2::CENTER_CENTER,
            hint,
            font(13.5),
            TEXT_2,
        );
    }
}

/// Draw a picture into a rounded tile. `cover` crops it to fill the tile;
/// otherwise the tile is assumed to have the picture's own shape.
/// Where the button went down, so a selection box starts exactly there
/// (not a few pixels on, where the drag was noticed).
fn press_point(ui: &Ui, resp: &Response) -> Option<Pos2> {
    ui.input(|i| i.pointer.press_origin())
        .or_else(|| resp.interact_pointer_pos())
}

pub(crate) fn paint_picture(
    painter: &egui::Painter,
    rect: Rect,
    tex: Option<&TextureHandle>,
    status: Status,
    aspect: f32,
    cover: bool,
    opacity: f32,
) {
    let radius = CornerRadius::same(TILE_RADIUS);
    if let Some(t) = tex {
        let uv = if cover {
            cover_uv(aspect, rect.width() / rect.height())
        } else {
            full_uv()
        };
        let tint = Color32::WHITE.gamma_multiply(opacity);
        painter.add(RectShape::filled(rect, radius, tint).with_texture(t.id(), uv));
        return;
    }
    painter.rect_filled(rect, radius, RAISED.gamma_multiply(opacity));
    let note = match status {
        Status::Waiting => "Drop to show",
        Status::Missing => "Missing",
        _ => "",
    };
    if !note.is_empty() && rect.width() > 70.0 {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            note,
            font(12.0),
            TEXT_3,
        );
    }
}

/// The lifted tile: tilted, with an accent edge. Several tiles show as a
/// small stack with a count.
fn paint_ghost(
    painter: &egui::Painter,
    rect: Rect,
    tex: Option<&TextureHandle>,
    aspect: f32,
    cover: bool,
    label: Option<&str>,
    count: usize,
) {
    let c = rect.center();
    let outline = icons::rounded_rect_points(rect, TILE_RADIUS as f32, 6);
    let turned_by = |degrees: f32, shift: Vec2| {
        let rot = Rot2::from_angle(degrees.to_radians());
        outline
            .iter()
            .map(|p| c + shift + rot * (*p - c))
            .collect::<Vec<Pos2>>()
    };

    // A faint shadow, tucked under the tile.
    let shadow: Vec<Pos2> = icons::rounded_rect_points(rect.shrink(6.0), TILE_RADIUS as f32, 6)
        .into_iter()
        .map(|p| c + vec2(0.0, 12.0) + Rot2::from_angle(GHOST_TILT_DEGREES.to_radians()) * (p - c))
        .collect();
    painter.add(Shape::convex_polygon(
        shadow,
        Color32::from_black_alpha(70),
        Stroke::NONE,
    ));

    // Cards underneath, when carrying more than one.
    if count > 1 {
        let backs: &[(f32, Vec2)] = if count > 2 {
            &[(4.0, vec2(14.0, -10.0)), (1.0, vec2(7.0, -5.0))]
        } else {
            &[(2.0, vec2(8.0, -6.0))]
        };
        for &(deg, shift) in backs {
            let card = turned_by(deg, shift);
            painter.add(Shape::convex_polygon(card.clone(), RAISED, Stroke::NONE));
            painter.add(Shape::closed_line(
                card,
                Stroke::new(1.0, Color32::from_gray(0x55)),
            ));
        }
    }

    let turned = turned_by(GHOST_TILT_DEGREES, Vec2::ZERO);
    match tex {
        Some(t) => {
            let uv = if cover {
                cover_uv(aspect, rect.width() / rect.height())
            } else {
                full_uv()
            };
            let uv_at = |p: Pos2| {
                let f = (p - rect.min) / rect.size();
                pos2(uv.min.x + f.x * uv.width(), uv.min.y + f.y * uv.height())
            };
            let tint = Color32::WHITE.gamma_multiply(0.94);
            let mut mesh = Mesh::with_texture(t.id());
            mesh.vertices.push(Vertex {
                pos: c,
                uv: uv_at(c),
                color: tint,
            });
            for (p, q) in outline.iter().zip(&turned) {
                mesh.vertices.push(Vertex {
                    pos: *q,
                    uv: uv_at(*p),
                    color: tint,
                });
            }
            let n = outline.len() as u32;
            for i in 0..n {
                mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
            }
            painter.add(Shape::mesh(mesh));
        }
        None => {
            painter.add(Shape::convex_polygon(turned.clone(), RAISED, Stroke::NONE));
        }
    }
    painter.add(Shape::closed_line(turned, Stroke::new(2.0, ACCENT)));
    let rot = Rot2::from_angle(GHOST_TILT_DEGREES.to_radians());
    let turn = |p: Pos2| c + rot * (p - c);
    if let Some(label) = label {
        badge(
            painter,
            turn(pos2(rect.min.x + 8.0, rect.max.y - 8.0)),
            label,
            ACCENT,
            ON_ACCENT,
        );
    }
    if count > 1 {
        let at = turn(pos2(rect.max.x - 4.0, rect.min.y + 4.0));
        painter.circle_filled(at, 14.0, ACCENT);
        painter.text(
            at,
            Align2::CENTER_CENTER,
            count.to_string(),
            font(13.0),
            ON_ACCENT,
        );
    }
}

fn number(painter: &egui::Painter, rect: Rect, index: usize, selected: bool) {
    let (fill, color) = if selected {
        (ACCENT, ON_ACCENT)
    } else {
        (Color32::from_black_alpha(150), TEXT_2)
    };
    let text = format!("{:02}", index + 1);
    badge(
        painter,
        pos2(rect.min.x + 8.0, rect.max.y - 8.0),
        &text,
        fill,
        color,
    );
}

/// The round check in the top-right corner: filled when selected, an empty
/// ring while choosing.
fn check_mark(painter: &egui::Painter, rect: Rect, on: bool) {
    let c = pos2(rect.max.x - 17.0, rect.min.y + 17.0);
    if on {
        painter.circle_filled(c, 10.0, ACCENT);
        icons::paint(
            painter,
            Icon::Check,
            Rect::from_center_size(c, Vec2::splat(12.0)),
            ON_ACCENT,
        );
    } else {
        painter.circle_filled(c, 10.0, Color32::from_black_alpha(90));
        painter.circle_stroke(c, 9.0, Stroke::new(1.5, Color32::from_white_alpha(200)));
    }
}

/// The title under a tile, like a small wall label.
fn caption(painter: &egui::Painter, rect: Rect, title: &str) {
    let (text, color) = if title.is_empty() {
        ("Untitled", TEXT_3)
    } else {
        (title, TEXT)
    };
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font(12.5), color);
    job.wrap.max_width = rect.width() - 2.0;
    job.wrap.max_rows = 1;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    painter.galley(pos2(rect.min.x + 2.0, rect.max.y + 6.0), galley, color);
}

/// The year, small, in the bottom-right corner of a tile.
fn year_badge(painter: &egui::Painter, rect: Rect, year: i32) {
    let text = year.to_string();
    let galley = painter.layout_no_wrap(text.clone(), font(11.5), TEXT_2);
    let width = galley.size().x + 12.0;
    badge(
        painter,
        pos2(rect.max.x - 8.0 - width, rect.max.y - 8.0),
        &text,
        Color32::from_black_alpha(150),
        TEXT_2,
    );
}

pub(crate) fn full_uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0))
}

/// The part of a picture (with `image` aspect) that fills a tile (with
/// `tile` aspect), centred.
pub(crate) fn cover_uv(image: f32, tile: f32) -> Rect {
    if image > tile {
        let w = tile / image;
        Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
    } else {
        let h = image / tile;
        Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
    }
}

/// Largest rect with the given aspect that fits centred in `outer`.
pub(crate) fn fit(outer: Rect, aspect: f32) -> Rect {
    let size = if outer.width() / outer.height() > aspect {
        vec2(outer.height() * aspect, outer.height())
    } else {
        vec2(outer.width(), outer.width() / aspect)
    };
    Rect::from_center_size(outer.center(), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_crops_the_long_side() {
        // A wide picture in a 4:5 tile: crop the sides.
        let uv = cover_uv(2.0, 0.8);
        assert!((uv.width() - 0.4).abs() < 1e-6 && uv.height() == 1.0);
        assert!((uv.center().x - 0.5).abs() < 1e-6);
        // A tall picture in a square tile: crop top and bottom.
        let uv = cover_uv(0.5, 1.0);
        assert!(uv.width() == 1.0 && (uv.height() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn fit_keeps_shape() {
        let outer = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));
        let r = fit(outer, 2.0);
        assert_eq!(r.size(), vec2(400.0, 200.0));
        let r = fit(outer, 0.5);
        assert_eq!(r.size(), vec2(150.0, 300.0));
    }
}
