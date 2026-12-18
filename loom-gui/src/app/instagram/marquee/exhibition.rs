//! Cover choices and exports are bound to the same nine linked posts.
use super::super::{
    controls::{button, hint, name, title, trimmed_line},
    profile::picture,
};
use super::{Cover, Editor, Pick};
use crate::{
    images::{Images, Status},
    theme::*,
    widgets::{caps, pill},
};
use eframe::egui::{self, Rect, Sense, Stroke, StrokeKind, Ui, vec2};
use loom_core::{
    Library,
    instagram::{CELLS, Frame, Marquee, Section, TRYPOST_SLIDES},
};

impl Editor {
    fn design_strip(
        &mut self,
        ui: &mut Ui,
        images: &mut Images,
        lib: &Library,
        sheet: &Marquee,
    ) -> Option<Cover> {
        if self.view.cut.strip.len() != sheet.designs.len() {
            // In a nine-work exhibition the project order is stable even after
            // restarting with a different design on the front of the carousels.
            let mut strip: Vec<usize> = (0..sheet.designs.len()).collect();
            strip.sort_by_key(|i| {
                sheet
                    .projects
                    .iter()
                    .position(|file| file == &sheet.designs[*i].image)
                    .unwrap_or(CELLS)
            });
            self.view.cut.strip = strip;
        }
        let mut options: Vec<_> = self
            .view
            .cut
            .strip
            .iter()
            .copied()
            .map(Cover::Design)
            .collect();
        if sheet.project_count() == CELLS {
            options.insert(0, Cover::Works);
        }
        if options.len() < 2 {
            return None;
        }
        let width = ui.available_width();
        let per_row = if options.len() == 10 && width < 385. {
            5
        } else {
            (width / 38.).floor().clamp(3., 10.) as usize
        };
        let step = (width / per_row as f32).min(64.);
        let rows = options.len().div_ceil(per_row);
        let (r, _) = ui.allocate_exact_size(vec2(width, rows as f32 * step * 1.26), Sense::hover());
        let mut click = None;
        for (i, option) in options.into_iter().enumerate() {
            let rect = Rect::from_min_size(
                r.min
                    + vec2(
                        (i % per_row) as f32 * step,
                        (i / per_row) as f32 * step * 1.26,
                    ),
                vec2(step, step * 1.26),
            )
            .shrink(3.);
            let label = match option {
                Cover::Works => "Nine whole works",
                Cover::Design(j) => name(lib, &sheet.designs[j].image),
            };
            let response = ui
                .interact(rect, ui.scope_id().with(("design", i)), Sense::click())
                .on_hover_text(label);
            match option {
                Cover::Design(j) => picture(
                    ui,
                    images,
                    &sheet.designs[j].image,
                    rect,
                    sheet.designs[j].frame.focus,
                    false,
                    5,
                ),
                Cover::Works => {
                    let size = rect.size() / 3.;
                    for (cell, file) in sheet.projects.iter().enumerate() {
                        let tiny = Rect::from_min_size(
                            rect.min + size * vec2((cell % 3) as f32, (cell / 3) as f32),
                            size,
                        );
                        picture(ui, images, file, tiny.shrink(0.55), [50; 2], false, 1);
                    }
                }
            }
            if sheet.cover() == option || response.hovered() {
                let color = if sheet.cover() == option {
                    ACCENT
                } else {
                    TEXT
                };
                ui.painter().rect_stroke(
                    rect.expand(1.),
                    5,
                    Stroke::new(2., color),
                    StrokeKind::Outside,
                );
            }
            if response.clicked() {
                click = Some(option);
            }
        }
        click
    }

    pub(in crate::app::instagram) fn marquee_controls(
        &mut self,
        ui: &mut Ui,
        images: &mut Images,
        lib: &Library,
    ) {
        let Some((section, mut sheet)) = self.active_sheet() else {
            title(ui, "3 × 3 marquee");
            hint(
                ui,
                "Drop nine works in reading order. Each becomes a carousel and a design for the full grid.",
            );
            hint(ui, "For a single 3 × 3 cut, drop one photograph.");
            if pill(ui, "Choose from Loom", ACCENT, ON_ACCENT, 36.).clicked() {
                self.view.pick(Pick::Portfolio);
            }
            if self.plan.profile_at(usize::MAX).any(|p| p.in_tab(false)) {
                hint(ui, "Select a post in the grid to edit it.");
            }
            return;
        };
        let group = self.view.cut.group.unwrap();
        let planned = section == Section::Queue;
        ui.horizontal_wrapped(|ui| {
            title(ui, "3 × 3 marquee");
            ui.label(caps(
                if planned { "PLANNED" } else { "ON PROFILE" },
                11.,
                TEXT_2,
            ));
        });
        let n = sheet.designs.len();
        let projects = sheet.project_count();
        let count = sheet.largest();
        if let Some(cover) = self.design_strip(ui, images, lib, &sheet)
            && cover != sheet.cover()
        {
            if let Err(e) = self.present(cover) {
                self.view.message = e;
                return;
            }
            sheet = self.plan.marquee(group).unwrap().1;
        }
        let whole = sheet.cover() == Cover::Works;
        let design = &sheet.designs[0];
        let label = if whole {
            "Nine individual works"
        } else {
            name(lib, &design.image)
        };
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 23.), Sense::hover());
        trimmed_line(ui, line, label, 17., TEXT);
        let slides = if (1..CELLS).contains(&projects) {
            format!("{n}–{count}")
        } else {
            count.to_string()
        };
        hint(
            ui,
            format!(
                "9 posts   ·   {slides} {} each",
                if count == 1 { "slide" } else { "slides" }
            ),
        );
        if planned {
            if !whole {
                if matches!(
                    images.status(&design.image),
                    Status::Waiting | Status::Missing
                ) {
                    ui.colored_label(ACCENT, "Drop this original to reconnect it.");
                }
                self.frame_controls(ui, design.frame);
            }
            ui.horizontal_wrapped(|ui| {
                if count < TRYPOST_SLIDES && button(ui, "Choose another design") {
                    self.view.pick(Pick::Design(None));
                }
                if !whole && button(ui, "Replace design") {
                    self.view.pick(Pick::Design(Some(0)));
                }
                if !whole && n > 1 && button(ui, "Remove design") {
                    let previous = self.plan.clone();
                    if self
                        .edit_sheet(|m| {
                            m.designs.remove(0);
                        })
                        .is_ok()
                    {
                        self.view.undo = Some((previous, "Removed from this plan."));
                        self.view.cut.strip.clear();
                    }
                }
            });
            hint(
                ui,
                if whole {
                    "Choose a design above to fill the grid. Open a tile to edit its whole work."
                } else if projects == 0 {
                    "Open a tile to give it a whole work, or drop nine works in reading order."
                } else {
                    "Open a tile to view its slides or change the work behind it."
                },
            );
            if count > TRYPOST_SLIDES {
                ui.colored_label(
                    ACCENT,
                    "Over ten slides. Save the carousel ZIP for manual posting.",
                );
            }
        } else if count > 1 {
            hint(
                ui,
                "Choose a cover above to change all nine posts in Loom. On Instagram, move that slide to the front of each existing carousel.",
            );
        }
        if let Some(index) = self
            .plan
            .profile_at(usize::MAX)
            .filter(|p| p.in_tab(false))
            .position(|p| p.tile.as_ref().is_some_and(|t| t.group == group))
            && !index.is_multiple_of(3)
        {
            ui.colored_label(
                ACCENT,
                "This marquee starts partway across a row. Check posts and pins above it.",
            );
        }
        ui.checkbox(&mut self.view.cut.numbers, "Show posting order");
        ui.separator();
        if self.exporting.is_none() {
            ui.horizontal_wrapped(|ui| {
                if count > 1 && button(ui, "Save 9 carousels (.zip)") {
                    self.view.cut.albums = true;
                    self.view.message.clear();
                }
                if !whole && button(ui, "Save 9 photos (.zip)") {
                    self.view.cut.export = Some((design.image.clone(), design.frame, false));
                    self.view.message.clear();
                }
            });
        } else {
            ui.horizontal(|ui| {
                ui.spinner();
                hint(ui, "Preparing JPEGs…");
            });
        }
        if planned {
            hint(
                ui,
                "Files are numbered from bottom right to top left. Nothing is published.",
            );
            if button(ui, "Mark nine posted") {
                self.transfer(group, Section::Current);
            }
        } else if button(ui, "New exhibition") {
            self.view.pick(Pick::Portfolio);
        }
    }

    fn frame_controls(&mut self, ui: &mut Ui, frame: Frame) {
        let mut next = frame;
        ui.horizontal(|ui| {
            hint(ui, "Zoom");
            ui.spacing_mut().slider_width = (ui.available_width() - 144.).clamp(54., 260.);
            ui.add(egui::Slider::new(&mut next.zoom, 100..=300).suffix("%"));
            if ui.small_button("Reset").clicked() {
                next = Frame::default();
            }
        });
        if next != frame {
            self.set_frame(next);
        }
        hint(ui, "Drag the photograph in the grid to frame it.");
    }
}
