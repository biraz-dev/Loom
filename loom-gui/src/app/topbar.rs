//! Top bar: back + title, page, Grid / Flip, Select, and the view menu.

use super::{LoomApp, Mode, Screen, count};
use crate::icons::{self, Icon};
use crate::theme::*;
use crate::widgets::{self, font, icon_button, lighten};
use eframe::egui::{
    Align, Align2, Color32, CornerRadius, Layout, Rect, RichText, Sense, Ui, UiBuilder, Vec2, pos2,
    vec2,
};
use loom_core::ListId;

const HEIGHT: f32 = 44.0;

impl LoomApp {
    pub(crate) fn top_bar(&mut self, ui: &mut Ui) {
        match self.screen {
            Screen::Instagram => {
                self.instagram_bar(ui);
                return;
            }
            Screen::Website => {
                self.website_bar(ui);
                return;
            }
            Screen::Reels => {
                self.reels_bar(ui);
                return;
            }
            Screen::Library => {}
        }
        ui.horizontal(|ui| {
            ui.set_min_height(HEIGHT);
            ui.spacing_mut().item_spacing.x = 10.0;
            if !self.sidebar_open
                && icon_button(ui, Icon::Sidebar, HEIGHT, CARD)
                    .on_hover_text("Show the sidebar")
                    .clicked()
            {
                self.sidebar_open = true;
            }
            self.title_pill(ui);
            ui.add_space(4.0);
            self.subtitle(ui);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let more = icon_button(ui, Icon::More, HEIGHT, CARD).on_hover_text("View options");
                self.menu_button = more.rect;
                if more.clicked() {
                    self.menu_open = !self.menu_open;
                    self.grid_options_open = false;
                }
                if self.mode == Mode::Flip {
                    let current = self.view_entries().get(self.flip_at).map(|e| e.filename.clone());
                    if ui.add_enabled_ui(current.is_some(), |ui| {
                        widgets::pill(ui, "Convert", CARD, TEXT, HEIGHT)
                    }).inner.clicked() && let Some(name) = current {
                        self.open_conversion(vec![name]);
                    }
                } else {
                    let (label, fill) = if self.select_mode { ("Done", RAISED) } else { ("Select", CARD) };
                    if widgets::pill(ui, label, fill, TEXT, HEIGHT).clicked() {
                        self.select_mode = !self.select_mode;
                    }
                }
                let mut i = usize::from(self.mode == Mode::Flip);
                if widgets::segmented(ui, &["Grid", "Flip"], &mut i, HEIGHT) {
                    self.set_mode(if i == 0 { Mode::Grid } else { Mode::Flip });
                }
                #[cfg(target_arch = "wasm32")]
                if ui.available_width() >= 140.0
                    && widgets::pill(ui, "Import photos", CARD, TEXT, HEIGHT)
                        .on_hover_text("JPEG, JPEG XL, WebP, AVIF, PNG, TIFF, HEIC, OpenEXR and more. Animated images open as stills.")
                        .clicked()
                {
                    use eframe::wasm_bindgen::JsCast as _;
                    if let Some(picker) = web_sys::window()
                        .and_then(|win| win.document())
                        .and_then(|doc| doc.get_element_by_id("loom-photos"))
                        .and_then(|input| input.dyn_into::<web_sys::HtmlElement>().ok())
                    {
                        picker.click();
                    }
                }
            });
        });
    }

    /// The bar over the website settings: back to the pictures, and a title.
    fn website_bar(&mut self, ui: &mut Ui) {
        let wide = ui.available_width() >= 700.;
        let subtitle = if wide { "How your pages look" } else { "" };
        let right = self.screen_bar(ui, "Website", subtitle);
        ui.scope_builder(UiBuilder::new().max_rect(right), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.browser_preview_button(ui, HEIGHT);
                if wide {
                    let expanded = &mut self.web_preview.expanded;
                    let label = if *expanded {
                        "Show settings"
                    } else {
                        "Expand preview"
                    };
                    if widgets::pill(ui, label, CARD, TEXT, HEIGHT).clicked() {
                        *expanded = !*expanded;
                    }
                }
            });
        });
    }

    /// The bar over a reel: back to the pictures, its name and length, and
    /// making its videos.
    fn reels_bar(&mut self, ui: &mut Ui) {
        let (title, subtitle) = match &self.reel {
            Some(view) => {
                let n = view.reel.pictures.len();
                (
                    view.name.clone(),
                    format!(
                        "{n} picture{} · {}{}",
                        if n == 1 { "" } else { "s" },
                        super::reels::clock(view.reel.duration()),
                        if view.reel.looped { " · loops" } else { "" }
                    ),
                )
            }
            None => (
                "Reels".to_string(),
                match self.reel_names.len() {
                    0 => "None yet".to_string(),
                    1 => "1 reel".to_string(),
                    n => format!("{n} reels"),
                },
            ),
        };
        let right = self.screen_bar(ui, &title, &subtitle);
        ui.scope_builder(UiBuilder::new().max_rect(right), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                self.reel_actions(ui, HEIGHT);
            });
        });
    }

    /// Back to the pictures, a title and a line about it. Gives the space
    /// left on the right.
    pub(super) fn screen_bar(&mut self, ui: &mut Ui, title: &str, subtitle: &str) -> Rect {
        ui.horizontal(|ui| {
            ui.set_min_height(HEIGHT);
            ui.spacing_mut().item_spacing.x = 10.0;
            if !self.sidebar_open
                && icon_button(ui, Icon::Sidebar, HEIGHT, CARD)
                    .on_hover_text("Show the sidebar")
                    .clicked()
            {
                self.sidebar_open = true;
            }
            let title_w = ui
                .painter()
                .layout_no_wrap(title.to_string(), font(16.0), TEXT)
                .size()
                .x;
            let circle = HEIGHT - 8.0;
            let (rect, _) = ui.allocate_exact_size(
                vec2(4.0 + circle + 12.0 + title_w + 20.0, HEIGHT),
                Sense::hover(),
            );
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same((HEIGHT / 2.0) as u8), CARD);
            let back = egui_rect(rect.min + vec2(4.0, 4.0), circle);
            let resp = ui.interact(back, ui.scope_id().with("screen-back"), Sense::click());
            let fill = if resp.hovered() {
                lighten(RAISED)
            } else {
                RAISED
            };
            painter.circle_filled(back.center(), circle / 2.0, fill);
            icons::paint(
                painter,
                Icon::Back,
                egui_rect(back.center() - Vec2::splat(8.0), 16.0),
                TEXT,
            );
            painter.text(
                pos2(back.max.x + 12.0, rect.center().y),
                Align2::LEFT_CENTER,
                title,
                font(16.0),
                TEXT,
            );
            if resp.on_hover_text("Back to the pictures").clicked() {
                self.screen = Screen::Library;
            }
            ui.add_space(4.0);
            ui.label(RichText::new(subtitle).size(13.5).color(TEXT_2));
            ui.available_rect_before_wrap()
        })
        .inner
    }

    /// "‹ 2026": back to wherever you were before, and the title.
    fn title_pill(&mut self, ui: &mut Ui) {
        let title = self.view.label().to_string();
        let title_w = ui
            .painter()
            .layout_no_wrap(title.clone(), font(16.0), TEXT)
            .size()
            .x;
        let circle = HEIGHT - 8.0;
        let (rect, _) = ui.allocate_exact_size(
            vec2(4.0 + circle + 12.0 + title_w + 20.0, HEIGHT),
            Sense::hover(),
        );
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same((HEIGHT / 2.0) as u8), CARD);

        let back = egui_rect(rect.min + vec2(4.0, 4.0), circle);
        let can_go_back = !self.history.is_empty();
        let sense = if can_go_back {
            Sense::click()
        } else {
            Sense::hover()
        };
        let resp = ui.interact(back, ui.scope_id().with("back"), sense);
        let fill = if resp.hovered() && can_go_back {
            lighten(RAISED)
        } else {
            RAISED
        };
        painter.circle_filled(back.center(), circle / 2.0, fill);
        let icon_rect = egui_rect(back.center() - Vec2::splat(8.0), 16.0);
        icons::paint(
            painter,
            Icon::Back,
            icon_rect,
            if can_go_back { TEXT } else { TEXT_3 },
        );
        painter.text(
            pos2(back.max.x + 12.0, rect.center().y),
            Align2::LEFT_CENTER,
            title,
            font(16.0),
            TEXT,
        );
        if can_go_back && resp.on_hover_text("Back").clicked() {
            self.back();
        }
    }

    fn subtitle(&mut self, ui: &mut Ui) {
        let n = self.view_entries().len();
        let pages = self.pages();
        let text = match &self.view {
            ListId::Sequence(_) if pages > 1 => {
                format!("Page {} of {pages} · newest first", self.page + 1)
            }
            ListId::Sequence(_) => "Page 1 · newest first".to_string(),
            ListId::Inbox if n == 0 => "Nothing new".to_string(),
            ListId::Inbox if n == 1 => "1 new image".to_string(),
            ListId::Inbox => format!("{n} new images"),
            ListId::Unplaced if n == 0 => "Nothing set aside".to_string(),
            ListId::Unplaced => format!("{} not on a page", count(n)),
        };
        ui.label(RichText::new(text).size(13.5).color(TEXT_2));
        if self.is_sequence() && pages > 1 {
            ui.spacing_mut().item_spacing.x = 2.0;
            let page = self.page;
            ui.add_enabled_ui(page > 0, |ui| {
                if icon_button(ui, Icon::Back, 30.0, Color32::TRANSPARENT).clicked() {
                    self.set_page(page - 1);
                    self.clear_selection();
                }
            });
            ui.add_enabled_ui(page + 1 < pages, |ui| {
                if icon_button(ui, Icon::Forward, 30.0, Color32::TRANSPARENT).clicked() {
                    self.set_page(page + 1);
                    self.clear_selection();
                }
            });
        }
    }
}

fn egui_rect(min: eframe::egui::Pos2, side: f32) -> eframe::egui::Rect {
    eframe::egui::Rect::from_min_size(min, Vec2::splat(side))
}
