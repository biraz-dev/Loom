//! The details panel: a larger look at one image and its wall label.

use super::{LoomApp, grid};
use crate::icons::Icon;
use crate::theme::*;
use crate::widgets::{font, icon_button};
use eframe::egui::{Align, Layout, Margin, RichText, Sense, TextEdit, Ui, vec2};
use loom_core::{ListId, TITLE_LIMIT, parse_year};

impl LoomApp {
    pub(crate) fn details(&mut self, ui: &mut Ui) {
        let Some(name) = self.selection.first().cloned() else {
            return;
        };
        let ctx = ui.ctx().clone();

        ui.horizontal(|ui| {
            ui.label(RichText::new("Details").size(16.0).color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, Icon::Close, 32.0, CARD)
                    .on_hover_text("Close")
                    .clicked()
                {
                    self.details_open = false;
                }
            });
        });
        ui.add_space(14.0);

        let width = ui.available_width();
        let aspect = self.images.aspect(&name);
        let height = (width / aspect).min(340.0);
        let (frame, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let shown = grid::fit(frame, aspect);
        let tex = self.images.thumb(&ctx, &name);
        let status = self.images.status(&name);
        grid::paint_picture(
            ui.painter(),
            shown,
            tex.as_ref(),
            status,
            aspect,
            false,
            1.0,
        );
        ui.add_space(10.0);

        let place = match self.lib.locate(&name) {
            Some((ListId::Sequence(s), i)) => format!("No. {:02} in {s}", i + 1),
            Some((ListId::Inbox, _)) => "In the Inbox".to_string(),
            Some((ListId::Unplaced, _)) => "Not on a page".to_string(),
            None => String::new(),
        };
        ui.label(RichText::new(place).size(12.5).color(TEXT_2));
        ui.add_space(14.0);

        // Keep the year as typed, so "20" on the way to "2026" isn't lost.
        if self.year_edit.as_ref().is_none_or(|(n, _)| n != &name) {
            let year = self
                .lib
                .entry(&name)
                .and_then(|e| e.year)
                .map(|y| y.to_string())
                .unwrap_or_default();
            self.year_edit = Some((name.clone(), year));
        }
        let Some(entry) = self.lib.entry_mut(&name) else {
            return;
        };
        let year_text = &mut self.year_edit.as_mut().expect("set above").1;
        let mut changed = false;

        label(ui, "Title");
        let title = ui.add(
            TextEdit::multiline(&mut entry.title)
                .hint_text("Untitled — or a line of story")
                .font(font(14.5))
                .margin(Margin::symmetric(10, 8))
                .desired_width(f32::INFINITY)
                .desired_rows(2)
                .char_limit(TITLE_LIMIT),
        );
        if title.changed() {
            // One paragraph: line breaks become spaces.
            if entry.title.contains(['\n', '\r']) {
                entry.title = entry.title.replace(['\n', '\r'], " ");
            }
            changed = true;
        }
        let used = entry.title.chars().count();
        let (count, color) = if used > TITLE_LIMIT {
            // Older, longer titles are kept as written, never cut.
            (
                format!("{used} / {TITLE_LIMIT} · {} over", used - TITLE_LIMIT),
                ACCENT,
            )
        } else {
            let near = used + 8 >= TITLE_LIMIT;
            (
                format!("{used} / {TITLE_LIMIT}"),
                if near { ACCENT } else { TEXT_3 },
            )
        };
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            ui.label(RichText::new(count).size(11.5).color(color));
        });
        ui.add_space(4.0);

        label(ui, "Year");
        let year_resp = ui.add(field(year_text, "e.g. 2026").desired_width(110.0));
        let trimmed = year_text.trim();
        let year_ok = trimmed.is_empty() || parse_year(trimmed).is_some();
        if year_resp.changed() && year_ok {
            entry.year = parse_year(trimmed);
            changed = true;
        }
        if !year_ok {
            ui.label(
                RichText::new("The year should be a number, like 2024.")
                    .size(12.5)
                    .color(ACCENT),
            );
        }
        ui.add_space(10.0);

        label(ui, "Material");
        changed |= ui
            .add(field(&mut entry.material, "e.g. oil on linen"))
            .changed();
        ui.add_space(18.0);

        ui.label(
            RichText::new(super::display_name(&name))
                .size(12.0)
                .color(TEXT_3),
        )
        .on_hover_text(name.as_str());
        match status {
            crate::images::Status::Waiting => {
                ui.label(
                    RichText::new("Drop this file in again to see it.")
                        .size(12.5)
                        .color(TEXT_2),
                );
            }
            crate::images::Status::Missing => {
                ui.label(
                    RichText::new("Can't find or open this file.")
                        .size(12.5)
                        .color(ACCENT),
                );
            }
            _ => {}
        }
        if changed {
            self.changed();
        }
        self.copy_details(ui, &name);
    }
}

fn field<'a>(text: &'a mut String, hint: &'static str) -> TextEdit<'a> {
    TextEdit::singleline(text)
        .hint_text(hint)
        .font(font(14.5))
        .margin(Margin::symmetric(10, 8))
        .desired_width(f32::INFINITY)
}

fn label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(TEXT_2));
    ui.add_space(2.0);
}
