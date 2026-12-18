//! The studio controls beside the profile. Only the plan is edited here.
use super::{Editor, Pane, Pick, ProfileTab, calendar};
use crate::{
    app::display_name,
    images::Images,
    theme::*,
    widgets::{caps, font, pill},
};
use eframe::egui::{self, Align2, Frame, Rect, RichText, Sense, Ui, pos2, vec2};
use loom_core::{Library, instagram::caption};

pub(super) fn hint(ui: &mut Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).color(TEXT_2).size(13.));
}

pub(super) fn title(ui: &mut Ui, s: &str) {
    ui.add_space(3.);
    ui.label(RichText::new(s).color(TEXT).size(20.));
}

fn field(ui: &mut Ui, label: &str, value: &mut String, placeholder: &str) -> bool {
    ui.label(RichText::new(label).color(TEXT).size(14.));
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(placeholder)
            .desired_width(f32::INFINITY)
            .margin(vec2(9., 7.)),
    )
    .changed()
}

pub(super) fn button(ui: &mut Ui, label: &str) -> bool {
    pill(ui, label, RAISED, TEXT, 32.).clicked()
}

pub(super) fn trimmed_line(ui: &Ui, r: Rect, s: &str, size: f32, col: egui::Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(s.to_string(), font(size), col);
    job.wrap.max_width = r.width().max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let g = ui.painter().layout_job(job);
    ui.painter()
        .galley(pos2(r.left(), r.center().y - g.size().y / 2.), g, col);
}

pub(super) fn name<'a>(lib: &'a Library, path: &'a str) -> &'a str {
    lib.entry(path)
        .map(|e| e.title.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| display_name(path))
}

impl Editor {
    pub(super) fn controls(
        &mut self,
        ui: &mut Ui,
        images: &mut Images,
        lib: &Library,
        compact: bool,
    ) -> bool {
        let r = ui.max_rect();
        if !compact {
            ui.set_clip_rect(r.intersect(ui.clip_rect()));
        }
        ui.set_width(r.width());
        ui.spacing_mut().item_spacing = vec2(8., 10.);
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
        ui.painter().rect_filled(bar, 10, CARD);
        let tabs = [
            (Pane::Grid, Some(ProfileTab::Posts), "Posts"),
            (Pane::Grid, Some(ProfileTab::Reels), "Reels"),
            (Pane::Timing, None, "Timing"),
            (Pane::Profile, None, "Profile"),
        ];
        for (i, (pane, tab, label)) in tabs.into_iter().enumerate() {
            let w = bar.width() / tabs.len() as f32;
            let rect = Rect::from_min_size(bar.min + vec2(i as f32 * w, 0.), vec2(w, bar.height()))
                .shrink(3.);
            let hit = ui
                .interact(
                    rect,
                    ui.scope_id().with(("instagram-section", i)),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if hit.clicked() {
                if let Some(tab) = tab {
                    self.show_tab(tab);
                } else {
                    self.view.settings(pane);
                }
            }
            let active = self.view.pane == pane && tab.is_none_or(|t| t == self.view.tab);
            if active || hit.hovered() {
                ui.painter()
                    .rect_filled(rect, 8, if active { RAISED } else { PANEL });
            }
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                font(if bar.width() < 305. { 12. } else { 14. }),
                if active { TEXT } else { TEXT_2 },
            );
        }
        let mut export = false;
        let scroll_id = (
            "instagram-controls",
            self.view.pane as usize,
            self.view.tab as usize,
            self.view.opened.map(|p| p.0),
            self.view.picking.is_some(),
        );
        let mut content = |ui: &mut Ui| {
            ui.set_width(ui.available_width());
            if !self.view.message.is_empty() {
                ui.label(RichText::new(&self.view.message).color(TEXT).size(14.));
            }
            if let Some((_, message)) = self.view.undo {
                ui.horizontal_wrapped(|ui| {
                    hint(ui, message);
                    if button(ui, "Undo") {
                        self.undo_change();
                    }
                });
            }
            if let Some(target) = self.view.picking {
                self.picker(ui, images, lib, target);
            } else {
                match self.view.pane {
                    Pane::Grid if self.view.opened.is_some() => {
                        if let Some((id, _)) = self.view.opened {
                            self.inspector(ui, id, images, lib);
                        }
                    }
                    Pane::Grid => match self.view.tab {
                        ProfileTab::Posts => self.marquee_controls(ui, images, lib),
                        ProfileTab::Reels => self.reel_controls(ui),
                        ProfileTab::Tagged => {
                            title(ui, "Tagged posts");
                            hint(
                                ui,
                                "Posts from other accounts would appear here. Loom works offline.",
                            );
                        }
                    },
                    Pane::Timing => self.timing(ui),
                    Pane::Profile => self.profile_form(ui),
                    Pane::Export => export = self.export_form(ui),
                }
            }
            ui.add_space(16.);
        };
        if compact {
            content(ui);
        } else {
            egui::ScrollArea::vertical()
                .id_salt(scroll_id)
                .auto_shrink(false)
                .show(ui, content);
        }
        export
    }

    fn caption_ui(&self, ui: &mut Ui) {
        match caption(&self.plan.tags) {
            Ok(text) => {
                Frame::new()
                    .fill(CARD)
                    .corner_radius(10)
                    .inner_margin(13)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(caps("CAPTION", 11., TEXT_2));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Copy caption").clicked() {
                                        ui.ctx().copy_text(text.clone());
                                    }
                                },
                            );
                        });
                        ui.add(egui::Label::new(RichText::new(&text).color(TEXT).size(14.)).wrap());
                    });
            }
            Err(e) => hint(ui, e),
        }
    }

    fn timing(&mut self, ui: &mut Ui) {
        let mut change = false;
        title(ui, "Five hashtags");
        change |= field(
            ui,
            "On every post and Reel",
            &mut self.plan.tags,
            "#art #process #3dprinting #dream #sculpture",
        );
        hint(
            ui,
            "Loom adds five lines with one dot each. Anyone can expand the caption to read the tags.",
        );
        self.caption_ui(ui);
        ui.add_space(6.);
        ui.separator();
        title(ui, "Weekly rhythm");
        hint(ui, "One release per time slot, in local time.");
        change |= field(ui, "Start on or after", &mut self.plan.start, "YYYY-MM-DD");
        if button(ui, "Start tomorrow") {
            self.plan.start = calendar::tomorrow();
            change = true;
        }
        for (i, slot) in self.plan.times.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    let mut on = !slot.is_empty();
                    let w = ui.available_width();
                    ui.allocate_ui(vec2((w - 110.).clamp(92., 165.), 26.), |ui| {
                        if ui.checkbox(&mut on, calendar::DAYS[i]).changed() {
                            *slot = if on { "12:00".into() } else { String::new() };
                            change = true;
                        }
                    });
                    change |= ui
                        .add(
                            egui::TextEdit::singleline(slot)
                                .hint_text("HH:MM")
                                .desired_width(77.)
                                .margin(vec2(9., 5.)),
                        )
                        .changed();
                })
            });
        }
        match calendar::slots(&self.plan) {
            Ok(slots) => {
                if let Some(t) = slots.first() {
                    hint(
                        ui,
                        format!(
                            "First release    {}  {}",
                            calendar::short(t),
                            t.format("%:z")
                        ),
                    )
                }
            }
            Err(e) => hint(ui, e),
        }
        if change {
            self.update()
        }
    }

    fn profile_form(&mut self, ui: &mut Ui) {
        title(ui, "Profile preview");
        hint(
            ui,
            "These fields only change the mockup. Enter counts if you want to see how they fit.",
        );
        self.highlight_controls(ui);
        ui.checkbox(&mut self.view.light, "Preview in light mode");
        let p = &mut self.plan.profile;
        let mut changed = field(ui, "Username", &mut p.username, "username");
        changed |= field(ui, "Name", &mut p.name, "Display name");
        ui.label("Bio");
        changed |= ui
            .add(
                egui::TextEdit::multiline(&mut p.bio)
                    .desired_width(f32::INFINITY)
                    .desired_rows(2)
                    .margin(vec2(9., 7.)),
            )
            .changed();
        changed |= field(ui, "Website", &mut p.website, "your website");
        changed |= field(ui, "Followers", &mut p.followers, "–");
        changed |= field(ui, "Following", &mut p.following, "–");
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Choose avatar") {
                self.view.pick(Pick::Avatar);
            }
            if !p.avatar.is_empty() && button(ui, "Clear avatar") {
                p.avatar.clear();
                changed = true;
            }
        });
        if changed {
            self.update()
        }
    }

    fn export_form(&mut self, ui: &mut Ui) -> bool {
        title(ui, "Prepare queue");
        hint(
            ui,
            "Save a ZIP for the scheduler. This step stays local. Only planned posts are included, in release order.",
        );
        let mut export = false;
        match super::export::check(&self.plan) {
            Ok(dates) => {
                let name = self.plan.profile.username.trim().trim_start_matches('@');
                let reels = self
                    .plan
                    .queue()
                    .iter()
                    .filter(|p| p.video.is_some())
                    .count();
                ui.label(format!(
                    "@{name}    ·    {} planned    ·    {reels} Reels",
                    dates.len()
                ));
                self.caption_ui(ui);
                hint(
                    ui,
                    "Photos are cropped to 3:4. Reel covers use 9:16. Movies are copied as supplied, including sound and metadata.",
                );
                ui.add_space(6.);
                if self.exporting.is_none() {
                    export = pill(ui, "Export queue (.zip)", ACCENT, ON_ACCENT, 38.).clicked();
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Preparing media…");
                    });
                }
                ui.add_space(6.);
                let mut inspect = None;
                for (i, (date, post)) in dates.iter().zip(self.plan.queue()).enumerate() {
                    if ui
                        .selectable_label(
                            false,
                            format!(
                                "{:02}    {}    ·    {}",
                                i + 1,
                                calendar::short(date),
                                if post.reels_only {
                                    "Reel · off main grid"
                                } else {
                                    post.kind()
                                }
                            ),
                        )
                        .clicked()
                    {
                        inspect = Some(post.id);
                    }
                }
                if let Some(id) = inspect {
                    self.open_post(id);
                }
                ui.add_space(4.);
                hint(
                    ui,
                    "Preview the package with the Loom command line before handing it to TryPost. Scheduling requires a separate explicit action.",
                );
            }
            Err(e) => {
                ui.label(RichText::new(e).color(TEXT));
                ui.horizontal_wrapped(|ui| {
                    if button(ui, "Posts") {
                        self.show_tab(ProfileTab::Posts);
                    }
                    if button(ui, "Reels") {
                        self.show_tab(ProfileTab::Reels);
                    }
                    if button(ui, "Timing") {
                        self.view.settings(Pane::Timing);
                    }
                    if button(ui, "Profile") {
                        self.view.settings(Pane::Profile);
                    }
                });
            }
        }
        export
    }
}
