//! Profile simulator. Thumbnails and exported stills use the same crop.
use super::{Editor, Pane, Pick, ProfileTab, tabs};
use crate::{
    icons::{self, Icon},
    images::{Images, Status},
    theme::*,
    widgets::font,
};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Painter, Rect, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, epaint::RectShape, pos2, vec2,
};
use loom_core::instagram::{Frame, Post, SIDE, Section, caption};

#[derive(Clone, Copy)]
struct Palette {
    paper: Color32,
    ink: Color32,
    secondary: Color32,
    button: Color32,
    link: Color32,
}
impl Palette {
    fn new(light: bool) -> Self {
        if light {
            Self {
                paper: Color32::WHITE,
                ink: Color32::from_gray(12),
                secondary: Color32::from_gray(85),
                button: Color32::from_gray(239),
                link: Color32::from_rgb(0, 55, 107),
            }
        } else {
            Self {
                paper: Color32::from_rgb(12, 15, 20),
                ink: Color32::from_gray(247),
                secondary: Color32::from_gray(177),
                button: Color32::from_rgb(38, 41, 47),
                link: Color32::from_rgb(178, 211, 244),
            }
        }
    }
}

fn crop(aspect: f32, target: f32, focus: [u8; 2]) -> Rect {
    let size = vec2((target / aspect).min(1.), (aspect / target).min(1.));
    let shift = vec2(focus[0] as f32, focus[1] as f32) * 0.01;
    let start = (Vec2::splat(1.) - size) * shift;
    Rect::from_min_size(start.to_pos2(), size)
}

pub(super) fn picture(
    ui: &Ui,
    images: &mut Images,
    name: &str,
    rect: Rect,
    focus: [u8; 2],
    reel: bool,
    round: u8,
) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    let radius = CornerRadius::same(round);
    let texture = if rect.height() > 300. && !loom_core::instagram::valid_video(name) {
        images.large(name)
    } else {
        None
    };
    let Some(t) = texture.or_else(|| images.thumb(ui.ctx(), name)) else {
        p.rect_filled(rect, radius, RAISED);
        if rect.width() > 62. {
            let msg = match images.status(name) {
                Status::Waiting => "Drop to show",
                Status::Missing => "Missing",
                _ => "",
            };
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                msg,
                font((rect.width() / 9.).clamp(9., 13.)),
                TEXT_2,
            );
        }
        return;
    };
    let aspect = images.aspect(name);
    let ratio = rect.width() / rect.height();
    let uv = if reel {
        // The cover is exported at 9:16. The main grid takes the middle 3:4.
        let cover = crop(aspect, 9. / 16., focus);
        let inner = crop(9. / 16., ratio, [50, 50]);
        Rect::from_min_size(
            cover.min + inner.min.to_vec2() * cover.size(),
            inner.size() * cover.size(),
        )
    } else {
        crop(aspect, ratio, focus)
    };
    p.add(RectShape::filled(rect, radius, Color32::WHITE).with_texture(t.id(), uv));
}

pub(super) fn post_picture(
    ui: &Ui,
    images: &mut Images,
    post: &Post,
    slide: usize,
    rect: Rect,
    round: u8,
) {
    if post.pictures.is_empty() {
        let video = post.cover();
        if matches!(images.status(video), Status::Missing | Status::Waiting) {
            ui.painter().rect_filled(rect, round, CARD);
            reel_icon(
                ui.painter(),
                Rect::from_center_size(
                    rect.center() - vec2(0., 9.),
                    Vec2::splat(rect.width().min(28.)),
                ),
                TEXT_2,
            );
            if rect.width() > 54. {
                line(
                    ui.painter(),
                    crate::app::display_name(video),
                    sub(rect, 6., rect.height() * 0.5 + 8., rect.width() - 12., 24.),
                    12.,
                    TEXT,
                );
            }
        } else {
            picture(ui, images, video, rect, [50; 2], true, round);
        }
    } else if let Some((frame, cell)) = post.frame_for(slide) {
        let mut dest = rect;
        if post.video.is_some() && rect.aspect_ratio() < 0.7 {
            ui.painter()
                .rect_filled(rect, round, Color32::from_rgb(32, 33, 31));
            dest = rect.shrink2(vec2(0., rect.height() / 8.));
        }
        tile_picture(
            ui,
            images,
            &post.pictures[slide],
            dest,
            frame,
            cell as usize,
        )
    } else {
        picture(
            ui,
            images,
            &post.pictures[slide],
            rect,
            post.focus,
            post.video.is_some(),
            round,
        )
    }
}

pub(super) fn tile_picture(
    ui: &Ui,
    images: &mut Images,
    master: &str,
    r: Rect,
    frame: Frame,
    cell: usize,
) {
    if !ui.is_rect_visible(r) {
        return;
    }
    let tiny = images.thumb(ui.ctx(), master);
    if let Some(t) = images.large(master).or(tiny) {
        let [x, y, w, h] = frame.tile(images.aspect(master) as f64, cell);
        let uv = Rect::from_min_size(pos2(x as f32, y as f32), vec2(w as f32, h as f32));
        ui.painter().image(t.id(), r, uv, Color32::WHITE);
    } else {
        picture(ui, images, master, r, [50; 2], false, 0)
    }
}

pub(super) fn reel_icon(p: &Painter, r: Rect, c: Color32) {
    let w = r.width();
    let xy = |x: f32, y: f32| r.min + vec2(x * w, y * w);
    p.rect_stroke(
        r,
        5,
        Stroke::new((w * 0.086).max(1.), c),
        StrokeKind::Inside,
    );
    let s = Stroke::new((w * 0.075).max(1.), c);
    p.line_segment([xy(0., 0.31), xy(1., 0.31)], s);
    for x in [0.23, 0.56] {
        p.line_segment([xy(x, 0.03), xy(x + 0.16, 0.30)], s);
    }
    p.add(egui::Shape::convex_polygon(
        vec![xy(0.41, 0.46), xy(0.41, 0.82), xy(0.71, 0.64)],
        c,
        Stroke::NONE,
    ));
}

fn line(p: &Painter, text: &str, rect: Rect, size: f32, c: Color32) {
    let mut layout = egui::text::LayoutJob::simple_singleline(text.into(), font(size), c);
    layout.wrap.max_width = rect.width().max(1.);
    layout.wrap.max_rows = 1;
    layout.wrap.break_anywhere = true;
    let g = p.layout_job(layout);
    p.galley(pos2(rect.left(), rect.center().y - g.size().y / 2.), g, c);
}

fn sub(rect: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(rect.min + vec2(x, y), vec2(w, h))
}

fn center(r: Rect, d: f32) -> Rect {
    Rect::from_center_size(r.center(), Vec2::splat(d))
}

impl Editor {
    /// Size the viewport to the actual three rows and circles. The profile
    /// details are always accessible by scrolling up or choosing Profile.
    pub(super) fn preview_size(&self, limit: Vec2) -> Vec2 {
        let mut width = limit.x.floor();
        let height = |width: f32| {
            let inner = width - 2.;
            let strip = if self.plan.highlights.is_empty() {
                0.
            } else {
                super::highlights::height(inner, &self.plan.highlights)
            };
            let step = ((inner - 4.) / 3.) / (3. / 4.) + 2.;
            (60. + strip + tabs::height(inner) + 3. * step).ceil()
        };
        while width > 246. && height(width) > limit.y {
            width -= 1.;
        }
        vec2(width, height(width).min(limit.y))
    }

    pub(super) fn preview(&mut self, ui: &mut Ui, images: &mut Images) {
        let phone = ui.max_rect();
        if self.view.preview_size != phone.size() {
            self.view.preview_size = phone.size();
            if self.view.pane != Pane::Profile
                && self.view.tab == ProfileTab::Posts
                && self.view.opened.is_none()
            {
                self.scroll_to_group();
            }
        }
        let palette = Palette::new(self.view.light);
        ui.painter().rect_filled(phone, 16, palette.paper);
        ui.painter()
            .rect_stroke(phone, 16, Stroke::new(1., LINE), StrokeKind::Outside);
        let content = phone.shrink2(vec2(1., 8.));
        ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
            ui.set_clip_rect(content.intersect(ui.clip_rect()));
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let ids = self.visible_ids();
            if let Some((id, slide)) = self.view.opened
                && ids.contains(&id)
            {
                self.single(ui, images, palette, id, slide, &ids);
            } else {
                self.view.opened = None;
                self.header(ui, palette);
                egui::ScrollArea::vertical()
                    .id_salt("ig-profile")
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        if std::mem::take(&mut self.view.profile_top) {
                            ui.scroll_to_cursor(Some(Align::Min));
                        }
                        self.bio(ui, images, palette);
                        let start = ui.cursor().min.y;
                        if !self.plan.highlights.is_empty() {
                            let h = super::highlights::height(
                                ui.available_width(),
                                &self.plan.highlights,
                            );
                            let (r, _) = ui
                                .allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
                            self.highlight_row(ui, images, r, palette.ink);
                        }
                        let w = ui.available_width();
                        let (bar, _) =
                            ui.allocate_exact_size(vec2(w, tabs::height(w)), Sense::hover());
                        if let Some(tab) =
                            tabs::row(ui, bar, self.view.tab, palette.ink, palette.secondary)
                        {
                            self.show_tab(tab);
                        }
                        self.grid(ui, images, palette, self.view.tab);
                        let remaining = start + phone.height() - 60. - ui.cursor().min.y;
                        if remaining > 0. {
                            ui.add_space(remaining);
                        }
                    });
            }
        });
    }

    fn header(&mut self, ui: &mut Ui, c: Palette) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::hover());
        let p = ui.painter();
        let left = sub(r, 4., 1., 42., 42.);
        let right = sub(r, r.width() - 46., 1., 42., 42.);
        icons::paint(p, Icon::Plus, center(left, 27.), c.ink);
        for k in [-6., 0., 6.] {
            p.line_segment(
                [
                    right.center() + vec2(-10., k),
                    right.center() + vec2(10., k),
                ],
                Stroke::new(2., c.ink),
            );
        }
        let name = self.plan.profile.username.trim_start_matches('@');
        let name = if name.is_empty() {
            "your_profile"
        } else {
            name
        };
        let text_size = (r.width() / 20.).clamp(15., 20.);
        let w = p
            .layout_no_wrap(name.into(), font(text_size), c.ink)
            .size()
            .x
            .min((r.width() - 122.).max(10.));
        let field = Rect::from_center_size(r.center() - vec2(6., 0.), vec2(w + 1., 30.));
        line(p, name, field, text_size, c.ink);
        icons::paint(
            p,
            Icon::ChevronDown,
            Rect::from_center_size(field.right_center() + vec2(10., 0.), vec2(12., 12.)),
            c.ink,
        );
        let draft = self
            .view
            .cut
            .group
            .is_some_and(|group| matches!(self.plan.locate(group), Some((Section::Queue, _))));
        if ui
            .interact(left, ui.scope_id().with("add-post"), Sense::click())
            .on_hover_text(if self.view.tab == ProfileTab::Reels {
                "Choose videos"
            } else if draft {
                "Choose another design for these nine posts"
            } else {
                "Choose works from Loom"
            })
            .clicked()
        {
            if self.view.tab == ProfileTab::Reels {
                self.request_video(ui.ctx());
            } else {
                self.show_tab(ProfileTab::Posts);
                self.view.pick(if draft {
                    Pick::Design(None)
                } else {
                    Pick::Portfolio
                });
            }
        }
        if ui
            .interact(
                right,
                ui.scope_id().with("profile-settings"),
                Sense::click(),
            )
            .on_hover_text("Edit the local profile")
            .clicked()
        {
            self.view.settings(Pane::Profile);
        }
    }

    fn bio(&mut self, ui: &mut Ui, images: &mut Images, c: Palette) {
        let profile = &self.plan.profile;
        let width = ui.available_width();
        let scale = (width / 395.).clamp(0.78, 1.08);
        let side = 15. * scale;
        let size = 78. * scale;
        let (r, _) = ui.allocate_exact_size(vec2(width, size + 14.), Sense::hover());
        let avatar = sub(r, side, 6., size, size);
        if profile.avatar.is_empty() {
            ui.painter()
                .circle_filled(avatar.center(), size / 2., c.button);
            icons::paint(
                ui.painter(),
                Icon::Camera,
                center(avatar, size * 0.43),
                c.secondary,
            );
        } else {
            picture(
                ui,
                images,
                &profile.avatar,
                avatar,
                [50, 50],
                false,
                ((size + 1.) / 2.) as u8,
            );
        }
        let edit = ui
            .interact(avatar, ui.scope_id().with("avatar"), Sense::click())
            .on_hover_text("Edit preview profile");
        let start = avatar.right() + 17. * scale;
        let right = r.right() - side;
        let long = (right - start).max(3.);
        let name = if profile.name.is_empty() {
            "Your name"
        } else {
            profile.name.as_str()
        };
        line(
            ui.painter(),
            name,
            Rect::from_min_size(pos2(start, r.top() + 6. * scale), vec2(long, 23. * scale)),
            15.5 * scale,
            c.ink,
        );
        let posts = self.plan.profile_at(usize::MAX).count().to_string();
        for (n, (number, unit)) in [
            (posts.as_str(), "posts"),
            (&profile.followers, "followers"),
            (&profile.following, "following"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = start + long * n as f32 / 3.;
            for (offset, txt, sz) in [
                (40., if number.is_empty() { "–" } else { number }, 16.5),
                (59., unit, 13.),
            ] {
                let rect = Rect::from_min_size(
                    pos2(x, r.top() + (offset - 7.) * scale),
                    vec2(long / 3. - 2., 18. * scale),
                );
                line(ui.painter(), txt, rect, sz * scale, c.ink);
            }
        }
        for (txt, col) in [(&profile.bio, c.ink), (&profile.website, c.link)] {
            if txt.trim().is_empty() {
                continue;
            }
            let galley =
                ui.painter()
                    .layout(txt.to_string(), font(13.8 * scale), col, width - side * 2.);
            let (r, _) = ui.allocate_exact_size(vec2(width, galley.size().y + 2.), Sense::hover());
            ui.painter().galley(r.min + vec2(side, 0.), galley, col);
        }
        let (r, _) = ui.allocate_exact_size(vec2(width, 51. * scale), Sense::hover());
        let w = (width - side * 2. - 7.) / 2.;
        for (i, label) in ["Edit profile", "Share profile"].iter().enumerate() {
            let target = sub(r, side + i as f32 * (w + 7.), 10. * scale, w, 32. * scale);
            let hit = ui.interact(target, ui.scope_id().with(label), Sense::click());
            ui.painter().rect_filled(
                target,
                8,
                if hit.hovered() {
                    c.button.gamma_multiply(0.9)
                } else {
                    c.button
                },
            );
            ui.painter().text(
                target.center(),
                Align2::CENTER_CENTER,
                label,
                font(13.5 * scale),
                c.ink,
            );
            if i == 0 && (hit.clicked() || edit.clicked()) {
                self.view.settings(Pane::Profile);
            }
            if i == 1
                && hit
                    .on_hover_text("Copy the profile address locally")
                    .clicked()
            {
                if profile.username.trim().is_empty() {
                    self.view.settings(Pane::Profile);
                } else {
                    ui.ctx().copy_text(format!(
                        "https://www.instagram.com/{}/",
                        profile.username.trim_start_matches('@')
                    ));
                    self.view.message = "Profile address copied.".into();
                }
            }
        }
    }

    fn grid(&mut self, ui: &mut Ui, images: &mut Images, c: Palette, tab: ProfileTab) {
        let w = ui.available_width();
        if tab == ProfileTab::Tagged {
            let (area, _) =
                ui.allocate_exact_size(vec2(w, (w * 0.56).clamp(155., 235.)), Sense::hover());
            tab.empty(ui, area, c.ink, c.secondary);
            return;
        }
        let count = self
            .plan
            .profile_at(usize::MAX)
            .filter(|post| tab.includes(post))
            .count();
        if count == 0 {
            let reel = tab == ProfileTab::Reels;
            let height = if reel {
                190.
            } else {
                (w * 4. / 3.).min(ui.clip_rect().height().max(170.) * 0.60)
            };
            let (area, hit) = ui.allocate_exact_size(vec2(w, height), Sense::click());
            let ink = if hit.hovered() { c.ink } else { c.secondary };
            if reel {
                reel_icon(
                    ui.painter(),
                    Rect::from_center_size(area.center() - vec2(0., 21.), Vec2::splat(38.)),
                    ink,
                );
            } else {
                icons::paint(
                    ui.painter(),
                    Icon::Camera,
                    Rect::from_center_size(area.center() - vec2(0., 21.), Vec2::splat(41.)),
                    ink,
                );
            }
            ui.painter().text(
                area.center() + vec2(0., 21.),
                Align2::CENTER_CENTER,
                if reel {
                    "Drop a video"
                } else {
                    "Drop one photo or nine works"
                },
                font(15.),
                c.ink,
            );
            if hit
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                if reel {
                    self.request_video(ui.ctx());
                } else {
                    self.view.pick(Pick::Portfolio);
                }
            }
            return;
        }
        let aspect = if tab == ProfileTab::Reels {
            9. / 16.
        } else {
            3. / 4.
        };
        let cols = SIDE;
        let tw = (w - (cols - 1) as f32 * 2.) / cols as f32;
        let th = tw / aspect;
        let (area, _) = ui.allocate_exact_size(
            vec2(w, (th + 2.) * count.div_ceil(cols) as f32),
            Sense::hover(),
        );
        let pointer = ui.ctx().pointer_interact_pos();
        let drag = self.view.dragging;
        let mut target = None;
        let mut open = None;
        let mut pan = None;
        let scroll_to = self.view.scroll_to.take();
        for (i, post) in self
            .plan
            .profile_at(usize::MAX)
            .filter(|p| tab.includes(p))
            .enumerate()
        {
            let r = sub(
                area,
                (i % cols) as f32 * (tw + 2.),
                (i / cols) as f32 * (th + 2.),
                tw,
                th,
            );
            if scroll_to == Some(post.id) {
                let head = tabs::height(w)
                    + if self.plan.highlights.is_empty() {
                        0.
                    } else {
                        super::highlights::height(w, &self.plan.highlights)
                    };
                ui.scroll_to_rect(
                    Rect::from_min_max(r.min - vec2(0., head), r.max),
                    Some(Align::Min),
                );
            }
            if !ui.is_rect_visible(r) {
                continue;
            }
            post_picture(ui, images, post, 0, r, 0);
            let can_pan = post.tile.is_some()
                && post.frame_for(0).is_some()
                && matches!(self.plan.locate(post.id), Some((Section::Queue, _)));
            if let Some(tile) = &post.tile {
                self.release_number(ui, r, tile.group, tile.cell as usize);
            }
            let resp = ui.interact(
                r,
                ui.scope_id().with(("tile", post.id)),
                if post.tile.is_some() && !can_pan {
                    Sense::click()
                } else {
                    Sense::click_and_drag()
                },
            );
            if can_pan
                && resp.dragged()
                && let (Some(start), Some(now)) = (
                    ui.input(|i| i.pointer.press_origin()),
                    resp.interact_pointer_pos(),
                )
            {
                pan = Some((post.id, resp.drag_started(), now - start, r.size()));
            }
            if post.tile.is_none() && post.reel_cell.is_none() && resp.drag_started() {
                self.view.dragging = Some(post.id);
            }
            if resp.clicked() {
                open = Some(post.id)
            }
            let pinned = self
                .plan
                .posts(Section::Pins)
                .iter()
                .any(|p| p.id == post.id);
            if pinned || post.video.is_some() || post.pictures.len() > 1 {
                let badge =
                    Rect::from_center_size(r.right_top() + vec2(-15., 15.), Vec2::splat(15.));
                for (dest, col) in [
                    (
                        badge.translate(vec2(0., 1.)),
                        Color32::from_black_alpha(130),
                    ),
                    (badge, Color32::WHITE),
                ] {
                    if pinned {
                        icons::paint(ui.painter(), Icon::Pin, dest, col)
                    } else if post.video.is_some() {
                        reel_icon(ui.painter(), dest, col)
                    } else {
                        icons::paint(ui.painter(), Icon::Stack, dest, col)
                    }
                }
            }
            if let Some(id) = drag
                && pointer.is_some_and(|p| r.intersect(ui.clip_rect()).contains(p))
                && id != post.id
            {
                target = Some(post.id);
                ui.painter()
                    .rect_stroke(r, 0, Stroke::new(3., ACCENT), StrokeKind::Inside);
            } else if resp.hovered() {
                ui.painter()
                    .rect_filled(r, 0, Color32::from_black_alpha(24));
                ui.ctx()
                    .set_cursor_icon(if post.tile.is_some() && !can_pan {
                        egui::CursorIcon::PointingHand
                    } else {
                        egui::CursorIcon::Grab
                    });
            }
            if drag == Some(post.id) {
                ui.painter()
                    .rect_filled(r, 0, Color32::from_black_alpha(125));
            }
        }
        if let Some((id, press, delta, tile)) = pan {
            self.drag_crop(id, press, delta, tile, images);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if let Some(id) = open {
            self.open_post(id);
        }
        if let Some(id) = self.view.dragging {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if let Some(pos) = pointer
                && let Some(post) = self.plan.get(id)
                && let Some(t) = images.thumb(ui.ctx(), post.cover())
            {
                let r = Rect::from_center_size(pos, vec2(tw * 0.78, th * 0.78));
                let layer = egui::LayerId::new(egui::Order::Tooltip, ui.scope_id().with("ig-drag"));
                let p = ui.ctx().layer_painter(layer);
                p.image(
                    t.id(),
                    r,
                    crop(images.aspect(post.cover()), aspect, post.focus),
                    Color32::WHITE,
                );
                p.rect_stroke(r, 1, Stroke::new(2., ACCENT), StrokeKind::Outside);
            }
            if !ui.input(|i| i.pointer.any_down()) {
                self.view.dragging = None;
                if let Some(to) = target {
                    if self.plan.move_to(id, to) {
                        self.update()
                    } else {
                        self.view.message =
                            "Move planned posts together. The nine marquee tiles stay linked."
                                .into()
                    }
                }
            }
        }
    }

    fn single(
        &mut self,
        ui: &mut Ui,
        images: &mut Images,
        c: Palette,
        id: u64,
        slide: usize,
        ids: &[u64],
    ) {
        let Some(post) = self.plan.get(id) else {
            return;
        };
        let slide = slide.min(post.pictures.len().saturating_sub(1));
        let w = ui.available_width();
        let (top, _) = ui.allocate_exact_size(vec2(w, 45.), Sense::hover());
        let back = sub(top, 4., 0., 45., 45.);
        icons::paint(ui.painter(), Icon::Back, center(back, 21.), c.ink);
        let index = ids.iter().position(|key| *key == id).unwrap_or(0);
        let heading = format!("{}  ·  {} of {}", post.kind(), index + 1, ids.len());
        ui.painter().text(
            top.center(),
            Align2::CENTER_CENTER,
            heading,
            font(15.),
            c.ink,
        );
        if ui
            .interact(back, ui.scope_id().with("back"), Sense::click())
            .on_hover_text("Return to grid")
            .clicked()
        {
            self.view.opened = None;
            return;
        }
        let reel = post.video.is_some();
        let aspect = if reel { 9. / 16. } else { 3. / 4. };
        let caption_text = caption(&self.plan.tags).ok();
        let space = if self.view.expanded_caption {
            170.
        } else {
            75.
        };
        let h = (ui.available_height() - space).max(80.).min(w / aspect);
        let (image, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let r = Rect::from_center_size(image.center(), vec2(h * aspect, h));
        post_picture(ui, images, post, slide, r, 0);
        if let Some(clip) = &post.video {
            let btn = Rect::from_center_size(r.center_bottom() - vec2(0., 27.), vec2(112., 34.));
            ui.painter()
                .rect_filled(btn, 17, Color32::from_black_alpha(184));
            icons::paint(
                ui.painter(),
                Icon::Play,
                Rect::from_center_size(btn.left_center() + vec2(22., 0.), Vec2::splat(16.)),
                Color32::WHITE,
            );
            ui.painter().text(
                btn.center() + vec2(10., 0.),
                Align2::CENTER_CENTER,
                "Play Reel",
                font(14.),
                Color32::WHITE,
            );
            if ui
                .interact(r, ui.scope_id().with("play-clip"), Sense::click())
                .on_hover_text("Watch the local movie")
                .clicked()
            {
                self.view.play = Some(clip.clone())
            }
        }
        let mut next = slide;
        if post.pictures.len() > 1 {
            for left in [false, true] {
                let side = sub(
                    r,
                    if left { 0. } else { r.width() / 2. },
                    0.,
                    r.width() / 2.,
                    r.height(),
                );
                if ui
                    .interact(side, ui.scope_id().with(("slide", left)), Sense::click())
                    .clicked()
                {
                    next = if left {
                        slide.saturating_sub(1)
                    } else {
                        (slide + 1).min(post.pictures.len().saturating_sub(1))
                    };
                }
            }
            let label = format!("{} / {}", slide + 1, post.pictures.len());
            let rect = sub(r, r.width() - 64., 8., 56., 24.);
            ui.painter()
                .rect_filled(rect, 12, Color32::from_black_alpha(170));
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                font(12.),
                Color32::WHITE,
            );
            for k in 0..post.pictures.len() {
                let x = (k as f32 - (post.pictures.len().saturating_sub(1)) as f32 / 2.) * 10.;
                ui.painter().circle_filled(
                    r.center_bottom() + vec2(x, -10.),
                    3.,
                    if k == slide { c.link } else { Color32::WHITE },
                );
            }
        }
        let (bottom, _) = ui.allocate_exact_size(vec2(w, 42.), Sense::hover());
        let label = self.plan.profile.username.trim_start_matches('@');
        let field = sub(bottom, 13., 1., w - 106., 40.);
        line(ui.painter(), label, field, 15., c.ink);
        let mut delta = 0;
        for (i, icon) in [Icon::Back, Icon::Forward].into_iter().enumerate() {
            let r = sub(bottom, w - 88. + i as f32 * 42., 1., 40., 40.);
            icons::paint(ui.painter(), icon, center(r, 18.), c.ink);
            if ui
                .interact(r, ui.scope_id().with(("post", i)), Sense::click())
                .clicked()
            {
                delta = if i == 0 { -1 } else { 1 }
            }
        }
        if let Some(text) = caption_text {
            let expanded = self.view.expanded_caption;
            let (toggle, hit) = ui.allocate_exact_size(vec2(w, 24.), Sense::click());
            ui.painter().text(
                toggle.left_center() + vec2(13., 0.),
                Align2::LEFT_CENTER,
                if expanded { "less" } else { ".   … more" },
                font(14.),
                c.secondary,
            );
            if hit
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.view.expanded_caption = !expanded;
            }
            if expanded {
                egui::ScrollArea::vertical()
                    .id_salt("caption")
                    .show(ui, |ui| {
                        let g = ui.painter().layout(text, font(13.), c.link, w - 26.);
                        let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y), Sense::hover());
                        ui.painter().galley(r.min + vec2(13., 0.), g, c.link);
                    });
            }
        }
        if next != slide {
            self.view.opened = Some((id, next))
        }
        if delta != 0 {
            self.navigate(delta)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn focus_moves_the_visible_crop() {
        assert_eq!(crop(1.5, 0.75, [0, 50]).left(), 0.);
        assert_eq!(crop(1.5, 0.75, [100, 50]).left(), 0.5);
        assert_eq!(crop(9. / 16., 3. / 4., [50, 50]).top(), 0.125);
    }
}
