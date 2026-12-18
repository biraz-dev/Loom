//! One plan per library. A preview never connects to a social account.
mod calendar;
mod controls;
mod export;
mod highlights;
mod marquee;
mod player;
mod profile;
mod tabs;
use marquee::Pick;
use tabs::ProfileTab;

use super::{LoomApp, Screen};
use crate::store::{self, Store};
use crate::theme::*;
use crate::widgets::pill;
use eframe::egui::{self, Align, Layout, Rect, Ui, UiBuilder, vec2};
use loom_core::{
    Storage,
    instagram::{CELLS, FILE, Plan, Section},
};
use std::collections::HashMap;
use std::sync::mpsc::Receiver;

#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
enum Pane {
    #[default]
    Grid,
    Timing,
    Profile,
    Export,
}

#[derive(Default)]
struct View {
    pane: Pane,
    cut: marquee::Studio,
    scroll_to: Option<u64>,
    picking: Option<Pick>,
    expanded_caption: bool,
    dragging: Option<u64>,
    /// When set, browse the profile one post and slide at a time.
    opened: Option<(u64, usize)>,
    play: Option<String>,
    tab: ProfileTab,
    pick: Vec<String>,
    search: String,
    message: String,
    undo: Option<(Plan, &'static str)>,
    focus_controls: bool,
    profile_top: bool,
    preview_size: egui::Vec2,
    focus_grid: bool,
    highlight: Option<usize>,
    highlight_batch: Vec<String>,
    light: bool,
}

impl View {
    fn cancel_picker(&mut self) {
        self.pick.clear();
        self.search.clear();
        self.picking = None;
    }

    fn pick(&mut self, target: Pick) {
        self.cancel_picker();
        self.picking = Some(target);
        self.message.clear();
        self.focus_controls = true;
    }

    fn settings(&mut self, pane: Pane) {
        self.cancel_picker();
        self.pane = pane;
        self.profile_top = pane == Pane::Profile;
        if self.profile_top {
            self.opened = None;
        }
        self.message.clear();
        self.focus_controls = true;
    }
}

fn fresh_plan() -> Plan {
    let mut plan = Plan::default();
    plan.new_reels_only = true;
    plan
}

pub(crate) struct Editor {
    pub plan: Plan,
    pub seen: Option<u64>,
    pub problem: Option<String>,
    pub drop_target: Rect,
    view: View,
    dirty: bool,
    exporting: Option<Receiver<Result<String, String>>>,
    #[cfg(target_os = "linux")]
    video_picker: Option<Receiver<Result<Vec<String>, String>>>,
    #[cfg(target_arch = "wasm32")]
    clips: HashMap<String, egui::DroppedFileHandle>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            plan: fresh_plan(),
            seen: None,
            problem: None,
            dirty: false,
            drop_target: Rect::NOTHING,
            view: View::default(),
            exporting: None,
            #[cfg(target_os = "linux")]
            video_picker: None,
            #[cfg(target_arch = "wasm32")]
            clips: HashMap::new(),
        }
    }
}

impl Editor {
    pub fn unsaved(&self) -> bool {
        self.dirty && self.problem.is_none()
    }

    pub fn load(&mut self, text: Option<&str>) -> bool {
        match text.map(Plan::parse).transpose() {
            Ok(plan) => {
                self.plan = plan.unwrap_or_else(fresh_plan);
                self.seen = store::fingerprint(text);
                self.dirty = false;
                self.problem = None;
                self.view = View::default();
                self.focus_group(self.plan.featured_marquee());
                self.scroll_to_group();
                true
            }
            Err(e) => {
                if !self.dirty {
                    self.seen = store::fingerprint(text);
                    self.problem = Some(format!(
                        "Cannot open {FILE}. {e}. The file is protected from changes."
                    ));
                }
                false
            }
        }
    }

    pub fn attach(&mut self, store: &Store) {
        match store::read(store, FILE) {
            Ok(Some(text)) => {
                self.load(Some(&text));
            }
            Ok(None) => self.seen = None,
            Err(e) => self.problem = Some(format!("Cannot read {FILE}. {e}")),
        }
    }

    /// Return false when both the artist and this app changed the same plan.
    pub fn save(&mut self, store: &mut Store) -> Result<bool, String> {
        if !self.unsaved() {
            return Ok(true);
        }
        let now = store::read(store, FILE)?;
        if store::fingerprint(now.as_deref()) != self.seen {
            return Ok(false);
        }
        let text = self.plan.to_text();
        store.write_text(FILE, &text)?;
        self.seen = store::fingerprint(Some(&text));
        self.dirty = false;
        Ok(true)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn follow(&mut self, renames: &HashMap<String, String>) {
        self.dirty |= self.plan.follow(renames);

        self.view.highlight_batch.clear();
        self.view.undo = None;
        self.view.cancel_picker();
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn consolidate(
        &mut self,
        old: Option<&std::path::Path>,
        folder: &std::path::Path,
        renames: &HashMap<String, String>,
    ) {
        self.follow(renames);
        if old == Some(folder) {
            return;
        }
        if self.problem.is_some() {
            if let Some(old) = old {
                super::carry_font(old, folder, FILE);
            }
            return;
        }
        // Videos are outside the set of image masters. Keep pointing at
        // the original until the artist renders a new movie here.
        if let Some(old) = old {
            let paths = self
                .plan
                .profile_at(usize::MAX)
                .filter_map(|post| post.video.as_ref())
                .filter(|file| !std::path::Path::new(file).is_absolute())
                .map(|file| (file.clone(), old.join(file).to_string_lossy().into_owned()))
                .collect();
            self.follow(&paths);
        }
        self.dirty |= self.seen.is_some();
        self.seen = None; // conflict prompt if the destination has its own plan
    }

    #[cfg(target_arch = "wasm32")]
    pub fn cache_clip(&mut self, name: &str, clip: egui::DroppedFileHandle) {
        self.clips.insert(name.into(), clip);
    }

    pub fn drop_media(&mut self, pictures: &[String], videos: &[String]) -> String {
        if self.problem.is_some() {
            return "Can't change this plan until its file is fixed.".into();
        }
        if !videos.is_empty() {
            let mut added = 0;
            let mut last = None;
            // A batch of videos needs no shared master or prescribed length.
            let cover = match (pictures, videos) {
                ([name], [_]) => Some(name.as_str()),
                _ => None,
            };
            for video in videos {
                if self
                    .plan
                    .profile_at(usize::MAX)
                    .any(|p| p.video.as_ref() == Some(video))
                {
                    continue;
                }
                match self.plan.add_video(video, cover) {
                    Ok(id) => {
                        added += 1;
                        last = Some(id);
                        self.update();
                    }
                    Err(e) => return e,
                }
            }
            if added == 0 {
                return String::new();
            }
            self.show_tab(ProfileTab::Reels);
            self.view.scroll_to = last;
            self.view.focus_grid = true;
            return match added {
                1 => "Added one Reel.".into(),
                n => format!("Added {n} Reels."),
            };
        }
        if pictures.is_empty() {
            return String::new();
        }
        if self.view.picking.is_none() && self.stage_highlights(pictures) {
            return "Covers ready to review in Profile. No new posts.".into();
        }
        self.stage_photos(pictures).err().unwrap_or_default()
    }

    fn scroll_to_group(&mut self) {
        self.view.scroll_to = self.view.cut.group.map(|g| g + CELLS as u64 - 1);
    }

    fn show_tab(&mut self, tab: ProfileTab) {
        self.view.tab = tab;
        self.view.pane = Pane::Grid;
        self.view.profile_top = false;
        self.view.focus_controls = false;
        self.view.opened = None;
        self.view.dragging = None;
        if tab == ProfileTab::Posts {
            self.scroll_to_group();
        } else {
            self.view.scroll_to = None;
        }
        self.view.expanded_caption = false;
        self.view.cancel_picker();
        self.view.message.clear();
    }

    fn open_post(&mut self, id: u64) {
        let Some(post) = self.plan.get(id) else {
            return;
        };
        // A Reel shown in Posts belongs to both tabs. Keep the current
        // neighbours so Next and Back follow the grid the artist opened.
        let tab = if self.view.tab.includes(post) {
            self.view.tab
        } else if post.video.is_some() {
            ProfileTab::Reels
        } else {
            ProfileTab::Posts
        };
        let group = post.tile.as_ref().map(|t| t.group);
        if let Some(group) = group {
            self.focus_group(Some(group));
        }
        self.show_tab(tab);
        self.view.opened = Some((id, 0));
    }

    fn update(&mut self) {
        self.dirty = true;
        self.view.undo = None;
        self.view.message.clear();
    }

    fn transfer(&mut self, id: u64, section: Section) {
        // When the oldest scheduled release actually goes up, keep all
        // remaining dates where they were instead of recycling its slot.
        let (first, end) = self
            .plan
            .get(id)
            .and_then(|p| p.tile.as_ref())
            .map_or((id, 0), |t| (t.group, loom_core::instagram::CELLS - 1));
        let next_start = if section == Section::Current
            && self.plan.locate(first) == Some((Section::Queue, 0))
        {
            calendar::slots(&self.plan)
                .ok()
                .and_then(|v| v.get(end).cloned())
                .filter(|first| *first <= chrono::Local::now())
                .and_then(|first| first.date_naive().succ_opt())
                .map(|s| s.to_string())
        } else {
            None
        };
        let previous = self.plan.clone();
        match self.plan.transfer(id, section) {
            Ok(()) => {
                if let Some(date) = next_start {
                    self.plan.start = date
                }
                self.update();
                self.show_tab(self.view.tab);
                let feedback = match section {
                    Section::Current
                        if previous.locate(id).is_some_and(|(s, _)| s == Section::Pins) =>
                    {
                        "Unpinned in Loom."
                    }
                    Section::Current => "Marked as posted in Loom.",
                    Section::Pins => "Pinned in Loom.",
                    Section::Queue => "Returned to the queue.",
                };
                self.view.undo = Some((previous, feedback));
            }
            Err(e) => self.view.message = e,
        }
    }

    fn remove(&mut self, id: u64) {
        let previous = self.plan.clone();
        let removed = if let Some(tile) = self.plan.get(id).and_then(|p| p.tile.as_ref()) {
            let ok = self.plan.remove_marquee(tile.group).is_ok();
            if ok {
                self.focus_group(self.plan.featured_marquee());
            }
            ok
        } else {
            self.plan.remove(id).is_some()
        };
        if removed {
            self.update();
            self.show_tab(self.view.tab);
            self.view.undo = Some((previous, "Removed from this plan."));
        }
    }

    fn undo_change(&mut self) {
        if let Some((plan, _)) = self.view.undo.take() {
            self.plan = plan;
            self.focus_group(self.plan.featured_marquee());
            self.show_tab(self.view.tab);
            self.update();
        }
    }

    fn navigate(&mut self, delta: isize) {
        if let Some((id, _)) = self.view.opened {
            let ids = self.visible_ids();
            if let Some(i) = ids.iter().position(|k| *k == id)
                && let Some(j) = i.checked_add_signed(delta)
                && let Some(&next) = ids.get(j)
            {
                self.open_post(next);
            }
        }
    }

    pub fn keys(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.view.picking.is_some() {
                self.view.cancel_picker();
            } else {
                self.view.opened = None;
                self.view.dragging = None;
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            self.navigate(-1)
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            self.navigate(1)
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Some(job) = &self.exporting {
            match job.try_recv() {
                Ok(res) => {
                    self.view.message = res.unwrap_or_else(|e| format!("Couldn't export. {e}"));
                    self.exporting = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(80))
                }
                Err(_) => {
                    self.view.message = "Export stopped. No queue was sent.".into();
                    self.exporting = None;
                }
            }
        }
    }

    fn visible_ids(&self) -> Vec<u64> {
        self.plan
            .profile_at(usize::MAX)
            .filter(|p| self.view.tab.includes(p))
            .map(|p| p.id)
            .collect()
    }
}

impl LoomApp {
    pub(crate) fn open_instagram(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.store.is_none() && self.problem.is_none() {
            self.attach_folder(crate::recent::default_home(), false);
        }
        self.screen = Screen::Instagram;
        self.menu_open = false;
        self.select_mode = false;
        self.clear_selection();
    }

    pub(crate) fn assign_instagram(&mut self, ctx: &egui::Context, names: &[String]) {
        self.open_instagram();
        self.instagram.show_tab(ProfileTab::Posts);
        let new_pictures: Vec<_> = names
            .iter()
            .filter(|file| self.instagram.accept_picture(file))
            .cloned()
            .collect();
        let message = self.instagram.drop_media(&new_pictures, &[]);
        if !message.is_empty() {
            self.toast(ctx, message);
        }
    }

    pub(crate) fn add_reel_to_instagram(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.reel else { return };
        let Some(first) = r.reel.pictures.first() else {
            return;
        };
        let cover = super::reels::library_name(&first.file);
        let file = format!("{}-9x16.mp4", r.name);
        let video = if cfg!(target_arch = "wasm32") {
            file
        } else {
            format!("reels/{file}")
        };
        if self.instagram.problem.is_some() {
            self.open_instagram();
            return;
        }
        match self.instagram.plan.add_reel(cover, &video) {
            Ok(id) => {
                self.instagram.update();
                self.instagram.show_tab(ProfileTab::Reels);
                self.instagram.view.scroll_to = Some(id);
                self.open_instagram();
                self.toast(ctx, "Added the Reel with its first picture as the cover.");
            }
            Err(e) => self.toast(ctx, e),
        }
    }

    pub(crate) fn instagram_bar(&mut self, ui: &mut Ui) {
        let compact = ui.available_width() < 640.;
        let right = self.screen_bar(ui, "Instagram", if compact { "" } else { "Local preview" });
        ui.scope_builder(UiBuilder::new().max_rect(right), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                let ig = &mut self.instagram;
                if pill(
                    ui,
                    if compact { "Queue" } else { "Prepare queue" },
                    ACCENT,
                    ON_ACCENT,
                    40.,
                )
                .clicked()
                {
                    ig.view.settings(Pane::Export);
                }
            });
        });
    }

    pub(crate) fn instagram_screen(&mut self, ui: &mut Ui) {
        #[cfg(target_os = "linux")]
        self.video_selection();
        #[cfg(not(target_arch = "wasm32"))]
        for post in self.instagram.plan.profile_at(usize::MAX) {
            if let Some(video) = &post.video
                && post.pictures.is_empty()
                && self.images.status(video) == crate::images::Status::Waiting
                && let Some(path) = self.path_of(video)
            {
                self.images
                    .set_source(video, crate::thumbs::Source::Path(path));
            }
        }
        let ig = &mut self.instagram;
        if let Some(e) = &ig.problem {
            ui.colored_label(ACCENT, e);
            ui.label("Correct the file and return to Loom, or reopen the library.");
            return;
        }
        let rect = ui.available_rect_before_wrap();
        let compact = rect.width() < 604.;
        let maximum = if compact {
            vec2(rect.width().min(460.), (rect.height() * 0.83).max(265.))
        } else {
            vec2(
                (rect.width() * 0.46).clamp(268., 460.),
                (rect.height() - 12.).max(120.),
            )
        };
        let size = ig.preview_size(maximum);
        let mut export = false;
        let mut render = |ui: &mut Ui, phone: Rect, controls: Rect| {
            ui.scope_builder(UiBuilder::new().max_rect(phone), |ui| {
                ig.preview(ui, &mut self.images);
            });
            let tools = std::mem::take(&mut ig.view.focus_controls);
            let grid = std::mem::take(&mut ig.view.focus_grid);
            if compact && grid {
                ui.scroll_to_rect(phone, Some(Align::Min));
            } else if compact && tools {
                ui.scroll_to_rect(controls, Some(Align::Min));
            }
            ui.scope_builder(UiBuilder::new().max_rect(controls), |ui| {
                export = ig.controls(ui, &mut self.images, &self.lib, compact);
            });
        };
        if compact {
            // Small screens scroll past the same live grid to reach its tools.
            egui::ScrollArea::vertical()
                .id_salt("instagram-stacked")
                .auto_shrink(false)
                .show(ui, |ui| {
                    let width = ui.available_width().min(460.);
                    let (area, _) =
                        ui.allocate_exact_size(vec2(width, size.y), egui::Sense::hover());
                    let phone = Rect::from_center_size(area.center(), size);
                    ui.add_space(8.);
                    let tools =
                        Rect::from_min_size(ui.cursor().min, vec2(width, rect.height().max(430.)));
                    render(ui, phone, tools);
                });
        } else {
            let width = size.x;
            let left = rect.left() + ((rect.width() - (width + 510.)) * 0.5).max(0.);
            let phone = Rect::from_min_size(egui::pos2(left, rect.top()), size);
            let tools = Rect::from_min_max(
                phone.right_top() + vec2(20., 0.),
                egui::pos2(
                    (phone.right() + 510.).min(rect.right()),
                    rect.bottom() - 12.,
                ),
            );
            render(ui, phone, tools);
        }
        if let Some((name, frame, reels)) = self.instagram.view.cut.export.take() {
            self.prepare_tiles(ui.ctx(), name, frame, reels);
        } else if std::mem::take(&mut self.instagram.view.cut.albums) {
            if let Some(group) = self.instagram.view.cut.group
                && let Ok((_, sheet)) = self.instagram.plan.marquee(group)
            {
                self.prepare_albums(ui.ctx(), &sheet);
            }
        } else if export {
            self.prepare_instagram(ui.ctx())
        }
        if let Some(file) = self.instagram.view.play.take()
            && let Err(problem) = self.play_instagram(&file)
        {
            self.toast(ui.ctx(), problem);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_shared_reel_keeps_its_place_when_browsing_the_posts_grid() {
        let mut ed = Editor::default();
        ed.plan.assign(&["older.jpg".into()], Section::Queue);
        let video = ed.plan.add_video("studio.mp4", None).unwrap();
        ed.plan.get_mut(video).unwrap().reels_only = false;
        ed.plan.assign(&["newer.jpg".into()], Section::Queue);
        ed.open_post(3);
        ed.navigate(1);
        assert_eq!(ed.view.opened, Some((video, 0)));
        assert_eq!(ed.view.tab, ProfileTab::Posts);
        ed.stage_photos(&["cover.jpg".into()]).unwrap();
        assert_eq!(ed.plan.get(video).unwrap().cover(), "cover.jpg");
        assert_eq!(ed.plan.queue().len(), 3);
        ed.navigate(1);
        assert_eq!(ed.view.opened, Some((1, 0)));
        ed.show_tab(ProfileTab::Reels);
        ed.open_post(video);
        assert_eq!(ed.view.tab, ProfileTab::Reels);
    }
    #[test]
    fn tagged_tab_is_empty_and_switching_tabs_does_not_edit_the_plan() {
        let mut e = Editor::default();
        e.plan.assign(&["work.jpg".into()], Section::Current);
        let clip = e.plan.add_reel("cover.jpg", "film.mp4").unwrap();
        e.plan.get_mut(clip).unwrap().reels_only = true;
        e.show_tab(ProfileTab::Posts);
        let unchanged = e.plan.clone();
        let grid = e.visible_ids();
        assert_eq!(grid.len(), 1);
        e.view.tab = ProfileTab::Reels;
        assert_eq!(e.visible_ids(), [clip]);
        e.view.tab = ProfileTab::Tagged;
        assert!(e.visible_ids().is_empty());
        e.view.tab = ProfileTab::Posts;
        assert_eq!(e.visible_ids(), grid);
        assert_eq!(e.plan, unchanged);
        assert!(!e.unsaved());
    }
    #[test]
    fn moving_through_the_profile_only_browses_open_posts() {
        let mut ed = Editor::default();
        ed.plan
            .assign(&["next.jpg".into(), "last.jpg".into()], Section::Queue);
        ed.plan.assign(&["existing.jpg".into()], Section::Current);
        let initial = ed.plan.clone();
        ed.navigate(-1);
        assert_eq!(ed.visible_ids(), [1, 2, 3]);
        ed.open_post(1);
        ed.navigate(1);
        assert_eq!(ed.view.opened, Some((2, 0)));
        assert_eq!(ed.plan, initial);
        ed.remove(2);
        assert!(ed.view.opened.is_none());
        ed.undo_change();
        assert_eq!(ed.plan, initial);
    }

    #[test]
    fn marking_the_oldest_as_posted_keeps_later_dates_in_place() {
        let mut ed = Editor::default();
        ed.plan.assign(
            &["a.jpg".into(), "b.jpg".into(), "c.jpg".into()],
            Section::Queue,
        );
        ed.plan.start = "2022-12-20".to_string();
        ed.plan.times[1] = "11:00".to_string();
        ed.plan.times[3] = "17:00".to_string();
        let dates = calendar::slots(&ed.plan).unwrap();
        let first = ed.plan.queue()[0].id;
        ed.transfer(first, Section::Current);
        assert_eq!(calendar::slots(&ed.plan).unwrap(), dates[1..]);
        assert_eq!(ed.plan.posts(Section::Current)[0].id, first);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn protect_corrupt_plans_and_edits_from_another_window() {
        use std::fs;
        let folder = std::env::temp_dir().join(format!(
            "loom-ig-store-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_micros()
        ));
        let mut store = Store {
            folder: folder.clone(),
        };
        let mut ed = Editor::default();
        ed.drop_media(&["a.jpg".into()], &[]);
        assert!(ed.save(&mut store).unwrap());
        let saved = ed.plan.clone();
        let mut other = Editor::default();
        other.attach(&store);
        assert_eq!(other.plan, saved);
        ed.drop_media(&["b.jpg".into()], &[]);
        other.drop_media(&["c.jpg".into()], &[]);
        assert!(ed.save(&mut store).unwrap());
        assert!(!other.save(&mut store).unwrap());
        assert!(other.unsaved());
        assert_eq!(store.read_text(FILE).unwrap(), ed.plan.to_text());
        store.write_text(FILE, "cut short").unwrap();
        let mut invalid = Editor::default();
        invalid.attach(&store);
        assert!(invalid.problem.is_some());
        assert!(!invalid.drop_media(&["no.jpg".into()], &[]).is_empty());
        assert!(invalid.plan.queue().is_empty());
        assert!(invalid.save(&mut store).unwrap());
        assert_eq!(store.read_text(FILE).unwrap(), "cut short");
        fs::remove_dir_all(folder).unwrap();
    }
}
