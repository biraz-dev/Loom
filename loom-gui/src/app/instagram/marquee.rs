//! One live profile. Editing a marquee writes the same nine posts that
//! the grid, carousel viewer and exports read. No detached sheet is kept.
mod exhibition;
mod preview;
mod tools;

use super::{Editor, ProfileTab};
use loom_core::instagram::{CELLS, Cover, Design, Frame, MAX_SLIDES, Marquee, Section};

/// A picker has one destination. Its selection never becomes a separate plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    Portfolio,
    Design(Option<usize>),
    Project(u64),
    Avatar,
    Highlight,
    ReelCover(u64),
}

#[derive(Default)]
pub(super) struct Studio {
    pub(super) group: Option<u64>,
    // Indices only. Keep thumbnails still while the canonical slide order changes.
    strip: Vec<usize>,
    pub(super) numbers: bool,
    drag_origin: [u8; 2],
    pub(super) export: Option<(String, Frame, bool)>,
    pub(super) albums: bool,
}

impl Editor {
    pub(super) fn focus_group(&mut self, group: Option<u64>) {
        if self.view.cut.group != group {
            self.view.cut.group = group;
            self.view.cut.strip.clear();
            self.view.cut.numbers = false;
        }
    }

    fn active_sheet(&self) -> Option<(Section, Marquee)> {
        self.plan.marquee(self.view.cut.group?).ok()
    }

    fn write_sheet(&mut self, sheet: &Marquee, group: Option<u64>) -> Result<(), String> {
        let id = self.plan.set_marquee(sheet, group)?;
        self.focus_group(Some(id));
        self.update();
        Ok(())
    }

    fn edit_sheet(&mut self, edit: impl FnOnce(&mut Marquee)) -> Result<(), String> {
        let (Section::Queue, mut sheet) =
            self.active_sheet().ok_or("Choose your portfolio first.")?
        else {
            return Err(
                "This set is on the profile. Only its existing slides are available.".into(),
            );
        };
        edit(&mut sheet);
        self.write_sheet(&sheet, self.view.cut.group)
    }

    fn start_portfolio(&mut self, names: &[String]) -> Result<(), String> {
        let sheet = match names.len() {
            1 => Marquee {
                designs: vec![Design::new(&names[0])],
                ..Marquee::default()
            },
            CELLS => Marquee::nine(std::array::from_fn(|i| names[i].clone())),
            n if n == CELLS + 1 => Marquee {
                designs: vec![Design::new(&names[0])],
                projects: std::array::from_fn(|i| names[i + 1].clone()),
                works_first: false,
            },
            _ => return Err("Choose one photograph to cut or nine works in reading order.".into()),
        };
        self.write_sheet(&sheet, None)?;
        self.show_tab(ProfileTab::Posts);
        self.view.focus_grid = true;
        Ok(())
    }

    /// Existing posts may switch only between slides they already contain.
    /// No transfer to the queue occurs when changing their opening image.
    fn present(&mut self, cover: Cover) -> Result<(), String> {
        let group = self.view.cut.group.ok_or("Choose your portfolio first.")?;
        self.plan.present_marquee(group, cover)?;
        if let Cover::Design(i) = cover {
            for j in &mut self.view.cut.strip {
                if *j == i {
                    *j = 0;
                } else if *j < i {
                    *j += 1;
                }
            }
        }
        self.show_tab(ProfileTab::Posts);
        self.view.focus_grid = true;
        self.update();
        Ok(())
    }

    fn add_designs(&mut self, names: &[String]) -> Result<(), String> {
        let (_, mut sheet) = self.active_sheet().ok_or("Choose your portfolio first.")?;
        if sheet.largest() + names.len() > MAX_SLIDES {
            return Err("Too many designs for one carousel. A whole work takes one slide.".into());
        }
        let next = sheet.designs.len();
        sheet.designs.extend(names.iter().map(Design::new));
        self.write_sheet(&sheet, self.view.cut.group)?;
        if self.view.cut.strip.len() != next {
            self.view.cut.strip = (0..next).collect();
        }
        self.view.cut.strip.extend(next..sheet.designs.len());
        self.present(Cover::Design(next))
    }

    fn set_frame(&mut self, frame: Frame) {
        if let Err(e) = self.edit_sheet(|m| m.designs[0].frame = frame) {
            self.view.message = e;
        }
    }

    /// A picker is an explicit choice. A routine browser reconnect should
    /// restore file access without turning unused pictures into new posts.
    pub(crate) fn use_drop(&self, name: &str, reconnecting: bool) -> bool {
        self.view.picking.is_some() || (!reconnecting && self.accept_picture(name))
    }

    /// A file reconnected in a browser must never create another release.
    pub(crate) fn accept_picture(&self, name: &str) -> bool {
        self.plan.profile.avatar != name
            && !self.plan.highlights.iter().any(|h| h.cover == name)
            && !self
                .plan
                .profile_at(usize::MAX)
                .any(|p| p.pictures.iter().any(|s| s == name))
            && !self.plan.poster.as_ref().is_some_and(|(s, _)| s == name)
    }

    pub(super) fn choose_pictures(&mut self, target: Pick, files: &[String]) -> Result<(), String> {
        let [name] = files else {
            return match target {
                Pick::Portfolio => self.start_portfolio(files),
                Pick::Design(None) if !files.is_empty() => self.add_designs(files),
                _ => Err("Choose one picture here.".into()),
            };
        };
        match target {
            Pick::Portfolio => return self.start_portfolio(files),
            Pick::Design(None) => return self.add_designs(files),
            Pick::Design(Some(i)) => {
                let (_, sheet) = self.active_sheet().ok_or("Choose a portfolio.")?;
                if i >= sheet.designs.len() {
                    return Err("Choose a design in this portfolio.".into());
                }
                self.edit_sheet(|s| s.designs[i] = Design::new(name))?;
                self.present(Cover::Design(i))?;
            }
            Pick::Project(id) => self.change_work(id, name)?,
            Pick::Avatar => {
                self.plan.profile.avatar.clone_from(name);
                self.update();
            }
            Pick::Highlight => self.set_highlight_cover(name),
            Pick::ReelCover(id) => self.change_reel_cover(id, Some(name))?,
        }
        self.view.cancel_picker();
        Ok(())
    }

    fn change_work(&mut self, id: u64, name: &str) -> Result<(), String> {
        let t = self
            .plan
            .get(id)
            .and_then(|p| p.tile.as_ref())
            .ok_or("Choose a tile first.")?;
        if Some(t.group) != self.view.cut.group {
            return Err("Choose a tile in this set.".into());
        }
        let i = t.cell as usize;
        self.edit_sheet(|s| {
            if name.is_empty() {
                s.works_first = false;
            }
            s.projects[i] = name.into();
        })?;
        self.view.opened = Some((
            id,
            self.plan
                .get(id)
                .and_then(|p| p.project_index())
                .unwrap_or(0),
        ));
        Ok(())
    }

    pub(super) fn stage_photos(&mut self, photos: &[String]) -> Result<(), String> {
        if let Some(pick) = self.view.picking {
            return self.choose_pictures(pick, photos);
        }
        if let Some((id, _)) = self.view.opened
            && let Some(post) = self.plan.get(id)
        {
            if post.video.is_some() {
                let [name] = photos else {
                    return Err("Choose one picture for this Reel's cover.".into());
                };
                return self.change_reel_cover(id, Some(name));
            }
            if let [name] = photos
                && post.tile.is_some()
            {
                return self.change_work(id, name);
            }
        }
        if self.view.tab == ProfileTab::Reels {
            return Err("Pictures are in Loom. Select a Reel to give it a cover.".into());
        }
        match self.active_sheet() {
            None if matches!(photos.len(), 1 | CELLS | 10) => self.start_portfolio(photos),
            None => {
                self.view.pick(Pick::Portfolio);
                self.view.pick = photos.iter().take(CELLS).cloned().collect();
                Err("Pictures are in Loom. Choose one photograph or nine works.".into())
            }
            Some((Section::Queue, sheet))
                if photos.len() == CELLS && sheet.project_count() == 0 =>
            {
                self.edit_sheet(|m| m.projects = std::array::from_fn(|i| photos[i].clone()))?;
                self.show_tab(ProfileTab::Posts);
                Ok(())
            }
            Some((Section::Queue, _)) => self.add_designs(photos),
            _ => Err("Pictures are in Loom. Choose New exhibition to start another set.".into()),
        }
    }

    pub(super) fn change_reel_cover(&mut self, id: u64, photo: Option<&str>) -> Result<(), String> {
        if !matches!(self.plan.locate(id), Some((Section::Queue, _))) {
            return Err("Only a planned Reel can change its cover.".into());
        }
        let post = self.plan.get_mut(id).ok_or("Choose a Reel first.")?;
        if post.video.is_none() {
            return Err("Choose a Reel first.".into());
        }
        post.reel_cell = None;
        post.pictures = photo.into_iter().map(String::from).collect();
        post.focus = [50; 2];
        self.update();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photos() -> [String; CELLS] {
        std::array::from_fn(|i| format!("work-{i}.jpg"))
    }

    #[test]
    fn the_grid_the_carousels_and_the_saved_queue_share_one_crop() {
        let mut e = Editor::default();
        let files = photos();
        assert!(e.drop_media(&files, &[]).is_empty());
        let ids = e.visible_ids();
        assert_eq!(ids.len(), CELLS);
        for (i, id) in ids.iter().enumerate() {
            let post = e.plan.get(*id).unwrap();
            assert_eq!(post.cover(), files[i]);
            assert_eq!(post.pictures.len(), CELLS + 1);
            assert_eq!(post.project_index(), Some(0));
        }
        e.view.cut.strip = (0..CELLS).collect();
        e.present(Cover::Design(5)).unwrap();
        let frame = Frame {
            focus: [12, 73],
            zoom: 217,
        };
        e.set_frame(frame);
        assert_eq!(e.view.cut.strip[5], 0);
        assert_eq!(e.view.cut.strip[4], 5);
        assert_eq!(e.visible_ids(), ids);
        for (i, id) in ids.iter().enumerate() {
            let post = e.plan.get(*id).unwrap();
            assert_eq!(post.cover(), files[5]);
            assert_eq!(post.frame_for(0), Some((frame, i as u8)));
            assert_eq!(post.project_index(), Some(1));
            assert_eq!(post.project(), Some(files[i].as_str()));
        }
        let mut reopened = Editor::default();
        assert!(reopened.load(Some(&e.plan.to_text())));
        assert_eq!(reopened.plan, e.plan);
        assert!(files.iter().all(|f| !reopened.accept_picture(f)));
        assert_eq!(reopened.visible_ids(), ids);
        reopened.present(Cover::Works).unwrap();
        assert_eq!(reopened.plan.queue().len(), CELLS);
        assert_eq!(
            reopened.plan.get(ids[0]).unwrap().frame_for(1),
            Some((frame, 0))
        );
    }

    #[test]
    fn whole_work_drop_on_an_open_tile_edits_only_that_slide() {
        let mut e = Editor::default();
        assert!(e.drop_media(&["master.jpg".into()], &[]).is_empty());
        let ids = e.visible_ids();
        assert_eq!(ids.len(), CELLS);
        assert!(e.drop_media(&photos(), &[]).is_empty());
        let prior = e.plan.clone();
        e.open_post(ids[1]);
        assert!(e.drop_media(&["finished.jpg".into()], &[]).is_empty());
        assert_eq!(e.view.opened, Some((ids[1], 1)));
        for (i, id) in ids.iter().enumerate() {
            if i == 1 {
                assert_eq!(
                    e.plan.get(*id).unwrap().pictures,
                    ["master.jpg", "finished.jpg"]
                );
            } else {
                assert_eq!(e.plan.get(*id), prior.get(*id));
            }
        }
        e.show_tab(ProfileTab::Posts);
        assert_eq!(e.view.scroll_to, Some(ids[0]));
        let before = e.plan.clone();
        e.remove(ids[1]);
        assert!(e.plan.queue().is_empty());
        e.undo_change();
        assert_eq!(e.plan, before);
    }

    #[test]
    fn posted_grid_can_change_its_front_without_releasing_again() {
        let mut e = Editor::default();
        e.start_portfolio(&photos()).unwrap();
        let ids = e.visible_ids();
        let draft = e.plan.clone();
        e.transfer(ids[4], Section::Current);
        assert!(e.plan.queue().is_empty());
        e.undo_change();
        assert_eq!(e.plan, draft);
        e.transfer(ids[5], Section::Current);
        e.present(Cover::Design(3)).unwrap();
        assert_eq!(e.visible_ids(), ids);
        assert!(e.plan.queue().is_empty());
        assert_eq!(e.plan.posts(Section::Current).len(), CELLS);
        let posted = e.plan.clone();
        assert!(e.change_work(ids[3], "new-photo.jpg").is_err());
        assert!(e.add_designs(&["new-design.jpg".into()]).is_err());
        e.set_frame(Frame {
            focus: [9, 18],
            zoom: 177,
        });
        assert_eq!(e.plan, posted);
    }

    #[test]
    fn reconnecting_the_library_respects_removals_and_explicit_choices() {
        let mut e = Editor::default();
        let photos = photos();
        e.start_portfolio(&photos).unwrap();
        e.remove(e.visible_ids()[0]);
        let saved = e.plan.to_text();
        assert!(e.load(Some(&saved)));
        assert!(photos.iter().all(|p| !e.use_drop(p, true)));
        assert!(e.use_drop("new.jpg", false));
        e.view.pick(Pick::Portfolio);
        assert!(photos.iter().all(|p| e.use_drop(p, true)));
        assert!(e.plan.queue().is_empty());
    }

    #[test]
    fn spontaneous_reels_survive_reconnection_and_leave_the_marquee_alone() {
        let mut e = Editor::default();
        e.start_portfolio(&photos()).unwrap();
        let posts = e.plan.queue().to_vec();
        let films = ["foundry.mp4".into(), "studio.MOV".into()];
        e.drop_media(&[], &films);
        assert_eq!(e.view.tab, ProfileTab::Reels);
        let reels = e.visible_ids();
        assert_eq!(reels.len(), 2);
        for id in &reels {
            let p = e.plan.get(*id).unwrap();
            assert!(p.reels_only && p.pictures.is_empty());
        }
        e.change_reel_cover(reels[0], Some("portrait.jpg")).unwrap();
        assert_eq!(e.plan.get(reels[0]).unwrap().cover(), "portrait.jpg");
        let saved = e.plan.clone();
        assert!(e.load(Some(&saved.to_text())));
        assert!(e.drop_media(&[], &films).is_empty());
        assert_eq!(e.plan, saved);
        e.change_reel_cover(reels[0], None).unwrap();
        assert_eq!(e.plan.get(reels[0]).unwrap().cover(), "studio.MOV");
        e.show_tab(ProfileTab::Posts);
        assert_eq!(e.visible_ids().len(), CELLS);
        assert_eq!(&e.plan.queue()[..CELLS], posts.as_slice());
        e.show_tab(ProfileTab::Tagged);
        assert!(e.visible_ids().is_empty());
    }
}
