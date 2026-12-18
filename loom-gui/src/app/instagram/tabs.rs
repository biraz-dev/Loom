//! Navigation in the simulated profile. This choice is never serialized
//! and never changes post placement, publication status or export order.
use crate::widgets::font;
use eframe::egui::{
    self, Align2, Color32, Painter, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2,
};
use loom_core::instagram::Post;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ProfileTab {
    #[default]
    Posts,
    Reels,
    Tagged,
}

impl ProfileTab {
    const ALL: [Self; 3] = [Self::Posts, Self::Reels, Self::Tagged];

    pub(super) fn includes(self, post: &Post) -> bool {
        match self {
            Self::Posts => post.in_tab(false),
            Self::Reels => post.in_tab(true),
            // Tagged posts belong to other accounts and are absent from
            // the local library, even when a caption contains hashtags.
            Self::Tagged => false,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Posts => "Posts",
            Self::Reels => "Reels",
            Self::Tagged => "Tagged",
        }
    }

    // All three glyphs share a 32-unit reference square. The Reels tab
    // uses an outlined play mark, separate from the small badges on posts.
    fn glyph(self, p: &Painter, r: Rect, color: Color32) {
        let unit = r.width() / 32.;
        let at = |x: f32, y: f32| r.min + vec2(x, y) * unit;
        let stroke = Stroke::new((2.35 * unit).max(1.2), color);
        let path = |points: &[(f32, f32)], closed: bool| {
            let v = points.iter().map(|&(x, y)| at(x, y)).collect();
            p.add(if closed {
                Shape::closed_line(v, stroke)
            } else {
                Shape::line(v, stroke)
            });
        };
        match self {
            Self::Posts => {
                for row in 0..3 {
                    for col in 0..3 {
                        let center =
                            at(16. + (col as f32 - 1.) * 9.2, 16. + (row as f32 - 1.) * 11.);
                        p.rect_filled(
                            Rect::from_center_size(center, vec2(6.6, 8.1) * unit),
                            1.1 * unit,
                            color,
                        );
                    }
                }
            }
            Self::Reels => {
                path(
                    &[
                        (16., 1.6),
                        (21., 1.9),
                        (23.6, 2.6),
                        (25.7, 4.),
                        (27.1, 6.1),
                        (27.8, 9.1),
                        (28., 16.),
                        (27.8, 22.9),
                        (27.1, 25.9),
                        (25.7, 28.),
                        (23.6, 29.4),
                        (21., 30.1),
                        (16., 30.4),
                        (11., 30.1),
                        (8.4, 29.4),
                        (6.3, 28.),
                        (4.9, 25.9),
                        (4.2, 22.9),
                        (4., 16.),
                        (4.2, 9.1),
                        (4.9, 6.1),
                        (6.3, 4.),
                        (8.4, 2.6),
                        (11., 1.9),
                    ],
                    true,
                );
                path(
                    &[
                        (12.6, 11.3),
                        (13.1, 10.6),
                        (14., 10.6),
                        (21.3, 15.1),
                        (21.8, 16.),
                        (21.3, 16.9),
                        (14., 21.4),
                        (13.1, 21.4),
                        (12.6, 20.7),
                    ],
                    true,
                );
            }
            Self::Tagged => {
                path(
                    &[
                        (1.9, 24.2),
                        (1.9, 11.6),
                        (2.2, 9.1),
                        (3.2, 7.4),
                        (4.9, 6.3),
                        (7.2, 5.9),
                        (10.5, 5.9),
                        (14.6, 2.1),
                        (15.4, 1.6),
                        (16.6, 1.6),
                        (17.4, 2.1),
                        (21.5, 5.9),
                        (24.8, 5.9),
                        (27.1, 6.3),
                        (28.8, 7.4),
                        (29.8, 9.1),
                        (30.1, 11.6),
                        (30.1, 24.2),
                        (29.8, 26.7),
                        (28.8, 28.5),
                        (27.1, 29.7),
                        (24.6, 30.),
                        (7.4, 30.),
                        (4.9, 29.7),
                        (3.2, 28.5),
                        (2.2, 26.7),
                    ],
                    true,
                );
                p.circle_stroke(at(16., 13.7), 4.35 * unit, stroke);
                path(
                    &[
                        (6.5, 29.6),
                        (6.8, 27.),
                        (7.8, 24.7),
                        (9.5, 22.9),
                        (12.1, 21.6),
                        (16., 21.1),
                        (19.9, 21.6),
                        (22.5, 22.9),
                        (24.2, 24.7),
                        (25.2, 27.),
                        (25.5, 29.6),
                    ],
                    false,
                );
            }
        }
    }

    pub(super) fn empty(self, ui: &Ui, area: Rect, ink: Color32, muted: Color32) {
        let center = area.center();
        let side = (area.width() * 0.12)
            .clamp(29., 47.)
            .min(area.height() * 0.32);
        let title = if self == Self::Tagged {
            "No tagged posts"
        } else {
            "No Reels"
        };
        self.glyph(
            ui.painter(),
            Rect::from_center_size(center - vec2(0., 22.), Vec2::splat(side)),
            ink,
        );
        ui.painter().text(
            center + vec2(0., side * 0.5 - 1.),
            Align2::CENTER_CENTER,
            title,
            font(if area.width() < 170. { 14. } else { 18. }),
            ink,
        );
        if area.height() > 128. {
            ui.painter().text(
                center + vec2(0., side * 0.5 + 22.),
                Align2::CENTER_CENTER,
                "Local preview",
                font(13.),
                muted,
            );
        }
    }
}

pub(super) fn height(width: f32) -> f32 {
    (width * 0.1375).clamp(40., 64.).round()
}

fn segment(bar: Rect, i: usize) -> Rect {
    let w = bar.width() / 3.;
    Rect::from_min_size(bar.min + vec2(i as f32 * w, 0.), vec2(w, bar.height()))
}

pub(super) fn row(
    ui: &mut Ui,
    bar: Rect,
    current: ProfileTab,
    ink: Color32,
    muted: Color32,
) -> Option<ProfileTab> {
    let mut next = None;
    for (i, tab) in ProfileTab::ALL.into_iter().enumerate() {
        let area = segment(bar, i);
        let selected = tab == current;
        let hit = ui.interact(area, ui.scope_id().with(("profile-tab", i)), Sense::click());
        hit.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), selected, tab.label())
        });
        let color = if selected || hit.hovered() || hit.has_focus() {
            ink
        } else {
            muted
        };
        let size = (bar.width() / 15.5).clamp(18., 31.).round();
        tab.glyph(
            ui.painter(),
            Rect::from_center_size(area.center(), Vec2::splat(size)),
            color,
        );
        if selected {
            let dx = area.width() * 0.275;
            let weight = (bar.width() / 160.).clamp(2., 3.).round();
            let y = area.bottom() - weight * 0.5;
            let x = area.center().x;
            ui.painter()
                .line_segment([pos2(x - dx, y), pos2(x + dx, y)], Stroke::new(weight, ink));
        }
        if hit
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tab.label())
            .clicked()
        {
            next = Some(tab);
        }
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn equal_hit_targets_follow_the_three_columns() {
        for w in [165., 320., 390., 460., 480.] {
            let bar = Rect::from_min_size(pos2(0., 0.), vec2(w, height(w)));
            for i in 0..3 {
                let t = segment(bar, i);
                assert!((t.center().x - (i as f32 + 0.5) * w / 3.).abs() < 0.001);
                assert!(t.height() >= 40.);
            }
        }
    }
}
