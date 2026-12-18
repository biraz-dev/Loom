//! Small, purpose-specific tools beside the live grid.
use super::super::{
    calendar,
    controls::{button, hint, name, title, trimmed_line},
    profile::picture,
};
use super::{Editor, Pick, ProfileTab};
use crate::{
    app::display_name,
    images::Images,
    theme::*,
    widgets::{caps, font, pill},
};
use eframe::egui::{self, Align2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, vec2};
use loom_core::{
    Library,
    instagram::{CELLS, Section, TRYPOST_SLIDES},
};

impl Editor {
    pub(in crate::app::instagram) fn reel_controls(&mut self, ui: &mut Ui) {
        title(ui, "Reels");
        hint(
            ui,
            "Drop an MP4 or MOV whenever it’s ready. Drop a photo with it for a custom cover.",
        );
        #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
        if pill(ui, "Choose videos", ACCENT, ON_ACCENT, 36.).clicked() {
            self.request_video(ui.ctx());
        }
        if ui
            .checkbox(
                &mut self.plan.new_reels_only,
                "Keep new Reels off the Posts grid",
            )
            .changed()
        {
            self.update();
        }
        if self.plan.profile_at(usize::MAX).any(|p| p.video.is_some()) {
            hint(
                ui,
                "Open a Reel to play it or choose a cover. Drag a planned Reel to move it.",
            );
        }
    }

    pub(in crate::app::instagram) fn inspector(
        &mut self,
        ui: &mut Ui,
        id: u64,
        images: &mut Images,
        lib: &Library,
    ) {
        let Some((section, index)) = self.plan.locate(id) else {
            return;
        };
        let planned = section == Section::Queue;
        let post = self.plan.get(id).unwrap();
        let tile = post.tile.as_ref().map(|t| t.cell as usize);
        let is_reel = post.video.is_some();
        let has_image = !post.pictures.is_empty();
        let has_work = post.project().is_some();
        let framed = post.reel_cell.is_some();
        let can_edit_work = planned && tile.is_some();
        let file = post.project().unwrap_or(post.cover()).to_string();
        let label = if let Some(cell) = tile {
            format!(
                "Row {}   ·   {}   ·   Post {:02}",
                cell / 3 + 1,
                ["Left", "Center", "Right"][cell % 3],
                CELLS - cell
            )
        } else if let Some(clip) = &post.video {
            display_name(clip).to_string()
        } else {
            name(lib, &file).to_string()
        };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 25.), Sense::hover());
        trimmed_line(ui, r, &label, 18., TEXT);
        if planned {
            if let Some(date) = calendar::slots(&self.plan)
                .ok()
                .and_then(|slots| slots.get(index).cloned())
            {
                hint(ui, format!("Planned   ·   {}", calendar::short(&date)));
            } else {
                hint(ui, "Set a release date in Timing.");
            }
        } else {
            hint(ui, "On profile   ·   Excluded from the queue");
        }
        if tile.is_some() && has_work {
            hint(ui, format!("Whole work   ·   {}", name(lib, &file)));
        }
        if can_edit_work {
            ui.horizontal_wrapped(|ui| {
                if button(
                    ui,
                    if has_work {
                        "Change work"
                    } else {
                        "Choose work"
                    },
                ) {
                    self.view.pick(Pick::Project(id));
                }
                if has_work && button(ui, "Clear work") {
                    let previous = self.plan.clone();
                    match self.change_work(id, "") {
                        Ok(()) => self.view.undo = Some((previous, "Removed from this plan.")),
                        Err(e) => self.view.message = e,
                    }
                }
            });
        }
        if is_reel && planned {
            ui.horizontal_wrapped(|ui| {
                if button(ui, "Choose cover") {
                    self.view.pick(Pick::ReelCover(id));
                }
                if has_image
                    && button(ui, "Use video frame")
                    && let Err(e) = self.change_reel_cover(id, None)
                {
                    self.view.message = e;
                }
            });
            if !has_image {
                hint(
                    ui,
                    "The video supplies the cover. The frame shown here is a local preview.",
                );
            }
        }
        let post = self.plan.get_mut(id).unwrap();
        let mut changed = false;
        if planned && (tile.is_none() || has_work) && !post.pictures.is_empty() && !framed {
            let aspect = if is_reel { 9. / 16. } else { 3. / 4. };
            let axis = usize::from(images.aspect(&file) < aspect);
            let project_slide = post.project_index();
            let both = !is_reel && tile.is_none() && post.pictures.len() > 1;
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(60., 60. / aspect), Sense::hover());
                picture(ui, images, &file, r, post.focus, is_reel, 4);
                ui.vertical(|ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 8.).clamp(54., 260.);
                    for (i, focus) in post.focus.iter_mut().enumerate() {
                        if i == axis || both {
                            hint(
                                ui,
                                if i == 0 {
                                    "Crop   ·   Left to right"
                                } else {
                                    "Crop   ·   Top to bottom"
                                },
                            );
                            if ui
                                .add(egui::Slider::new(focus, 0..=100).show_value(false))
                                .changed()
                            {
                                changed = true;
                                if let Some(slide) = project_slide {
                                    self.view.opened = Some((id, slide));
                                }
                            }
                        }
                    }
                    if ui.small_button("Center crop").clicked() {
                        post.focus = [50; 2];
                        changed = true;
                    }
                });
            });
        }
        if is_reel && section != Section::Pins {
            let placement_changed = ui
                .checkbox(&mut post.reels_only, "Reels tab only")
                .changed();
            if placement_changed && post.reels_only {
                self.view.tab = ProfileTab::Reels;
            }
            changed |= placement_changed;
        }
        if planned {
            changed |= ui
                .checkbox(&mut post.ai_label, "Disclose AI-generated media")
                .changed();
        }
        if changed {
            self.update();
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Back to grid") {
                self.show_tab(self.view.tab);
            }
            if planned
                && button(
                    ui,
                    if tile.is_some() {
                        "Mark nine posted"
                    } else {
                        "Mark posted"
                    },
                )
            {
                self.transfer(id, Section::Current);
            }
            if !planned
                && tile.is_none()
                && button(
                    ui,
                    if section == Section::Pins {
                        "Unpin"
                    } else {
                        "Pin"
                    },
                )
            {
                self.transfer(
                    id,
                    if section == Section::Pins {
                        Section::Current
                    } else {
                        Section::Pins
                    },
                );
            }
            if button(
                ui,
                if tile.is_some() {
                    "Remove nine from plan"
                } else {
                    "Remove from plan"
                },
            ) {
                self.remove(id);
            }
        });
    }

    pub(in crate::app::instagram) fn picker(
        &mut self,
        ui: &mut Ui,
        images: &mut Images,
        lib: &Library,
        target: Pick,
    ) {
        let label = match target {
            Pick::Portfolio => "Choose your works",
            Pick::Design(None) => "Choose another design",
            Pick::Design(Some(_)) => "Replace this design",
            Pick::Project(_) => "Choose a whole work",
            Pick::ReelCover(_) => "Choose a Reel cover",
            Pick::Avatar => "Choose your avatar",
            Pick::Highlight => "Choose a Highlight cover",
        };
        title(ui, label);
        let multiple = target == Pick::Portfolio;
        if target == Pick::Design(None)
            && self
                .active_sheet()
                .is_some_and(|(_, s)| s.largest() >= TRYPOST_SLIDES)
        {
            hint(
                ui,
                "Another design takes these carousels past TryPost’s ten slides. To stay at ten, select a design and choose Replace design.",
            );
        }
        if multiple {
            hint(
                ui,
                "Select nine works from top left to bottom right, or one photograph to cut into nine tiles.",
            );
        } else {
            hint(ui, "Click a picture in Loom or drop one here.");
        }
        ui.horizontal_wrapped(|ui| {
            let count = self.view.pick.len();
            if multiple {
                let text = match count {
                    1 => "Cut into 9 tiles".into(),
                    CELLS => "Use nine works".into(),
                    n => format!("{n} of 9 selected"),
                };
                if ui
                    .add_enabled_ui(matches!(count, 1 | CELLS), |ui| {
                        pill(ui, &text, ACCENT, ON_ACCENT, 34.).clicked()
                    })
                    .inner
                {
                    let files = self.view.pick.clone();
                    if let Err(e) = self.choose_pictures(target, &files) {
                        self.view.message = e;
                    }
                }
                if count > 0 && button(ui, "Clear") {
                    self.view.pick.clear();
                }
            }
            if button(ui, "Cancel") {
                self.view.cancel_picker();
            }
        });
        if lib.image_count() == 0 {
            hint(ui, "Drop files to bring them into your library.");
            return;
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.view.search)
                .desired_width(f32::INFINITY)
                .hint_text("Search titles or files")
                .margin(vec2(9., 6.)),
        );
        let query = self.view.search.to_lowercase();
        let width = ui.available_width();
        let columns = ((width / 95.).floor() as usize).clamp(3, 5);
        let side = (width + 6.) / columns as f32;
        for (list, items) in lib.lists() {
            let choices: Vec<_> = items
                .iter()
                .filter(|item| {
                    query.is_empty()
                        || item.title.to_lowercase().contains(&query)
                        || display_name(&item.filename).to_lowercase().contains(&query)
                })
                .collect();
            if choices.is_empty() {
                continue;
            }
            ui.label(caps(&list.label().to_uppercase(), 11., TEXT_2));
            let (area, _) = ui.allocate_exact_size(
                vec2(width, choices.len().div_ceil(columns) as f32 * side),
                Sense::hover(),
            );
            for (i, choice) in choices.into_iter().enumerate() {
                let r = Rect::from_min_size(
                    area.min + vec2((i % columns) as f32, (i / columns) as f32) * side,
                    Vec2::splat(side - 6.),
                );
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let file = &choice.filename;
                let hit = ui
                    .interact(
                        r,
                        ui.scope_id().with(("instagram-picture", file)),
                        Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(name(lib, file));
                picture(ui, images, file, r, [50; 2], false, 6);
                let selected = self.view.pick.iter().position(|p| p == file);
                if hit.hovered() || selected.is_some() {
                    ui.painter()
                        .rect_stroke(r, 6, Stroke::new(2., ACCENT), StrokeKind::Inside);
                }
                if let Some(n) = selected {
                    let center = r.right_top() + vec2(-16., 16.);
                    ui.painter().circle_filled(center, 11., ACCENT);
                    ui.painter().text(
                        center,
                        Align2::CENTER_CENTER,
                        (n + 1).to_string(),
                        font(13.),
                        ON_ACCENT,
                    );
                }
                if hit.clicked() {
                    if multiple {
                        if let Some(pos) = selected {
                            self.view.pick.remove(pos);
                        } else if self.view.pick.len() < CELLS {
                            self.view.pick.push(file.clone());
                        }
                        self.view.message.clear();
                    } else if let Err(e) = self.choose_pictures(target, std::slice::from_ref(file))
                    {
                        self.view.message = e;
                    }
                    return;
                }
            }
        }
    }
}
