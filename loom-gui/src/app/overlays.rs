//! Things that float above the page: the view menu, the selection bar and
//! its "Move to page" list, dialogs, short notices, and the drop overlay.

use super::{Dialog, LoomApp, Mode, SavedFile, TileShape, ZOOM_STEP, count};
use crate::icons::Icon;
use crate::theme::*;
use crate::widgets::{self, Trailing, caps, font, menu_row};
use eframe::egui::{
    self, Align, Align2, Area, Color32, Context, CornerRadius, Frame, Id, Key, Layout, Margin,
    Modal, Order, Rect, RichText, Shadow, Stroke, TextEdit, Ui, pos2, vec2,
};
use loom_core::{ListId, page_count};

pub(super) fn popup_frame() -> Frame {
    Frame::NONE
        .fill(CARD)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(8))
        .shadow(Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(120),
        })
}

fn menu_heading(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(caps(text, 10.5, TEXT_3));
    });
    ui.add_space(4.0);
}

/// True if a click landed outside both rects this frame.
fn clicked_outside(ctx: &Context, a: Rect, b: Rect) -> bool {
    ctx.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !a.contains(p) && !b.contains(p))
    })
}

enum DialogAction {
    None,
    Cancel,
    Submit,
    /// The second of two choices.
    Alternative,
}

impl LoomApp {
    pub(crate) fn overlays(&mut self, ctx: &Context) {
        self.library_menu(ctx);
        self.naming_window(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.consolidate_window(ctx);
        self.view_menu(ctx);
        self.action_bar(ctx);
        self.dialogs(ctx);
        self.toast_view(ctx);
        self.drop_overlay(ctx);
    }

    /// The menu under the library's name: Consolidate, show the folder,
    /// and where things are saved.
    fn library_menu(&mut self, ctx: &Context) {
        if !self.library_menu_open {
            return;
        }
        #[derive(PartialEq)]
        enum Choice {
            Consolidate,
            Reveal,
        }
        let mut choice = None;
        let anchor = pos2(self.library_button.min.x, self.library_button.max.y + 8.0);
        let area = Area::new(Id::unique("loom-library-menu"))
            .order(Order::Foreground)
            .pivot(Align2::LEFT_TOP)
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                popup_frame().show(ui, |ui| {
                    ui.set_width(272.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    menu_heading(ui, "Library");
                    let desktop = cfg!(not(target_arch = "wasm32"));
                    let consolidate = ui
                        .add_enabled_ui(desktop, |ui| {
                            menu_row(ui, Some(Icon::Package), "Consolidate…", Trailing::None)
                        })
                        .inner
                        .on_hover_text(
                            "Copy every image into one library folder, renamed, with web \
                             images. Your originals stay where they are.",
                        )
                        .on_disabled_hover_text("Consolidate is in the desktop app.");
                    if consolidate.clicked() {
                        choice = Some(Choice::Consolidate);
                    }
                    let reveal = ui
                        .add_enabled_ui(desktop && self.store.is_some(), |ui| {
                            menu_row(ui, Some(Icon::Folder), "Show folder", Trailing::None)
                        })
                        .inner;
                    if reveal.clicked() {
                        choice = Some(Choice::Reveal);
                    }
                    widgets::divider(ui);
                    let note = match (self.save_problems(), &self.store) {
                        (Some(p), _) => p,
                        (None, Some(s)) => s.describe(),
                        (None, None) => "Not saving yet. Add images and Loom keeps its library \
                                         in Pictures/Loom."
                            .into(),
                    };
                    Frame::NONE
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(note).size(12.0).color(TEXT_3))
                                    .wrap(),
                            );
                        });
                });
            });
        if let Some(choice) = choice {
            self.library_menu_open = false;
            #[cfg(not(target_arch = "wasm32"))]
            match choice {
                Choice::Consolidate => self.open_consolidate(),
                Choice::Reveal => {
                    if let Some(store) = &self.store {
                        super::reveal(&store.folder);
                    }
                }
            }
            #[cfg(target_arch = "wasm32")]
            let _ = choice == Choice::Reveal;
        } else if clicked_outside(ctx, area.response.rect, self.library_button) {
            self.library_menu_open = false;
        }
    }

    /// The Consolidate window: what will happen, progress, and the result.
    #[cfg(not(target_arch = "wasm32"))]
    fn consolidate_window(&mut self, ctx: &Context) {
        use super::Consolidating;
        use crate::consolidate::Stage;
        use crate::web_images::{WEB_FULL, WEB_THUMB};
        enum Act {
            None,
            Close,
            Start,
            Reveal(std::path::PathBuf),
        }
        let Some(state) = &mut self.consolidating else {
            return;
        };
        let running = matches!(state, Consolidating::Running { .. });
        let modal = Modal::new(Id::unique("loom-consolidate"))
            .frame(popup_frame().inner_margin(Margin::same(24)))
            .backdrop_color(Color32::from_black_alpha(160))
            .show(ctx, |ui| {
                ui.set_width(470.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                let mut act = Act::None;
                match state {
                    Consolidating::Setup {
                        to,
                        in_place,
                        web,
                        format,
                        error,
                        stats,
                    } => {
                        heading(ui, "Consolidate library");
                        para(
                            ui,
                            "Gathers every image into one library folder: exact copies of your \
                             originals with stable names, and numbered web images for the site. \
                             Your originals stay exactly where they are, and Loom works from the \
                             library afterwards.",
                        );
                        ui.add_space(8.0);
                        Frame::NONE
                            .fill(RAISED)
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} on pages",
                                        count(stats.images),
                                        stats.on_pages
                                    ))
                                    .size(14.0)
                                    .color(TEXT),
                                );
                                let copy = if stats.to_copy == 0 {
                                    "Everything is already in this library.".to_string()
                                } else if *in_place {
                                    format!("{} to bring in · {}", stats.to_copy, size(stats.bytes))
                                } else {
                                    format!("{} to copy · {}", stats.to_copy, size(stats.bytes))
                                };
                                ui.label(RichText::new(copy).size(13.0).color(TEXT_2));
                                if stats.missing > 0 {
                                    let place = if stats.missing == 1 {
                                        "where it is"
                                    } else {
                                        "where they are"
                                    };
                                    ui.label(
                                        RichText::new(format!(
                                            "{} can't be found right now; Loom will keep \
                                             pointing to {place}.",
                                            count(stats.missing)
                                        ))
                                        .size(13.0)
                                        .color(ACCENT),
                                    );
                                }
                            });
                        ui.add_space(10.0);
                        if *in_place {
                            ui.label(RichText::new("Into this library").size(12.0).color(TEXT_2));
                            ui.label(RichText::new(to.as_str()).size(13.0).color(TEXT));
                        } else {
                            ui.label(RichText::new("New library folder").size(12.0).color(TEXT_2));
                            ui.add(
                                TextEdit::singleline(to)
                                    .font(font(14.0))
                                    .margin(Margin::symmetric(10, 8))
                                    .desired_width(f32::INFINITY),
                            );
                        }
                        if let Some(error) = error {
                            ui.label(RichText::new(error.as_str()).size(12.5).color(ACCENT));
                        }
                        ui.add_space(6.0);
                        ui.checkbox(
                            web,
                            RichText::new(format!(
                                "Make web images ({WEB_FULL} px) and thumbnails ({WEB_THUMB} px)"
                            ))
                            .size(13.0)
                            .color(TEXT),
                        );
                        if *web {
                            super::website::format_picker(ui, format);
                        }
                        ui.add_space(14.0);
                        let can_start = stats.images > 0;
                        button_row(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let start = ui
                                .add_enabled_ui(can_start, |ui| {
                                    widgets::accent_button(ui, "Consolidate", vec2(140.0, 40.0), 12)
                                })
                                .inner;
                            if start.clicked() {
                                act = Act::Start;
                            }
                            if widgets::pill(ui, "Cancel", RAISED, TEXT, 40.0).clicked() {
                                act = Act::Close;
                            }
                        });
                    }
                    Consolidating::Running {
                        task,
                        stage,
                        done,
                        total,
                        item,
                        stopping,
                    } => {
                        heading(
                            ui,
                            if *stopping {
                                "Stopping…"
                            } else {
                                "Consolidating…"
                            },
                        );
                        ui.add_space(8.0);
                        let fraction = if *total == 0 {
                            0.0
                        } else {
                            *done as f32 / *total as f32
                        };
                        progress(ui, fraction);
                        let what = match stage {
                            Stage::Copying => "Copying",
                            Stage::Web => "Making web images",
                        };
                        let n = (*done + 1).min((*total).max(1));
                        let mut line = format!("{what} {n} of {total}");
                        if !item.is_empty() {
                            line += &format!(" · {item}");
                        }
                        ui.label(RichText::new(line).size(13.0).color(TEXT_2));
                        para(ui, "Your originals are only being read, never changed.");
                        ui.add_space(12.0);
                        button_row(ui, |ui| {
                            let stop = ui
                                .add_enabled_ui(!*stopping, |ui| {
                                    widgets::pill(ui, "Stop", RAISED, TEXT, 40.0)
                                })
                                .inner;
                            if stop.clicked() {
                                task.stop();
                                *stopping = true;
                            }
                        });
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    }
                    Consolidating::Finished {
                        title,
                        body,
                        folder,
                    } => {
                        heading(ui, title);
                        ui.add_space(4.0);
                        for line in body.lines() {
                            para(ui, line);
                        }
                        ui.add_space(14.0);
                        button_row(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if widgets::accent_button(ui, "Done", vec2(110.0, 40.0), 12).clicked() {
                                act = Act::Close;
                            }
                            if let Some(folder) = folder
                                && widgets::pill(ui, "Show folder", RAISED, TEXT, 40.0).clicked()
                            {
                                act = Act::Reveal(folder.clone());
                            }
                        });
                    }
                }
                act
            });
        let close = modal.should_close() && !running;
        match modal.inner {
            Act::Start => self.start_consolidate(ctx),
            Act::Close => self.consolidating = None,
            Act::Reveal(folder) => super::reveal(&folder),
            Act::None if close => self.consolidating = None,
            Act::None => {}
        }
    }

    /// The ··· menu: what tiles show, their shape, and zoom.
    fn view_menu(&mut self, ctx: &Context) {
        if !self.menu_open {
            return;
        }
        let anchor = pos2(self.menu_button.max.x, self.menu_button.max.y + 10.0);
        let area = Area::new(Id::unique("loom-view-menu"))
            .order(Order::Foreground)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                popup_frame().show(ui, |ui| {
                    ui.set_width(248.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    menu_heading(ui, "Show");
                    if menu_row(
                        ui,
                        Some(Icon::Hash),
                        "Sequence number",
                        Trailing::Check(self.show_numbers),
                    )
                    .clicked()
                    {
                        self.show_numbers = !self.show_numbers;
                    }
                    if menu_row(
                        ui,
                        Some(Icon::Title),
                        "Title",
                        Trailing::Check(self.show_titles),
                    )
                    .clicked()
                    {
                        self.show_titles = !self.show_titles;
                    }
                    if menu_row(
                        ui,
                        Some(Icon::Calendar),
                        "Year",
                        Trailing::Check(self.show_years),
                    )
                    .clicked()
                    {
                        self.show_years = !self.show_years;
                    }
                    widgets::divider(ui);
                    menu_heading(ui, "Grid");
                    let open = self.grid_options_open;
                    if menu_row(
                        ui,
                        Some(Icon::Grid),
                        self.shape.label(),
                        Trailing::Chevron { open },
                    )
                    .clicked()
                    {
                        self.grid_options_open = !open;
                    }
                    if open {
                        for shape in TileShape::ALL {
                            let row = menu_row(
                                ui,
                                None,
                                &format!("      {}", shape.label()),
                                Trailing::Check(self.shape == shape),
                            );
                            if row.clicked() {
                                self.shape = shape;
                            }
                        }
                    }
                    widgets::divider(ui);
                    menu_heading(ui, "View");
                    // Spelled out: the ⌘ symbol isn't in the interface font.
                    let keys = if ui.ctx().os() == egui::os::OperatingSystem::Mac {
                        ("Cmd +", "Cmd −")
                    } else {
                        ("Ctrl +", "Ctrl −")
                    };
                    let zoom_in = ui
                        .add_enabled_ui(self.can_zoom(ZOOM_STEP), |ui| {
                            menu_row(
                                ui,
                                Some(Icon::ZoomIn),
                                "Zoom in",
                                Trailing::Shortcut(keys.0),
                            )
                        })
                        .inner;
                    if zoom_in.clicked() {
                        self.zoom_by(ZOOM_STEP);
                    }
                    let zoom_out = ui
                        .add_enabled_ui(self.can_zoom(1.0 / ZOOM_STEP), |ui| {
                            menu_row(
                                ui,
                                Some(Icon::ZoomOut),
                                "Zoom out",
                                Trailing::Shortcut(keys.1),
                            )
                        })
                        .inner;
                    if zoom_out.clicked() {
                        self.zoom_by(1.0 / ZOOM_STEP);
                    }
                    let fit = ui
                        .add_enabled_ui(!self.is_default_zoom(), |ui| {
                            menu_row(ui, Some(Icon::Fit), "Default size", Trailing::Shortcut("F"))
                        })
                        .inner;
                    if fit.clicked() {
                        self.reset_zoom();
                    }
                    widgets::divider(ui);
                    menu_heading(ui, "Files");
                    let sequence = match &self.view {
                        ListId::Sequence(name) => Some(name.clone()),
                        _ => None,
                    };
                    let naming = ui
                        .add_enabled_ui(sequence.is_some(), |ui| {
                            menu_row(ui, Some(Icon::Tag), "Naming…", Trailing::None)
                        })
                        .inner
                        .on_disabled_hover_text("Open a sequence to set how its files are named.");
                    if naming.clicked()
                        && let Some(name) = sequence
                    {
                        self.open_naming(&name);
                    }
                });
            });
        if clicked_outside(ctx, area.response.rect, self.menu_button) {
            self.menu_open = false;
        }
    }

    /// The Renamer: a sequence's naming rule, with pieces to add, a live
    /// preview, and (on desktop) renaming the files already in the library.
    fn naming_window(&mut self, ctx: &Context) {
        use loom_core::consolidate::{is_master, preview, rename_plan, web_name_in};
        use loom_core::naming::{self, DEFAULT_RULE, PIECES};
        enum Act {
            None,
            Close,
            Save,
        }
        let Some(dialog) = &mut self.naming else {
            return;
        };
        let lib = &self.lib;
        let id = ListId::Sequence(dialog.sequence.clone());
        let entries = lib.list(&id).unwrap_or(&[]);
        let desktop = cfg!(not(target_arch = "wasm32")) && self.store.is_some();
        let problem = naming::check(&dialog.rule).err();
        // How many masters already in the library this rule would rename.
        let to_rename = if problem.is_none() {
            let mut trial = lib.clone();
            let _ = trial.set_naming(&dialog.sequence, Some(&dialog.rule));
            rename_plan(&trial, &dialog.sequence).len()
        } else {
            0
        };
        let outside = entries.iter().filter(|e| !is_master(&e.filename)).count();
        let modal = Modal::new(Id::unique("loom-naming"))
            .frame(popup_frame().inner_margin(Margin::same(24)))
            .backdrop_color(Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                let mut act = Act::None;
                ui.label(RichText::new(format!("Naming · {}", dialog.sequence)).size(17.0).color(TEXT));
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "How master files in this sequence are named. Masters keep their \
                             names when you reorder; web images for the site are simply \
                             numbered in order.",
                        )
                        .size(13.0)
                        .color(TEXT_2),
                    )
                    .wrap(),
                );
                ui.add_space(8.0);
                ui.add(
                    TextEdit::singleline(&mut dialog.rule)
                        .font(egui::FontId::monospace(14.0))
                        .margin(Margin::symmetric(10, 9))
                        .desired_width(f32::INFINITY),
                );
                // Pieces: click to add to the end of the rule.
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for piece in PIECES {
                        let chip = egui::Button::new(RichText::new(piece).size(12.5).color(TEXT))
                            .fill(RAISED)
                            .corner_radius(CornerRadius::same(12));
                        if ui.add(chip).clicked() {
                            let joined = dialog.rule.is_empty() || dialog.rule.ends_with(['/', '-', '_', ' ']);
                            if !joined {
                                dialog.rule.push('-');
                            }
                            dialog.rule.push_str(&format!("{{{piece}}}"));
                        }
                    }
                });
                ui.label(
                    RichText::new("Slashes make folders. Letters, numbers, - _ and . are kept; spaces become -.")
                        .size(12.0)
                        .color(TEXT_3),
                );
                ui.add_space(8.0);
                if let Some(problem) = &problem {
                    ui.label(RichText::new(problem.to_string()).size(13.0).color(ACCENT));
                } else if entries.is_empty() {
                    ui.label(RichText::new("This sequence is empty.").size(13.0).color(TEXT_2));
                } else {
                    Frame::NONE
                        .fill(RAISED)
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(caps("Master", 10.0, TEXT_3));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(caps("Web", 10.0, TEXT_3));
                                });
                            });
                            for (i, name) in preview(lib, &dialog.sequence, &dialog.rule, 6) {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{:02}", i + 1)).size(12.0).color(TEXT_3));
                                    ui.label(RichText::new(name).monospace().size(12.5).color(TEXT));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let web = web_name_in(&dialog.sequence, i + 1, entries.len(), self.site.web_format);
                                        ui.label(RichText::new(web).monospace().size(12.0).color(TEXT_2));
                                    });
                                });
                            }
                            if entries.len() > 6 {
                                ui.label(
                                    RichText::new(format!("… and {} more", entries.len() - 6))
                                        .size(12.0)
                                        .color(TEXT_3),
                                );
                            }
                        });
                    let note = if !desktop {
                        "Files are named this way when you consolidate in the desktop app.".to_string()
                    } else if to_rename > 0 {
                        format!("{} already in the library will be renamed to match.", super::files(to_rename))
                    } else if outside > 0 {
                        "Images not in the library yet will be named this way when you consolidate.".to_string()
                    } else {
                        "The files already follow this rule.".to_string()
                    };
                    ui.label(RichText::new(note).size(12.5).color(TEXT_2));
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if dialog.rule.trim() != DEFAULT_RULE
                        && ui
                            .add(egui::Button::new(RichText::new("Use the default").size(13.0).color(TEXT_2)).frame(false))
                            .clicked()
                    {
                        dialog.rule = DEFAULT_RULE.to_string();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let label = if desktop && to_rename > 0 { "Save & rename" } else { "Save" };
                        let save = ui
                            .add_enabled_ui(problem.is_none(), |ui| {
                                widgets::accent_button(ui, label, vec2(140.0, 40.0), 12)
                            })
                            .inner;
                        if save.clicked() {
                            act = Act::Save;
                        }
                        if widgets::pill(ui, "Cancel", RAISED, TEXT, 40.0).clicked() {
                            act = Act::Close;
                        }
                    });
                });
                act
            });
        let close = modal.should_close();
        match modal.inner {
            Act::Save => self.save_naming(ctx, true),
            Act::Close => self.naming = None,
            Act::None if close => self.naming = None,
            Act::None => {}
        }
    }

    /// "1 selected · Details · Move to page · Remove", floating at the bottom.
    fn action_bar(&mut self, ctx: &Context) {
        if self.screen != super::Screen::Library
            || self.selection.is_empty()
            || self.mode != Mode::Grid
            || self.drag.is_some()
        {
            self.move_menu_open = false;
            self.action_rect = Rect::NOTHING;
            return;
        }
        let n = self.selection.len();
        let center = if self.main_rect.width() < 728. {
            ctx.content_rect().center().x
        } else {
            self.main_rect.center().x
        };
        let pos = pos2(center, self.main_rect.max.y - 22.0);
        let area = Area::new(Id::unique("loom-action-bar"))
            .order(Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                popup_frame()
                    .corner_radius(CornerRadius::same(18))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        let narrow = ctx.content_rect().width() < 728.;
                        if narrow {
                            ui.set_width((ctx.content_rect().width() - 30.).max(235.));
                        }
                        ui.with_layout(
                            Layout::left_to_right(Align::Center).with_main_wrap(narrow),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new(format!("{n} selected"))
                                        .size(13.5)
                                        .color(TEXT_2),
                                );
                                ui.add_space(12.0);
                                let (fill, color) = if n == 1 {
                                    (ACCENT, ON_ACCENT)
                                } else {
                                    (RAISED, TEXT_3)
                                };
                                let details = ui
                                    .add_enabled_ui(n == 1, |ui| {
                                        widgets::pill(ui, "Details", fill, color, 38.0)
                                    })
                                    .inner;
                                if details.clicked() {
                                    self.details_open = true;
                                }
                                if widgets::pill(ui, "Convert", RAISED, TEXT, 38.0)
                                    .on_hover_text("Make other formats or sizes of these pictures")
                                    .clicked()
                                {
                                    self.open_conversion(self.selection_in_order());
                                }
                                let move_to = widgets::pill(ui, "Move to page", RAISED, TEXT, 38.0);
                                self.move_button = move_to.rect;
                                if move_to.clicked() {
                                    self.move_menu_open = !self.move_menu_open;
                                }
                                if widgets::pill(ui, "Reel", RAISED, TEXT, 38.0)
                                    .on_hover_text(
                                        "A video of these pictures, in this order: each drifts \
                                     slowly and dissolves into the next",
                                    )
                                    .clicked()
                                {
                                    self.make_reel(ctx);
                                }
                                if widgets::pill(ui, "Instagram", RAISED, TEXT, 38.0)
                                .on_hover_text(
                                    "Add to the future grid and keep the original sequence intact",
                                )
                                .clicked()
                            {
                                self.assign_instagram(ctx, &self.selection_in_order());
                            }
                                let remove = if self.view == ListId::Unplaced {
                                    "Remove from Loom"
                                } else {
                                    "Remove"
                                };
                                let tip = if self.view == ListId::Unplaced {
                                    "Loom forgets these images. The files themselves are untouched."
                                } else {
                                    "Take off this page and keep in Unplaced"
                                };
                                if widgets::pill(ui, remove, CARD, TEXT_2, 38.0)
                                    .on_hover_text(tip)
                                    .clicked()
                                {
                                    self.remove_selection(ctx);
                                }
                            },
                        );
                    });
            });
        self.action_rect = area.response.rect;
        if self.move_menu_open {
            self.move_menu(ctx);
        }
    }

    fn move_menu(&mut self, ctx: &Context) {
        let targets = self.move_targets();
        let anchor = pos2(self.move_button.center().x, self.action_rect.min.y - 10.0);
        let mut chosen = None;
        let area = Area::new(Id::unique("loom-move-menu"))
            .order(Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                popup_frame().show(ui, |ui| {
                    ui.set_width(230.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    menu_heading(ui, "Move to");
                    for (label, id, page) in targets {
                        let icon = match id {
                            ListId::Sequence(_) => Icon::Sequence,
                            ListId::Inbox => Icon::Inbox,
                            ListId::Unplaced => Icon::Unplaced,
                        };
                        if menu_row(ui, Some(icon), &label, Trailing::None).clicked() {
                            chosen = Some((id, page));
                        }
                    }
                });
            });
        if let Some((id, page)) = chosen {
            self.move_menu_open = false;
            self.move_selection(ctx, id, page);
        } else if clicked_outside(ctx, area.response.rect, self.move_button) {
            self.move_menu_open = false;
        }
    }

    /// Every page an image could move to, except the one on screen.
    fn move_targets(&self) -> Vec<(String, ListId, usize)> {
        let mut out = Vec::new();
        for (i, s) in self.lib.sequences.iter().enumerate() {
            let id = ListId::Sequence(s.name.clone());
            let pages = page_count(s.entries.len());
            for page in 0..pages {
                if id == self.view && page == self.page {
                    continue;
                }
                let mut label = s.name.clone();
                if pages > 1 {
                    label += &format!(" · page {}", page + 1);
                } else if i == 0 {
                    label += " · current";
                }
                out.push((label, id.clone(), page));
            }
        }
        for id in [ListId::Inbox, ListId::Unplaced] {
            if id != self.view {
                out.push((id.label().to_string(), id, 0));
            }
        }
        out
    }

    /// New sequence, rename, delete.
    fn dialogs(&mut self, ctx: &Context) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let lib = &self.lib;
        let modal = Modal::new(Id::unique("loom-dialog"))
            .frame(popup_frame().inner_margin(Margin::same(22)))
            .backdrop_color(Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(340.0);
                let title = match dialog {
                    Dialog::Rename { .. } => "Rename sequence",
                    _ => "New sequence",
                };
                match dialog {
                    Dialog::Changed(file) => changed_form(ui, *file),
                    Dialog::NewSequence { text, error } | Dialog::Rename { text, error, .. } => {
                        name_form(ui, title, text, error.as_deref())
                    }
                    Dialog::Delete { name } => {
                        let n = lib
                            .list(&ListId::Sequence(name.clone()))
                            .map_or(0, <[_]>::len);
                        ui.label(
                            RichText::new(format!("Delete “{name}”?"))
                                .size(17.0)
                                .color(TEXT),
                        );
                        ui.add_space(6.0);
                        let what = if n == 0 {
                            "It's empty.".to_string()
                        } else {
                            format!("Its {} will move to Unplaced.", count(n))
                        };
                        ui.label(
                            RichText::new(format!("{what} No files are deleted."))
                                .size(13.0)
                                .color(TEXT_2),
                        );
                        ui.add_space(18.0);
                        buttons(ui, "Delete")
                    }
                    Dialog::DeleteReel { name } => {
                        ui.label(
                            RichText::new(format!("Delete the reel “{name}”?"))
                                .size(17.0)
                                .color(TEXT),
                        );
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "Its settings go. The pictures and any videos made from \
                                     it are kept.",
                                )
                                .size(13.0)
                                .color(TEXT_2),
                            )
                            .wrap(),
                        );
                        ui.add_space(18.0);
                        buttons(ui, "Delete")
                    }
                }
            });
        let close = modal.should_close();
        let mut action = modal.inner;
        // A changed file needs an answer: it can't be waved away.
        let changed = match self.dialog {
            Some(Dialog::Changed(file)) => Some(file),
            _ => None,
        };
        if close && changed.is_none() {
            action = DialogAction::Cancel;
        }
        match (action, changed) {
            (DialogAction::Submit, Some(file)) => self.settle(ctx, file, false),
            (DialogAction::Alternative, Some(file)) => self.settle(ctx, file, true),
            (DialogAction::Cancel, None) => self.dialog = None,
            (DialogAction::Submit, None) => self.submit_dialog(ctx),
            _ => {}
        }
    }

    fn submit_dialog(&mut self, ctx: &Context) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        match dialog {
            Dialog::Changed(_) => {} // settled in `dialogs`
            Dialog::NewSequence { text, .. } => match self.lib.add_sequence(&text) {
                Ok(name) => {
                    self.changed();
                    self.go(ListId::Sequence(name.clone()));
                    self.toast(ctx, format!("Created {name}"));
                }
                Err(e) => {
                    self.dialog = Some(Dialog::NewSequence {
                        text,
                        error: Some(e.to_string()),
                    })
                }
            },
            Dialog::Rename { old, text, .. } => match self.lib.rename_sequence(&old, &text) {
                Ok(new) => {
                    let (old_id, new_id) = (ListId::Sequence(old), ListId::Sequence(new));
                    if self.view == old_id {
                        self.view = new_id.clone();
                    }
                    for (v, _) in &mut self.history {
                        if *v == old_id {
                            *v = new_id.clone();
                        }
                    }
                    self.changed();
                }
                Err(e) => {
                    self.dialog = Some(Dialog::Rename {
                        old,
                        text,
                        error: Some(e.to_string()),
                    })
                }
            },
            Dialog::DeleteReel { name } => self.delete_reel(ctx, &name),
            Dialog::Delete { name } => {
                let n = self
                    .lib
                    .list(&ListId::Sequence(name.clone()))
                    .map_or(0, <[_]>::len);
                if self.lib.delete_sequence(&name) {
                    self.changed();
                    let note = if n > 0 {
                        format!(" Its {} are in Unplaced.", count(n))
                    } else {
                        String::new()
                    };
                    self.toast(ctx, format!("Deleted {name}.{note}"));
                }
            }
        }
    }

    fn toast_view(&mut self, ctx: &Context) {
        let Some((message, until)) = &self.toast else {
            return;
        };
        let now = ctx.input(|i| i.time);
        if now > *until {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(until - now));
        let bottom = if self.action_rect.is_positive() {
            self.action_rect.min.y - 12.0
        } else if self.mode == Mode::Flip {
            self.main_rect.max.y - 110.0 // clear of the caption
        } else {
            self.main_rect.max.y - 24.0
        };
        Area::new(Id::unique("loom-toast"))
            .order(Order::Tooltip)
            .interactable(false)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(self.main_rect.center().x, bottom))
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(RAISED)
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(RichText::new(message.as_str()).size(13.5).color(TEXT));
                    });
            });
    }

    /// While files are dragged over the window.
    fn drop_overlay(&self, ctx: &Context) {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return;
        }
        let layer = egui::LayerId::new(Order::Foreground, Id::unique("loom-drop-overlay"));
        let painter = ctx.layer_painter(layer);
        let r = self.main_rect.shrink(14.0);
        painter.rect_filled(r, CornerRadius::same(16), Color32::from_black_alpha(225));
        widgets::dashed_rounded_rect(&painter, r, 16.0, ACCENT);
        // Fonts always go to the website, even while planning the profile.
        let font_file = ctx.input(|i| {
            i.raw.hovered_files.iter().any(|f| {
                f.mime.starts_with("font/")
                    || f.path.as_ref().is_some_and(|p| {
                        loom_core::font::FontKind::from_name(&p.to_string_lossy()).is_some()
                    })
            })
        });
        let message = if font_file {
            "Drop to use this font for the website".to_string()
        } else if self.screen == super::Screen::Instagram {
            if r.width() < 440. {
                "Drop photos or videos".to_string()
            } else {
                "Drop photos for Posts or videos for Reels".to_string()
            }
        } else {
            format!("Drop to add to {}", self.view.label())
        };
        painter.text(r.center(), Align2::CENTER_CENTER, message, font(20.0), TEXT);
    }
}

/// A row of buttons, right-aligned, one line tall.
fn button_row(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(17.0).color(TEXT));
}

#[cfg(not(target_arch = "wasm32"))]
fn para(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(13.0).color(TEXT_2)).wrap());
}

/// A thin progress bar in the accent colour.
#[cfg(not(target_arch = "wasm32"))]
fn progress(ui: &mut Ui, fraction: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), RAISED);
    let mut done = rect;
    done.set_width(rect.width() * fraction.clamp(0.0, 1.0));
    if done.width() > 0.0 {
        ui.painter()
            .rect_filled(done, CornerRadius::same(4), ACCENT);
    }
}

/// "1.2 GB", "340 MB".
#[cfg(not(target_arch = "wasm32"))]
fn size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.0} MB", b / 1e6)
    } else {
        format!("{:.0} KB", (b / 1e3).max(1.0))
    }
}

/// The name field shared by "New sequence" and "Rename".
fn name_form(ui: &mut Ui, title: &str, text: &mut String, error: Option<&str>) -> DialogAction {
    ui.label(RichText::new(title).size(17.0).color(TEXT));
    ui.add_space(4.0);
    ui.label(
        RichText::new("Usually a year, like 2026. Sequences are listed newest first.")
            .size(13.0)
            .color(TEXT_2),
    );
    ui.add_space(14.0);
    let field = ui.add(
        TextEdit::singleline(text)
            .font(font(15.0))
            .margin(Margin::symmetric(10, 8))
            .desired_width(f32::INFINITY),
    );
    if !field.has_focus() && !field.lost_focus() {
        field.request_focus();
    }
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if let Some(error) = error {
        ui.add_space(6.0);
        ui.label(RichText::new(error).size(12.5).color(ACCENT));
    }
    ui.add_space(18.0);
    match buttons(ui, "Save") {
        DialogAction::None if enter => DialogAction::Submit,
        other => other,
    }
}

/// A file changed outside Loom while Loom had unsaved changes to it.
fn changed_form(ui: &mut Ui, file: SavedFile) -> DialogAction {
    let name = file.name();
    ui.label(
        RichText::new(format!("{name} was changed outside Loom"))
            .size(17.0)
            .color(TEXT),
    );
    ui.add_space(6.0);
    ui.add(
        egui::Label::new(
            RichText::new(
                "Something else changed it (a text editor, a sync service or another Loom) \
                 while there were changes here that weren't saved yet. Which should stay? The \
                 other is kept beside it, so nothing is lost.",
            )
            .size(13.0)
            .color(TEXT_2),
        )
        .wrap(),
    );
    ui.add_space(18.0);
    let mut action = DialogAction::None;
    button_row(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if widgets::accent_button(ui, "Use the file", vec2(130.0, 40.0), 12).clicked() {
            action = DialogAction::Submit;
        }
        if widgets::pill(ui, "Keep Loom's", RAISED, TEXT, 40.0).clicked() {
            action = DialogAction::Alternative;
        }
    });
    action
}

fn buttons(ui: &mut Ui, confirm: &str) -> DialogAction {
    let mut action = DialogAction::None;
    button_row(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let size = vec2(110.0, 40.0);
        if widgets::accent_button(ui, confirm, size, 12).clicked() {
            action = DialogAction::Submit;
        }
        if widgets::pill(ui, "Cancel", RAISED, TEXT, 40.0).clicked() {
            action = DialogAction::Cancel;
        }
    });
    action
}
