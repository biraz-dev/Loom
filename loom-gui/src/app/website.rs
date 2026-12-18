//! The Website screen: how the site's pages look — title, colours, type,
//! layout and lightbox — beside a live preview of a page made from the
//! pictures in a sequence. The same settings produce plain HTML and CSS.
//!
//! The type can be built in (fonts every visitor has), a font file kept with
//! the library (embedded in index.html or saved in fonts/), or a link to a
//! font on another site.

use super::LoomApp;
use crate::theme::*;
use crate::widgets::{caps, dashed_rounded_rect, font, segmented};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, pos2, vec2,
};
use loom_core::font::{FontKind, family_from_link};
use loom_core::photo::WebFormat;
use loom_core::site::{self, Color as SiteColor, Font, FontSource, Shape, Site};

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(not(target_arch = "wasm32"))]
mod desktop;
mod export;
mod favicon;
mod preview;
#[cfg(target_os = "linux")]
mod server;
pub(super) use export::WebExport;
pub(super) use favicon::IconPicker;
pub(super) use preview::Preview;

const CONTROLS_WIDTH: f32 = 360.0;

/// A ready-made colour set.
struct Palette {
    name: &'static str,
    background: [u8; 3],
    text: [u8; 3],
    accent: [u8; 3],
}

const PALETTES: [Palette; 4] = [
    Palette {
        name: "Dark",
        background: [0x12, 0x12, 0x12],
        text: [0xec, 0xec, 0xec],
        accent: [0xe2, 0x61, 0x2d],
    },
    Palette {
        name: "Light",
        background: [0xff, 0xff, 0xff],
        text: [0x1b, 0x1b, 0x1b],
        accent: [0xe2, 0x61, 0x2d],
    },
    Palette {
        name: "Paper",
        background: [0xf4, 0xf1, 0xea],
        text: [0x2b, 0x2a, 0x28],
        accent: [0xa8, 0x4b, 0x2f],
    },
    Palette {
        name: "Stone",
        background: [0x2a, 0x28, 0x26],
        text: [0xe8, 0xe4, 0xdc],
        accent: [0xd9, 0xa4, 0x41],
    },
];

fn color32(c: SiteColor) -> Color32 {
    let [r, g, b] = c.0;
    Color32::from_rgb(r, g, b)
}

fn family(font: Font) -> FontFamily {
    match font {
        Font::Sans => FontFamily::Proportional,
        Font::Serif => FontFamily::Name(SERIF.into()),
        Font::Mono => FontFamily::Monospace,
    }
}

impl LoomApp {
    pub(crate) fn website(&mut self, ui: &mut Ui) {
        let compact = ui.available_width() < 700.;
        if compact {
            self.web_preview.expanded = false;
            let mut choice = usize::from(self.web_preview.settings);
            if segmented(ui, &["Preview", "Settings"], &mut choice, 34.) {
                self.web_preview.settings = choice == 1;
            }
            ui.add_space(8.);
        }
        let full = ui.available_rect_before_wrap();
        if self.web_preview.expanded || (compact && !self.web_preview.settings) {
            self.site_preview(ui);
            return;
        }
        let controls = if compact {
            full
        } else {
            Rect::from_min_size(full.min, vec2(CONTROLS_WIDTH, full.height()))
        };
        let before = self.site.clone();
        ui.scope_builder(UiBuilder::new().max_rect(controls), |ui| {
            ScrollArea::vertical()
                .id_salt("site-settings")
                .auto_shrink(false)
                .show(ui, |ui| self.site_controls(ui));
        });
        if self.site != before {
            self.site_changed();
        }
        if !compact {
            let preview = Rect::from_min_max(pos2(controls.max.x + 24.0, full.min.y), full.max);
            ui.scope_builder(UiBuilder::new().max_rect(preview), |ui| {
                self.site_preview(ui)
            });
        }
    }

    fn site_controls(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 10.0;

        if let Some(problem) = &self.site_problem {
            // Settings that can't be read are never saved over.
            Frame::NONE
                .fill(ACCENT.gamma_multiply(0.14))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "Couldn't read the website settings ({problem}). Changes made \
                                 here won't be saved until site.loom is fixed; Loom reads it \
                                 again when you come back to it."
                            ))
                            .size(12.5)
                            .color(TEXT),
                        )
                        .wrap(),
                    );
                });
        }
        card(ui, "Site", |ui| {
            label(ui, "Title");
            ui.add(
                TextEdit::singleline(&mut self.site.title)
                    .hint_text("Visual diary")
                    .font(font(14.5))
                    .margin(Margin::symmetric(10, 8))
                    .desired_width(f32::INFINITY),
            );
            label(ui, "Tagline");
            ui.add(
                TextEdit::singleline(&mut self.site.tagline)
                    .hint_text("A line under the title")
                    .font(font(14.0))
                    .margin(Margin::symmetric(10, 8))
                    .desired_width(f32::INFINITY)
                    .char_limit(120),
            );
            self.favicon_controls(ui);
        });

        card(ui, "Publishing", |ui| {
            self.web_image_controls(ui);
        });

        card(ui, "Lightbox", |ui| {
            note(
                ui,
                "Click a picture to see it in full. Choose which details appear when it opens.",
            );
            ui.horizontal_wrapped(|ui| {
                for (value, text) in [
                    (&mut self.site.show_title, "Title"),
                    (&mut self.site.show_year, "Year"),
                    (&mut self.site.show_material, "Material"),
                    (&mut self.site.show_number, "Number"),
                ] {
                    ui.checkbox(value, RichText::new(text).size(13.5).color(TEXT));
                }
            });
        });

        card(ui, "Colours", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for palette in &PALETTES {
                    if palette_chip(ui, palette).clicked() {
                        self.site.background = SiteColor(palette.background);
                        self.site.text = SiteColor(palette.text);
                        self.site.accent = SiteColor(palette.accent);
                    }
                }
            });
            ui.add_space(2.0);
            colour_row(
                ui,
                "Background",
                &mut self.site.background,
                &mut self.site_hex[0],
            );
            colour_row(ui, "Text", &mut self.site.text, &mut self.site_hex[1]);
            colour_row(ui, "Accent", &mut self.site.accent, &mut self.site_hex[2]);
        });

        card(ui, "Type", |ui| {
            let mut i = FontSource::ALL
                .iter()
                .position(|f| *f == self.site.font_source)
                .unwrap_or(0);
            let labels: Vec<&str> = FontSource::ALL.iter().map(|f| f.label()).collect();
            if segmented(ui, &labels, &mut i, 34.0) {
                self.site.font_source = FontSource::ALL[i];
            }
            match self.site.font_source {
                FontSource::BuiltIn => {
                    built_in_choice(ui, &mut self.site.font);
                    note(
                        ui,
                        "Fonts every visitor already has, so pages have nothing to load.",
                    );
                }
                FontSource::File => self.font_file_controls(ui),
                FontSource::Link => self.font_link_controls(ui),
            }
            slider_row(
                ui,
                "Size",
                &mut self.site.font_size,
                site::FONT_SIZES,
                " px",
            );
        });

        card(ui, "Layout", |ui| {
            slider_row(
                ui,
                "Desktop columns",
                &mut self.site.columns,
                site::COLUMNS,
                "",
            );
            slider_row(
                ui,
                "Tablet columns",
                &mut self.site.tablet_columns,
                site::TABLET_COLUMNS,
                "",
            );
            label(ui, "Desktop and tablet shape");
            let mut i = Shape::ALL
                .iter()
                .position(|s| *s == self.site.shape)
                .unwrap_or(0);
            let labels: Vec<&str> = Shape::ALL.iter().map(|s| s.label()).collect();
            if segmented(ui, &labels, &mut i, 34.0) {
                self.site.shape = Shape::ALL[i];
            }
            let mut full_width = self.site.width == 0;
            if ui
                .checkbox(
                    &mut full_width,
                    RichText::new("Use the full width of the window")
                        .size(13.0)
                        .color(TEXT),
                )
                .changed()
            {
                self.site.width = if full_width { 0 } else { 1200 };
            }
            if !full_width {
                slider_row(ui, "Page width", &mut self.site.width, site::WIDTHS, " px");
            }
            label(ui, "Phone");
            let mut framing = usize::from(self.site.phone_crop);
            if segmented(ui, &["Photo feed", "Full screen"], &mut framing, 34.) {
                self.site.phone_crop = framing == 1;
            }
            note(
                ui,
                if self.site.phone_crop {
                    "Each photo crops to fill one screen. Tap for the whole photo and its details."
                } else {
                    "Full-width photos scroll edge to edge without cropping. Tap a photo for details."
                },
            );
        });

        ui.horizontal(|ui| {
            let reset = egui::Button::new(
                RichText::new("Reset to the defaults")
                    .size(13.0)
                    .color(TEXT_2),
            )
            .frame(false);
            if ui.add(reset).clicked() {
                // Keep the words, and any font brought in; reset the look.
                self.site = Site {
                    title: self.site.title.clone(),
                    tagline: self.site.tagline.clone(),
                    favicon: self.site.favicon.clone(),
                    font_file: self.site.font_file.clone(),
                    font_link: self.site.font_link.clone(),
                    font_name: self.site.font_name.clone(),
                    extra: self.site.extra.clone(),
                    ..Site::default()
                };
                self.site_hex = Default::default();
            }
        });
        let saved = if cfg!(target_arch = "wasm32") {
            "Saved in this browser."
        } else {
            "Saved with the library, in site.loom."
        };
        ui.label(
            RichText::new(format!(
                "{saved} Pages for the site will be made with these settings."
            ))
            .size(12.0)
            .color(TEXT_3),
        );
        ui.add_space(24.0);
    }

    /// A font file kept with the library: what it is, the name pages ask
    /// for, and whether it travels inside index.html.
    fn font_file_controls(&mut self, ui: &mut Ui) {
        let kind = self
            .site_font
            .as_ref()
            .and_then(|f| f.info.as_ref().ok())
            .map(|i| i.kind);
        if self.site.font_file.is_empty() {
            drop_zone(ui);
        } else {
            self.font_file_panel(ui);
        }
        if self.site.font_file.is_empty() {
            return;
        }
        label(ui, "Family name");
        ui.add(
            TextEdit::singleline(&mut self.site.font_name)
                .hint_text("The name pages use for the font")
                .font(font(14.0))
                .margin(Margin::symmetric(10, 7))
                .desired_width(f32::INFINITY),
        );
        ui.checkbox(
            &mut self.site.font_embed,
            RichText::new("Embed font in index.html")
                .size(13.0)
                .color(TEXT),
        );
        let size = self
            .site_font
            .as_ref()
            .filter(|f| f.info.is_ok())
            .map_or(0, |f| f.size);
        if self.site.font_embed {
            // Base64 makes it a third bigger.
            let kb = (size * 4 / 3).div_ceil(1000);
            if size > 0 {
                note(
                    ui,
                    &format!("Adds about {kb} KB to index.html. The font works offline."),
                );
            } else {
                note(ui, "The font travels inside index.html.");
            }
        } else {
            note(
                ui,
                "Keep the fonts folder beside index.html when you upload the site.",
            );
        }
        if size > 300_000 && kind.is_some_and(FontKind::is_plain) {
            note(
                ui,
                "A WOFF2 version of the font can reduce the download size.",
            );
        }
        label(ui, "If it can't load, use");
        built_in_choice(ui, &mut self.site.font);
        if kind.is_some_and(|k| !k.is_plain()) {
            note(
                ui,
                &format!(
                    "The design panel uses {}. Preview in browser to check your web font.",
                    self.site.font.label()
                ),
            );
        }
    }

    /// The font file: its name set in the font itself, and what it is.
    fn font_file_panel(&self, ui: &mut Ui) {
        let file = super::display_name(&self.site.font_file).to_string();
        let loaded = self.site_font.as_ref();
        let drawn = loaded.is_some_and(|f| f.drawn);
        Frame::NONE
            .fill(RAISED)
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                let name = if self.site.font_name.trim().is_empty() {
                    file.clone()
                } else {
                    self.site.font_name.clone()
                };
                let family = if drawn {
                    FontFamily::Name(SITE_FONT.into())
                } else {
                    family(self.site.font)
                };
                ui.add(
                    egui::Label::new(
                        RichText::new(name)
                            .font(FontId::new(24.0, family))
                            .color(TEXT),
                    )
                    .truncate(),
                );
                match loaded.map(|f| (&f.info, f.size)) {
                    Some((Ok(info), size)) => {
                        let kind = match info.kind {
                            FontKind::TrueType => "TrueType",
                            FontKind::OpenType => "OpenType",
                            FontKind::Woff => "WOFF",
                            FontKind::Woff2 => "WOFF2",
                        };
                        let kb = size.div_ceil(1000);
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("{file} · {kind} · {kb} KB"))
                                    .size(12.0)
                                    .color(TEXT_2),
                            )
                            .truncate(),
                        );
                    }
                    Some((Err(problem), _)) => {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("{file}: {problem}"))
                                    .size(12.0)
                                    .color(ACCENT),
                            )
                            .wrap(),
                        );
                    }
                    None => {}
                }
            });
        note(ui, "To change it, drop another font file on Loom.");
    }

    /// A font on another site: its address and the name pages ask for.
    fn font_link_controls(&mut self, ui: &mut Ui) {
        label(ui, "Address");
        let before = self.site.font_link.clone();
        ui.add(
            TextEdit::singleline(&mut self.site.font_link)
                .hint_text("https://fonts.googleapis.com/css2?family=…")
                .font(font(13.0))
                .margin(Margin::symmetric(10, 7))
                .desired_width(f32::INFINITY),
        );
        if self.site.font_link != before {
            // Fill in the name when the address gives it, unless one was
            // typed by hand.
            let guess = |link: &str| {
                family_from_link(link).or_else(|| {
                    let path = link.split(['?', '#']).next().unwrap_or(link);
                    FontKind::from_name(path)
                        .map(|_| super::name_from_file(super::display_name(path)))
                })
            };
            let typed = !self.site.font_name.is_empty()
                && guess(&before).as_deref() != Some(self.site.font_name.as_str());
            if !typed && let Some(name) = guess(&self.site.font_link) {
                self.site.font_name = name;
            }
        }
        label(ui, "Family name");
        ui.add(
            TextEdit::singleline(&mut self.site.font_name)
                .hint_text("The name pages use for the font")
                .font(font(14.0))
                .margin(Margin::symmetric(10, 7))
                .desired_width(f32::INFINITY),
        );
        label(ui, "If it can't load, use");
        built_in_choice(ui, &mut self.site.font);
        note(
            ui,
            &format!(
                "Pages fetch the font from that address each time they open, so they rely on \
                 that site. For pages that stand on their own, use a file. The preview uses {} \
                 instead.",
                self.site.font.label()
            ),
        );
    }

    /// The family the preview draws with.
    fn preview_family(&self) -> FontFamily {
        let drawn = self.site_font.as_ref().is_some_and(|f| f.drawn);
        if self.site.font_source == FontSource::File && drawn {
            FontFamily::Name(SITE_FONT.into())
        } else {
            family(self.site.font)
        }
    }
}

fn card(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(CARD)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(caps(title, 10.5, TEXT_3));
            add(ui);
        });
}

fn label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(TEXT_2));
}

/// A line or two of explanation.
fn note(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.0).color(TEXT_2)).wrap());
}

pub(super) fn format_picker(ui: &mut Ui, format: &mut WebFormat) {
    let mut selected = WebFormat::ALL
        .iter()
        .position(|f| f == format)
        .unwrap_or_default();
    if segmented(
        ui,
        &WebFormat::ALL.map(WebFormat::label),
        &mut selected,
        34.0,
    ) {
        *format = WebFormat::ALL[selected];
    }
    note(
        ui,
        match format {
            WebFormat::Jpeg => "JPEG · Transparent areas become white.",
            WebFormat::JpegXl => {
                "JPEG XL · Lossless with transparency. Check your visitors’ browser support."
            }
            WebFormat::WebP => "WebP · Lossless with transparency.",
            WebFormat::Avif => "AVIF · Compact photos with transparency. Takes longer to prepare.",
        },
    );
}

/// Sans, Serif or Mono.
fn built_in_choice(ui: &mut Ui, font: &mut Font) {
    let mut i = Font::ALL.iter().position(|f| f == font).unwrap_or(0);
    let labels: Vec<&str> = Font::ALL.iter().map(|f| f.label()).collect();
    if segmented(ui, &labels, &mut i, 34.0) {
        *font = Font::ALL[i];
    }
}

/// Where a font file goes: anywhere on Loom, really.
fn drop_zone(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 92.0), Sense::hover());
    let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());
    let painter = ui.painter();
    if hovering {
        painter.rect_filled(rect, CornerRadius::same(10), ACCENT.gamma_multiply(0.08));
    }
    dashed_rounded_rect(
        painter,
        rect.shrink(1.0),
        10.0,
        if hovering { ACCENT } else { TEXT_3 },
    );
    painter.text(
        rect.center() - vec2(0.0, 10.0),
        Align2::CENTER_CENTER,
        "Drop a font file on Loom",
        font(14.0),
        TEXT,
    );
    painter.text(
        rect.center() + vec2(0.0, 12.0),
        Align2::CENTER_CENTER,
        ".ttf, .otf, .woff or .woff2",
        font(12.0),
        TEXT_2,
    );
}

fn slider_row(ui: &mut Ui, text: &str, value: &mut u32, (low, high): (u32, u32), unit: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).size(13.0).color(TEXT_2));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // A fixed column for the value, so the sliders line up.
            let column = vec2(54.0, 18.0);
            ui.allocate_ui_with_layout(column, Layout::right_to_left(Align::Center), |ui| {
                ui.set_min_size(column);
                ui.label(
                    RichText::new(format!("{value}{unit}"))
                        .size(13.0)
                        .color(TEXT),
                );
            });
            // A visible track on the card, filled in the accent up to the knob.
            ui.visuals_mut().widgets.inactive.bg_fill = LINE;
            ui.add(
                egui::Slider::new(value, low..=high)
                    .show_value(false)
                    .trailing_fill(true),
            );
        });
    });
}

/// A colour: a swatch that opens a picker, and its hex code to type into.
fn colour_row(ui: &mut Ui, text: &str, colour: &mut SiteColor, hex: &mut String) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).size(13.0).color(TEXT_2));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut rgb = colour.0;
            if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
                colour.0 = rgb;
                *hex = colour.hex();
            }
            let field = ui.add(
                TextEdit::singleline(hex)
                    .font(FontId::monospace(13.0))
                    .margin(Margin::symmetric(8, 5))
                    .desired_width(78.0),
            );
            if field.changed()
                && let Some(c) = SiteColor::parse(hex)
            {
                *colour = c;
            }
            if !field.has_focus() && SiteColor::parse(hex) != Some(*colour) {
                *hex = colour.hex();
            }
        });
    });
}

/// A ready-made colour set, shown in its own colours.
fn palette_chip(ui: &mut Ui, palette: &Palette) -> egui::Response {
    let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
    let (rect, resp) = ui.allocate_exact_size(vec2(70.0, 34.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), rgb(palette.background));
    let edge = if resp.hovered() { TEXT_2 } else { LINE };
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    painter.text(
        pos2(rect.min.x + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        palette.name,
        font(12.5),
        rgb(palette.text),
    );
    painter.circle_filled(
        pos2(rect.max.x - 11.0, rect.center().y),
        4.0,
        rgb(palette.accent),
    );
    resp
}
