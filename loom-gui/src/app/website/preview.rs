//! A local rendering of the public pages. Keep the selection out of the
//! library and site.loom. Changing a detail updates the open picture in place.
use super::{LoomApp, color32};
use crate::{
    app::grid::{cover_uv, fit, full_uv},
    icons::{self, Icon},
    images::{Images, Status},
    theme::{LINE, TEXT_2},
    widgets::{font, segmented},
};
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontFamily, FontId, Rect, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, emath::GuiRounding, pos2,
    scroll_area::ScrollSource, text::LayoutJob, vec2,
};
use loom_core::{
    Library, ListId, PAGE_SIZE,
    layout::{Placed, flow, grid},
    site::{self, Caption, Page, Site},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Device {
    Desktop,
    Tablet,
    Phone,
}

impl Device {
    const ALL: [Self; 3] = [Self::Desktop, Self::Tablet, Self::Phone];

    fn size(self, tablet_landscape: bool) -> Vec2 {
        match self {
            Self::Desktop => vec2(1440., 900.),
            Self::Tablet if tablet_landscape => vec2(1180., 820.),
            Self::Tablet => vec2(820., 1180.),
            Self::Phone => vec2(390., 844.),
        }
    }

    fn padding(self) -> f32 {
        match self {
            Self::Desktop => 40.,
            Self::Tablet => 24.,
            Self::Phone => 16.,
        }
    }

    fn columns(self, site: &Site) -> usize {
        match self {
            Self::Desktop => site.columns as usize,
            Self::Tablet => site.tablet_columns as usize,
            Self::Phone => 1,
        }
    }
}

#[derive(Default)]
pub(in crate::app) struct Preview {
    pub(super) settings: bool,
    pub(in crate::app) expanded: bool,
    device: Option<Device>,
    tablet_landscape: bool,
    pub(super) page: usize,
    open: Option<String>,
    snap: Snap,
}

impl Preview {
    pub(in crate::app) fn enter(&mut self, lib: &Library, view: &ListId, page: usize) {
        self.settings = false;
        self.expanded = false;
        self.open = None;
        self.snap = Snap::default();
        self.page = site::pages(lib)
            .iter()
            .position(|p| {
                matches!(view, ListId::Sequence(s) if s == p.sequence)
                    && page == p.start / PAGE_SIZE
            })
            .unwrap_or(0);
    }

    pub(in crate::app) fn escape(&mut self) -> bool {
        self.open.take().is_some() || std::mem::take(&mut self.expanded)
    }
}

impl LoomApp {
    pub(super) fn site_preview(&mut self, ui: &mut Ui) {
        let family = self.preview_family();
        let preview = &mut self.web_preview;
        let pages = site::pages(&self.lib);
        preview.page = preview.page.min(pages.len().saturating_sub(1));
        let empty = Page {
            entries: &[],
            sequence: "No pictures yet",
            start: 0,
            total: 0,
        };
        let page = pages.get(preview.page).unwrap_or(&empty);
        let mut device = preview
            .device
            .unwrap_or_else(|| match ui.ctx().content_rect().width() {
                w if w <= 700. => Device::Phone,
                w if w <= 1200. => Device::Tablet,
                _ => Device::Desktop,
            });
        let viewport = ui
            .horizontal_wrapped(|ui| {
                let mut choice = device as usize;
                if segmented(ui, &["Desktop", "Tablet", "Phone"], &mut choice, 34.) {
                    device = Device::ALL[choice];
                    preview.device = Some(device);
                    preview.snap = Snap::default();
                }
                if device == Device::Tablet {
                    let mut orientation = usize::from(preview.tablet_landscape);
                    if segmented(ui, &["Portrait", "Landscape"], &mut orientation, 34.) {
                        preview.tablet_landscape = orientation == 1;
                        preview.device = Some(device);
                    }
                }
                let size = device.size(preview.tablet_landscape);
                if ui.available_rect_before_wrap().width() > 90. {
                    ui.add_space(5.);
                    ui.label(
                        RichText::new(format!("{} × {}", size.x, size.y))
                            .size(12.)
                            .color(TEXT_2),
                    );
                }
                if ui.available_rect_before_wrap().width() > 100. {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("·  {}", page.sequence))
                                .size(12.)
                                .color(TEXT_2),
                        )
                        .truncate(),
                    );
                }
                size
            })
            .inner;
        ui.add_space(16.);
        let area = ui.available_rect_before_wrap();
        if area.width() < 60. || area.height() < 60. {
            return;
        }
        let room = area.size() - Vec2::splat(16.);
        let scale = (room.x / viewport.x).min(room.y / viewport.y).min(1.);
        let size = viewport * scale;
        let frame = Rect::from_min_size(pos2(area.center().x - size.x / 2., area.min.y + 2.), size)
            .round_to_pixels(ui.painter().pixels_per_point());
        let outer = frame.expand(7.);
        ui.painter().rect_filled(outer, 10., Color32::from_gray(8));
        ui.painter()
            .rect_filled(frame, 0., color32(self.site.background));
        ui.painter()
            .rect_stroke(outer, 10., Stroke::new(1., LINE), StrokeKind::Outside);
        let paper = Paper {
            site: &self.site,
            family,
            device,
            scale,
            frame,
        };
        let active = preview
            .open
            .as_deref()
            .and_then(|file| page.entries.iter().position(|entry| entry.filename == file));
        if active.is_none() {
            preview.open = None;
        }
        let bar = frame.shrink(3.);
        ui.scope_builder(UiBuilder::new().max_rect(frame), |ui| {
            ui.shrink_clip_rect(frame);
            // No editor gradient over the first or last row of artwork.
            ui.spacing_mut().scroll.fade.strength = 0.;
            let mut scroll = ScrollArea::vertical()
                .id_salt((
                    "site-preview",
                    device,
                    preview.page,
                    device == Device::Phone && self.site.phone_crop,
                    device == Device::Tablet && preview.tablet_landscape,
                ))
                .content_margin(0)
                .auto_shrink(false)
                .scroll_bar_rect(bar);
            if device == Device::Phone {
                scroll = scroll
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            }
            if active.is_some() {
                scroll = scroll.scroll_source(ScrollSource::NONE);
            }
            scroll.show_viewport(ui, |ui, visible| {
                paper.grid(ui, &mut self.images, preview, page, pages.len(), visible)
            });
        });
        if let Some(i) = active {
            let entry = &page.entries[i];
            let caption = self.site.caption(entry, page.start + i + 1, page.total);
            if paper.lightbox(ui, &mut self.images, &entry.filename, caption) {
                preview.open = None;
            }
        }
    }
}

struct Paper<'a> {
    site: &'a Site,
    family: FontFamily,
    device: Device,
    scale: f32,
    frame: Rect,
}

impl Paper<'_> {
    /// The painted image and its tap target always share the same edges.
    fn photo_uv(&self, tile: Rect, aspect: f32) -> Rect {
        let crop = if self.device == Device::Phone {
            self.site.phone_crop
        } else {
            self.site.shape.aspect().is_some()
        };
        if crop {
            cover_uv(aspect, tile.width() / tile.height())
        } else {
            full_uv()
        }
    }

    fn tiles(
        &self,
        count: usize,
        width: f32,
        header: f32,
        aspect: impl Fn(usize) -> f32,
    ) -> Vec<Placed> {
        if self.device == Device::Phone {
            let screen = self.frame.height() / self.scale;
            let mut y = 0.;
            return (0..count)
                .map(|i| {
                    let h = if !self.site.phone_crop {
                        width / aspect(i)
                    } else if i == 0 {
                        (screen - header).max(screen / 2.)
                    } else {
                        screen
                    };
                    let tile = Placed {
                        x: 0.,
                        y,
                        w: width,
                        h,
                    };
                    y += h;
                    tile
                })
                .collect();
        }
        let cols = self.device.columns(self.site);
        match self.site.shape.aspect() {
            Some(a) => grid(count, width, cols, a, 0., 0.).items,
            None => {
                let aspects: Vec<_> = (0..count).map(aspect).collect();
                flow(&aspects, width, width / cols as f32 * 1.25, 0., 0.).items
            }
        }
    }

    fn font(&self, em: f32) -> FontId {
        FontId::new(
            self.site.font_size as f32 * em * self.scale,
            self.family.clone(),
        )
    }

    fn grid(
        &self,
        ui: &mut Ui,
        images: &mut Images,
        preview: &mut Preview,
        page: &Page<'_>,
        pages: usize,
        visible: Rect,
    ) {
        let site = self.site;
        let text = color32(site.text);
        let soft = text.gamma_multiply(0.72);
        let base = site.font_size as f32;
        let scale = self.scale;
        let pad = self.device.padding();
        let phone = self.device == Device::Phone;
        let width = ui.available_width() / scale;
        let room = width - 2. * pad;
        let content = if site.width == 0 {
            room
        } else {
            (site.width as f32).min(room)
        };
        let left = (width - content) / 2.;
        let entries = page.entries;
        let count = if entries.is_empty() { 9 } else { entries.len() };
        let painter = ui.painter().clone();
        let heading = painter.layout(site.heading().into(), self.font(2.), text, content * scale);
        let subtitle = painter.layout(
            site.tagline.trim().into(),
            self.font(1.),
            soft,
            content * scale,
        );
        let line = (base * 2.6).max(heading.size().y / scale);
        let extra = if site.tagline.trim().is_empty() {
            0.
        } else {
            (base * 1.8).max(subtitle.size().y / scale)
        };
        let header_top = if phone { 12. } else { pad };
        let header_bottom = if phone { 12. } else { base * 1.4 };
        let header = header_top + line + extra + header_bottom;
        let items = self.tiles(count, if phone { width } else { content }, header, |i| {
            entries
                .get(i)
                .map_or(0.8, |entry| images.aspect(&entry.filename))
        });
        let height = items.last().map_or(0., |p| p.y + p.h);
        let total =
            header + height + if pages > 1 { base * 5. } else { 0. } + if phone { 0. } else { pad };
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), total * scale), Sense::hover());
        let at = |x: f32, y: f32| rect.min + vec2(x, y) * scale;
        painter.galley(at(left, header_top), heading, text);
        if extra > 0. {
            painter.galley(at(left, header_top + line), subtitle, soft);
        }

        if phone && site.phone_crop && preview.open.is_none() {
            preview
                .snap
                .settle(ui, visible, &items, header, total, self);
        } else {
            preview.snap = Snap::default();
        }
        let origin = if phone { 0. } else { left };
        for (k, p) in items.iter().enumerate() {
            // Round shared edges, not widths, so fractional scales have no
            // background seams between adjacent photos.
            let r = Rect::from_min_max(
                at(origin + p.x, header + p.y),
                at(origin + p.x + p.w, header + p.y + p.h),
            )
            .round_to_pixels(painter.pixels_per_point());
            if !ui.is_rect_visible(r) {
                continue;
            }
            let entry = entries.get(k);
            if let Some(e) = entry
                && let Some(tex) = images.thumb(ui.ctx(), &e.filename)
            {
                let uv = self.photo_uv(r, images.aspect(&e.filename));
                // A full-width photo can use more pixels than its
                // thumbnail. Reuse the lightbox's asynchronous texture cache.
                let tex = if phone && r.contains(self.frame.center()) {
                    images.large(&e.filename).unwrap_or(tex)
                } else {
                    tex
                };
                painter.image(tex.id(), r, uv, Color32::WHITE);
            } else {
                let level = [0.08, 0.14, 0.11, 0.17, 0.10][k % 5];
                painter.rect_filled(r, 0., text.gamma_multiply(level));
            }
            if let Some(e) = entry
                && preview.open.is_none()
            {
                let hit = ui
                    .interact(r, ui.scope_id().with(("web-picture", k)), Sense::click())
                    .on_hover_cursor(CursorIcon::ZoomIn);
                if hit.has_focus() {
                    painter.rect_stroke(
                        r.shrink(1.),
                        0.,
                        Stroke::new(1., color32(site.accent)),
                        StrokeKind::Inside,
                    );
                }
                if hit.clicked() {
                    preview.open = Some(e.filename.clone());
                    ui.ctx().request_repaint();
                }
            }
        }
        if pages > 1 {
            let index = preview.page;
            let y = header + height + base * 2.;
            let mut x = left;
            if index > 0 {
                let r = painter.text(
                    at(x, y),
                    Align2::LEFT_TOP,
                    "← Newer",
                    self.font(0.9),
                    color32(site.accent),
                );
                if preview.open.is_none() && page_link(ui, r, "newer") {
                    preview.page -= 1;
                }
                x += r.width() / scale + base;
            }
            painter.text(
                at(x, y),
                Align2::LEFT_TOP,
                format!("Page {} of {pages}", index + 1),
                self.font(0.9),
                soft,
            );
            if index + 1 < pages {
                let r = painter.text(
                    at(left + content, y),
                    Align2::RIGHT_TOP,
                    "Older →",
                    self.font(0.9),
                    color32(site.accent),
                );
                if preview.open.is_none() && page_link(ui, r, "older") {
                    preview.page += 1;
                }
            }
        }
    }

    fn lightbox(&self, ui: &mut Ui, images: &mut Images, file: &str, caption: Caption) -> bool {
        let frame = self.frame;
        let painter = ui.painter().with_clip_rect(frame.intersect(ui.clip_rect()));
        let text = color32(self.site.text);
        let soft = text.gamma_multiply(0.75);
        let background = color32(self.site.background);
        painter.rect_filled(frame, 0., background.gamma_multiply(0.94));
        let close_size = (44. * self.scale).clamp(30., 44.);
        let close = Rect::from_min_size(
            pos2(frame.right() - close_size - 6., frame.top() + 6.),
            Vec2::splat(close_size),
        );
        let side = self.scale * self.device.padding();
        let inner = frame.shrink2(vec2(side, (close_size + 8.).min(frame.height() * 0.24)));
        let base = (self.site.font_size as f32 * self.scale).max(12.);
        let wrap = (inner.width() - 12.).max(1.).min(base * 42.);
        let mut lines = Vec::new();
        for (words, size, color) in [(caption.title, 1.25, text), (caption.info, 1., soft)] {
            if words.is_empty() {
                continue;
            }
            let mut job = LayoutJob::simple(
                words,
                FontId::new(base * size, self.family.clone()),
                color,
                wrap,
            );
            job.halign = Align::Center;
            lines.push(painter.layout_job(job));
        }
        let text_height = lines.iter().map(|line| line.size().y + 3.).sum::<f32>();
        let gap = if lines.is_empty() { 0. } else { base };
        // Match the site on small screens. Give the caption its natural
        // height first, then make unusually long descriptions scrollable.
        let min_image = (90. * self.scale).min(frame.height() * 0.2);
        let mut stage = inner;
        stage.max.y -= (text_height + gap).min(inner.height() - min_image);
        let thumb = images.thumb(ui.ctx(), file);
        let texture = images.large(file).or(thumb);
        let image = fit(stage, images.aspect(file));
        if let Some(texture) = texture {
            painter.image(texture.id(), image, full_uv(), Color32::WHITE);
        } else {
            let message = match images.status(file) {
                Status::Missing | Status::Waiting => "Drop the original to reconnect it",
                _ => "Loading…",
            };
            painter.text(
                image.center(),
                Align2::CENTER_CENTER,
                message,
                font(13.),
                text,
            );
        }
        let backdrop = ui.interact(frame, ui.scope_id().with("web-lightbox"), Sense::click());
        let mut occupied = image;
        if !lines.is_empty() {
            let top = image.bottom() + gap;
            let width = lines.iter().map(|line| line.size().x).fold(0., f32::max);
            let height = text_height.min((inner.bottom() - top).max(1.));
            let label = Rect::from_center_size(
                pos2(image.center().x, top + height / 2.),
                vec2((width + 12.).min(inner.width()), height),
            );
            occupied = occupied.union(label);
            ui.scope_builder(UiBuilder::new().max_rect(label), |ui| {
                ScrollArea::vertical()
                    .id_salt(("lightbox-caption", file))
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        let (rect, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), text_height),
                            Sense::hover(),
                        );
                        let mut y = rect.top();
                        for line in lines {
                            let height = line.size().y;
                            ui.painter().galley(pos2(image.center().x, y), line, text);
                            y += height + 3.;
                        }
                    });
            });
        }
        let dismiss = ui
            .interact(
                close,
                ui.scope_id().with("web-lightbox-close"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let color = if dismiss.hovered() || dismiss.has_focus() {
            color32(self.site.accent)
        } else {
            text
        };
        painter.circle_filled(close.center(), close_size * 0.5, background);
        icons::paint(
            &painter,
            Icon::Close,
            Rect::from_center_size(close.center(), Vec2::splat(17.)),
            color,
        );
        let outside = |p| !occupied.contains(p);
        if backdrop.hovered() && ui.ctx().pointer_hover_pos().is_some_and(outside) {
            ui.ctx().set_cursor_icon(CursorIcon::ZoomOut);
        }
        dismiss.clicked()
            || (backdrop.clicked() && backdrop.interact_pointer_pos().is_some_and(outside))
    }
}

fn page_link(ui: &Ui, r: Rect, key: &str) -> bool {
    ui.interact(r.expand(7.), ui.scope_id().with(key), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}

/// Emulate the exported site's CSS scroll snapping after a wheel gesture
/// or a touch fling has settled. Leave both the header and footer reachable.
#[derive(Default)]
struct Snap {
    offset: Option<f32>,
    gesture: Option<(f32, f64)>,
}

impl Snap {
    fn settle(
        &mut self,
        ui: &Ui,
        visible: Rect,
        tiles: &[Placed],
        header: f32,
        total: f32,
        paper: &Paper<'_>,
    ) {
        let y = visible.top();
        let Some(previous) = self.offset.replace(y) else {
            return;
        };
        let (now, held) = ui.input(|i| (i.time, i.pointer.any_down()));
        if (previous - y).abs() > 0.1 {
            self.gesture.get_or_insert((previous, now)).1 = now;
        }
        let Some((start, last)) = self.gesture else {
            return;
        };
        if held {
            return;
        }
        if now - last < 0.12 {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(125));
            return;
        }
        self.gesture = None;
        let h = visible.height();
        let end = (total * paper.scale - h).max(0.);
        let anchors = std::iter::once(0.)
            .chain(
                tiles
                    .iter()
                    .skip(1)
                    .map(|tile| (tile.y + header) * paper.scale),
            )
            .chain(std::iter::once(end));
        let target = snap_target(start, y, h, anchors);
        if (y - target).abs() > 1. {
            ui.scroll_with_delta(vec2(0., y - target));
        }
    }
}

fn snap_target(start: f32, y: f32, height: f32, anchors: impl Iterator<Item = f32>) -> f32 {
    let mut nearest = f32::INFINITY;
    let mut next = None;
    for stop in anchors {
        if (stop - y).abs() < (nearest - y).abs() {
            nearest = stop;
        }
        if y > start && stop > start + 1. && next.is_none() || y < start && stop < start - 1. {
            next = Some(stop);
        }
    }
    if (nearest - start).abs() <= 1. && (y - start).abs() > (height * 0.08).min(40.) {
        // A single wheel notch is often shorter than half a phone screen.
        next.unwrap_or(nearest)
    } else {
        nearest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_core::Entry;

    fn layout(device: Device, site: &Site) -> Vec<Placed> {
        let size = device.size(false);
        let paper = Paper {
            device,
            site,
            family: FontFamily::Proportional,
            scale: 0.5,
            frame: Rect::from_min_size(egui::Pos2::ZERO, size * 0.5),
        };
        let width = if device == Device::Phone {
            size.x
        } else {
            size.x - 2. * device.padding()
        };
        paper.tiles(9, width, 84., |i| [0.75, 2., 1.][i % 3])
    }

    #[test]
    fn previews_share_edges_and_tablet_settings_are_independent() {
        let mut site = Site::default();
        for (device, columns) in [(Device::Desktop, 3), (Device::Tablet, 2)] {
            let items = layout(device, &site);
            for (i, tile) in items.iter().enumerate() {
                if i % columns != 0 {
                    assert_eq!(tile.x, items[i - 1].x + items[i - 1].w);
                }
                if i >= columns {
                    assert!((tile.y - items[i - columns].y - items[i - columns].h).abs() < 0.001);
                }
            }
        }
        let desktop = layout(Device::Desktop, &site);
        site.tablet_columns = 4;
        assert_eq!(layout(Device::Desktop, &site), desktop);
        let tablet = layout(Device::Tablet, &site);
        assert_eq!(tablet[3].y, 0.);
        assert_eq!(tablet[4].x, 0.);
        assert_eq!(tablet[4].y, tablet[0].h);
    }

    #[test]
    fn tablet_rotates_without_changing_its_grid_or_other_devices() {
        let site = Site {
            tablet_columns: 4,
            ..Site::default()
        };
        let portrait = Device::Tablet.size(false);
        let landscape = Device::Tablet.size(true);
        assert_eq!(portrait, vec2(820., 1180.));
        assert_eq!(landscape, vec2(portrait.y, portrait.x));
        for size in [portrait, landscape] {
            let paper = Paper {
                device: Device::Tablet,
                site: &site,
                family: FontFamily::Proportional,
                scale: 1.,
                frame: Rect::from_min_size(egui::Pos2::ZERO, size),
            };
            let room = size.x - 2. * paper.device.padding();
            let items = paper.tiles(9, room, 92., |_| 0.75);
            assert_eq!(items[3].x + items[3].w, room);
            assert_eq!(items[4].y, items[0].h);
        }
        for other in [Device::Desktop, Device::Phone] {
            assert_eq!(other.size(false), other.size(true));
        }
    }

    #[test]
    fn phone_feed_keeps_every_pixel_of_the_photo_at_its_natural_height() {
        let tile = Rect::from_min_size(egui::Pos2::ZERO, Device::Phone.size(false));
        let mut site = Site::parse("phone-fill: yes\nphone-crop: no").unwrap();
        for shape in site::Shape::ALL {
            site.shape = shape;
            let paper = Paper {
                device: Device::Phone,
                site: &site,
                family: FontFamily::Proportional,
                scale: 1.,
                frame: tile,
            };
            let aspects = [0.75, 0.75, 2., 1., 0.25, 1.5, 3.];
            let items = paper.tiles(aspects.len(), 390., 68.2, |i| aspects[i]);
            assert_eq!(items[0].y, 0.);
            assert_eq!(items[0].h, 520.);
            assert_eq!(items[1].y, 520.);
            assert_eq!(items[2].h, 195.);
            assert_eq!(items[3].h, 390.);
            assert!(items.windows(2).all(|p| p[0].y + p[0].h == p[1].y));
            for (p, aspect) in items.iter().zip(aspects) {
                let r = Rect::from_min_size(pos2(p.x, p.y), vec2(p.w, p.h));
                assert_eq!((r.left(), r.right()), (0., 390.));
                assert!((r.width() / r.height() - aspect).abs() < 0.001);
                assert_eq!(paper.photo_uv(r, aspect), full_uv());
            }
        }
    }

    #[test]
    fn optional_phone_crop_fills_each_screen_and_shares_the_first_with_the_heading() {
        let mut site = Site {
            phone_crop: true,
            ..Site::default()
        };
        for shape in site::Shape::ALL {
            site.shape = shape;
            let items = layout(Device::Phone, &site);
            assert_eq!(items[0].h + 84., 844.);
            for (i, tile) in items.iter().enumerate() {
                assert_eq!((tile.x, tile.w), (0., 390.));
                assert_eq!(84. + tile.y + tile.h, 844. * (i + 1) as f32);
            }
        }
        let tile = Rect::from_min_size(egui::Pos2::ZERO, Device::Phone.size(false));
        let paper = Paper {
            device: Device::Phone,
            site: &site,
            family: FontFamily::Proportional,
            scale: 1.,
            frame: tile,
        };
        assert!(paper.photo_uv(tile, 0.75).width() < 0.62);
    }

    #[test]
    fn cropped_mode_handles_short_wheel_ticks_and_the_link_to_the_next_page() {
        let snap = |from, to| snap_target(from, to, 700., [0., 700., 1400., 1480.].into_iter());
        assert_eq!(snap(0., 1.), 0.);
        assert_eq!(snap(0., 90.), 700.);
        assert_eq!(snap(700., 609.), 0.);
        assert_eq!(snap(700., 1190.), 1400.);
        assert_eq!(snap(1400., 1465.), 1480.);
        assert_eq!(snap(1480., 1400.), 1400.);
    }

    #[test]
    fn website_opens_the_current_sequence_page_and_resets_an_old_lightbox() {
        let mut lib =
            Library::parse("[sequence First]\na.jpg | | |\n[sequence Empty]\n[sequence Last]\n")
                .unwrap();
        lib.sequences[2].entries = (0..=PAGE_SIZE)
            .map(|n| Entry::new(format!("{n}.jpg")))
            .collect();
        let mut preview = Preview::default();
        preview.enter(&lib, &ListId::Sequence("Last".to_owned()), 1);
        assert_eq!(preview.page, 2);
        preview.open = Some("90.jpg".into());
        preview.expanded = true;
        assert!(preview.escape());
        assert!(preview.expanded);
        assert!(preview.escape());
        assert!(!preview.expanded);
        assert!(!preview.escape());
        preview.open = Some("90.jpg".into());
        preview.enter(&lib, &ListId::Inbox, 0);
        assert_eq!(preview.page, 0);
        assert!(preview.open.is_none());
    }
}
