//! The marquee describes a single crop split into equal cells. A post
//! references the shared master, so a library rename cannot leave stale
//! derivatives behind. Coordinates are row-major in *profile* order.
use super::{Plan, Post, Section, valid_file};

pub const SIDE: usize = 3;
pub const CELLS: usize = SIDE * SIDE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub focus: [u8; 2],
    /// Percent of the initial crop magnification.
    pub zoom: u16,
}
impl Default for Frame {
    fn default() -> Self {
        Self {
            focus: [50, 50],
            zoom: 100,
        }
    }
}
impl Frame {
    pub fn valid(self) -> bool {
        (100..=300).contains(&self.zoom) && self.focus.iter().all(|n| *n <= 100)
    }
    /// Normalized source coordinates for the whole 3:4 sheet, before
    /// dividing it. Quantization to actual pixels happens once at export.
    pub fn bounds(self, aspect: f64) -> [f64; 4] {
        let scale = 100. / self.zoom as f64;
        let w = scale * (0.75 / aspect).min(1.);
        let h = scale * (aspect / 0.75).min(1.);
        [
            (1. - w) * self.focus[0] as f64 / 100.,
            (1. - h) * self.focus[1] as f64 / 100.,
            w,
            h,
        ]
    }
    pub fn tile(self, aspect: f64, cell: usize) -> [f64; 4] {
        let [x, y, w, h] = self.bounds(aspect);
        let (tw, th) = (w / SIDE as f64, h / SIDE as f64);
        [
            x + tw * (cell % SIDE) as f64,
            y + th * (cell / SIDE) as f64,
            tw,
            th,
        ]
    }
}

/// Each carousel uses the same set of cropped designs. A full work, when
/// present, is identified by position. Its filename may also be a design.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    pub group: u64,
    pub cell: u8,
    pub frames: Vec<Frame>,
    pub works_first: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Design {
    pub image: String,
    pub frame: Frame,
}
impl Design {
    pub fn new(image: impl Into<String>) -> Self {
        Self {
            image: image.into(),
            frame: Frame::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cover {
    Design(usize),
    Works,
}
impl Default for Cover {
    fn default() -> Self {
        Self::Design(0)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marquee {
    /// Order of the mosaics within each carousel, ignoring the whole work.
    pub designs: Vec<Design>,
    pub projects: [String; CELLS],
    pub works_first: bool,
}

impl Marquee {
    /// One whole work at each position and nine complete 3 × 3 designs.
    pub fn nine(pictures: [String; CELLS]) -> Self {
        Self {
            designs: pictures.iter().map(Design::new).collect(),
            projects: pictures,
            works_first: true,
        }
    }

    pub fn cover(&self) -> Cover {
        if self.works_first {
            Cover::Works
        } else {
            Cover::Design(0)
        }
    }
    pub fn project_count(&self) -> usize {
        self.projects.iter().filter(|s| !s.is_empty()).count()
    }
    pub fn largest(&self) -> usize {
        self.designs.len() + usize::from(self.project_count() > 0)
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.designs.is_empty() {
            return Err("Choose a design for the marquee.".into());
        }
        if self.largest() > super::MAX_SLIDES {
            return Err("Instagram allows 20 slides. A whole work takes one spot.".into());
        }
        if self
            .designs
            .iter()
            .any(|d| !valid_file(&d.image) || !d.frame.valid())
        {
            return Err("Check each design and crop.".into());
        }
        if self
            .projects
            .iter()
            .any(|s| !s.is_empty() && !valid_file(s))
        {
            return Err("Check each project image.".into());
        }
        if self.works_first && self.project_count() != CELLS {
            return Err(
                "Choose a complete work for all nine positions before showing them first.".into(),
            );
        }
        Ok(())
    }

    /// Move the requested design to the front, leaving other designs in
    /// their relative order. Each whole work stays first or second.
    pub fn present(&mut self, cover: Cover) -> Result<(), String> {
        match cover {
            Cover::Works if self.project_count() != CELLS => {
                return Err("Choose all nine project photos first.".into());
            }
            Cover::Works => self.works_first = true,
            Cover::Design(i) => {
                let Some(range) = self.designs.get_mut(..=i) else {
                    return Err("That design is not among the original slides.".into());
                };
                range.rotate_right(1);
                self.works_first = false;
            }
        }
        Ok(())
    }

    /// Position in an actual carousel, zero based. A partly assembled
    /// project row can give different positions in different posts.
    pub fn slide(&self, cover: Cover, cell: usize) -> Option<usize> {
        let project = !self.projects.get(cell)?.is_empty();
        match cover {
            Cover::Works => project.then_some(usize::from(!self.works_first)),
            Cover::Design(i) if i < self.designs.len() => {
                Some(i + usize::from(project && (i > 0 || self.works_first)))
            }
            _ => None,
        }
    }

    pub fn photos(&self, cell: usize) -> Vec<(&str, Option<Frame>)> {
        let mut photos: Vec<_> = self
            .designs
            .iter()
            .map(|d| (d.image.as_str(), Some(d.frame)))
            .collect();
        if let Some(i) = self.slide(Cover::Works, cell) {
            photos.insert(i.min(photos.len()), (&self.projects[cell], None));
        }
        photos
    }

    fn slides(&self, cell: usize) -> Vec<String> {
        self.photos(cell)
            .iter()
            .map(|(s, _)| s.to_string())
            .collect()
    }
    fn tile(&self, group: u64, cell: usize) -> Tile {
        Tile {
            group,
            cell: cell as u8,
            frames: self.designs.iter().map(|d| d.frame).collect(),
            works_first: self.works_first,
        }
    }
    pub fn follow(&mut self, renames: &std::collections::HashMap<String, String>) {
        for name in self
            .designs
            .iter_mut()
            .map(|d| &mut d.image)
            .chain(self.projects.iter_mut())
        {
            if let Some(new) = renames.get(name) {
                name.clone_from(new)
            }
        }
    }
}

impl Post {
    pub fn frame_for(&self, slide: usize) -> Option<(Frame, u8)> {
        if self.video.is_some() {
            return self.reel_cell.filter(|_| slide == 0);
        }
        let t = self.tile.as_ref()?;
        let offset = match self.project_index() {
            Some(i) if i == slide => return None,
            Some(i) if i < slide => 1,
            _ => 0,
        };
        Some((*t.frames.get(slide - offset)?, t.cell))
    }
    pub fn project_index(&self) -> Option<usize> {
        let t = self.tile.as_ref()?;
        (self.pictures.len() == t.frames.len() + 1).then_some(usize::from(!t.works_first))
    }
    pub fn project(&self) -> Option<&str> {
        self.pictures.get(self.project_index()?).map(String::as_str)
    }
    pub fn in_tab(&self, reels: bool) -> bool {
        if reels {
            self.video.is_some()
        } else {
            !self.reels_only
        }
    }
}

impl Plan {
    /// These are new, distinct films. Only the outgoing cover is split from
    /// one master. Existing carousels are never copied into this sequence.
    pub fn add_reel_series(
        &mut self,
        poster: &str,
        frame: Frame,
        films: &[String],
    ) -> Result<u64, String> {
        if !valid_file(poster) || !frame.valid() {
            return Err("Choose a picture and crop first.".into());
        }
        if films.len() != CELLS
            || films.iter().any(|f| !super::valid_video(f))
            || films.iter().collect::<std::collections::HashSet<_>>().len() != CELLS
        {
            return Err("Choose nine different MP4 or MOV files in release order.".into());
        }
        if self
            .profile_at(usize::MAX)
            .filter_map(|p| p.video.as_ref())
            .any(|f| films.contains(f))
        {
            return Err("A film is already in this plan. Choose nine new films.".into());
        }
        let first = self.last_id + 1;
        for (n, video) in films.iter().enumerate() {
            let mut post = self.new_post(vec![poster.to_string()], Some(video.clone()));
            post.reel_cell = Some((frame, (CELLS - 1 - n) as u8));
            post.reels_only = true;
            self.queue.push(post)
        }
        self.poster = Some((poster.to_string(), frame));
        Ok(first)
    }

    /// A crop can be applied to the series only while every film is
    /// still planned. Each Reel is otherwise free to move off the grid.
    pub fn complete_reels(&self, first: u64) -> bool {
        let Some((Section::Queue, start)) = self.locate(first) else {
            return false;
        };
        let Some(run) = self.queue.get(start..start + CELLS) else {
            return false;
        };
        let Some((frame, _)) = run[0].reel_cell else {
            return false;
        };
        run.iter().enumerate().all(|(i, p)| {
            p.id == first + i as u64
                && p.cover() == run[0].cover()
                && p.reel_cell == Some((frame, (CELLS - 1 - i) as u8))
        })
    }

    pub fn draft_reels(&self, source: &str) -> Option<u64> {
        self.queue
            .iter()
            .rev()
            .find(|p| {
                p.cover() == source
                    && matches!(p.reel_cell, Some((_, 8)))
                    && self.complete_reels(p.id)
            })
            .map(|p| p.id)
    }

    pub fn apply_reel_crop(&mut self, first: u64) -> Result<(), String> {
        if !self.complete_reels(first) {
            return Err("Only a complete, unpublished series can be reframed.".into());
        }
        let (_, start) = self.locate(first).unwrap();
        let Some((source, frame)) = &self.poster else {
            return Err("Choose a cover image.".into());
        };
        if !valid_file(source) || !frame.valid() {
            return Err("Check the crop.".into());
        }
        for (i, p) in self.queue[start..start + CELLS].iter_mut().enumerate() {
            p.pictures[0].clone_from(source);
            p.reel_cell = Some((*frame, (CELLS - 1 - i) as u8));
        }
        Ok(())
    }

    /// Find the topmost portfolio in a complete profile preview.
    pub fn featured_marquee(&self) -> Option<u64> {
        self.profile_at(usize::MAX)
            .find_map(|p| p.tile.as_ref().map(|t| t.group))
    }

    /// Preserve IDs, the position of the run, disclosure and per-project
    /// crops when editing a draft. Current work is never republished here.
    pub fn set_marquee(&mut self, sheet: &Marquee, edit: Option<u64>) -> Result<u64, String> {
        sheet.validate()?;
        if let Some(group) = edit {
            let (section, _) = self.marquee(group)?;
            if section != Section::Queue {
                return Err("The covers on a published carousel can only be reordered from its existing slides.".into());
            }
            self.write_marquee(section, group, sheet);
            return Ok(group);
        }
        if self
            .profile_at(usize::MAX)
            .filter_map(|p| p.tile.as_ref())
            .filter(|t| t.cell == 0)
            .any(|t| {
                self.marquee(t.group).is_ok_and(|(_, existing)| {
                    existing.projects == sheet.projects
                        && existing.designs.len() == sheet.designs.len()
                        && sheet.designs.iter().all(|d| existing.designs.contains(d))
                })
            })
        {
            return Err("That marquee is already in the plan. Select its tiles in Posts.".into());
        }
        let group = self.last_id + 1;
        for cell in (0..CELLS).rev() {
            let mut post = self.new_post(sheet.slides(cell), None);
            post.tile = Some(sheet.tile(group, cell));
            self.queue.push(post);
        }
        Ok(group)
    }

    fn write_marquee(&mut self, section: Section, group: u64, sheet: &Marquee) {
        for p in self.posts_mut(section) {
            if let Some(t) = &p.tile
                && t.group == group
            {
                let cell = t.cell as usize;
                if p.project().unwrap_or("") != sheet.projects[cell] {
                    p.focus = [50; 2]
                }
                p.pictures = sheet.slides(cell);
                p.tile = Some(sheet.tile(group, cell));
            }
        }
    }

    /// Validate the nine references as a single run in one section.
    pub fn marquee(&self, group: u64) -> Result<(Section, Marquee), String> {
        let bad = || "All nine tiles must use the same designs in the same order.".to_string();
        let (section, _) = self.locate(group).ok_or_else(bad)?;
        if section == Section::Pins {
            return Err(bad());
        }
        let list = self.posts(section);
        let start = list
            .iter()
            .position(|post| post.tile.as_ref().is_some_and(|t| t.group == group))
            .ok_or_else(bad)?;
        let posts = list.get(start..start + CELLS).ok_or_else(bad)?;
        let first = &posts[0];
        let t = first.tile.as_ref().ok_or_else(bad)?;
        let mut sheet = Marquee {
            works_first: t.works_first,
            ..Default::default()
        };
        for (slide, image) in first.pictures.iter().enumerate() {
            if let Some((frame, _)) = first.frame_for(slide) {
                sheet.designs.push(Design {
                    image: image.clone(),
                    frame,
                });
            }
        }
        for (i, p) in posts.iter().enumerate() {
            let cell = if section == Section::Queue {
                CELLS - 1 - i
            } else {
                i
            };
            if p.video.is_some()
                || p.tile.as_ref() != Some(&sheet.tile(group, cell))
                || p.id != group + (CELLS - 1 - cell) as u64
            {
                return Err(bad());
            }
            if let Some(project) = p.project() {
                sheet.projects[cell] = project.into()
            }
            if p.pictures != sheet.slides(cell) {
                return Err(bad());
            }
        }
        sheet.validate()?;
        Ok((section, sheet))
    }

    /// Can only reorder previously included media. Never adds a post.
    pub fn present_marquee(&mut self, group: u64, cover: Cover) -> Result<(), String> {
        let (section, mut sheet) = self.marquee(group)?;
        sheet.present(cover)?;
        self.write_marquee(section, group, &sheet);
        Ok(())
    }

    pub fn remove_marquee(&mut self, group: u64) -> Result<(), String> {
        let (section, _) = self.marquee(group)?;
        self.posts_mut(section)
            .retain(|p| p.tile.as_ref().is_none_or(|t| t.group != group));
        Ok(())
    }

    /// A finished run belongs to the current profile as one whole block.
    pub(super) fn transfer_marquee(&mut self, group: u64, to: Section) -> Result<(), String> {
        let (from, _) = self.marquee(group)?;
        if from == to {
            return Ok(());
        }
        if to != Section::Current {
            return Err("The marquee stays together. Pin a single post outside this set.".into());
        }
        let index = self.queue.iter().position(|p| p.id == group).unwrap();
        let moved: Vec<_> = self.queue.drain(index..index + CELLS).rev().collect();
        self.current.splice(0..0, moved);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sheet() -> Marquee {
        Marquee {
            designs: vec![
                Design {
                    image: "opening.jpg".into(),
                    frame: Frame {
                        focus: [2, 91],
                        zoom: 113,
                    },
                },
                Design {
                    image: "season.jpg".into(),
                    frame: Frame {
                        focus: [80, 90],
                        zoom: 242,
                    },
                },
            ],
            works_first: false,
            projects: std::array::from_fn(|i| format!("project {i}.jpg")),
        }
    }
    fn films() -> [String; CELLS] {
        std::array::from_fn(|i| format!("study {i}.mp4"))
    }
    fn grid(plan: &Plan, n: usize) -> Vec<u64> {
        plan.profile_at(n)
            .filter(|post| post.in_tab(false))
            .map(|p| p.id)
            .collect()
    }
    fn round_trip(plan: &Plan) {
        assert_eq!(Plan::parse(&plan.to_text()).unwrap(), *plan)
    }
    #[test]
    fn nine_works_can_rotate_through_every_design_without_republishing() {
        let files: [String; 9] = std::array::from_fn(|i| format!("work{i}.jpg"));
        let mut sheet = Marquee::nine(files.clone());
        for (i, design) in sheet.designs.iter_mut().enumerate() {
            design.frame.zoom += i as u16;
        }
        let mut plan = Plan::default();
        let group = plan.set_marquee(&sheet, None).unwrap();
        assert_eq!(plan.queue().len(), CELLS);
        for (n, p) in plan.queue().iter().enumerate() {
            assert_eq!(p.pictures.len(), 10);
            assert_eq!(p.cover(), files[8 - n]);
            assert_eq!(p.frame_for(0), None);
            assert_eq!(p.frame_for(1), Some((Frame::default(), (8 - n) as u8)));
        }
        plan.transfer(group, Section::Current).unwrap();
        let ids = grid(&plan, 0);
        let original = plan.clone();
        for name in &files {
            let (_, previous) = plan.marquee(group).unwrap();
            let index = previous
                .designs
                .iter()
                .position(|d| d.image == *name)
                .unwrap();
            let next = Cover::Design(index);
            let expected: Vec<_> = (0..CELLS)
                .map(|i| {
                    let mut order = previous.slides(i);
                    let design = order.remove(previous.slide(next, i).unwrap());
                    order.insert(0, design);
                    if !previous.works_first && index > 0 {
                        order.swap(1, 2)
                    }
                    order
                })
                .collect();
            plan.present_marquee(group, next).unwrap();
            for (i, p) in plan.posts(Section::Current).iter().enumerate() {
                assert_eq!(p.cover(), name);
                assert_eq!(p.pictures, expected[i]);
                assert_eq!(p.project_index(), Some(1));
                assert_eq!(p.project(), Some(files[i].as_str()));
                assert_eq!(p.frame_for(1), None);
                assert_eq!(
                    p.frame_for(0).unwrap().0.zoom,
                    100 + files.iter().position(|f| f == name).unwrap() as u16
                );
                assert_eq!(p.frame_for(10), None);
            }
            assert_eq!(grid(&plan, 0), ids);
            assert!(plan.queue().is_empty());
            round_trip(&plan);
        }
        plan.present_marquee(group, Cover::Works).unwrap();
        for (a, b) in original
            .posts(Section::Current)
            .iter()
            .zip(plan.posts(Section::Current))
        {
            assert_eq!(a.cover(), b.cover());
            assert_eq!(b.frame_for(0), None);
            let sorted = |p: &Post| {
                let mut files = p.pictures.clone();
                files.sort();
                files
            };
            assert_eq!(sorted(a), sorted(b));
        }
        let before = plan.clone();
        assert!(plan.present_marquee(group, Cover::Design(9)).is_err());
        assert!(plan.set_marquee(&sheet, None).is_err());
        assert_eq!(plan, before);
        round_trip(&plan);
        let second = Marquee::nine(std::array::from_fn(|i| format!("new{i}.jpg")));
        let next = plan.set_marquee(&second, None).unwrap();
        assert_eq!(plan.queue().len(), 9);
        assert_eq!(plan.posts(Section::Current), before.posts(Section::Current));
        plan.transfer(next, Section::Current).unwrap();
        assert_eq!(plan.featured_marquee(), Some(next));
        assert_eq!(
            &plan.posts(Section::Current)[9..],
            before.posts(Section::Current)
        );
        round_trip(&plan)
    }

    #[test]
    fn new_and_legacy_plans_validate_all_crops_and_slide_limits() {
        let mut plan = Plan::default();
        let mut sheet = Marquee::nine(std::array::from_fn(|i| format!("{i}.jpg")));
        sheet
            .designs
            .extend((9..19).map(|i| Design::new(format!("{i}.jpg"))));
        let group = plan.set_marquee(&sheet, None).unwrap();
        assert_eq!(plan.queue()[0].pictures.len(), 20);
        round_trip(&plan);
        let text = plan.to_text();
        for damaged in [
            text.replacen("instagram | 3", "instagram | 2", 1),
            text.replacen(" | works |", " | design |", 1),
            text.replacen("50,50,100", "50,50,99", 1),
            text.replacen("50,50,100", "50,50,110", 1),
            text.replacen(" | 50,50,100", "", 1),
            text.replacen(" | 18.jpg", "", 1),
        ] {
            assert_ne!(damaged, text);
            assert!(Plan::parse(&damaged).is_err());
        }
        sheet.designs.push(Design::new("20.jpg"));
        assert!(plan.set_marquee(&sheet, Some(group)).is_err());
        assert_eq!(plan.to_text(), text);
        sheet.projects = Default::default();
        assert!(sheet.validate().is_err());
        sheet.works_first = false;
        plan.set_marquee(&sheet, Some(group)).unwrap();
        assert_eq!(plan.queue()[0].pictures.len(), 20);
        assert!(plan.present_marquee(group, Cover::Works).is_err());
        round_trip(&plan)
    }

    #[test]
    fn one_crop_has_shared_edges_for_every_aspect_and_zoom() {
        let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-10, "{a} vs {b}");
        for aspect in [0.21, 0.5625, 0.75, 1., 1.7777, 5.4] {
            for zoom in [100, 147, 300] {
                for focus in [[0, 0], [50, 50], [15, 67], [100, 100]] {
                    let frame = Frame { focus, zoom };
                    let [x, y, w, h] = frame.bounds(aspect);
                    assert!(x >= 0. && y >= 0. && x + w <= 1.000000001 && y + h <= 1.000000001);
                    close(w / h * aspect, 0.75);
                    close(frame.tile(aspect, 0)[0], x);
                    close(frame.tile(aspect, 0)[1], y);
                    for cell in 0..CELLS {
                        let [tx, ty, tw, th] = frame.tile(aspect, cell);
                        if cell % 3 < 2 {
                            close(tx + tw, frame.tile(aspect, cell + 1)[0])
                        } else {
                            close(tx + tw, x + w)
                        }
                        if cell < 6 {
                            close(ty + th, frame.tile(aspect, cell + 3)[1])
                        } else {
                            close(ty + th, y + h)
                        }
                    }
                }
            }
        }
        assert_eq!(Frame::default().bounds(0.75), [0., 0., 1., 1.]);
        assert!(
            !Frame {
                focus: [101, 80],
                zoom: 100
            }
            .valid()
        );
        assert!(
            !Frame {
                focus: [0, 0],
                zoom: 301
            }
            .valid()
        );
    }
    #[test]
    fn reverse_release_whole_transfer_and_public_slide_swap_preserve_portfolio() {
        let mut plan = Plan::default();
        plan.assign(&["before.jpg".into()], Section::Current);
        let mut s = sheet();
        let first = plan.set_marquee(&s, None).unwrap();
        assert_eq!(plan.featured_marquee(), Some(first));
        assert_eq!(plan.queue().len(), 9);
        assert_eq!(plan.queue()[0].tile.as_ref().unwrap().cell, 8);
        assert_eq!(plan.queue()[8].tile.as_ref().unwrap().cell, 0);
        plan.get_mut(first + 3).unwrap().focus = [12, 42];
        plan.get_mut(first + 3).unwrap().ai_label = true;
        s.designs[0].frame.zoom = 211;
        assert_eq!(plan.set_marquee(&s, Some(first)).unwrap(), first);
        assert_eq!(plan.queue().len(), 9);
        assert_eq!(plan.queue()[3].focus, [12, 42]);
        assert!(plan.queue()[3].ai_label);
        assert_eq!(plan.marquee(first).unwrap(), (Section::Queue, s.clone()));
        assert!(!plan.move_to(first, first + 5));
        assert!(plan.transfer(first, Section::Pins).is_err());
        assert!(plan.remove(first).is_none());
        assert!(plan.set_marquee(&s, None).is_err());
        round_trip(&plan);
        let before = grid(&plan, 9);
        plan.transfer(first + 4, Section::Current).unwrap();
        assert_eq!(before, grid(&plan, 0));
        assert!(plan.queue().is_empty());
        assert!(plan.transfer(first, Section::Queue).is_err());
        assert!(plan.set_marquee(&sheet(), Some(first)).is_err());
        plan.present_marquee(first, Cover::Design(1)).unwrap();
        s.present(Cover::Design(1)).unwrap();
        assert_eq!(plan.marquee(first).unwrap(), (Section::Current, s.clone()));
        assert_eq!(grid(&plan, 0), before);
        assert!(plan.queue().is_empty());
        for (i, p) in plan.profile_at(0).take(CELLS).enumerate() {
            assert_eq!(p.project(), Some(s.projects[i].as_str()));
            assert_eq!(p.frame_for(0), Some((s.designs[0].frame, i as u8)));
            assert_eq!(p.frame_for(1), None);
            assert_eq!(p.frame_for(2), Some((s.designs[1].frame, i as u8)));
            assert_eq!(p.cover(), "season.jpg");
        }
        round_trip(&plan);
        plan.remove_marquee(first).unwrap();
        assert_eq!(plan.posts(Section::Current).len(), 1);
    }
    #[test]
    fn photo_only_and_partly_filled_sets_reconstruct_without_imaginary_slides() {
        let mut plan = Plan::default();
        let mut s = Marquee {
            designs: vec![Design::new("one.png")],
            ..Default::default()
        };
        let id = plan.set_marquee(&s, None).unwrap();
        assert!(
            plan.queue()
                .iter()
                .all(|p| p.kind() == "Photo" && p.project().is_none())
        );
        assert!(plan.present_marquee(id, Cover::Design(1)).is_err());
        round_trip(&plan);
        s.projects[4] = "center.png".into();
        s.designs.push(Design::new("two.png"));
        plan.set_marquee(&s, Some(id)).unwrap();
        assert_eq!(plan.queue()[4].project(), Some("center.png"));
        assert_eq!(plan.queue()[3].project(), None);
        assert_eq!(plan.queue()[3].frame_for(1), Some((Frame::default(), 5)));
        round_trip(&plan);
        let map = std::collections::HashMap::from([
            ("one.png".into(), "moved.jpg".into()),
            ("center.png".into(), "artist.jpg".into()),
        ]);
        s.follow(&map);
        assert!(plan.follow(&map));
        assert_eq!(plan.marquee(id).unwrap().1, s);
    }
    #[test]
    fn reject_incomplete_duplicate_or_misplaced_tiles() {
        let mut plan = Plan::default();
        plan.set_marquee(&sheet(), None).unwrap();
        let text = plan.to_text();
        let tile = text.lines().find(|l| l.starts_with("tile")).unwrap();
        for damaged in [
            text.replacen(tile, "", 1),
            text.replacen(tile, &format!("{tile}\n{tile}"), 1),
            text.replacen("opening.jpg", "another.jpg", 1),
            text.replacen("2,91,113", "2,200,113", 1),
            text.replacen("2,91,113", "2,91,99", 1),
            text.replacen("2,91,113", "2,91,112", 1),
            text.replacen("instagram | 2", "instagram | 1", 1),
        ] {
            assert_ne!(damaged, text);
            assert!(Plan::parse(&damaged).is_err());
        }
    }

    #[test]
    fn daily_reels_leave_every_pinned_and_portfolio_position_in_place() {
        let mut plan = Plan::default();
        let first = plan.set_marquee(&sheet(), None).unwrap();
        plan.transfer(first, Section::Current).unwrap();
        for key in ["E", "Ro", "L"] {
            let id = plan
                .add_reel(&format!("{key}.jpg"), &format!("{key}.mov"))
                .unwrap();
            plan.transfer(id, Section::Pins).unwrap()
        }
        let original = grid(&plan, 0);
        assert_eq!(original.len(), 12);
        let videos = films();
        let id = plan
            .add_reel_series("edition.jpg", Frame::default(), &videos)
            .unwrap();
        for n in 0..=CELLS {
            assert_eq!(grid(&plan, n), original);
            assert_eq!(plan.profile_at(n).filter(|p| p.in_tab(true)).count(), 3 + n);
        }
        assert_eq!(plan.queue().len(), 9);
        assert_eq!(plan.draft_reels("edition.jpg"), Some(id));
        assert!(!plan.move_to(id, id + 4));
        let zoom = Frame {
            focus: [34, 40],
            zoom: 150,
        };
        plan.poster = Some(("edition.jpg".into(), zoom));
        plan.apply_reel_crop(id).unwrap();
        for (i, p) in plan.queue().iter().enumerate() {
            assert_eq!(p.frame_for(0), Some((zoom, (8 - i) as u8)));
            assert_eq!(p.video.as_ref(), Some(&videos[i]));
            assert_eq!(p.pictures, ["edition.jpg"]);
            assert!(p.reels_only)
        }
        round_trip(&plan);
        plan.transfer(id, Section::Current).unwrap();
        assert!(plan.apply_reel_crop(id).is_err());
        assert!(plan.transfer(id, Section::Queue).is_err());
        assert_eq!(grid(&plan, 9), original);
        for i in 1..9 {
            plan.transfer(id + i, Section::Current).unwrap()
        }
        assert!(plan.queue().is_empty());
        for i in 0..9 {
            plan.get_mut(id + i).unwrap().reels_only = false
        }
        let visible = grid(&plan, 0);
        assert_eq!(visible.len(), 21);
        assert_eq!(&visible[..3], &original[..3]);
        assert_eq!(&visible[12..], &original[3..]);
        assert_eq!(&visible[3..12], &(id..id + 9).rev().collect::<Vec<_>>());
        assert!(plan.queue().is_empty());
        round_trip(&plan)
    }

    #[test]
    fn adding_footage_is_atomic_and_cannot_recycle_an_existing_film() {
        let mut plan = Plan::default();
        let crop = Frame::default();
        let mut videos = films();
        for n in 0..9 {
            assert!(plan.add_reel_series("f.jpg", crop, &videos[..n]).is_err())
        }
        videos[8] = videos[0].clone();
        assert!(plan.add_reel_series("f.jpg", crop, &videos).is_err());
        assert_eq!(plan, Plan::default());
        plan.new_reels_only = true;
        let id = plan.add_reel("cover.jpg", &films()[7]).unwrap();
        assert!(plan.get(id).unwrap().reels_only);
        plan.transfer(id, Section::Pins).unwrap();
        assert!(!plan.get(id).unwrap().reels_only);
        let old = plan.clone();
        assert!(plan.add_reel_series("f.jpg", crop, &films()).is_err());
        assert_eq!(plan, old);
        round_trip(&plan);
    }
}
