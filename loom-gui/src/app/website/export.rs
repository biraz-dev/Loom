//! One snapshot and the same public files for an HTML preview, a folder
//! ready for uploading, and a ZIP. Only the destination differs.
use super::{LoomApp, favicon, format_picker, note};
use crate::{web_images, widgets};
use eframe::egui::{self, Ui, vec2};
use loom_core::{
    consolidate::{WebImage, web_images as plan_images},
    photo::WebFormat,
    site::{FontFile, FontSource, GalleryPlan},
};
use std::sync::mpsc;

#[derive(Default)]
pub(in crate::app) struct WebExport {
    pending: Option<mpsc::Receiver<Update>>,
    message: String,
    progress: Option<(usize, usize)>,
    #[cfg(not(target_arch = "wasm32"))]
    previews: Vec<tempfile::TempDir>,
    #[cfg(not(target_arch = "wasm32"))]
    published: Option<std::path::PathBuf>,
    #[cfg(target_os = "linux")]
    server: super::server::Server,
}

pub(super) enum Update {
    Progress(usize, usize),
    Finished(Result<Outcome, String>),
}

#[derive(Debug)]
pub(super) enum Outcome {
    Notice(String),
    #[cfg(not(target_arch = "wasm32"))]
    Preview(tempfile::TempDir, usize),
    #[cfg(not(target_arch = "wasm32"))]
    Published(std::path::PathBuf),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Contents {
    Preview(usize),
    Folder,
    Website,
    Images,
}

pub(super) struct Pages {
    pub(super) plan: GalleryPlan,
    font: Option<(String, Vec<u8>)>,
}

type Files = Vec<(String, Vec<u8>)>;

impl Pages {
    /// Write index.html last, after every asset it points to is ready.
    pub(super) fn finish(self, sizes: &[(u32, u32)]) -> Result<Files, String> {
        let gallery = self.plan.finish(sizes);
        let mut files: Files = self.font.into_iter().collect();
        if let Some(icon) = gallery.favicon {
            files.push(("favicon.png".into(), favicon::png(&icon)?));
        }
        for (path, doc) in gallery.documents {
            files.push((path, doc.into_bytes()));
        }
        Ok(files)
    }
}

pub(super) fn picture_files(item: &WebImage, copies: web_images::WebCopies) -> Files {
    let mut files = Vec::with_capacity(4);
    if let Some((full, thumb)) = copies.fallback {
        files.push((item.full.replace(".jxl", ".webp"), full));
        files.push((item.thumb.replace(".jxl", ".webp"), thumb));
    }
    let (full, thumb) = copies.primary;
    files.push((item.full.clone(), full));
    files.push((item.thumb.clone(), thumb));
    files
}

impl LoomApp {
    pub(in crate::app) fn poll_web_export(&mut self, ctx: &egui::Context) {
        while let Some(rx) = &self.web_export.pending {
            let result = match rx.try_recv() {
                Ok(Update::Progress(i, total)) => {
                    self.web_export.progress = Some((i, total));
                    self.web_export.message = format!("Preparing {i} of {total}…");
                    continue;
                }
                Ok(Update::Finished(result)) => result,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => Err("Couldn’t finish the website.".into()),
            };
            self.web_export.pending = None;
            self.web_export.progress = None;
            let message = match result {
                Ok(Outcome::Notice(message)) => message,
                #[cfg(not(target_arch = "wasm32"))]
                Ok(Outcome::Preview(dir, page)) => {
                    let status = super::desktop::open_preview(dir.path(), page);
                    self.web_export.previews.push(dir);
                    status.unwrap_or_else(|e| e)
                }
                #[cfg(not(target_arch = "wasm32"))]
                Ok(Outcome::Published(dir)) => {
                    let message = format!("Ready to upload · {}", dir.display());
                    crate::app::reveal(&dir);
                    self.web_export.published = Some(dir);
                    message
                }
                Err(error) => {
                    self.toast(ctx, &error);
                    error
                }
            };
            self.web_export.message = message;
        }
    }

    fn start_website(&mut self, ctx: &egui::Context, contents: Contents) {
        if self.web_export.pending.is_some() || self.icon_picker.busy() || !self.flush() {
            return;
        }
        match self.start_web_export(ctx.clone(), contents) {
            Ok(rx) => {
                self.web_export.message = match contents {
                    Contents::Folder => "Choose where to create your website folder…",
                    _ => "Preparing pictures…",
                }
                .into();
                self.web_export.pending = Some(rx);
            }
            Err(error) => {
                self.toast(ctx, &error);
                self.web_export.message = error;
            }
        }
    }

    pub(in crate::app) fn browser_preview_button(&mut self, ui: &mut Ui, height: f32) {
        let empty = self.lib.sequences.iter().all(|s| s.entries.is_empty());
        let state = &self.web_export;
        let compact = ui.available_width() < 175.;
        let label = if let Some((i, total)) = state.progress {
            format!("{i} / {total}…")
        } else if state.pending.is_some() {
            "Preparing…".to_string()
        } else if compact {
            "HTML preview".into()
        } else {
            "Preview in browser".into()
        };
        let enabled = !empty && state.pending.is_none() && !self.icon_picker.busy();
        let pressed = ui
            .add_enabled_ui(enabled, |ui| {
                widgets::pill(ui, &label, crate::theme::CARD, crate::theme::TEXT, height)
                    .on_hover_text(
                        "Open the actual HTML gallery in your browser. Nothing is uploaded.",
                    )
                    .on_disabled_hover_text(if empty {
                        "Add photos to a sequence first."
                    } else {
                        "Finishing the current task."
                    })
                    .clicked()
            })
            .inner;
        if pressed {
            self.start_website(ui.ctx(), Contents::Preview(self.web_preview.page));
        }
    }

    pub(super) fn web_image_controls(&mut self, ui: &mut Ui) {
        let state = &mut self.web_export;
        let before = self.site.web_format;
        ui.add_enabled_ui(state.pending.is_none(), |ui| {
            format_picker(ui, &mut self.site.web_format);
        });
        if before != self.site.web_format {
            state.message.clear();
        }
        let empty = self.lib.sequences.iter().all(|s| s.entries.is_empty());
        if empty {
            note(
                ui,
                "Put photos in a sequence first. The Inbox stays private.",
            );
        } else {
            note(
                ui,
                &format!(
                    "Sequence names become public folders. Up to {} px per photo and {} px per thumbnail.",
                    web_images::WEB_FULL,
                    web_images::WEB_THUMB
                ),
            );
        }
        #[cfg(target_arch = "wasm32")]
        let folder = super::browser::can_save_folder();
        #[cfg(not(target_arch = "wasm32"))]
        let folder = true;
        let mut start = None;
        ui.add_enabled_ui(
            !empty && state.pending.is_none() && !self.icon_picker.busy(),
            |ui| {
                let width = ui.available_width();
                let primary = if folder {
                    "Publish to folder…"
                } else {
                    "Publish as ZIP"
                };
                if widgets::accent_button(ui, primary, vec2(width, 38.), 10).clicked() {
                    start = Some(if folder {
                        Contents::Folder
                    } else {
                        Contents::Website
                    });
                }
                ui.horizontal(|ui| {
                    let width = if folder {
                        (width - ui.spacing().item_spacing.x) / 2.
                    } else {
                        width
                    };
                    let mut button = |text| {
                        ui.add_sized([width, 32.], egui::Button::new(text).corner_radius(9.))
                            .clicked()
                    };
                    if folder && button("Website ZIP") {
                        start = Some(Contents::Website);
                    }
                    if button("Images ZIP") {
                        start = Some(Contents::Images);
                    }
                });
            },
        );
        if state.message.is_empty() {
            note(
                ui,
                if folder {
                    "Creates a new folder with index.html and the web images. Upload its contents to your web host."
                } else {
                    "This browser saves a ZIP. Unzip it and upload the contents to your web host."
                },
            );
        } else {
            note(ui, &state.message);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = &state.published
            && ui.button("Show published folder").clicked()
        {
            crate::app::reveal(dir);
        }
        if self.site.web_format == WebFormat::JpegXl {
            note(
                ui,
                "The website also includes WebP for browsers that need it.",
            );
        }
        #[cfg(target_os = "linux")]
        state.server.show(ui);
        if let Some(contents) = start {
            self.start_website(ui.ctx(), contents);
        }
    }

    /// File names for exported fonts are fixed by their format. A local
    /// path from site.loom can never become a path in the ZIP.
    fn website_files(&self) -> Result<Pages, String> {
        let mut font = None;
        let site = &self.site;
        let plan = if site.font_source == FontSource::File
            && !site.font_file.is_empty()
            && !site.font_name.trim().is_empty()
        {
            let file = site
                .font_file
                .strip_prefix("fonts/")
                .filter(|f| !f.contains(['/', '\\']) && !matches!(*f, "" | "." | ".."))
                .ok_or("Choose a font from the library’s fonts folder.")?;
            let bytes = self
                .read_font(&site.font_file)
                .map_err(|_| format!("Drop {file} again or choose a built-in font."))?;
            let kind = loom_core::font::inspect(&bytes)
                .map_err(|e| e.to_string())?
                .kind;
            if site.font_embed {
                site.gallery_plan(&self.lib, Some(FontFile::Inside(&bytes)))
            } else {
                let path = format!("fonts/site.{}", kind.extension());
                let gallery = site.gallery_plan(&self.lib, Some(FontFile::Beside(&path)));
                font = Some((path, bytes));
                gallery
            }
        } else {
            site.gallery_plan(&self.lib, None)
        };
        Ok(Pages { plan, font })
    }

    fn start_web_export(
        &self,
        ctx: egui::Context,
        contents: Contents,
    ) -> Result<mpsc::Receiver<Update>, String> {
        let format = self.site.web_format;
        let website = contents != Contents::Images;
        let pages = if website {
            self.website_files()?
        } else {
            Pages {
                plan: GalleryPlan::images_only(plan_images(&self.lib, format)),
                font: None,
            }
        };
        if pages.plan.images().is_empty() {
            return Err("Put pictures in a sequence first.".into());
        }
        let prefix = if website { "website" } else { "web" };
        let name = format!(
            "{prefix}-{}-{}.zip",
            format.extension(),
            chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
        );
        let (tx, rx) = mpsc::channel();
        let (updates, repaint) = (tx.clone(), ctx.clone());
        let progress = move |i, total| {
            updates
                .send(Update::Progress(i, total))
                .map_err(|_| "Library closed.")?;
            repaint.request_repaint();
            Ok::<(), String>(())
        };
        let finish = move |result| {
            let _ = tx.send(Update::Finished(result));
            ctx.request_repaint();
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let folder = self
                .store
                .as_ref()
                .ok_or("Choose a library folder first.")?
                .folder
                .clone();
            std::thread::spawn(move || {
                finish(super::desktop::export(
                    &folder, pages, contents, format, &name, progress,
                ));
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let files = pages
                .plan
                .images()
                .iter()
                .map(|item| {
                    self.images
                        .original(&item.image)
                        .and_then(|f| f.web_file().cloned())
                        .ok_or_else(|| {
                            format!("Drop {} again to reconnect the original.", item.image)
                        })
                })
                .collect::<Result<Vec<_>, _>>()?;
            // Reserve the tab / request a destination during the user gesture.
            let output = super::browser::Output::begin(contents, name)?;
            wasm_bindgen_futures::spawn_local(async move {
                finish(output.export(files, pages, format, progress).await);
            });
        }
        Ok(rx)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{store::Store, thumbs};
    use loom_core::{Entry, Library};
    use std::{fs, io::Read};

    fn finish(rx: mpsc::Receiver<Update>) -> Result<Outcome, String> {
        while let Ok(update) = rx.recv_timeout(std::time::Duration::from_secs(15)) {
            if let Update::Finished(result) = update {
                return result;
            }
        }
        panic!("Web export did not finish");
    }

    #[test]
    fn browser_preview_matches_the_site_archive_and_leaves_no_files_in_the_library() {
        let folder = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = LoomApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.store = Some(Store {
            folder: folder.path().to_owned(),
        });
        app.lib = Library::parse(
            "[sequence Stone]\nprivate-one.png | Sun | 2025 | Marble\n[sequence Wood]\nprivate-two.png | Moon | 2026 | Oak\n[inbox]\nnever.png | Draft | |\n"
        ).unwrap();
        for name in ["private-one.png", "private-two.png"] {
            image::RgbaImage::from_pixel(12, 8, image::Rgba([34, 56, 78, 150]))
                .save(folder.path().join(name))
                .unwrap();
        }
        app.site.favicon = loom_core::site::Favicon::from_rgba(vec![127; 64 * 64 * 4]);
        let preview = finish(
            app.start_web_export(ctx.clone(), Contents::Preview(1))
                .unwrap(),
        )
        .unwrap();
        let Outcome::Preview(temp, page) = preview else {
            panic!("wanted local HTML")
        };
        assert_eq!(page, 1);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
        let root = temp.path().to_owned();
        let html = fs::read_to_string(root.join("index.html")).unwrap();
        assert!(html.contains("#page-2") && html.contains("favicon.png"));
        assert!(!html.contains("private") && !html.contains("Draft") && !html.contains("<script"));
        assert_eq!(
            image::image_dimensions(root.join("favicon.png")).unwrap(),
            (64, 64)
        );
        finish(
            app.start_web_export(ctx.clone(), Contents::Website)
                .unwrap(),
        )
        .unwrap();
        let path = fs::read_dir(folder.path().join("web-exports"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
        assert_eq!(zip.len(), 6);
        for i in 0..zip.len() {
            let mut file = zip.by_index(i).unwrap();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            assert_eq!(data, fs::read(root.join(file.name())).unwrap());
        }
        drop(temp);
        assert!(!root.exists());
        app.lib.sequences[0].entries.push(Entry::new("missing.jpg"));
        let err = finish(app.start_web_export(ctx, Contents::Preview(0)).unwrap()).unwrap_err();
        assert!(err.contains("missing.jpg"));
        assert_eq!(
            fs::read_dir(folder.path().join("web-exports"))
                .unwrap()
                .count(),
            1
        );
    }

    #[test]
    fn website_zip_keeps_the_selected_details_font_and_matching_webp_alternatives() {
        let folder = std::env::temp_dir().join(format!("loom-gallery-zip-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let ctx = egui::Context::default();
        let mut app = LoomApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.store = Some(Store {
            folder: folder.clone(),
        });
        app.lib = Library::parse(
            "[sequence Bronze]\noriginal.png | Fold | 2025 | Bronze\n[inbox]\nprivate.png | Draft | | Clay\n"
        ).unwrap();
        image::RgbImage::from_pixel(16, 18, image::Rgb([130, 111, 87]))
            .save(folder.join("original.png"))
            .unwrap();
        app.site.web_format = WebFormat::JpegXl;
        app.site.font_source = FontSource::File;
        app.site.font_file = "fonts/Unpublished.ttf".into();
        app.site.font_name = "Liberation Serif".into();
        let font = loom_reel::fonts::SERIF_BYTES;
        app.font_in_memory = Some((app.site.font_file.clone(), font.to_vec()));
        app.site.font_embed = false;
        app.site.show_material = true;
        let job = app.start_web_export(ctx, Contents::Website).unwrap();
        app.site.show_title = false;
        app.site.font_embed = true;
        app.lib.sequences[0].entries[0].year = Some(2026);
        finish(job).unwrap();

        let path = fs::read_dir(folder.join("web-exports"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
        assert_eq!(zip.len(), 6);
        let mut page = String::new();
        zip.by_name("index.html")
            .unwrap()
            .read_to_string(&mut page)
            .unwrap();
        assert!(page.contains("<strong>Fold</strong><span>2025 · Bronze</span>"));
        assert!(page.contains(r#"width="16" height="18""#));
        assert!(page.contains("fonts/site.ttf"));
        for hidden in [
            "Draft",
            "Unpublished",
            "original.png",
            "private.png",
            "<script",
        ] {
            assert!(!page.contains(hidden));
        }
        let mut stored = Vec::new();
        zip.by_name("fonts/site.ttf")
            .unwrap()
            .read_to_end(&mut stored)
            .unwrap();
        assert_eq!(stored, font);
        for dir in ["", "thumbs/"] {
            for ext in ["jxl", "webp"] {
                let path = format!("web/bronze/{dir}001.{ext}");
                assert!(page.contains(&path));
                let mut data = Vec::new();
                zip.by_name(&path).unwrap().read_to_end(&mut data).unwrap();
                assert_eq!(thumbs::make_image(&data, 9).unwrap().size, [8, 9]);
            }
        }
        drop(zip);
        let pages = app.website_files().unwrap();
        assert!(pages.font.is_none());
        let embedded = &pages.plan.finish(&[]).documents[0].1;
        assert!(embedded.contains("data:font/ttf;base64,"));
        assert!(!embedded.contains("Fold"));
        assert!(embedded.contains("<span>2026 · Bronze</span>"));
        app.site.font_file = "fonts/../private.ttf".into();
        assert!(app.website_files().is_err());
        drop(app);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn desktop_zip_snapshots_sequences_and_never_saves_a_partial_export() {
        let folder = std::env::temp_dir().join(format!("loom-site-zip-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let ctx = egui::Context::default();
        let mut app = LoomApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.store = Some(Store {
            folder: folder.clone(),
        });
        app.lib = Library::default();
        app.lib.add_sequence("Bronze").unwrap();
        app.lib.inbox.push(Entry::new("private.jpg"));
        app.lib.unplaced.push(Entry::new("unreleased.webp"));
        for (name, format) in [
            ("original.JPEGXL", WebFormat::JpegXl),
            ("second.AVIF", WebFormat::Avif),
        ] {
            let photo = thumbs::Decoded {
                image: image::RgbImage::from_pixel(16, 18, image::Rgb([130, 111, 87])).into(),
                icc: None,
                orientation: image::metadata::Orientation::NoTransforms,
            };
            fs::write(
                folder.join(name),
                web_images::make(photo, format).unwrap().0,
            )
            .unwrap();
            app.lib.sequences[0].entries.push(Entry::new(name));
        }
        app.site.web_format = WebFormat::WebP;
        let job = app.start_web_export(ctx.clone(), Contents::Images).unwrap();
        app.site.web_format = WebFormat::Jpeg;
        app.lib.sequences[0].entries.push(Entry::new("lost.jxl"));
        finish(job).unwrap();

        let exports = folder.join("web-exports");
        let path = fs::read_dir(&exports)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let mut zip = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
        assert_eq!(zip.len(), 4);
        for i in [1, 2] {
            for dir in ["", "thumbs/"] {
                let mut data = Vec::new();
                zip.by_name(&format!("web/bronze/{dir}00{i}.webp"))
                    .unwrap()
                    .read_to_end(&mut data)
                    .unwrap();
                assert_eq!(
                    image::guess_format(&data).unwrap(),
                    image::ImageFormat::WebP
                );
                assert_eq!(thumbs::make_image(&data, 9).unwrap().size, [8, 9]);
            }
        }
        drop(zip);
        let error = finish(app.start_web_export(ctx, Contents::Images).unwrap()).unwrap_err();
        assert!(error.contains("lost.jxl"));
        assert!(path.exists());
        assert_eq!(fs::read_dir(exports).unwrap().count(), 1);
        drop(app);
        fs::remove_dir_all(folder).unwrap();
    }
}
