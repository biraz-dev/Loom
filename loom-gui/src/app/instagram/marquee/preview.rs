//! Interactions on the profile grid. Convert one tile's drag into normalized
//! movement across the full three-column master, including its two gutters.
use super::Editor;
use crate::{images::Images, theme::TEXT, widgets::font};
use eframe::egui::{Align2, Color32, Rect, Ui, Vec2, vec2};
use loom_core::instagram::{CELLS, Frame, SIDE, Section};

fn pan(frame: Frame, origin: [u8; 2], amount: Vec2, aspect: f32) -> Frame {
    let [_, _, w, h] = frame.bounds(aspect as f64);
    let focus = std::array::from_fn(|k| {
        let unit = [w, h][k];
        if unit > 0.999999 {
            return origin[k];
        }
        (origin[k] as f64 - amount[k] as f64 * unit * 100. / (1. - unit))
            .round()
            .clamp(0., 100.) as u8
    });
    Frame { focus, ..frame }
}

impl Editor {
    pub(in crate::app::instagram) fn drag_crop(
        &mut self,
        id: u64,
        press: bool,
        delta: Vec2,
        tile: Vec2,
        images: &Images,
    ) {
        let Some(post) = self.plan.get(id) else {
            return;
        };
        let Some((frame, _)) = post.frame_for(0) else {
            return;
        };
        let Some(t) = post.tile.as_ref() else { return };
        if !matches!(self.plan.locate(id), Some((Section::Queue, _))) {
            return;
        }
        let aspect = images.aspect(post.cover());
        let group = t.group;
        self.focus_group(Some(group));
        if press {
            self.view.cut.drag_origin = frame.focus;
        }
        let dimensions = tile * SIDE as f32 + Vec2::splat(2. * (SIDE - 1) as f32);
        let crop = pan(frame, self.view.cut.drag_origin, delta / dimensions, aspect);
        if crop != frame {
            self.set_frame(crop);
        }
    }

    pub(in crate::app::instagram) fn release_number(
        &self,
        ui: &Ui,
        r: Rect,
        group: u64,
        cell: usize,
    ) {
        if self.view.cut.numbers && self.view.cut.group == Some(group) {
            let center = r.left_bottom() + vec2(19., -19.);
            ui.painter()
                .circle_filled(center, 12., Color32::from_black_alpha(205));
            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                (CELLS - cell).to_string(),
                font(13.),
                TEXT,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dragging_a_crop_is_clamped_to_real_pixels() {
        let base = Frame::default();
        assert_eq!(pan(base, [50; 2], vec2(0.7, 0.4), 0.75), base);
        assert_eq!(pan(base, [50; 2], vec2(-4., 5.), 1.6).focus, [100, 50]);
        let zoom = Frame { zoom: 200, ..base };
        assert_eq!(pan(zoom, [50; 2], vec2(0.2, -0.1), 0.75).focus, [30, 60]);
    }
}
