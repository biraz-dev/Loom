//! Reels: pictures shown one after another as a slow, moving video, each
//! drifting and dissolving into the next. A reel is made from a selection,
//! tuned here with a live preview, and turned into videos by `loom-reel`.
//!
//! The preview and the videos share `loom_core::reel`'s timing and
//! movement, and the same fonts, so what plays here is what gets made.
//! Captions, colours and type come from the website settings.

use super::{LoomApp, SAVE_DELAY, Screen};
use crate::icons::{self, Icon};
use crate::store;
use crate::theme::*;
#[cfg(not(target_arch = "wasm32"))]
use crate::widgets::pill;
use crate::widgets::{accent_button, caps, font, icon_button, segmented};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, epaint::RectShape, pos2, vec2,
};
use loom_core::reel::{self, Fit, Move, Picture, Reel, Strength, Video};
use loom_core::site::FontSource;
use loom_core::{ListId, Storage as _};
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;

const CONTROLS_WIDTH: f32 = 360.0;

/// A reel being looked at.
pub(crate) struct ReelView {
    /// Its name, as saved (`reels/NAME.reel`).
    pub name: String,
    /// The name as typed, until it's done.
    pub typed: String,
    pub reel: Reel,
    /// When it last changed and isn't saved yet.
    pub changed_at: Option<f64>,
    /// Where the preview is, in seconds, and whether it's playing.
    pub time: f64,
    pub playing: bool,
    /// Which video the preview shows.
    pub video: Video,
    /// The videos made last time, or why they couldn't be.
    pub made: Vec<std::path::PathBuf>,
    pub problem: Option<String>,
    /// The reel's file as Loom last read or wrote it, so a change made
    /// outside Loom is noticed instead of written over.
    pub seen: Option<u64>,
}

/// Desktop: videos being made, in the background.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Making {
    /// Which reel they're for.
    pub name: String,
    rx: std::sync::mpsc::Receiver<Made>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub video: Video,
    pub done: usize,
    pub total: usize,
    /// No ffmpeg: PNG frames instead of movies.
    pub frames_only: bool,
    made: Vec<std::path::PathBuf>,
    problem: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
enum Made {
    Progress(Video, usize, usize),
    Video(std::path::PathBuf),
    Failed(String),
    Finished,
}

/// A library image as a reel (in `reels/`) refers to it.
fn reel_file(name: &str) -> String {
    if std::path::Path::new(name).is_absolute() {
        name.to_string()
    } else {
        format!("../{name}")
    }
}

/// The library's name for a reel's picture.
pub(crate) fn library_name(file: &str) -> &str {
    file.strip_prefix("../").unwrap_or(file)
}

/// Point a reel's pictures at their new names (library names, old → new).
/// Gives whether any changed.
#[cfg(not(target_arch = "wasm32"))]
fn follow(reel: &mut Reel, renames: &HashMap<String, String>) -> bool {
    let mut changed = false;
    for p in &mut reel.pictures {
        if let Some(new) = renames.get(library_name(&p.file)) {
            p.file = reel_file(new);
            changed = true;
        }
    }
    changed
}

/// A reel file's text, if it changed since Loom read or wrote it (`seen`).
fn changed_outside(
    store: &store::Store,
    name: &str,
    seen: Option<u64>,
) -> Result<Option<String>, String> {
    let text = store::read(store, &store::reel_key(name))?;
    Ok(text.filter(|s| store::fingerprint(Some(s)) != seen))
}

#[cfg(not(target_arch = "wasm32"))]
fn same_folder(a: &store::Store, b: &store::Store) -> bool {
    a.folder == b.folder
        || matches!(
            (a.folder.canonicalize(), b.folder.canonicalize()), (Ok(a), Ok(b)) if a == b
        )
}

/// Desktop: the reels in `from`, into `to`, their pictures under their new
/// names. A reel `to` has already is left as it is; one that can't be read
/// goes along as it is, to be fixed there. Gives how many couldn't be copied.
#[cfg(not(target_arch = "wasm32"))]
fn bring_reels(
    from: &store::Store,
    to: &mut store::Store,
    renames: &HashMap<String, String>,
) -> usize {
    let same = same_folder(from, to);
    let theirs = if same {
        Vec::new()
    } else {
        store::reel_names(to)
    };
    let mut failed = 0;
    for name in store::reel_names(from) {
        if theirs.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let key = store::reel_key(&name);
        let Ok(text) = from.read_text(&key) else {
            failed += 1;
            continue;
        };
        let followed = Reel::parse(&text)
            .ok()
            .and_then(|mut reel| follow(&mut reel, renames).then(|| reel.to_text()));
        let text = match followed {
            Some(changed) => changed,
            None if same => continue,
            None => text,
        };
        let saved = if same {
            to.write_text(&key, &text)
        } else {
            to.create_text(&key, &text)
        };
        if saved.is_err() {
            failed += 1;
        }
    }
    failed
}

/// "0:45", "1:05".
pub(crate) fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// A reel's name that can be a file name.
fn tidy_name(name: &str) -> String {
    let cleaned: String = name
        .replace(": ", " - ")
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    cleaned.trim().trim_matches('.').trim().to_string()
}

impl LoomApp {
    // ----- making and keeping reels -------------------------------------------

    /// A new reel of the selected pictures, in their order.
    pub(crate) fn make_reel(&mut self, ctx: &egui::Context) {
        let names = self.selection_in_order();
        if names.is_empty() || self.store.is_none() || !self.save_reel() {
            return;
        }
        let mut reel = Reel {
            pictures: names.iter().map(|n| Picture::new(reel_file(n))).collect(),
            ..Reel::default()
        };
        self.dress(&mut reel);
        let base = match &self.view {
            ListId::Sequence(s) => s.clone(),
            other => other.label().to_string(),
        };
        let name = self.free_reel_name(&format!("{base} reel"), None);
        let n = reel.pictures.len();
        self.show_reel(name.clone(), reel, None);
        if !self.save_reel() {
            return;
        }
        self.toast(
            ctx,
            format!("A reel of {n} pictures: “{name}”. It plays on the right."),
        );
    }

    /// Open a saved reel.
    pub(crate) fn open_reel(&mut self, ctx: &egui::Context, name: &str) {
        // Flush before reading, including when the same reel is clicked again.
        if !self.save_reel() {
            self.toast(
                ctx,
                "The open reel has unsaved edits. Check its save message.",
            );
            return;
        }
        let Some(store) = &self.store else { return };
        let loaded = store.read_text(&store::reel_key(name)).and_then(|text| {
            let reel = Reel::parse(&text).map_err(|e| e.to_string())?;
            Ok((reel, store::fingerprint(Some(&text))))
        });
        match loaded {
            Ok((mut reel, seen)) => {
                self.dress(&mut reel);
                self.show_reel(name.to_string(), reel, seen);
            }
            Err(e) => self.toast(ctx, format!("Couldn't open that reel: {e}")),
        }
    }

    fn show_reel(&mut self, name: String, reel: Reel, seen: Option<u64>) {
        // Pictures no longer in the library are still found where they are.
        #[cfg(not(target_arch = "wasm32"))]
        for p in &reel.pictures {
            let name = library_name(&p.file);
            if !self.images.has_picture(name) {
                match self.path_of(name) {
                    Some(path) if path.is_file() => {
                        self.images
                            .set_source(name, crate::thumbs::Source::Path(path));
                    }
                    _ => self.images.mark_missing(name),
                }
            }
        }
        // Videos made from it before, there to be shown.
        #[cfg(not(target_arch = "wasm32"))]
        let made = self.store.as_ref().map_or_else(Vec::new, |store| {
            use loom_reel::render::{Output, output_path};
            let file = store::reel_path(store, &name);
            Video::ALL
                .iter()
                .flat_map(|&v| [Output::Movie, Output::Frames].map(|o| output_path(&file, v, o)))
                .filter(|p| p.exists())
                .collect()
        });
        #[cfg(target_arch = "wasm32")]
        let made = Vec::new();
        let video = reel.videos.last().copied().unwrap_or(Video::Framed);
        self.reel = Some(ReelView {
            typed: name.clone(),
            name,
            reel,
            changed_at: seen.is_none().then_some(0.),
            time: 0.0,
            playing: true,
            video,
            made,
            problem: None,
            seen,
        });
        self.screen = Screen::Reels;
        self.clear_selection();
        self.menu_open = false;
        self.select_mode = false;
    }

    /// Show the reels (the one open, or the list).
    pub(crate) fn open_reels(&mut self) {
        self.screen = Screen::Reels;
        self.clear_selection();
        self.menu_open = false;
        self.select_mode = false;
    }

    /// Captions, colours and type from the library and the website
    /// settings, as they are now. Pictures Loom doesn't know keep theirs.
    fn dress(&self, reel: &mut Reel) {
        let site = &self.site;
        reel.background = site.background;
        reel.text = site.text;
        reel.font = site.font;
        reel.font_file = if site.font_source == FontSource::File && !site.font_file.is_empty() {
            reel_file(&site.font_file)
        } else {
            String::new()
        };
        let digits = reel.pictures.len().to_string().len().max(2);
        for (i, p) in reel.pictures.iter_mut().enumerate() {
            let Some(entry) = self.lib.entry(library_name(&p.file)) else {
                continue;
            };
            let mut title = if site.show_number {
                format!("{:0digits$}", i + 1)
            } else {
                String::new()
            };
            if site.show_title && !entry.title.is_empty() {
                if !title.is_empty() {
                    title.push_str("  ");
                }
                title.push_str(&entry.title);
            }
            let mut details = Vec::new();
            if site.show_year
                && let Some(year) = entry.year
            {
                details.push(year.to_string());
            }
            if site.show_material && !entry.material.is_empty() {
                details.push(entry.material.clone());
            }
            p.title = title;
            p.details = details.join(" · ");
        }
    }

    /// `base`, or "base 2", "base 3"… if a reel has that name already
    /// (other than `except`).
    fn free_reel_name(&self, base: &str, except: Option<&str>) -> String {
        let base = tidy_name(base);
        let base = if base.is_empty() {
            "Reel".to_string()
        } else {
            base
        };
        let taken = |n: &str| {
            Some(n) != except && self.reel_names.iter().any(|r| r.eq_ignore_ascii_case(n))
        };
        if !taken(&base) {
            return base;
        }
        (2..)
            .map(|k| format!("{base} {k}"))
            .find(|n| !taken(n))
            .expect("some name is free")
    }

    /// Save the open reel, if it has changed (or is new).
    pub(crate) fn save_reel(&mut self) -> bool {
        let Some(view) = &mut self.reel else {
            return true;
        };
        let Some(at) = view.changed_at else {
            return true;
        };
        let Some(store) = self.store.as_mut() else {
            return false;
        };
        let key = store::reel_key(&view.name);
        let save = (|| -> Result<_, String> {
            let mut backup = None;
            if view.seen.is_none() {
                let text = view.reel.to_text();
                store.create_text(&key, &text)?;
                return Ok((store::fingerprint(Some(&text)), backup));
            }
            if let Some(theirs) = changed_outside(store, &view.name, view.seen)? {
                backup = Some(store::preserve(store, &format!("{key}.outside"), &theirs)?);
            }
            Ok((store::save_reel(store, &view.name, &view.reel)?, backup))
        })();
        match save {
            Ok((seen, backup)) => {
                view.seen = seen;
                view.changed_at = None;
                if let Some(path) = backup {
                    view.problem =
                        Some(format!("The edits made outside Loom are saved in {path}."));
                } else if view
                    .problem
                    .as_deref()
                    .is_some_and(|p| p.starts_with("Couldn't save the reel"))
                {
                    view.problem = None;
                }
                if !self.reel_names.contains(&view.name) {
                    self.reel_names.push(view.name.clone());
                    self.reel_names.sort_by_key(|n| n.to_lowercase());
                }
                true
            }
            Err(e) => {
                view.problem = Some(format!("Couldn't save the reel. {e}"));
                view.changed_at = Some(at + 5.0);
                false
            }
        }
    }

    /// Back from another app: reels added, removed or changed there. The
    /// open one is read again, unless it has changes of its own not saved
    /// yet (then the other version is kept beside it when they are).
    pub(crate) fn reels_outside_changes(&mut self) {
        let Some(store) = &self.store else {
            return;
        };
        self.reel_names = store::reel_names(store);
        let Some(view) = &self.reel else {
            return;
        };
        let name = view.name.clone();
        if view.changed_at.is_some() {
            return;
        }
        let text = match store::read(store, &store::reel_key(&name)) {
            Ok(Some(text)) => text,
            Ok(None) => {
                self.reel = None; // removed outside Loom
                return;
            }
            Err(e) => {
                if let Some(view) = &mut self.reel {
                    view.problem = Some(format!("Couldn't read the reel. {e}"));
                }
                return;
            }
        };
        let on_disk = store::fingerprint(Some(&text));
        if on_disk == view.seen {
            return;
        }
        match Reel::parse(&text) {
            Ok(mut reel) => {
                self.dress(&mut reel);
                if let Some(view) = &mut self.reel {
                    view.time = view.time.min(reel.duration());
                    view.reel = reel;
                    view.seen = on_disk;
                    view.problem = None;
                }
            }
            Err(e) => {
                if let Some(view) = &mut self.reel {
                    view.problem = Some(format!(
                        "The reel's file can't be read as it is now ({e}), so this is \
                         the reel as it was. Change it here and that file is kept \
                         beside it, as {name}.reel.outside."
                    ));
                }
            }
        }
    }

    /// The name was changed: keep the reel under its new name.
    fn rename_reel(&mut self) {
        let Some(view) = &self.reel else {
            return;
        };
        let (old, typed) = (view.name.clone(), view.typed.clone());
        let wanted = tidy_name(&typed);
        if wanted.is_empty() || wanted == old {
            if let Some(view) = &mut self.reel {
                view.typed = old;
            }
            return;
        }
        if let Some(store) = &self.store {
            self.reel_names = store::reel_names(store);
        }
        let new = self.free_reel_name(&wanted, Some(&old));
        let (Some(view), Some(store)) = (&mut self.reel, self.store.as_mut()) else {
            return;
        };
        let old_key = store::reel_key(&old);
        let rename = (|| -> Result<(), String> {
            let current = store::read(store, &old_key)?;
            if store::fingerprint(current.as_deref()) != view.seen {
                return Err(format!(
                    "{old_key} changed outside Loom. Its contents are untouched."
                ));
            }
            let text = view.reel.to_text();
            store.create_text(&store::reel_key(&new), &text)?;
            if view.seen.is_some()
                && (store::read(store, &old_key).ok() != Some(current)
                    || store::delete_reel(store, &old).is_err())
            {
                view.problem = Some(format!("Saved {new}. The old file {old_key} was kept."));
            } else {
                view.problem = None;
            }
            view.name = new;
            view.changed_at = None;
            view.seen = store::fingerprint(Some(&text));
            view.made.clear();
            Ok(())
        })();
        if let Err(e) = rename {
            view.problem = Some(format!("Couldn't rename the reel. {e}"));
        }
        self.reel_names = store::reel_names(store);
        view.typed = view.name.clone();
    }

    /// Delete a reel (asked first). Its videos stay.
    pub(crate) fn delete_reel(&mut self, ctx: &egui::Context, name: &str) {
        let Some(view) = self.reel.as_ref().filter(|v| v.name == name) else {
            return; // The reel in the confirmation dialog is no longer open.
        };
        if view.seen.is_some() {
            let Some(store) = self.store.as_mut() else {
                return;
            };
            let deleted = match changed_outside(store, name, view.seen) {
                Ok(None) => store::delete_reel(store, name),
                Ok(Some(_)) => {
                    Err("The reel changed outside Loom. Review the changes first.".into())
                }
                Err(e) => Err(e),
            };
            if let Err(e) = deleted {
                self.toast(ctx, format!("Couldn't delete the reel. {e}"));
                self.reels_outside_changes();
                return;
            }
        }
        self.reel = None;
        self.reel_names.retain(|n| n != name);
        self.toast(
            ctx,
            format!("Deleted the reel “{name}”. Videos made from it are kept."),
        );
    }

    /// Every frame: playing, saving soon after a change, and (desktop)
    /// following the videos being made.
    pub(crate) fn reels_tick(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        self.follow_making(ctx);
        let now = ctx.input(|i| i.time);
        if let Some(view) = &mut self.reel {
            if self.screen == Screen::Reels && view.playing {
                let total = view.reel.duration();
                view.time += f64::from(ctx.input(|i| i.stable_dt).min(0.1));
                if view.time >= total {
                    if view.reel.looped && total > 0.0 {
                        view.time %= total;
                    } else {
                        view.time = total;
                        view.playing = false;
                    }
                }
                ctx.request_repaint();
            }
            if let Some(at) = view.changed_at {
                let wait = SAVE_DELAY - (now - at);
                if wait > 0. {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
                } else if !self.save_reel() {
                    ctx.request_repaint_after(std::time::Duration::from_secs(5));
                }
            }
        }
    }

    /// Space, or the play button: from the start again if it had ended.
    pub(crate) fn play_or_pause(&mut self) {
        let Some(view) = &mut self.reel else {
            return;
        };
        if !view.playing && view.time >= view.reel.duration() {
            view.time = 0.0;
        }
        view.playing = !view.playing;
    }

    /// Renaming masters or consolidating a library changes the pictures'
    /// paths. Update the reels and refresh the open one from what was saved.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn carry_reels(
        &mut self,
        old: &std::path::Path,
        renames: &HashMap<String, String>,
    ) -> usize {
        let from = store::Store {
            folder: old.to_path_buf(),
        };
        let Some(to) = self.store.as_mut() else {
            return 0;
        };
        let occupied = !same_folder(&from, to)
            && self.reel.as_ref().is_some_and(|view| {
                store::reel_names(to)
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(&view.name))
            });
        let failed = bring_reels(&from, to, renames);
        if occupied {
            self.reel = None;
        } else if let Some(view) = &mut self.reel {
            view.made.clear();
        }
        // A separate editor may have changed more than the picture paths.
        // Only acknowledge the new version after reading it successfully.
        self.reels_outside_changes();
        failed
    }

    // ----- making videos (desktop) ---------------------------------------------------

    /// Stop making videos. With `wait`, give it a moment to tidy up (the
    /// app is closing), so no half-made file is left behind.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn stop_making(&mut self, wait: bool) {
        let Some(making) = self.making.take() else {
            return;
        };
        making
            .stop
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if !wait {
            return;
        }
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
            match making.rx.recv_timeout(left) {
                Ok(Made::Finished) | Err(_) => return,
                Ok(_) => {}
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn make_videos(&mut self, ctx: &egui::Context) {
        use std::sync::{Arc, atomic::AtomicBool};
        if self.making.is_some() {
            return;
        }
        let Some(mut view) = self.reel.take() else {
            return;
        };
        // Fresh captions, and saved, so the reel file matches the videos.
        self.dress(&mut view.reel);
        view.changed_at = Some(0.0);
        view.made.clear();
        view.problem = None;
        self.reel = Some(view);
        if !self.save_reel() {
            return;
        }
        let frames_only = !self.has_ffmpeg();
        let (Some(view), Some(store)) = (&self.reel, &self.store) else {
            return;
        };
        let file = store::reel_path(store, &view.name);
        let reel = view.reel.clone();
        let output = if frames_only {
            loom_reel::render::Output::Frames
        } else {
            loom_reel::render::Output::Movie
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (stopping, ctx) = (stop.clone(), ctx.clone());
        std::thread::spawn(move || {
            for &video in &reel.videos {
                let made = loom_reel::render::make(
                    &reel,
                    &file,
                    video,
                    output,
                    &mut |done, total| {
                        let _ = tx.send(Made::Progress(video, done, total));
                        ctx.request_repaint();
                    },
                    &stopping,
                );
                match made {
                    Ok(path) => {
                        let _ = tx.send(Made::Video(path));
                    }
                    Err(e) => {
                        let _ = tx.send(Made::Failed(e));
                        break;
                    }
                }
            }
            let _ = tx.send(Made::Finished);
            ctx.request_repaint();
        });
        self.making = Some(Making {
            name: view.name.clone(),
            rx,
            stop,
            video: view.reel.videos.first().copied().unwrap_or(Video::Full),
            done: 0,
            total: 1,
            frames_only,
            made: Vec::new(),
            problem: None,
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn follow_making(&mut self, ctx: &egui::Context) {
        let Some(making) = &mut self.making else {
            return;
        };
        let mut finished = false;
        for message in making.rx.try_iter() {
            match message {
                Made::Progress(video, done, total) => {
                    (making.video, making.done, making.total) = (video, done, total);
                }
                Made::Video(path) => making.made.push(path),
                Made::Failed(e) => making.problem = Some(e),
                Made::Finished => finished = true,
            }
        }
        if !finished {
            return;
        }
        let Some(making) = self.making.take() else {
            return;
        };
        let message = match (&making.problem, making.made.is_empty()) {
            (Some(p), _) if p == "Stopped." => "Stopped making the videos.".to_string(),
            (Some(p), _) => format!("Couldn't make the videos: {p}"),
            (None, false) => format!("Made {}.", file_names(&making.made)),
            (None, true) => "Nothing was made.".into(),
        };
        if let Some(view) = &mut self.reel
            && view.name == making.name
        {
            view.made = making.made;
            view.problem = making.problem.filter(|p| p != "Stopped.");
        }
        self.toast(ctx, message);
    }

    /// Whether ffmpeg is installed (asked once).
    #[cfg(not(target_arch = "wasm32"))]
    fn has_ffmpeg(&mut self) -> bool {
        *self
            .ffmpeg
            .get_or_insert_with(loom_reel::render::ffmpeg_available)
    }

    // ----- the screen -------------------------------------------------------------------

    pub(crate) fn reels_screen(&mut self, ui: &mut Ui) {
        if self.reel.is_none() {
            self.reel_list(ui);
            return;
        }
        let full = ui.available_rect_before_wrap();
        let controls = Rect::from_min_size(full.min, vec2(CONTROLS_WIDTH, full.height()));
        let preview = Rect::from_min_max(pos2(controls.max.x + 24.0, full.min.y), full.max);
        let before = self.reel.as_ref().map(|v| v.reel.clone());
        ui.scope_builder(UiBuilder::new().max_rect(controls), |ui| {
            ScrollArea::vertical()
                .id_salt("reel-settings")
                .auto_shrink(false)
                .show(ui, |ui| self.reel_controls(ui));
        });
        let now = ui.input(|i| i.time);
        if let Some(view) = &mut self.reel
            && before.is_some_and(|b| b != view.reel)
        {
            view.changed_at = Some(now);
            view.time = view.time.min(view.reel.duration());
        }
        if self.reel.is_some() {
            ui.scope_builder(UiBuilder::new().max_rect(preview), |ui| {
                self.reel_preview(ui)
            });
        }
    }

    /// No reel open: what reels are, and the ones there are.
    fn reel_list(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.add_space(8.0);
        ui.allocate_ui(vec2(560.0, ui.available_height()), |ui| {
            ui.label(caps("Reels", 11.0, TEXT_3));
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "A reel shows pictures one after another, each drifting slowly and \
                         dissolving into the next, with its caption. Select pictures in a \
                         sequence, then press Reel.",
                    )
                    .size(14.0)
                    .color(TEXT_2),
                )
                .wrap(),
            );
            ui.add_space(14.0);
            let names = self.reel_names.clone();
            for name in names {
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                let painter = ui.painter();
                if resp.hovered() {
                    painter.rect_filled(rect, CornerRadius::same(10), CARD);
                }
                icons::paint(
                    painter,
                    Icon::Film,
                    Rect::from_center_size(
                        pos2(rect.min.x + 20.0, rect.center().y),
                        vec2(16.0, 16.0),
                    ),
                    TEXT_2,
                );
                painter.text(
                    pos2(rect.min.x + 42.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    &name,
                    font(14.0),
                    TEXT,
                );
                if resp.clicked() {
                    self.open_reel(&ctx, &name);
                }
            }
        });
    }

    fn reel_controls(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 10.0;
        #[cfg(not(target_arch = "wasm32"))]
        let ffmpeg = self.has_ffmpeg();
        #[cfg(target_arch = "wasm32")]
        let ffmpeg = true;
        let mut rename = false;
        let mut delete = false;
        let mut plan_reel = false;
        let Some(view) = &mut self.reel else {
            return;
        };

        card(ui, "Timing", |ui| {
            seconds_row(ui, "Each picture", &mut view.reel.seconds, (2.0, 15.0), 0.5);
            seconds_row(ui, "Dissolve", &mut view.reel.dissolve, (0.0, 3.0), 0.25);
            ui.checkbox(
                &mut view.reel.looped,
                RichText::new("Loop: the last picture dissolves into the first")
                    .size(13.0)
                    .color(TEXT),
            );
        });

        card(ui, "Movement", |ui| {
            let mut i = Move::ALL
                .iter()
                .position(|m| *m == view.reel.moves)
                .unwrap_or(0);
            let labels: Vec<&str> = Move::ALL.iter().map(|m| m.label()).collect();
            if segmented(ui, &labels, &mut i, 34.0) {
                view.reel.moves = Move::ALL[i];
            }
            note(
                ui,
                match view.reel.moves {
                    Move::Varied => {
                        "Each picture its own: pictures of another shape than the frame \
                         drift along it; the others zoom in and out by turns."
                    }
                    Move::ZoomIn => "Each picture slowly comes closer.",
                    Move::ZoomOut => "Each picture slowly draws back.",
                    Move::Pan => "Each picture drifts across, the next the other way.",
                    Move::Still => "The pictures stay still and dissolve.",
                },
            );
            if view.reel.moves != Move::Still {
                let mut s = Strength::ALL
                    .iter()
                    .position(|m| *m == view.reel.strength)
                    .unwrap_or(0);
                let labels: Vec<&str> = Strength::ALL.iter().map(|m| m.label()).collect();
                if segmented(ui, &labels, &mut s, 34.0) {
                    view.reel.strength = Strength::ALL[s];
                }
            }
        });

        card(ui, "Picture", |ui| {
            let mut i = Fit::ALL
                .iter()
                .position(|f| *f == view.reel.fit)
                .unwrap_or(0);
            let labels: Vec<&str> = Fit::ALL.iter().map(|f| f.label()).collect();
            if segmented(ui, &labels, &mut i, 34.0) {
                view.reel.fit = Fit::ALL[i];
            }
            note(
                ui,
                match view.reel.fit {
                    Fit::Fill => "Cropped to fill the frame.",
                    Fit::Whole => "The whole picture, on the background colour.",
                },
            );
        });

        card(ui, "Videos", |ui| {
            for (video, text) in [
                (Video::Full, "4:5, the picture filling the frame"),
                (Video::Framed, "9:16, the picture framed, with its caption"),
            ] {
                let mut on = view.reel.videos.contains(&video);
                if ui
                    .checkbox(&mut on, RichText::new(text).size(13.0).color(TEXT))
                    .changed()
                {
                    view.reel.videos.retain(|v| *v != video);
                    if on {
                        view.reel.videos.push(video);
                        view.reel
                            .videos
                            .sort_by_key(|v| Video::ALL.iter().position(|a| a == v));
                    }
                }
            }
            ui.add_enabled_ui(view.reel.videos.contains(&Video::Framed), |ui| {
                ui.checkbox(
                    &mut view.reel.captions,
                    RichText::new("Captions under the picture (9:16)")
                        .size(13.0)
                        .color(TEXT),
                );
            });
            let mut size = usize::from(view.reel.width > 1080);
            if segmented(ui, &["1080 px wide", "2160 px wide"], &mut size, 34.0) {
                view.reel.width = if size == 0 { 1080 } else { 2160 };
            }
            if !ffmpeg {
                note(
                    ui,
                    "Loom needs ffmpeg with an H.264 encoder for movies. It can still make numbered PNG frames.",
                );
            }
            if let Some(problem) = &view.problem {
                ui.add(egui::Label::new(RichText::new(problem).size(12.5).color(ACCENT)).wrap());
            }
            if !view.made.is_empty() {
                note(ui, &format!("Made {}.", file_names(&view.made)));
            }
            if !view.reel.pictures.is_empty() && view.reel.videos.contains(&Video::Framed) {
                plan_reel = ui.button("Add to Instagram").clicked();
                note(
                    ui,
                    if cfg!(target_arch = "wasm32") {
                        "Uses the first picture as a cover. Drop the finished 9:16 MP4 with the matching filename into the Instagram tab to play or export it."
                    } else {
                        "Uses the first picture as a cover. Make the 9:16 movie before you export the queue."
                    },
                );
            }
        });

        card(ui, "Reel", |ui| {
            let field = ui.add(
                TextEdit::singleline(&mut view.typed)
                    .font(font(14.5))
                    .margin(Margin::symmetric(10, 8))
                    .desired_width(f32::INFINITY),
            );
            rename = field.lost_focus();
            let saved = if cfg!(target_arch = "wasm32") {
                "Saved in this browser.".to_string()
            } else {
                format!(
                    "Saved as reels/{}.reel; the videos are made beside it.",
                    view.name
                )
            };
            note(ui, &saved);
            note(
                ui,
                "Captions, colours and type come from the Website settings, so the \
                 videos match the site.",
            );
            let delete_button =
                egui::Button::new(RichText::new("Delete this reel").size(12.5).color(TEXT_3))
                    .frame(false);
            delete = ui.add(delete_button).clicked();
        });
        ui.add_space(24.0);

        if rename {
            self.rename_reel();
        }
        if plan_reel {
            self.add_reel_to_instagram(ui.ctx());
        }
        if delete && let Some(view) = &self.reel {
            self.dialog = Some(super::Dialog::DeleteReel {
                name: view.name.clone(),
            });
        }
    }

    /// The top bar's part, right to left: make the videos (or follow them
    /// being made), and find them once made.
    pub(crate) fn reel_actions(&mut self, ui: &mut Ui, height: f32) {
        let Some(view) = &self.reel else {
            return;
        };
        let ready = !view.reel.videos.is_empty() && !view.reel.pictures.is_empty();
        #[cfg(target_arch = "wasm32")]
        {
            let width = text_width(ui, "Make videos") + 44.0;
            ui.add_enabled_ui(false, |ui| {
                accent_button(ui, "Make videos", vec2(width, height), (height / 2.0) as u8)
            })
            .response
            .on_disabled_hover_text("Videos are made in the desktop app.");
            let _ = ready;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let ctx = ui.ctx().clone();
            if let Some(m) = &self.making {
                let stopping = m.stop.load(std::sync::atomic::Ordering::Relaxed);
                let stop = ui
                    .add_enabled_ui(!stopping, |ui| pill(ui, "Stop", CARD, TEXT, height))
                    .inner
                    .clicked();
                let fraction = m.done as f32 / m.total.max(1) as f32;
                ui.allocate_ui_with_layout(
                    vec2(140.0, height),
                    Layout::top_down(Align::Min).with_main_align(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        let what = if m.frames_only {
                            "frames"
                        } else {
                            m.video.name()
                        };
                        let whose = if m.name == view.name {
                            String::new()
                        } else {
                            format!(" of “{}”", m.name)
                        };
                        let text = if stopping {
                            "Stopping…".to_string()
                        } else {
                            format!("Making {what}{whose} · {}%", (fraction * 100.0) as u32)
                        };
                        ui.label(RichText::new(text).size(12.5).color(TEXT_2));
                        progress(ui, fraction);
                    },
                );
                if stop {
                    m.stop.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                return;
            }
            let width = text_width(ui, "Make videos") + 44.0;
            let make = ui
                .add_enabled_ui(ready, |ui| {
                    accent_button(ui, "Make videos", vec2(width, height), (height / 2.0) as u8)
                })
                .inner
                .on_hover_text(if self.has_ffmpeg() {
                    "Make the videos ticked on the left, as MP4 files"
                } else {
                    "Make the videos ticked on the left, as PNG frames (no ffmpeg)"
                })
                .clicked();
            let made = self.reel.as_ref().is_some_and(|v| !v.made.is_empty());
            if made
                && pill(ui, "Show in folder", CARD, TEXT, height).clicked()
                && let Some(store) = &self.store
            {
                super::reveal(&store.folder.join(store::REELS_FOLDER));
            }
            if make {
                self.make_videos(&ctx);
            }
        }
    }

    // ----- the preview ---------------------------------------------------------------------

    fn reel_preview(&mut self, ui: &mut Ui) {
        let mut play = false;
        let Some(view) = &mut self.reel else {
            return;
        };
        let total = view.reel.duration();
        ui.horizontal(|ui| {
            let mut i = Video::ALL
                .iter()
                .position(|v| *v == view.video)
                .unwrap_or(0);
            let names: Vec<&str> = Video::ALL.iter().map(|v| v.name()).collect();
            if segmented(ui, &names, &mut i, 34.0) {
                view.video = Video::ALL[i];
            }
            ui.add_space(8.0);
            let icon = if view.playing {
                Icon::Pause
            } else {
                Icon::Play
            };
            let tip = if view.playing {
                "Pause (space)"
            } else {
                "Play (space)"
            };
            if icon_button(ui, icon, 34.0, CARD)
                .on_hover_text(tip)
                .clicked()
            {
                play = true;
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("{} / {}", clock(view.time), clock(total)))
                    .size(13.0)
                    .color(TEXT_2),
            );
        });
        ui.add_space(6.0);
        // Scrub.
        ui.spacing_mut().slider_width = ui.available_width();
        ui.visuals_mut().widgets.inactive.bg_fill = LINE;
        let mut t = view.time;
        let scrub = ui.add(
            egui::Slider::new(&mut t, 0.0..=total.max(0.01))
                .show_value(false)
                .trailing_fill(true),
        );
        if scrub.changed() {
            view.time = t;
            view.playing = false;
        }
        ui.add_space(10.0);

        let mut area = ui.available_rect_before_wrap();
        area.max.y -= 22.0;
        let aspect = view.video.aspect();
        let height = area.height().min(area.width() / aspect);
        let frame = Rect::from_min_size(
            pos2(area.center().x - height * aspect / 2.0, area.min.y),
            vec2(height * aspect, height),
        );
        let (time, video) = (view.time, view.video);
        let reel = view.reel.clone();
        self.paint_reel(ui, frame, &reel, video, time);
        if play {
            self.play_or_pause();
        }
    }

    /// One frame of a reel, drawn as the video will show it.
    fn paint_reel(&mut self, ui: &mut Ui, frame: Rect, reel: &Reel, video: Video, t: f64) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().with_clip_rect(frame);
        let rgb = |c: loom_core::site::Color| Color32::from_rgb(c.0[0], c.0[1], c.0[2]);
        painter.rect_filled(frame, CornerRadius::ZERO, rgb(reel.background));
        let a = video.picture();
        let area = Rect::from_min_size(
            frame.min + vec2(a.x * frame.width(), a.y * frame.height()),
            vec2(a.w * frame.width(), a.h * frame.height()),
        );
        let layers = reel.layers_at(t);
        for layer in &layers {
            let name = library_name(&reel.pictures[layer.picture].file).to_string();
            let aspect = self.images.aspect(&name);
            let v = reel.view(
                layer.picture,
                aspect,
                area.width() / area.height(),
                layer.progress,
            );
            let place = v.placement();
            let dest = Rect::from_min_size(
                area.min + vec2(place.area.x * area.width(), place.area.y * area.height()),
                vec2(place.area.w * area.width(), place.area.h * area.height()),
            );
            let uv =
                Rect::from_min_size(pos2(place.uv.x, place.uv.y), vec2(place.uv.w, place.uv.h));
            let tex = self
                .images
                .large(&name)
                .or_else(|| self.images.thumb(&ctx, &name));
            let tint = Color32::WHITE.gamma_multiply(layer.opacity);
            match tex {
                Some(tex) => {
                    painter.add(
                        RectShape::filled(dest, CornerRadius::ZERO, tint)
                            .with_texture(tex.id(), uv),
                    );
                }
                None => {
                    painter.rect_filled(
                        dest,
                        CornerRadius::ZERO,
                        rgb(reel.text).gamma_multiply(0.08 * layer.opacity),
                    );
                }
            }
        }
        // Get the next pictures ready.
        for later in reel.layers_at(t + 1.0) {
            let name = library_name(&reel.pictures[later.picture].file).to_string();
            self.images.thumb(&ctx, &name);
            self.images.request_large(&name);
        }
        // Captions.
        if let (Some(c), true) = (video.caption(), reel.captions) {
            let own =
                !reel.font_file.is_empty() && self.site_font.as_ref().is_some_and(|f| f.drawn);
            let family = loom_reel::fonts::family(reel.font, own);
            let w = frame.width();
            let origin = frame.min + vec2(c.x * w, c.y * frame.height());
            let width = c.w * w;
            let text = rgb(reel.text);
            for (layer, opacity) in layers.iter().zip(Reel::caption_opacities(&layers)) {
                if opacity <= 0.0 {
                    continue;
                }
                let p = &reel.pictures[layer.picture];
                let mut y = origin.y;
                if !p.title.trim().is_empty() {
                    let mut job = egui::text::LayoutJob::simple(
                        p.title.trim().to_string(),
                        FontId::new(reel::TITLE_SIZE * w, family.clone()),
                        text.gamma_multiply(opacity),
                        width,
                    );
                    job.wrap.max_rows = reel::TITLE_LINES;
                    job.wrap.overflow_character = Some('…');
                    let galley = painter.layout_job(job);
                    let h = galley.size().y;
                    painter.galley(pos2(origin.x, y), galley, text);
                    y += h + reel::DETAILS_GAP * w;
                }
                if !p.details.trim().is_empty() {
                    let mut job = egui::text::LayoutJob::simple(
                        p.details.trim().to_string(),
                        FontId::new(reel::DETAILS_SIZE * w, family.clone()),
                        text.gamma_multiply(0.6 * opacity),
                        width,
                    );
                    job.wrap.max_rows = 1;
                    job.wrap.overflow_character = Some('…');
                    painter.galley(pos2(origin.x, y), painter.layout_job(job), text);
                }
            }
        }
        ui.painter().rect_stroke(
            frame,
            CornerRadius::ZERO,
            Stroke::new(1.0, LINE),
            StrokeKind::Outside,
        );
    }
}

/// "spring-4x5.mp4 and spring-9x16.mp4".
fn file_names(paths: &[std::path::PathBuf]) -> String {
    let names: Vec<String> = paths
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    names.join(" and ")
}

fn text_width(ui: &Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_string(), font(14.5), TEXT)
        .size()
        .x
}

fn card(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(CARD)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(caps(title, 10.5, TEXT_3));
            add(ui);
        });
}

fn note(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.0).color(TEXT_2)).wrap());
}

/// A number of seconds, on a slider.
fn seconds_row(ui: &mut Ui, text: &str, value: &mut f32, (low, high): (f32, f32), step: f64) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).size(13.0).color(TEXT_2));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let column = vec2(54.0, 18.0);
            ui.allocate_ui_with_layout(column, Layout::right_to_left(Align::Center), |ui| {
                ui.set_min_size(column);
                let shown = format!("{value:.2}");
                let shown = shown.trim_end_matches('0').trim_end_matches('.');
                ui.label(RichText::new(format!("{shown} s")).size(13.0).color(TEXT));
            });
            ui.visuals_mut().widgets.inactive.bg_fill = LINE;
            ui.add(
                egui::Slider::new(value, low..=high)
                    .step_by(step)
                    .show_value(false)
                    .trailing_fill(true),
            );
        });
    });
}

/// A thin progress bar in the accent colour.
#[cfg(not(target_arch = "wasm32"))]
fn progress(ui: &mut Ui, fraction: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), RAISED);
    let mut done = rect;
    done.set_width(rect.width() * fraction.clamp(0.0, 1.0));
    if done.width() > 0.0 {
        ui.painter()
            .rect_filled(done, CornerRadius::same(4), ACCENT);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod save_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_paths() {
        assert_eq!(reel_file("masters/2026/a.jpg"), "../masters/2026/a.jpg");
        assert_eq!(library_name("../masters/2026/a.jpg"), "masters/2026/a.jpg");
        assert_eq!(library_name(&reel_file("/photos/b.jpg")), "/photos/b.jpg");
        assert_eq!(tidy_name(" 2026/Spring: reel. "), "2026-Spring - reel");
        assert_eq!(tidy_name("a:b?"), "a-b-");
        assert_eq!(clock(65.4), "1:05");
        assert_eq!(clock(0.0), "0:00");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn reels_follow_their_pictures() {
        let mut reel = Reel {
            pictures: vec![
                Picture::new("../masters/a.jpg"),
                Picture::new("/photos/b.jpg"),
                Picture::new("../masters/c.jpg"),
            ],
            ..Reel::default()
        };
        let renames: HashMap<String, String> = [
            (
                "masters/a.jpg".to_string(),
                "masters/2026/001.jpg".to_string(),
            ),
            (
                "/photos/b.jpg".to_string(),
                "masters/2026/002.jpg".to_string(),
            ),
        ]
        .into();
        assert!(follow(&mut reel, &renames));
        let files: Vec<&str> = reel.pictures.iter().map(|p| p.file.as_str()).collect();
        assert_eq!(
            files,
            [
                "../masters/2026/001.jpg",
                "../masters/2026/002.jpg",
                "../masters/c.jpg"
            ]
        );
        assert!(!follow(&mut reel, &renames), "nothing more to change");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_reel_changed_outside_is_noticed() {
        let dir = std::env::temp_dir().join(format!("loom-test-outside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut store = store::Store {
            folder: dir.clone(),
        };
        let reel = Reel {
            pictures: vec![Picture::new("../masters/a.jpg")],
            ..Reel::default()
        };
        let seen = store::save_reel(&mut store, "spring", &reel).unwrap();
        assert!(seen.is_some());
        assert_eq!(store::reel_seen(&store, "spring"), seen);
        assert_eq!(changed_outside(&store, "spring", seen).unwrap(), None);
        // Edited by hand.
        std::fs::write(dir.join("reels/spring.reel"), "seconds: 7\n").unwrap();
        assert_ne!(store::reel_seen(&store, "spring"), seen);
        assert_eq!(
            changed_outside(&store, "spring", seen).unwrap().as_deref(),
            Some("seconds: 7\n")
        );
        // Removed: nothing to keep.
        std::fs::remove_file(dir.join("reels/spring.reel")).unwrap();
        assert_eq!(store::reel_seen(&store, "spring"), None);
        assert_eq!(changed_outside(&store, "spring", seen).unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn consolidate_brings_the_reels_along() {
        let base = std::env::temp_dir().join(format!("loom-test-reels-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (old, new) = (base.join("old"), base.join("new"));
        std::fs::create_dir_all(old.join("reels")).unwrap();
        std::fs::create_dir_all(new.join("reels")).unwrap();
        let reel = |file: &str| {
            Reel {
                pictures: vec![Picture::new(file)],
                ..Reel::default()
            }
            .to_text()
        };
        std::fs::write(old.join("reels/spring.reel"), reel("../masters/a.jpg")).unwrap();
        std::fs::write(old.join("reels/same.reel"), reel("../masters/a.jpg")).unwrap();
        std::fs::write(old.join("reels/broken.reel"), "seconds: lots\n").unwrap();
        std::fs::write(new.join("reels/Same.reel"), "theirs").unwrap();
        let renames: HashMap<String, String> = [(
            "masters/a.jpg".to_string(),
            "masters/2026/001.jpg".to_string(),
        )]
        .into();
        let from = store::Store {
            folder: old.clone(),
        };
        let mut to = store::Store {
            folder: new.clone(),
        };
        assert_eq!(bring_reels(&from, &mut to, &renames), 0);
        let spring = store::load_reel(&to, "spring").unwrap();
        assert_eq!(spring.pictures[0].file, "../masters/2026/001.jpg");
        // Theirs is kept; one that can't be read goes along as it is.
        assert_eq!(
            std::fs::read_to_string(new.join("reels/Same.reel")).unwrap(),
            "theirs"
        );
        let mut there: Vec<String> = std::fs::read_dir(new.join("reels"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        there.sort();
        assert_eq!(there, ["Same.reel", "broken.reel", "spring.reel"]);
        assert_eq!(
            std::fs::read_to_string(new.join("reels/broken.reel")).unwrap(),
            "seconds: lots\n"
        );
        // The old library is untouched.
        let old_spring = store::load_reel(&from, "spring").unwrap();
        assert_eq!(old_spring.pictures[0].file, "../masters/a.jpg");
        // In place: only reels that change are written.
        let mut here = store::Store {
            folder: old.clone(),
        };
        assert_eq!(bring_reels(&from, &mut here, &renames), 0);
        assert_eq!(
            store::load_reel(&here, "spring").unwrap().pictures[0].file,
            "../masters/2026/001.jpg"
        );
        assert_eq!(
            std::fs::read_to_string(old.join("reels/broken.reel")).unwrap(),
            "seconds: lots\n"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
