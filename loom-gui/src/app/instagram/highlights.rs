//! A separate row under the bio. Highlights have never been grid pins or
//! schedulable content in Loom. Cover artwork stays local.
use super::{
    Editor, Pane,
    controls::{button, hint},
    profile::picture,
};
use crate::{
    images::Images,
    theme::*,
    widgets::{caps, font},
};
use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2,
};
use loom_core::instagram::Highlight;

/// A plain set can start with 01-L.jpg. A photographic series also carries
/// a short shared edition suffix so crops never reuse the previous names.
fn cover_letter(i: usize, file: &str) -> Option<&str> {
    let name = crate::app::display_name(file)
        .strip_suffix(".jpg")?
        .strip_prefix(&format!("{:02}-", i + 1))?;
    let letter = if let Some((letter, edition)) = name.split_once('-') {
        if edition.len() != 8 || !edition.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        letter
    } else {
        name
    };
    (letter.chars().count() == 1).then_some(letter)
}

fn title_space(items: &[Highlight]) -> f32 {
    if items.iter().any(|h| !h.title.trim().is_empty()) {
        16.
    } else {
        0.
    }
}

pub(super) fn height(w: f32, items: &[Highlight]) -> f32 {
    (w * 0.22).clamp(60., 100.) - 16. + title_space(items)
}

impl Editor {
    pub(super) fn highlight_row(
        &mut self,
        ui: &mut Ui,
        images: &mut Images,
        area: Rect,
        ink: Color32,
    ) {
        if self.plan.highlights.is_empty() {
            return;
        }
        let n = self.plan.highlights.len();
        let gap = if area.width() < 240. { 3. } else { 9. };
        let width = (area.width() - 2. * gap) / 4.;
        let circle_height = area.height() - title_space(&self.plan.highlights);
        let diameter = (width * 0.71).min(circle_height - 10.).clamp(25., 74.);
        let mut clicked = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(area));
            egui::ScrollArea::horizontal()
                .auto_shrink(false)
                .id_salt("highlights-scroll")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    let (row, _) = ui.allocate_exact_size(
                        vec2(n as f32 * width + 2. * gap, area.height()),
                        Sense::hover(),
                    );
                    for (i, h) in self.plan.highlights.iter().enumerate() {
                        let r = Rect::from_min_size(
                            row.min + vec2(gap + width * i as f32, 0.),
                            vec2(width, area.height()),
                        );
                        if !ui.is_rect_visible(r) {
                            continue;
                        }
                        let hit = ui.interact(r, ui.scope_id().with(("story", i)), Sense::click());
                        let center = r.center_top() + vec2(0., circle_height * 0.5);
                        let p = ui.painter();
                        p.circle_stroke(
                            center,
                            diameter * 0.5,
                            Stroke::new(
                                1.8,
                                if hit.hovered() {
                                    ACCENT
                                } else {
                                    Color32::from_gray(61)
                                },
                            ),
                        );
                        let side = diameter - 7.;
                        let crop = Rect::from_center_size(center, Vec2::splat(side));
                        if !h.cover.is_empty() && images.has_picture(&h.cover) {
                            picture(
                                ui,
                                images,
                                &h.cover,
                                crop,
                                [50; 2],
                                false,
                                (side / 2.).ceil() as u8,
                            )
                        } else {
                            p.circle_filled(center, side * 0.5, Color32::from_rgb(38, 40, 37));
                            let lower = h.letter.chars().next().is_some_and(char::is_lowercase);
                            let size = side
                                * if h.letter.chars().count() > 1 {
                                    0.56
                                } else {
                                    0.94
                                };
                            let at = center - vec2(0., side * if lower { 0.067 } else { 0.005 });
                            p.text(
                                at,
                                Align2::CENTER_CENTER,
                                &h.letter,
                                FontId::new(size, FontFamily::Name(SERIF.into())),
                                if lower {
                                    Color32::from_rgb(240, 141, 94)
                                } else {
                                    Color32::from_rgb(240, 231, 217)
                                },
                            );
                        }
                        if !h.title.trim().is_empty() {
                            let mut job = egui::text::LayoutJob::simple_singleline(
                                h.title.clone(),
                                font((width * 0.16).clamp(9., 12.5)),
                                ink,
                            );
                            job.wrap.max_width = width - 3.;
                            job.wrap.max_rows = 1;
                            job.wrap.break_anywhere = true;
                            let text = p.layout_job(job);
                            p.galley(
                                pos2(center.x - text.size().x * 0.5, crop.bottom() + 7.),
                                text,
                                ink,
                            );
                        }
                        if hit
                            .on_hover_text("Edit this Story Highlight in Profile")
                            .clicked()
                        {
                            clicked = Some(i)
                        }
                    }
                });
        });
        if let Some(i) = clicked {
            self.view.highlight = Some(i);
            self.view.settings(Pane::Profile);
        }
    }

    pub(super) fn set_highlight_cover(&mut self, file: &str) {
        let i = self
            .view
            .highlight
            .filter(|&i| i < self.plan.highlights.len())
            .unwrap_or_else(|| {
                self.plan.highlights.push(Highlight::default());
                self.plan.highlights.len() - 1
            });
        self.plan.highlights[i].cover = file.into();
        self.view.highlight = Some(i);
        self.view.pane = Pane::Profile;
        self.update()
    }

    // Four numbered portrait covers from the local letter editor are
    // references regardless of which planning pane receives the drop.
    pub(super) fn stage_highlights(&mut self, pictures: &[String]) -> bool {
        let mut files = pictures.to_vec();
        files.sort_by_key(|n| crate::app::display_name(n).to_owned());
        let numbered = files.len() == 4
            && files
                .iter()
                .enumerate()
                .all(|(i, file)| cover_letter(i, file).is_some());
        if self.view.pane != Pane::Profile && !numbered {
            return false;
        }
        self.view.highlight_batch = if numbered { files } else { pictures.to_vec() };
        self.view.pane = Pane::Profile;
        self.view.focus_controls = true;
        true
    }

    pub(super) fn use_highlight_row(&mut self, names: &[String]) {
        for (i, file) in names.iter().enumerate() {
            if i >= self.plan.highlights.len() {
                let letter = cover_letter(i, file).unwrap_or_default().into();
                self.plan.highlights.push(Highlight {
                    letter,
                    ..Default::default()
                });
            }
            self.plan.highlights[i].cover = file.to_owned();
        }
        self.view.pane = Pane::Profile;
        self.view.highlight = Some(0);
        self.update();
    }

    pub(super) fn highlight_controls(&mut self, ui: &mut Ui) {
        ui.label(caps("STORY HIGHLIGHTS", 11., TEXT_2));
        hint(
            ui,
            "Circles above the grid. They use no pins and are never added to a release.",
        );
        if !self.view.highlight_batch.is_empty() {
            let count = self.view.highlight_batch.len();
            let label = if count == 1 {
                "Use this cover".into()
            } else {
                format!("Use {count} covers")
            };
            hint(
                ui,
                "Ready to preview. One picture replaces the selected cover. A set starts at the left.",
            );
            ui.horizontal_wrapped(|ui| {
                if button(ui, &label) {
                    let names = std::mem::take(&mut self.view.highlight_batch);
                    if names.len() == 1 {
                        self.set_highlight_cover(&names[0])
                    } else {
                        self.use_highlight_row(&names)
                    }
                }
                if button(ui, "Cancel") {
                    self.view.highlight_batch.clear()
                }
            });
        }
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            let items = &mut self.plan.highlights;
            if items.is_empty()
                && !self.plan.profile.name.trim().is_empty()
                && button(ui, "Use display name")
            {
                items.extend(
                    self.plan
                        .profile
                        .name
                        .chars()
                        .filter(|c| !c.is_whitespace())
                        .map(|c| Highlight {
                            letter: c.to_string(),
                            ..Default::default()
                        }),
                );
                self.view.highlight = Some(0);
                changed = true;
            }
            if button(ui, "Add circle") {
                self.view.highlight = Some(items.len());
                items.push(Highlight::default());
                changed = true;
            }
        });
        let count = self.plan.highlights.len();
        if count > 0 {
            let mut active = self.view.highlight.unwrap_or(0).min(count - 1);
            ui.horizontal_wrapped(|ui| {
                for (i, h) in self.plan.highlights.iter().enumerate() {
                    let label = if h.letter.is_empty() {
                        format!("{}", i + 1)
                    } else {
                        h.letter.clone()
                    };
                    if ui
                        .selectable_label(active == i, egui::RichText::new(label).size(17.))
                        .clicked()
                    {
                        active = i
                    }
                }
            });
            let h = &mut self.plan.highlights[active];
            ui.horizontal(|ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut h.letter)
                            .char_limit(2)
                            .hint_text("E")
                            .desired_width(38.)
                            .margin(vec2(8., 6.)),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut h.title)
                            .hint_text("Name (optional)")
                            .desired_width(f32::INFINITY)
                            .margin(vec2(8., 6.)),
                    )
                    .changed();
            });
            if !h.cover.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    hint(ui, crate::app::display_name(&h.cover));
                    if ui.small_button("Use letter").clicked() {
                        h.cover.clear();
                        changed = true;
                    }
                });
            }
            let rows = &mut self.plan.highlights;
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Choose photo").clicked() {
                    self.view.pick(super::Pick::Highlight);
                }
                if active > 0 && ui.small_button("Left").clicked() {
                    rows.swap(active, active - 1);
                    active -= 1;
                    changed = true
                }
                if active + 1 < count && ui.small_button("Right").clicked() {
                    rows.swap(active, active + 1);
                    active += 1;
                    changed = true
                }
                if ui.small_button("Remove").clicked() {
                    rows.remove(active);
                    active = active.saturating_sub(1);
                    changed = true
                }
            });
            self.view.highlight = (!rows.is_empty()).then_some(active);
        }
        if changed {
            self.update()
        }
        ui.separator();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_core::instagram::{Plan, Section};
    #[test]
    fn letter_only_rows_keep_the_circles_and_skip_the_caption_space() {
        let mut items: Vec<_> = "LOoM"
            .chars()
            .map(|letter| Highlight {
                letter: letter.into(),
                ..Default::default()
            })
            .collect();
        for width in [210., 310., 460.] {
            let compact = height(width, &items);
            items[1].title = "Studio".into();
            assert_eq!(height(width, &items), compact + 16.);
            items[1].title = "  ".into();
            assert_eq!(height(width, &items), compact);
        }
    }

    #[test]
    fn a_row_of_four_circles_uses_no_pins_and_survives_reopening() {
        let mut ed = Editor::default();
        let covers = ["02-O.jpg", "04-M.jpg", "01-L.jpg", "03-o.jpg"].map(str::to_string);
        let message = ed.drop_media(&covers, &[]);
        assert!(message.contains("No new posts"));
        assert!(ed.plan.queue().is_empty());
        let staged = std::mem::take(&mut ed.view.highlight_batch);
        ed.use_highlight_row(&staged);
        assert!(ed.plan.posts(Section::Pins).is_empty());
        assert!(ed.plan.profile_at(9).next().is_none());
        assert_eq!(
            ed.plan
                .highlights
                .iter()
                .map(|h| h.letter.as_str())
                .collect::<String>(),
            "LOoM"
        );
        assert_eq!(ed.plan.highlights[2].cover, "03-o.jpg");
        ed.plan.highlights[1].title = "Research | process".into();
        for n in 1..=3 {
            let id = ed
                .plan
                .add_reel("pin.jpg", &format!("pin-{n}.mp4"))
                .unwrap();
            ed.plan.transfer(id, Section::Pins).unwrap();
        }
        assert_eq!(ed.plan.posts(Section::Pins).len(), 3);
        assert!(ed.plan.queue().is_empty());
        assert_eq!(ed.visible_ids().len(), 3);
        let text = ed.plan.to_text();
        assert_eq!(Plan::parse(&text).unwrap(), ed.plan);
        let mut reopened = Editor::default();
        assert!(reopened.load(Some(&text)));
        assert!(staged.iter().all(|f| !reopened.accept_picture(f)));
        assert_eq!(reopened.plan.highlights[1].title, "Research | process");
        assert_eq!(reopened.plan.profile_at(9).count(), 3);
    }
    #[test]
    fn a_new_cover_edition_replaces_only_the_highlight_references() {
        let mut ed = Editor::default();
        let set = ["01-L.jpg", "02-O.jpg", "03-o.jpg", "04-M.jpg"].map(str::to_string);
        ed.use_highlight_row(&set);
        ed.plan.highlights[1].title = "Studio notes".into();
        ed.view.pane = Pane::Grid;
        let next = set.map(|n| n.replace(".jpg", "-81ce47d2.jpg"));
        ed.drop_media(&next, &[]);
        assert_eq!(ed.view.highlight_batch, next);
        assert_eq!(ed.plan.highlights[1].cover, "02-O.jpg");
        ed.use_highlight_row(&next);
        assert_eq!(ed.plan.highlights[1].title, "Studio notes");
        assert_eq!(ed.plan.highlights[2].cover, "03-o-81ce47d2.jpg");
        assert!(ed.plan.queue().is_empty());
    }
    #[test]
    fn four_unnamed_images_do_not_make_posts_or_replace_highlights() {
        let mut ed = Editor::default();
        ed.drop_media(
            &["0.jpg", "1.jpg", "2.jpg", "3.jpg"].map(str::to_string),
            &[],
        );
        assert!(ed.plan.queue().is_empty());
        assert!(ed.plan.highlights.is_empty());
        assert_eq!(ed.view.pick.len(), 4);
    }
}
