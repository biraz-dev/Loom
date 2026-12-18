//! What the UI knows about each picture, keyed by filename: where to read it
//! from, its shape, and its textures.
//!
//! Thumbnails are requested the first time a tile is painted and uploaded to
//! the GPU on the paint after they arrive. Ones that leave the screen before
//! they're decoded are taken out of the queue, and only the most recently
//! seen few pages of thumbnails are held; the rest come back (quickly, from
//! the cache) when shown again. A few large views are kept for flipping
//! through; older ones are dropped.

use crate::thumbs::{Kind, Source, Thumbnailer};
use eframe::egui::{self, TextureHandle, TextureOptions, epaint::textures::TextureFilter};
use std::collections::{HashMap, VecDeque};

/// Shape assumed before a picture has loaded (4:5, like the default grid).
pub const DEFAULT_ASPECT: f32 = 0.8;
/// How many large views to keep.
const LARGE_KEEP: usize = 6;
/// How many thumbnails to hold: three pages' worth. (A screen never shows
/// more than one page, and ones let go come back quickly from the cache.)
const THUMB_KEEP: usize = 270;
/// Let a few more build up before letting go, so it isn't every frame.
const THUMB_SLACK: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Known from the saved library, but there is nothing to read yet
    /// (browser: the file needs dropping in again).
    Waiting,
    /// Ready to load when first shown.
    Idle,
    Loading,
    Ready,
    /// The file couldn't be found or read.
    Missing,
}

struct Picture {
    generation: u64,
    source: Option<Source>,
    status: Status,
    /// Decoded, waiting to be uploaded on first paint.
    pending: Option<egui::ColorImage>,
    texture: Option<TextureHandle>,
    aspect: f32,
    aspect_pixels: usize,
    large: Option<TextureHandle>,
    large_requested: bool,
    detail_requested: bool,
    /// The frame its thumbnail was last shown in.
    seen: u64,
}

impl Picture {
    fn new() -> Self {
        Self {
            generation: 0,
            source: None,
            status: Status::Waiting,
            pending: None,
            texture: None,
            aspect: DEFAULT_ASPECT,
            aspect_pixels: 0,
            large: None,
            large_requested: false,
            detail_requested: false,
            seen: 0,
        }
    }

    fn holds_thumb(&self) -> bool {
        self.texture.is_some() || self.pending.is_some()
    }
}

pub struct Images {
    pictures: HashMap<String, Picture>,
    worker: Thumbnailer,
    large_recent: VecDeque<String>,
    /// The one close-up kept for zooming in while flipping.
    detail: Option<(String, TextureHandle)>,
    /// The frame being drawn.
    frame: u64,
    /// Thumbnails asked for and not back yet.
    queued: Vec<String>,
    /// New thumbnails arrived: check how many are held.
    grew: bool,
    /// Results are matched to pictures by name; when names change meaning
    /// (another library, renamed files) this moves on, and results asked
    /// for before are dropped instead of landing on the wrong picture.
    generation: u64,
}

fn options() -> TextureOptions {
    TextureOptions {
        mipmap_mode: Some(TextureFilter::Linear),
        ..TextureOptions::LINEAR
    }
}

impl Images {
    pub fn new(ctx: &egui::Context) -> Self {
        Self {
            pictures: HashMap::new(),
            worker: Thumbnailer::new(ctx),
            large_recent: VecDeque::new(),
            detail: None,
            frame: 0,
            queued: Vec::new(),
            grew: false,
            generation: 0,
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn original(&self, name: &str) -> Option<egui::DroppedFileHandle> {
        let Source::File(file) = self.pictures.get(name)?.source.as_ref()?;
        Some(file.clone())
    }

    pub fn copy_source(&self, name: &str) -> Option<Source> {
        self.pictures.get(name)?.source.clone()
    }

    /// Say where a picture can be read from; it loads when first shown.
    pub fn set_source(&mut self, name: &str, source: Source) {
        if self.pictures.contains_key(name) {
            self.forget(name);
        }
        self.generation += 1;
        self.pictures.insert(
            name.to_owned(),
            Picture {
                generation: self.generation,
                source: Some(source),
                status: Status::Idle,
                ..Picture::new()
            },
        );
    }

    /// Pictures under new names (after renaming or consolidating), keeping
    /// everything already loaded: (old name, new name, where it is now).
    /// All at once, so that names can swap or follow one another.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn rename(&mut self, renames: Vec<(String, String, Source)>) {
        let mut moved = Vec::new();
        let mut names = HashMap::new();
        for (old, new, source) in renames {
            if let Some(mut p) = self.pictures.remove(&old) {
                p.source = Some(source);
                moved.push((new.clone(), p));
            }
            names.insert(old, new);
        }
        for (new, p) in moved {
            self.pictures.insert(new, p);
        }
        for n in &mut self.large_recent {
            if let Some(new) = names.get(n) {
                *n = new.clone();
            }
        }
        if let Some((n, _)) = &mut self.detail
            && let Some(new) = names.get(n)
        {
            *n = new.clone();
        }
        self.start_over();
    }

    /// Names changed meaning: whatever was asked for and isn't back yet is
    /// let go, and asked for again (under the new names) when shown.
    #[cfg(not(target_arch = "wasm32"))]
    fn start_over(&mut self) {
        self.generation += 1;
        self.worker.cancel(&self.queued);
        self.queued.clear();
        for p in self.pictures.values_mut() {
            p.generation = self.generation;
            if p.status == Status::Loading {
                p.status = Status::Idle;
            }
            if p.large.is_none() {
                p.large_requested = false;
            }
            p.detail_requested = false;
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn mark_missing(&mut self, name: &str) {
        self.pictures
            .entry(name.to_string())
            .or_insert_with(Picture::new)
            .status = Status::Missing;
    }

    pub fn status(&self, name: &str) -> Status {
        self.pictures
            .get(name)
            .map_or(Status::Waiting, |p| p.status)
    }

    /// True if the picture itself is (or will be) available.
    pub fn has_picture(&self, name: &str) -> bool {
        matches!(
            self.status(name),
            Status::Idle | Status::Loading | Status::Ready
        )
    }

    pub fn aspect(&self, name: &str) -> f32 {
        self.pictures.get(name).map_or(DEFAULT_ASPECT, |p| p.aspect)
    }

    /// The thumbnail texture, loading it if this is the first time it's shown.
    pub fn thumb(&mut self, ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
        let p = self.pictures.get_mut(name)?;
        p.seen = self.frame;
        if p.status == Status::Idle
            && let Some(src) = &p.source
        {
            self.worker.request(name, Kind::Thumb, src, p.generation);
            p.status = Status::Loading;
            self.queued.push(name.to_string());
        }
        if p.texture.is_none()
            && let Some(img) = p.pending.take()
        {
            p.texture = Some(ctx.load_texture(format!("thumb:{name}"), img, options()));
        }
        p.texture.clone()
    }

    /// The large view if it's ready; otherwise asks for it and returns None.
    pub fn large(&mut self, name: &str) -> Option<TextureHandle> {
        self.request_large(name);
        let large = self.pictures.get(name)?.large.clone();
        if large.is_some() {
            self.large_recent.retain(|n| n != name);
            self.large_recent.push_back(name.to_string());
        }
        large
    }

    pub fn request_large(&mut self, name: &str) {
        let Some(p) = self.pictures.get_mut(name) else {
            return;
        };
        if !p.large_requested
            && p.large.is_none()
            && matches!(p.status, Status::Idle | Status::Loading | Status::Ready)
            && let Some(src) = &p.source
        {
            self.worker.request(name, Kind::Large, src, p.generation);
            p.large_requested = true;
        }
    }

    /// The close-up if it's ready; otherwise asks for it and returns None.
    pub fn detail(&mut self, name: &str) -> Option<TextureHandle> {
        if let Some((n, tex)) = &self.detail
            && n == name
        {
            return Some(tex.clone());
        }
        let p = self.pictures.get_mut(name)?;
        if !p.detail_requested
            && matches!(p.status, Status::Idle | Status::Loading | Status::Ready)
            && let Some(src) = &p.source
        {
            self.worker.request(name, Kind::Detail, src, p.generation);
            p.detail_requested = true;
        }
        None
    }

    /// Take in finished decodes (at the start of each frame). Returns true
    /// if anything changed.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        self.frame = ctx.cumulative_pass_nr();
        let mut changed = false;
        let done: Vec<_> = self.worker.poll().collect();
        for d in done {
            let Some(p) = self.pictures.get_mut(&d.name) else {
                continue;
            };
            // A late result for an earlier file with this name must not
            // replace the new picture or invalidate unrelated requests.
            if d.generation != p.generation {
                continue;
            }
            // Any of the three resolutions may arrive first. Retain the
            // best known proportions even after its texture is evicted.
            if let Ok(img) = &d.image {
                let [w, h] = img.size;
                if w.max(h) > p.aspect_pixels {
                    p.aspect = w as f32 / h.max(1) as f32;
                    p.aspect_pixels = w.max(h);
                }
            }
            changed = true;
            match (d.kind, d.image) {
                (Kind::Thumb, Ok(img)) => {
                    p.pending = Some(img);
                    p.texture = None;
                    p.status = Status::Ready;
                    self.grew = true;
                }
                (Kind::Thumb, Err(_)) => p.status = Status::Missing,
                (Kind::Large, Ok(img)) => {
                    p.large = Some(ctx.load_texture(format!("large:{}", d.name), img, options()));
                    self.large_recent.retain(|n| n != &d.name);
                    self.large_recent.push_back(d.name.clone());
                }
                (Kind::Large, Err(_)) => {}
                (Kind::Detail, Ok(img)) => {
                    // Only one close-up at a time: they're big.
                    if let Some((old, _)) = self.detail.take()
                        && let Some(o) = self.pictures.get_mut(&old)
                    {
                        o.detail_requested = false;
                    }
                    let Some(p) = self.pictures.get_mut(&d.name) else {
                        continue;
                    };
                    p.detail_requested = false;
                    let tex = ctx.load_texture(format!("detail:{}", d.name), img, options());
                    self.detail = Some((d.name.clone(), tex));
                }
                (Kind::Detail, Err(_)) => {}
            }
        }
        while self.large_recent.len() > LARGE_KEEP {
            if let Some(old) = self.large_recent.pop_front()
                && let Some(p) = self.pictures.get_mut(&old)
            {
                p.large = None;
                p.large_requested = false;
            }
        }
        let pictures = &self.pictures;
        self.queued
            .retain(|n| pictures.get(n).is_some_and(|p| p.status == Status::Loading));
        changed
    }

    /// After drawing: thumbnails asked for but gone from the screen before
    /// they were decoded leave the queue (what's on screen now comes first),
    /// and the longest-unseen thumbnails beyond three pages are let go.
    pub fn end_frame(&mut self) {
        let frame = self.frame;
        let gone: Vec<String> = self
            .queued
            .iter()
            .filter(|n| {
                self.pictures
                    .get(*n)
                    .is_some_and(|p| p.status == Status::Loading && p.seen < frame)
            })
            .cloned()
            .collect();
        if !gone.is_empty() {
            self.worker.cancel(&gone);
            for n in &gone {
                if let Some(p) = self.pictures.get_mut(n) {
                    p.status = Status::Idle; // asked for again when shown
                }
            }
            self.queued.retain(|n| !gone.contains(n));
        }
        if std::mem::take(&mut self.grew) {
            self.trim_thumbs();
        }
    }

    fn trim_thumbs(&mut self) {
        let held = self.pictures.values().filter(|p| p.holds_thumb()).count();
        if held <= THUMB_KEEP + THUMB_SLACK {
            return;
        }
        let frame = self.frame;
        let mut unseen: Vec<(u64, String)> = self
            .pictures
            .iter()
            .filter(|(_, p)| p.holds_thumb() && p.seen < frame)
            .map(|(n, p)| (p.seen, n.clone()))
            .collect();
        unseen.sort_unstable();
        for (_, name) in unseen.into_iter().take(held - THUMB_KEEP) {
            if let Some(p) = self.pictures.get_mut(&name) {
                p.texture = None;
                p.pending = None;
                if p.status == Status::Ready {
                    p.status = Status::Idle;
                }
            }
        }
    }

    /// Forget everything (when another library is opened).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn clear(&mut self) {
        self.start_over();
        self.pictures.clear();
        self.large_recent.clear();
        self.detail = None;
    }

    pub fn forget(&mut self, name: &str) {
        self.pictures.remove(name);
        if let Some(i) = self.queued.iter().position(|n| n == name) {
            self.worker.cancel(&self.queued[i..=i]);
            self.queued.swap_remove(i);
        }
        self.large_recent.retain(|n| n != name);
        if self.detail.as_ref().is_some_and(|(n, _)| n == name) {
            self.detail = None;
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn picture(images: &mut Images, name: &str) {
        let path = std::env::temp_dir().join(format!("loom-no-such-{name}.jpg"));
        images.set_source(name, Source::Path(path));
    }

    #[test]
    fn reconnecting_a_filename_forgets_the_old_crop_and_close_up() {
        let ctx = egui::Context::default();
        let mut images = Images::new(&ctx);
        picture(&mut images, "bronze");
        images.pictures.get_mut("bronze").unwrap().aspect = 1.7;
        images.detail = Some((
            "bronze".into(),
            ctx.load_texture(
                "old",
                egui::ColorImage::filled([17, 10], egui::Color32::WHITE),
                options(),
            ),
        ));
        images.set_source("bronze", Source::Path("new.jpg".into()));
        assert!(images.detail.is_none());
        assert_eq!(images.aspect("bronze"), DEFAULT_ASPECT);
    }

    #[test]
    fn large_preview_knows_the_shape_even_before_a_thumbnail_is_requested() {
        let ctx = egui::Context::default();
        let mut images = Images::new(&ctx);
        let path = std::env::temp_dir().join(format!("loom-landscape-{}.png", std::process::id()));
        image::RgbImage::new(60, 20).save(&path).unwrap();
        images.set_source("wide.png", Source::Path(path.clone()));
        images.request_large("wide.png");
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !images.poll(&ctx) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::fs::remove_file(&path).unwrap();
        assert!(images.large("wide.png").is_some());
        assert_eq!(images.aspect("wide.png"), 3.0);
    }

    #[test]
    fn thumbnails_gone_from_the_screen_leave_the_queue() {
        let ctx = egui::Context::default();
        let mut images = Images::new(&ctx);
        picture(&mut images, "a");
        picture(&mut images, "b");
        images.frame = 1;
        images.thumb(&ctx, "a");
        images.thumb(&ctx, "b");
        images.end_frame(); // both on screen: both wanted
        assert_eq!(images.queued.len(), 2);
        images.frame = 2;
        images.thumb(&ctx, "a"); // only "a" still on screen
        images.end_frame();
        assert_eq!(images.status("a"), Status::Loading);
        assert_eq!(images.status("b"), Status::Idle); // asked for again when shown
        assert_eq!(images.queued, ["a"]);
    }

    #[test]
    fn only_the_latest_pages_of_thumbnails_are_held() {
        let ctx = egui::Context::default();
        let mut images = Images::new(&ctx);
        let n = THUMB_KEEP + THUMB_SLACK + 10;
        for k in 0..n {
            let name = format!("p{k}");
            picture(&mut images, &name);
            let p = images.pictures.get_mut(&name).unwrap();
            p.pending = Some(egui::ColorImage::filled([1, 1], egui::Color32::BLACK));
            p.status = Status::Ready;
            p.seen = k as u64; // p0 is the longest unseen
        }
        images.frame = n as u64;
        images.grew = true;
        images.end_frame();
        let held: Vec<usize> = (0..n)
            .filter(|k| images.pictures[&format!("p{k}")].holds_thumb())
            .collect();
        assert_eq!(held.len(), THUMB_KEEP);
        assert_eq!(held[0], n - THUMB_KEEP, "the longest unseen go first");
        assert_eq!(images.status("p0"), Status::Idle);
        assert_eq!(images.status(&format!("p{}", n - 1)), Status::Ready);
    }

    #[test]
    fn renamed_pictures_keep_their_own_picture_whatever_the_order() {
        let ctx = egui::Context::default();
        let path = |n: &str| Source::Path(std::env::temp_dir().join(format!("{n}.jpg")));
        // study → study-blue, and old → study: a chain, in both orders.
        for flip in [false, true] {
            let mut images = Images::new(&ctx);
            picture(&mut images, "study");
            picture(&mut images, "old");
            images.pictures.get_mut("study").unwrap().aspect = 1.0;
            images.pictures.get_mut("old").unwrap().aspect = 2.0;
            let mut renames = vec![
                (
                    "study".to_string(),
                    "study-blue".to_string(),
                    path("study-blue"),
                ),
                ("old".to_string(), "study".to_string(), path("study")),
            ];
            if flip {
                renames.reverse();
            }
            images.rename(renames);
            assert_eq!(images.aspect("study-blue"), 1.0, "flip: {flip}");
            assert_eq!(images.aspect("study"), 2.0, "flip: {flip}");
        }
    }

    #[test]
    fn results_asked_for_under_old_names_are_dropped() {
        let ctx = egui::Context::default();
        let mut images = Images::new(&ctx);
        picture(&mut images, "a");
        images.frame = 1;
        images.thumb(&ctx, "a");
        assert_eq!(images.status("a"), Status::Loading);
        let asked = images.generation;
        images.rename(vec![(
            "a".into(),
            "b".into(),
            Source::Path("/elsewhere/b.jpg".into()),
        )]);
        assert_ne!(images.generation, asked);
        // Asked again under its new name when shown.
        assert_eq!(images.status("b"), Status::Idle);
        assert!(images.queued.is_empty());
    }
}
