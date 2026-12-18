//! Left sidebar: library name, sequences, library lists, page card.

use super::{Dialog, LoomApp, Screen};
use crate::icons::{self, Icon};
use crate::theme::*;
use crate::widgets::{self, caps, font, icon_button};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use loom_core::{ListId, PAGE_SIZE};

const CARD_HEIGHT: f32 = 168.0;

impl LoomApp {
    pub(crate) fn sidebar(&mut self, ui: &mut Ui) {
        self.drop_targets.clear();
        self.instagram.drop_target = Rect::NOTHING;
        let full = ui.max_rect();
        let show_card = self.screen == Screen::Library
            && !self.lib.sequences.is_empty()
            && full.height() > 660.0;
        let lists_bottom = if show_card {
            full.max.y - CARD_HEIGHT - 12.0
        } else {
            full.max.y
        };
        let lists = Rect::from_min_max(full.min, pos2(full.max.x, lists_bottom));

        ui.scope_builder(UiBuilder::new().max_rect(lists), |ui| {
            self.header(ui);
            ui.add_space(8.0);
            widgets::divider(ui);
            egui::ScrollArea::vertical()
                .id_salt("sidebar-lists")
                .auto_shrink(false)
                .show(ui, |ui| self.lists(ui));
        });
        if show_card {
            let card = Rect::from_min_max(pos2(full.min.x, full.max.y - CARD_HEIGHT), full.max);
            ui.scope_builder(UiBuilder::new().max_rect(card), |ui| self.page_card(ui));
        }
    }

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.set_min_height(36.0);
            let name = self
                .store
                .as_ref()
                .map(|s| s.name())
                .unwrap_or_else(|| "Loom".into());
            // The library's name opens the library menu.
            let galley = ui.painter().layout_job(caps(&name, 13.0, TEXT));
            let size = vec2(galley.size().x + 40.0, 34.0);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            if resp.hovered() || self.library_menu_open {
                ui.painter().rect_filled(rect, CornerRadius::same(10), CARD);
            }
            let text_y = rect.center().y - galley.size().y / 2.0;
            ui.painter()
                .galley(pos2(rect.min.x + 8.0, text_y), galley, TEXT);
            let chevron =
                Rect::from_center_size(pos2(rect.max.x - 16.0, rect.center().y), Vec2::splat(12.0));
            icons::paint(ui.painter(), Icon::ChevronDown, chevron, TEXT_2);
            self.library_button = rect;
            if resp.clicked() {
                self.library_menu_open = !self.library_menu_open;
            }
            if let Some(problem) = self.save_problems() {
                ui.label(RichText::new("Not saved").size(12.0).color(ACCENT))
                    .on_hover_text(problem);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if icon_button(ui, Icon::Sidebar, 36.0, CARD)
                    .on_hover_text("Hide the sidebar")
                    .clicked()
                {
                    self.sidebar_open = false;
                }
                if icon_button(ui, Icon::Plus, 36.0, CARD)
                    .on_hover_text("New sequence")
                    .clicked()
                {
                    self.dialog = Some(Dialog::NewSequence {
                        text: self.lib.suggest_name(self.this_year),
                        error: None,
                    });
                }
            });
        });
    }

    fn lists(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        let title = format!("Sequences · {}", self.lib.sequences.len());
        if section_header(ui, &title, Some(self.sequences_open)).clicked() {
            self.sequences_open = !self.sequences_open;
        }
        if self.sequences_open {
            let rows: Vec<(String, usize)> = self
                .lib
                .sequences
                .iter()
                .map(|s| (s.name.clone(), s.entries.len()))
                .collect();
            for (i, (name, n)) in rows.into_iter().enumerate() {
                let id = ListId::Sequence(name.clone());
                let label = if i == 0 {
                    format!("{name} · current")
                } else {
                    name.clone()
                };
                let resp = self.nav_row(ui, Icon::Sequence, &label, n, &id);
                if resp.clicked() {
                    self.go(id);
                }
                resp.context_menu(|ui| {
                    if ui.button("Rename…").clicked() {
                        self.dialog = Some(Dialog::Rename {
                            old: name.clone(),
                            text: name.clone(),
                            error: None,
                        });
                        ui.close();
                    }
                    if ui.button("Naming…").clicked() {
                        self.open_naming(&name);
                        ui.close();
                    }
                    if ui.button("Delete…").clicked() {
                        self.dialog = Some(Dialog::Delete { name: name.clone() });
                        ui.close();
                    }
                });
            }
        }
        ui.add_space(6.0);
        widgets::divider(ui);
        section_header(ui, "Library", None);
        for (icon, id) in [
            (Icon::Inbox, ListId::Inbox),
            (Icon::Unplaced, ListId::Unplaced),
        ] {
            let n = self.lib.list(&id).map_or(0, <[_]>::len);
            let label = id.label().to_string();
            if self.nav_row(ui, icon, &label, n, &id).clicked() {
                self.go(id);
            }
        }
        ui.add_space(6.0);
        widgets::divider(ui);
        section_header(ui, "Publish", None);
        if self
            .screen_row(
                ui,
                Icon::Globe,
                "Website",
                self.screen == Screen::Website,
                "",
            )
            .clicked()
        {
            self.open_website();
        }
        let hint = match self.instagram.plan.queue().len() {
            0 => String::new(),
            n => format!("{n} planned"),
        };
        let row = self.screen_row(
            ui,
            Icon::Camera,
            "Instagram",
            self.screen == Screen::Instagram,
            &hint,
        );
        self.instagram.drop_target = row.rect.intersect(ui.clip_rect());
        if self.drag.is_some()
            && ui
                .ctx()
                .pointer_latest_pos()
                .is_some_and(|p| self.instagram.drop_target.contains(p))
        {
            ui.painter()
                .rect_stroke(row.rect, 10, Stroke::new(1.5, ACCENT), StrokeKind::Inside);
        }
        if row
            .on_hover_text("Drop one photograph for a 3 × 3 cut or nine works for the portfolio.")
            .clicked()
        {
            self.open_instagram();
        }
        ui.add_space(6.0);
        widgets::divider(ui);
        let title = format!("Reels · {}", self.reel_names.len());
        if section_header(ui, &title, Some(self.reels_open)).clicked() {
            self.reels_open = !self.reels_open;
        }
        if self.reels_open {
            let ctx = ui.ctx().clone();
            if self.reel_names.is_empty() {
                let active = self.screen == Screen::Reels;
                if self
                    .screen_row(ui, Icon::Film, "About reels", active, "")
                    .clicked()
                {
                    self.open_reels();
                }
            }
            // The reel whose videos are being made shows how far along.
            #[cfg(not(target_arch = "wasm32"))]
            let making = self.making.as_ref().map(|m| {
                (
                    m.name.clone(),
                    format!("{}%", m.done * 100 / m.total.max(1)),
                )
            });
            #[cfg(target_arch = "wasm32")]
            let making: Option<(String, String)> = None;
            for name in self.reel_names.clone() {
                let active = self.screen == Screen::Reels
                    && self.reel.as_ref().is_some_and(|r| r.name == name);
                let trailing = match &making {
                    Some((n, done)) if *n == name => done.as_str(),
                    _ => "",
                };
                if self
                    .screen_row(ui, Icon::Film, &name, active, trailing)
                    .clicked()
                {
                    if self.reel.as_ref().is_some_and(|r| r.name == name) {
                        self.open_reels();
                    } else {
                        self.open_reel(&ctx, &name);
                    }
                }
            }
        }
    }

    /// A row that opens a screen of its own (the website, a reel), with a
    /// note on the right.
    fn screen_row(
        &mut self,
        ui: &mut Ui,
        icon: Icon,
        label: &str,
        active: bool,
        trailing: &str,
    ) -> Response {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
        let painter = ui.painter();
        let radius = CornerRadius::same(10);
        if active {
            painter.rect_filled(rect, radius, RAISED);
        } else if resp.hovered() {
            painter.rect_filled(rect, radius, CARD);
        }
        let icon_rect =
            Rect::from_center_size(pos2(rect.min.x + 20.0, rect.center().y), Vec2::splat(16.0));
        icons::paint(
            painter,
            icon,
            icon_rect,
            if active { ACCENT } else { TEXT_2 },
        );
        let color = if active {
            TEXT
        } else {
            Color32::from_gray(0xC6)
        };
        let note = painter.text(
            pos2(rect.max.x - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            trailing,
            font(13.0),
            TEXT_2,
        );
        // Long names end in "…" rather than running into the note.
        let mut job = LayoutJob::simple_singleline(label.to_string(), font(14.0), color);
        job.wrap.max_width = note.min.x - 8.0 - (rect.min.x + 42.0);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = painter.layout_job(job);
        let y = rect.center().y - galley.size().y / 2.0;
        painter.galley(pos2(rect.min.x + 42.0, y), galley, color);
        resp
    }

    /// One row in the sidebar. It is also a place to drop a dragged image.
    fn nav_row(&mut self, ui: &mut Ui, icon: Icon, label: &str, n: usize, id: &ListId) -> Response {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
        if ui.is_rect_visible(rect) {
            self.drop_targets
                .push((rect.intersect(ui.clip_rect()), id.clone()));
        }
        let active = self.screen == Screen::Library && &self.view == id;
        let drop_hover = self.drag.is_some()
            && !active
            && ui
                .ctx()
                .pointer_latest_pos()
                .is_some_and(|p| rect.contains(p));
        let painter = ui.painter();
        let radius = CornerRadius::same(10);
        if active {
            painter.rect_filled(rect, radius, RAISED);
        } else if resp.hovered() || drop_hover {
            painter.rect_filled(rect, radius, CARD);
        }
        if drop_hover {
            painter.rect_stroke(rect, radius, Stroke::new(1.5, ACCENT), StrokeKind::Inside);
        }
        let icon_rect =
            Rect::from_center_size(pos2(rect.min.x + 20.0, rect.center().y), Vec2::splat(16.0));
        icons::paint(
            painter,
            icon,
            icon_rect,
            if active { ACCENT } else { TEXT_2 },
        );
        let color = if active {
            TEXT
        } else {
            Color32::from_gray(0xC6)
        };
        painter.text(
            pos2(rect.min.x + 42.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font(14.0),
            color,
        );
        painter.text(
            pos2(rect.max.x - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            n.to_string(),
            font(13.0),
            TEXT_2,
        );
        resp
    }

    /// How full the page is, and the export button.
    fn page_card(&mut self, ui: &mut Ui) {
        let seq = self.view.label();
        let page = self.page;
        let range = self.page_range();
        let on_page = range.len();
        let left = PAGE_SIZE - on_page;

        let rect = ui.max_rect();
        let painter = ui.painter().clone();
        painter.rect_filled(rect, CornerRadius::same(14), CARD);
        let inner = rect.shrink(16.0);

        let ring_center = pos2(inner.min.x + 28.0, inner.min.y + 30.0);
        widgets::ring(
            &painter,
            ring_center,
            26.0,
            on_page as f32 / PAGE_SIZE as f32,
        );

        let x = inner.min.x + 74.0;
        let label = painter.layout_job(caps(&format!("Page {} · {seq}", page + 1), 10.5, TEXT_3));
        painter.galley(pos2(x, inner.min.y + 2.0), label, TEXT_3);
        let mut big = LayoutJob::default();
        let fmt = |size: f32, color: Color32| TextFormat {
            font_id: font(size),
            color,
            valign: Align::BOTTOM,
            ..Default::default()
        };
        big.append(&on_page.to_string(), 0.0, fmt(26.0, TEXT));
        big.append(&format!(" / {PAGE_SIZE}"), 0.0, fmt(14.0, TEXT_2));
        painter.galley(pos2(x, inner.min.y + 17.0), painter.layout_job(big), TEXT);
        let slots = match left {
            0 => "Page full".to_string(),
            1 => "1 slot left".to_string(),
            n => format!("{n} slots left"),
        };
        painter.text(
            pos2(x, inner.min.y + 51.0),
            Align2::LEFT_TOP,
            slots,
            font(12.5),
            TEXT_2,
        );

        let button = Rect::from_min_max(pos2(inner.min.x, inner.max.y - 46.0), inner.max);
        let clicked = ui
            .scope_builder(UiBuilder::new().max_rect(button), |ui| {
                ui.add_enabled_ui(on_page > 0, |ui| {
                    widgets::accent_button(ui, "Export page", button.size(), 10)
                })
                .inner
                .on_hover_text("Convert every picture on this page into the formats you choose.")
                .on_disabled_hover_text("Add pictures to this page to export them.")
                .clicked()
            })
            .inner;
        if clicked {
            let names = self.view_entries()[range]
                .iter()
                .map(|e| e.filename.clone())
                .collect();
            self.open_conversion(names);
        }
    }
}

/// "SEQUENCES · 5", with a chevron if it can be folded away.
fn section_header(ui: &mut Ui, text: &str, open: Option<bool>) -> Response {
    let sense = if open.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), sense);
    let galley = ui.painter().layout_job(caps(text, 11.0, TEXT_3));
    let y = rect.center().y - galley.size().y / 2.0;
    ui.painter()
        .galley(pos2(rect.min.x + 10.0, y), galley, TEXT_3);
    if let Some(open) = open {
        let icon = if open {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        let r = Rect::from_center_size(pos2(rect.max.x - 16.0, rect.center().y), Vec2::splat(14.0));
        icons::paint(
            ui.painter(),
            icon,
            r,
            if resp.hovered() { TEXT_2 } else { TEXT_3 },
        );
    }
    resp
}
