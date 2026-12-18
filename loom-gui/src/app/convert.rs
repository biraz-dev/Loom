//! A conversion is a separate action on originals. The size preview uses
//! the actual output files. Saving only attaches receipts to existing entries.
use super::{LoomApp, display_name, grid, overlays::popup_frame};
use crate::{
    convert::{Input, Options, Prepared, Receipt, Task, Update},
    theme::*,
    widgets,
};
use eframe::egui::{
    self, Align, Color32, Context, Id, Layout, Margin, Modal, RichText, Sense, Stroke, Ui, vec2,
};
use loom_core::copies::{Format, PhotoCopy};
use std::sync::mpsc::TryRecvError;

pub(super) struct Dialog {
    names: Vec<String>,
    options: Options,
    edge: u32,
    task: Option<Task>,
    saving: bool,
    progress: (usize, String),
    batch: Option<Prepared>,
    error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    None,
    Cancel,
    Preview,
    Back,
    Save,
}

impl LoomApp {
    pub(super) fn open_conversion(&mut self, names: Vec<String>) {
        if names.is_empty() || self.busy() || self.dialog.is_some() {
            return;
        }
        self.move_menu_open = false;
        let mut options = Options::default();
        if names
            .iter()
            .all(|n| n.to_ascii_lowercase().ends_with(".webp"))
        {
            options.formats = vec![Format::Png];
        }
        self.converting = Some(Dialog {
            names,
            options,
            edge: 2048,
            task: None,
            saving: false,
            progress: Default::default(),
            batch: None,
            error: None,
        });
    }

    fn prepare_copies(&self, ctx: &Context, dialog: &Dialog) -> Result<Task, String> {
        let mut inputs = Vec::new();
        for name in &dialog.names {
            let source = self.images.copy_source(name).ok_or_else(|| {
                format!(
                    "Select {} again to reconnect the original.",
                    display_name(name)
                )
            })?;
            inputs.push(Input {
                name: name.clone(),
                source,
                #[cfg(not(target_arch = "wasm32"))]
                known: self
                    .lib
                    .entry(name)
                    .ok_or("The original has moved.")?
                    .copies
                    .clone(),
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let folder = self
                .store
                .as_ref()
                .ok_or("Choose a library folder first.")?
                .folder
                .clone();
            Ok(crate::convert::desktop::start(
                ctx,
                folder,
                inputs,
                dialog.options.clone(),
            ))
        }
        #[cfg(target_arch = "wasm32")]
        crate::convert::browser::start(ctx, inputs, dialog.options.clone())
    }

    fn remember_copies(&mut self, ctx: &Context, files: Vec<Receipt>) {
        let mut linked = 0;
        let total = files.len();
        for file in files {
            if let Some(entry) = self.lib.entry_mut(&file.name)
                && entry.register_copy(file.copy)
            {
                linked += 1;
            }
        }
        if linked > 0 {
            self.changed();
            if !self.flush() {
                self.toast(
                    ctx,
                    "Copies made. Check the library save warning to keep the links.",
                );
                return;
            }
        }
        let action = if cfg!(target_arch = "wasm32") {
            "Download started"
        } else {
            "Saved in conversions"
        };
        let message = if linked == 0 {
            format!("{action} · Already linked")
        } else if total == 1 {
            format!("{action} · 1 copy linked")
        } else {
            format!("{action} · {linked} new copies linked")
        };
        self.toast(ctx, message);
    }

    pub(super) fn conversion_window(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.converting.take() else {
            return;
        };
        while let Some(task) = &dialog.task {
            match task.queue.try_recv() {
                Ok(Update::Progress(done, message)) => dialog.progress = (done, message),
                Ok(Update::Prepared(Ok(batch))) => {
                    dialog.task = None;
                    dialog.batch = Some(batch);
                }
                #[cfg(not(target_arch = "wasm32"))]
                Ok(Update::Saved(result)) => match result {
                    Ok(files) => {
                        self.remember_copies(ctx, files);
                        return;
                    }
                    Err(e) => dialog.fail(e),
                },
                Ok(Update::Prepared(Err(e))) => dialog.fail(e),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    dialog.fail("Conversion stopped unexpectedly.".into())
                }
            }
        }
        let modal = Modal::new(Id::unique("loom-convert"))
            .frame(popup_frame().inner_margin(Margin::same(22)))
            .backdrop_color(Color32::from_black_alpha(158))
            .show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 68.).clamp(268., 466.));
                ui.spacing_mut().item_spacing.y = 7.;
                let name = &dialog.names[0];
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(52., 52.), Sense::hover());
                    let tex = self.images.thumb(ctx, name);
                    grid::paint_picture(
                        ui.painter(),
                        rect,
                        tex.as_ref(),
                        self.images.status(name),
                        self.images.aspect(name),
                        true,
                        1.,
                    );
                    ui.add_space(3.);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.;
                        let title = if dialog.batch.is_some() {
                            "Review copies"
                        } else {
                            "Convert"
                        };
                        ui.label(RichText::new(title).size(19.).color(TEXT));
                        let label = if dialog.names.len() == 1 {
                            display_name(name).to_string()
                        } else {
                            format!("{} original pictures", dialog.names.len())
                        };
                        ui.add(
                            egui::Label::new(RichText::new(label).size(13.).color(TEXT_2))
                                .truncate(),
                        );
                    });
                });
                ui.add_space(6.);
                let height = (ctx.content_rect().height() - 214.).clamp(100., 435.);
                egui::ScrollArea::vertical()
                    .id_salt("convert-settings")
                    .auto_shrink([false, true])
                    .max_height(height)
                    .show(ui, |ui| {
                        if dialog.task.is_some() {
                            dialog.progress(ui);
                        } else if let Some(batch) = &dialog.batch {
                            review(ui, &batch.files, dialog.options.keep_exif);
                        } else {
                            dialog.settings(ui);
                        }
                        if let Some(e) = &dialog.error {
                            ui.add(
                                egui::Label::new(RichText::new(e).size(13.).color(ACCENT)).wrap(),
                            );
                        }
                    });
                ui.add_space(6.);
                widgets::divider(ui);
                ui.add_space(4.);
                dialog.actions(ui)
            });
        if modal.should_close() && !dialog.saving {
            return;
        }
        match modal.inner {
            Action::Cancel => return,
            Action::Preview => {
                dialog.error = None;
                dialog.progress = (0, "Reading originals…".into());
                match self.prepare_copies(ctx, &dialog) {
                    Ok(task) => dialog.task = Some(task),
                    Err(e) => dialog.fail(e),
                }
            }
            Action::Back => {
                dialog.batch = None;
                dialog.error = None;
            }
            Action::Save => {
                let batch = dialog.batch.take().expect("prepared copies");
                #[cfg(target_arch = "wasm32")]
                match crate::convert::browser::download(&batch) {
                    Ok(()) => {
                        self.remember_copies(ctx, batch.files);
                        return;
                    }
                    Err(e) => {
                        dialog.batch = Some(batch);
                        dialog.fail(e);
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    dialog.saving = true;
                    dialog.task = Some(crate::convert::desktop::save(ctx, batch));
                }
            }
            Action::None => {}
        }
        self.converting = Some(dialog);
    }

    pub(super) fn copy_details(&mut self, ui: &mut Ui, name: &str) {
        let Some(entry) = self.lib.entry(name) else {
            return;
        };
        let copies = &entry.copies;
        ui.add_space(10.);
        widgets::divider(ui);
        ui.add_space(8.);
        let mut convert = false;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Copies · {}", copies.len()))
                    .size(14.)
                    .color(TEXT),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                convert = widgets::pill(ui, "Convert", RAISED, TEXT, 32.).clicked();
            });
        });
        if copies.is_empty() {
            note(ui, "Other formats and sizes will appear here.");
        } else {
            for copy in copies.iter().rev() {
                ui.add_space(5.);
                copy_row(ui, copy, false);
                ui.add(
                    egui::Label::new(RichText::new(copy.filename()).size(11.5).color(TEXT_2))
                        .truncate(),
                )
                .on_hover_text(copy.filename());
            }
            ui.add_space(8.);
            #[cfg(target_arch = "wasm32")]
            note(
                ui,
                "Files go to your downloads. Keep the original to make new copies.",
            );
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(store) = &self.store {
                let dir = store.folder.join(crate::convert::desktop::FOLDER);
                if dir.is_dir() && !dir.is_symlink() {
                    if widgets::pill(ui, "Show copies in folder", RAISED, TEXT, 34.).clicked() {
                        super::reveal(&dir);
                    }
                } else {
                    note(ui, "The copies folder is unavailable.");
                }
            }
        }
        if convert {
            self.open_conversion(vec![name.to_string()]);
        }
    }
}

impl Dialog {
    fn fail(&mut self, reason: String) {
        self.task = None;
        self.error = Some(reason);
        self.saving = false;
    }

    fn total(&self) -> usize {
        self.names.len() * self.options.formats.len()
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1., Color32::from_gray(100));
        let options = &mut self.options;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Formats").size(14.).color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let all = options.formats.len() == Format::ALL.len();
                let text = if all { "Clear" } else { "Select all" };
                if ui
                    .add(
                        egui::Button::new(RichText::new(text).size(13.).color(ACCENT)).frame(false),
                    )
                    .clicked()
                {
                    options.formats = if all {
                        Vec::new()
                    } else {
                        Format::ALL.to_vec()
                    };
                }
            });
        });
        let cols = if ui.available_width() < 326. { 2 } else { 4 };
        let width = (ui.available_width() - 7. * (cols - 1) as f32) / cols as f32;
        for row in Format::ALL.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.;
                for &f in row {
                    let selected = options.formats.contains(&f);
                    let (fill, stroke, text) = if selected {
                        (
                            Color32::from_rgb(62, 38, 27),
                            ACCENT,
                            Color32::from_rgb(255, 170, 121),
                        )
                    } else {
                        (RAISED, Color32::from_gray(55), TEXT)
                    };
                    let button = egui::Button::new(RichText::new(f.label()).size(13.5).color(text))
                        .fill(fill)
                        .stroke(Stroke::new(1., stroke))
                        .corner_radius(9.);
                    if ui
                        .add_sized(vec2(width, 35.), button)
                        .on_hover_text(format_tip(f))
                        .clicked()
                    {
                        if selected {
                            options.formats.retain(|&old| old != f);
                        } else {
                            options.formats.push(f);
                        }
                    }
                }
            });
        }
        ui.add_space(7.);
        ui.horizontal_wrapped(|ui| {
            let mut shrink = usize::from(options.max_edge.is_some());
            widgets::segmented(ui, &["Original size", "Fit within"], &mut shrink, 36.);
            if shrink == 1 {
                ui.add(
                    egui::DragValue::new(&mut self.edge)
                        .range(1..=65535)
                        .speed(5.)
                        .suffix(" px"),
                );
                options.max_edge = Some(self.edge);
            } else {
                options.max_edge = None;
            }
        });
        if options.max_edge.is_some() {
            note(
                ui,
                "Longest edge in pixels. Smaller pictures stay the same size.",
            );
        }
        let jpeg = options.formats.contains(&Format::Jpeg);
        let variable = options
            .formats
            .iter()
            .any(|f| matches!(f, Format::Heic | Format::Avif));
        if jpeg || variable {
            ui.add_space(2.);
            if variable {
                ui.checkbox(
                    &mut options.lossless,
                    "Lossless AVIF and HEIC at output bit depth",
                );
            }
            if jpeg || !options.lossless {
                ui.horizontal_wrapped(|ui| {
                    let label = if jpeg && (!variable || options.lossless) {
                        "JPEG quality"
                    } else {
                        "Quality"
                    };
                    ui.label(RichText::new(label).size(13.5));
                    ui.spacing_mut().slider_width = (ui.available_width() - 55.).clamp(86., 250.);
                    ui.visuals_mut().widgets.inactive.bg_fill = Color32::from_gray(76);
                    ui.visuals_mut().selection.bg_fill = ACCENT;
                    ui.add(egui::Slider::new(&mut options.quality, 1..=100).trailing_fill(true));
                });
            }
        }
        if jpeg {
            note(ui, "JPEG fills transparent areas with white.");
        }
        if options.formats.iter().any(|f| f.supports_exif()) {
            ui.add_space(2.);
            ui.checkbox(
                &mut options.keep_exif,
                "Include camera data (EXIF) where supported",
            )
            .on_hover_text(
                "May include a GPS location and an embedded preview. TIFF and EXR omit EXIF.",
            );
            if options.keep_exif {
                note(ui, "EXIF may include your location.");
            }
        }
        ui.add_space(3.);
        note(
            ui,
            "Originals stay untouched. Copies appear together under Details.",
        );
    }

    fn progress(&self, ui: &mut Ui) {
        let total = self.total();
        let (done, label) = &self.progress;
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(62., 62.), Sense::hover());
            let progress = if self.saving {
                1.
            } else {
                *done as f32 / total.max(1) as f32
            };
            widgets::ring(ui.painter(), rect.center(), 25., progress);
            ui.vertical(|ui| {
                if self.saving {
                    ui.label("Saving copies…");
                } else {
                    ui.label(format!("Preparing {} of {total}", done + 1));
                    ui.add(
                        egui::Label::new(RichText::new(label).size(13.).color(TEXT_2)).truncate(),
                    );
                }
            });
        });
    }

    fn actions(&self, ui: &mut Ui) -> Action {
        let mut action = Action::None;
        if self.saving {
            return action;
        }
        let ready = self.batch.is_some();
        ui.horizontal(|ui| {
            if widgets::pill(ui, "Cancel", RAISED, TEXT, 38.).clicked() {
                action = Action::Cancel;
            }
            if self.task.is_some() {
                return;
            }
            if ready && widgets::pill(ui, "Back", RAISED, TEXT, 38.).clicked() {
                action = Action::Back;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let n = self.total();
                let compact = ui.available_width() < 165.;
                let label = match (ready, cfg!(target_arch = "wasm32"), n) {
                    (false, _, _) if compact || n == 0 => "Preview sizes".into(),
                    (false, _, 1) => "Preview 1 copy".into(),
                    (false, _, _) => format!("Preview {n} copies"),
                    (true, true, _) if compact => "Download".into(),
                    (true, true, 1) => "Download image".into(),
                    (true, true, _) => "Download ZIP".into(),
                    (true, false, 1) => "Save copy".into(),
                    (true, false, _) => "Save copies".into(),
                };
                let width = ui.available_width().clamp(88., 174.);
                if ui
                    .add_enabled_ui(n > 0, |ui| {
                        widgets::accent_button(ui, &label, vec2(width, 40.), 11)
                    })
                    .inner
                    .clicked()
                {
                    action = if ready { Action::Save } else { Action::Preview };
                }
            });
        });
        action
    }
}

fn format_tip(format: Format) -> &'static str {
    match format {
        Format::Jpeg => "8-bit photograph. Adjustable quality and a white background.",
        Format::JpegXl => "Lossless sRGB with transparency. Up to 16 bits.",
        Format::WebP => "Lossless 8-bit web image with transparency.",
        Format::Avif => "AV1 image with transparency. Up to 10 bits.",
        Format::Png => "Lossless with transparency. Up to 16 bits.",
        Format::Tiff => "Uncompressed print or editing copy. Up to 16 bits.",
        Format::Heic => "HEIF image using HEVC. Up to 10 bits.",
        Format::OpenExr => "Linear RGB or RGBA for rendering. 32-bit floating point.",
    }
}

fn review(ui: &mut Ui, files: &[Receipt], show_exif: bool) {
    // Leave room for the floating scrollbar at the end of long lists.
    ui.set_width(ui.available_width() - 14.);
    let mut unique = std::collections::HashSet::new();
    let bytes: u64 = files
        .iter()
        .filter(|r| unique.insert(r.copy.filename()))
        .map(|r| r.copy.bytes)
        .sum();
    let count = unique.len();
    ui.label(
        RichText::new(format!(
            "{count} {} · {}",
            if count == 1 { "file" } else { "files" },
            size(bytes)
        ))
        .size(15.)
        .color(TEXT),
    );
    if cfg!(target_arch = "wasm32") {
        note(
            ui,
            if count == 1 && files.len() == 1 {
                "A single image in your downloads."
            } else {
                "One ZIP in your downloads. Original files stay out of the ZIP."
            },
        );
    } else {
        note(
            ui,
            "Saved in the conversions folder inside this library. Identical files are reused.",
        );
    }
    if show_exif {
        let n = files.iter().filter(|f| f.exif).count();
        note(
            ui,
            &format!("{} of {} copies include EXIF.", n, files.len()),
        );
    }
    let mut previous = if files
        .first()
        .zip(files.last())
        .is_some_and(|(first, last)| first.name == last.name)
    {
        files[0].name.as_str()
    } else {
        ""
    };
    for r in files {
        if previous != r.name {
            ui.add_space(6.);
            ui.add(
                egui::Label::new(
                    RichText::new(display_name(&r.name))
                        .size(12.5)
                        .color(TEXT_2),
                )
                .truncate(),
            );
            previous = &r.name;
        }
        copy_row(ui, &r.copy, r.exif);
    }
}

fn copy_row(ui: &mut Ui, copy: &PhotoCopy, exif: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(copy.format.label()).size(13.5).color(TEXT));
        let suffix = if exif { " · EXIF" } else { "" };
        let detail = format!(
            "{} × {} · {}-bit{suffix}",
            copy.width, copy.height, copy.depth
        );
        ui.label(RichText::new(detail).size(12.5).color(TEXT_2));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(size(copy.bytes)).size(13.0).color(TEXT))
                .on_hover_text(format!("{} bytes", copy.bytes));
        });
    })
    .response
    .on_hover_text(copy.filename());
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1000 => format!("{bytes} B"),
        1000..1_000_000 => format!("{:.1} kB", bytes as f64 / 1_000.),
        _ => format!("{:.2} MB", bytes as f64 / 1_000_000.),
    }
}

fn note(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.75).color(TEXT_2)).wrap());
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
