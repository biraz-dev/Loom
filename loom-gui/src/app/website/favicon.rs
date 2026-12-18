//! Pick a separate image without adding a logo to the picture library.
use super::{LoomApp, label, note};
use crate::{icons, theme::*, thumbs};
use eframe::egui::{self, Context, Rect, Sense, TextureHandle, Ui, vec2};
use image::{ImageEncoder, RgbaImage, imageops};
use loom_core::site::Favicon;
use std::sync::mpsc;

type Selection = Result<Option<Favicon>, String>;
const SIDE: u32 = Favicon::SIDE;

#[derive(Default)]
pub(in crate::app) struct IconPicker {
    waiting: Option<mpsc::Receiver<Selection>>,
    swatch: Option<(Favicon, TextureHandle)>,
    problem: String,
}

impl IconPicker {
    pub(super) fn busy(&self) -> bool {
        self.waiting.is_some()
    }

    fn choose(&mut self, ctx: Context) {
        let (tx, rx) = mpsc::channel();
        self.waiting = Some(rx);
        self.problem.clear();
        let finish = move |result| {
            let _ = tx.send(result);
            ctx.request_repaint();
        };
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || {
            finish(super::desktop::choose(false).and_then(|path| {
                let Some(path) = path else { return Ok(None) };
                let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                from_picture(&bytes).map(Some)
            }));
        });
        #[cfg(target_arch = "wasm32")]
        super::browser::choose_icon(finish);
    }

    fn show(&mut self, ui: &mut Ui, icon: Option<&Favicon>) -> bool {
        if self.swatch.as_ref().map(|(icon, _)| icon) != icon {
            self.swatch = icon.map(|icon| {
                let img =
                    egui::ColorImage::from_rgba_unmultiplied([SIDE as usize; 2], icon.pixels());
                (
                    icon.clone(),
                    ui.ctx()
                        .load_texture("favicon", img, egui::TextureOptions::LINEAR),
                )
            });
        }
        let (rect, click) = ui.allocate_exact_size(vec2(36., 36.), Sense::click());
        ui.painter()
            .rect_filled(rect, 8., if click.hovered() { LINE } else { BG });
        if let Some((_, tex)) = &self.swatch {
            ui.painter().image(
                tex.id(),
                rect.shrink(5.),
                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                egui::Color32::WHITE,
            );
        } else {
            icons::paint(ui.painter(), icons::Icon::Globe, rect.shrink(9.), TEXT_3);
        }
        click
            .on_hover_text("Choose the icon for the browser tab")
            .clicked()
    }
}

impl LoomApp {
    pub(in crate::app) fn poll_favicon(&mut self, ctx: &Context) {
        let Some(rx) = &self.icon_picker.waiting else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Image picker closed.".into()),
        };
        self.icon_picker.waiting = None;
        match result {
            Ok(Some(icon)) => {
                self.site.favicon = Some(icon);
                self.site_changed();
            }
            Ok(None) => (),
            Err(msg) => {
                self.icon_picker.problem = msg.clone();
                self.toast(ctx, msg);
            }
        }
    }

    pub(super) fn favicon_controls(&mut self, ui: &mut Ui) {
        label(ui, "Favicon · browser tab");
        let picker = &mut self.icon_picker;
        let busy = picker.busy();
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let has_icon = self.site.favicon.is_some();
                let clicked = picker.show(ui, self.site.favicon.as_ref());
                let text = if busy {
                    "Preparing…"
                } else if has_icon {
                    "Replace…"
                } else {
                    "Choose image…"
                };
                if ui
                    .add_sized([118., 32.], egui::Button::new(text).corner_radius(9.))
                    .clicked()
                    || clicked
                {
                    picker.choose(ui.ctx().clone());
                }
                if has_icon
                    && ui
                        .add_sized([78., 32.], egui::Button::new("Remove").corner_radius(9.))
                        .clicked()
                {
                    self.site.favicon = None;
                    picker.problem.clear();
                }
            });
        });
        if !picker.problem.is_empty() {
            note(ui, &picker.problem);
        }
    }
}

/// Fit the whole image inside a transparent square. Resize with alpha
/// premultiplied so invisible colours don't bleed into the artwork.
pub(super) fn from_picture(bytes: &[u8]) -> Result<Favicon, String> {
    let thumbs::Decoded {
        image,
        orientation,
        icc,
    } = thumbs::decode(bytes)
        .map_err(|_| "Choose a readable image such as a PNG, ICO or JPEG.".to_string())?;
    if image.width() == 0 || image.height() == 0 {
        return Err("The image has no pixels.".into());
    }
    let mut scaled = loom_reel::photo::resample(image, |img| {
        img.resize(SIDE, SIDE, imageops::FilterType::Lanczos3)
    });
    scaled.apply_orientation(orientation);
    let icon = loom_reel::photo::display_rgba(scaled, icc.as_deref());
    let mut square = RgbaImage::new(SIDE, SIDE);
    imageops::replace(
        &mut square,
        &icon,
        ((SIDE - icon.width()) / 2) as i64,
        ((SIDE - icon.height()) / 2) as i64,
    );
    Favicon::from_rgba(square.into_raw()).ok_or_else(|| "Couldn't size that icon.".into())
}

pub(super) fn png(icon: &Favicon) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(icon.pixels(), SIDE, SIDE, image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    #[test]
    fn wide_icon_is_centered_with_transparency_and_original_source_can_go_away() {
        let mut bytes = std::io::Cursor::new(Vec::new());
        let wide = RgbaImage::from_pixel(100, 50, Rgba([120, 48, 24, 128]));
        wide.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let icon = from_picture(bytes.get_ref()).unwrap();
        drop(bytes);
        let img = image::load_from_memory(&png(&icon).unwrap())
            .unwrap()
            .into_rgba8();
        assert_eq!(img.dimensions(), (64, 64));
        assert_eq!(img.get_pixel(12, 15).0[3], 0);
        assert_eq!(img.get_pixel(0, 16).0[3], 128);
        assert_eq!(img.get_pixel(63, 47).0[3], 128);
        assert_eq!(img.get_pixel(12, 48).0[3], 0);
        assert!(from_picture(b"not a picture").is_err());
    }
}
