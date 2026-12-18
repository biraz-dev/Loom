//! Small outline icons, drawn with lines so they stay crisp at any size and
//! need no icon font. Each is designed on a 16×16 grid.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Plus,
    Sidebar,
    Back,
    Forward,
    ChevronRight,
    ChevronDown,
    Check,
    Close,
    More,
    Hash,
    Title,
    Calendar,
    Grid,
    ZoomIn,
    ZoomOut,
    Fit,
    Package,
    Folder,
    Tag,
    Globe,
    Sequence,
    Inbox,
    Unplaced,
    Film,
    Camera,
    Pin,
    Stack,
    Play,
    Pause,
}

/// Paint `icon` centred in `rect` (any size; drawn on a 16-unit grid).
pub fn paint(painter: &Painter, icon: Icon, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height()) / 16.0;
    let o = rect.center() - vec2(8.0, 8.0) * s;
    let p = |x: f32, y: f32| o + vec2(x, y) * s;
    let stroke = Stroke::new((1.5 * s).max(1.0), color);
    let line = |pts: &[(f32, f32)]| {
        painter.add(Shape::line(
            pts.iter().map(|&(x, y)| p(x, y)).collect(),
            stroke,
        ));
    };
    let rrect = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        let pts = rounded_rect_points(Rect::from_min_max(p(x0, y0), p(x1, y1)), r * s, 4);
        painter.add(Shape::closed_line(pts, stroke));
    };

    match icon {
        Icon::Camera => {
            rrect(1.4, 1.4, 14.6, 14.6, 4.0);
            painter.circle_stroke(p(8.0, 8.0), 3.15 * s, stroke);
            painter.circle_filled(p(12.0, 4.1), 0.98 * s, color);
        }
        Icon::Pin => {
            line(&[
                (8., 2.),
                (14., 8.),
                (12., 8.),
                (9., 11.),
                (9., 14.),
                (2., 7.),
                (5., 7.),
                (8., 4.),
                (8., 2.),
            ]);
            line(&[(5.5, 10.5), (1., 15.)]);
        }
        Icon::Stack => {
            rrect(1., 1., 12., 12., 2.);
            line(&[(5., 15.), (13., 15.), (15., 13.), (15., 5.)]);
        }
        Icon::Plus => {
            line(&[(8.0, 3.0), (8.0, 13.0)]);
            line(&[(3.0, 8.0), (13.0, 8.0)]);
        }
        Icon::Sidebar => {
            rrect(2.0, 3.0, 14.0, 13.0, 2.0);
            line(&[(6.5, 3.0), (6.5, 13.0)]);
        }
        Icon::Back => line(&[(10.0, 3.5), (5.5, 8.0), (10.0, 12.5)]),
        Icon::Forward => line(&[(6.0, 3.5), (10.5, 8.0), (6.0, 12.5)]),
        Icon::ChevronRight => line(&[(6.5, 4.5), (10.0, 8.0), (6.5, 11.5)]),
        Icon::ChevronDown => line(&[(4.5, 6.5), (8.0, 10.0), (11.5, 6.5)]),
        Icon::Check => line(&[(3.5, 8.5), (6.5, 11.5), (12.5, 4.5)]),
        Icon::Close => {
            line(&[(4.0, 4.0), (12.0, 12.0)]);
            line(&[(12.0, 4.0), (4.0, 12.0)]);
        }
        Icon::More => {
            for x in [3.5, 8.0, 12.5] {
                painter.circle_filled(p(x, 8.0), 1.3 * s, color);
            }
        }
        Icon::Hash => {
            line(&[(6.5, 2.5), (5.5, 13.5)]);
            line(&[(11.0, 2.5), (10.0, 13.5)]);
            line(&[(3.0, 6.0), (13.5, 6.0)]);
            line(&[(2.5, 10.0), (13.0, 10.0)]);
        }
        Icon::Title => {
            line(&[(3.0, 3.5), (13.0, 3.5)]);
            line(&[(8.0, 3.5), (8.0, 13.0)]);
            line(&[(6.0, 13.0), (10.0, 13.0)]);
        }
        Icon::Calendar => {
            rrect(2.5, 3.5, 13.5, 13.5, 1.5);
            line(&[(2.5, 6.8), (13.5, 6.8)]);
            line(&[(5.5, 2.0), (5.5, 4.8)]);
            line(&[(10.5, 2.0), (10.5, 4.8)]);
        }
        Icon::Grid => {
            rrect(2.5, 2.5, 7.0, 7.0, 1.0);
            rrect(9.0, 2.5, 13.5, 7.0, 1.0);
            rrect(2.5, 9.0, 7.0, 13.5, 1.0);
            rrect(9.0, 9.0, 13.5, 13.5, 1.0);
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            painter.circle_stroke(p(7.0, 7.0), 4.5 * s, stroke);
            line(&[(10.4, 10.4), (13.5, 13.5)]);
            line(&[(5.0, 7.0), (9.0, 7.0)]);
            if icon == Icon::ZoomIn {
                line(&[(7.0, 5.0), (7.0, 9.0)]);
            }
        }
        Icon::Fit => {
            line(&[(2.5, 6.0), (2.5, 2.5), (6.0, 2.5)]);
            line(&[(10.0, 2.5), (13.5, 2.5), (13.5, 6.0)]);
            line(&[(13.5, 10.0), (13.5, 13.5), (10.0, 13.5)]);
            line(&[(6.0, 13.5), (2.5, 13.5), (2.5, 10.0)]);
        }
        Icon::Package => {
            // A box with its lid seam and a label line.
            rrect(2.5, 4.5, 13.5, 13.5, 1.5);
            line(&[(2.5, 7.5), (13.5, 7.5)]);
            line(&[(3.5, 4.5), (5.0, 2.5), (11.0, 2.5), (12.5, 4.5)]);
            line(&[(6.5, 10.5), (9.5, 10.5)]);
        }
        Icon::Folder => {
            line(&[
                (2.5, 4.0),
                (6.5, 4.0),
                (8.0, 5.5),
                (13.5, 5.5),
                (13.5, 13.0),
                (2.5, 13.0),
                (2.5, 4.0),
            ]);
        }
        Icon::Tag => {
            // A luggage label: the rules names hang from.
            line(&[
                (2.5, 2.5),
                (8.5, 2.5),
                (13.5, 7.5),
                (7.5, 13.5),
                (2.5, 8.5),
                (2.5, 2.5),
            ]);
            painter.circle_stroke(p(5.6, 5.6), 1.2 * s, stroke);
        }
        Icon::Globe => {
            painter.circle_stroke(p(8.0, 8.0), 5.8 * s, stroke);
            line(&[(2.2, 8.0), (13.8, 8.0)]);
            // A meridian: two arcs make the globe round.
            let arc = |dir: f32| -> Vec<eframe::egui::Pos2> {
                (0..=12)
                    .map(|i| {
                        let t = std::f32::consts::PI * (i as f32 / 12.0 - 0.5);
                        p(8.0 + dir * 2.6 * t.cos(), 8.0 + 5.8 * t.sin())
                    })
                    .collect()
            };
            painter.add(Shape::line(arc(1.0), stroke));
            painter.add(Shape::line(arc(-1.0), stroke));
        }
        Icon::Sequence => rrect(4.0, 2.5, 12.0, 13.5, 1.5),
        Icon::Inbox => {
            line(&[
                (2.5, 9.0),
                (4.2, 3.5),
                (11.8, 3.5),
                (13.5, 9.0),
                (13.5, 13.0),
                (2.5, 13.0),
                (2.5, 9.0),
            ]);
            line(&[
                (2.5, 9.0),
                (5.5, 9.0),
                (6.5, 10.8),
                (9.5, 10.8),
                (10.5, 9.0),
                (13.5, 9.0),
            ]);
        }
        Icon::Unplaced => {
            let mut pts =
                rounded_rect_points(Rect::from_min_max(p(2.5, 2.5), p(13.5, 13.5)), 2.0 * s, 4);
            pts.push(pts[0]);
            painter.extend(Shape::dashed_line(&pts, stroke, 2.2 * s, 1.8 * s));
        }
        Icon::Film => {
            // A frame with a play mark: a video.
            rrect(2.0, 3.5, 14.0, 12.5, 2.0);
            painter.add(Shape::closed_line(
                vec![p(6.8, 5.9), p(10.4, 8.0), p(6.8, 10.1)],
                stroke,
            ));
        }
        Icon::Play => {
            painter.add(Shape::closed_line(
                vec![p(5.0, 3.5), p(12.5, 8.0), p(5.0, 12.5)],
                stroke,
            ));
        }
        Icon::Pause => {
            line(&[(5.5, 3.5), (5.5, 12.5)]);
            line(&[(10.5, 3.5), (10.5, 12.5)]);
        }
    }
}

/// Outline of a rounded rectangle, clockwise from the top-left corner, with
/// `segments` straight pieces per corner.
pub fn rounded_rect_points(rect: Rect, radius: f32, segments: usize) -> Vec<Pos2> {
    let r = radius
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0)
        .max(0.0);
    let corners = [
        (pos2(rect.min.x + r, rect.min.y + r), 180.0_f32),
        (pos2(rect.max.x - r, rect.min.y + r), 270.0),
        (pos2(rect.max.x - r, rect.max.y - r), 0.0),
        (pos2(rect.min.x + r, rect.max.y - r), 90.0),
    ];
    let mut pts = Vec::with_capacity(4 * (segments + 1));
    for (c, start) in corners {
        for i in 0..=segments {
            let a = (start + 90.0 * i as f32 / segments as f32).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * r);
        }
    }
    pts
}
