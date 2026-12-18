//! Image decoding, kept off the UI path.
//!
//! A file is read and decoded in the background, scaled down, turned the
//! right way up, and only the small result is handed to the UI, which
//! uploads it to the GPU when it is first painted.
//!
//! - Desktop: a few worker threads share one queue. Large views jump the
//!   queue, and thumbnails that have gone off screen are taken out of it.
//!   Thumbnails are also kept in the system's cache folder (never in the
//!   library), so a library opens quickly the next time.
//! - Web: the browser reads the file asynchronously; decoding then runs as a
//!   local async task between frames (wasm has no threads here).

mod movie;

use eframe::egui;
use std::sync::mpsc;

/// Longest edge of a grid thumbnail, in pixels.
pub const THUMB_SIZE: u32 = 512;
/// Longest edge of the large view used when flipping through.
pub const LARGE_SIZE: u32 = 1600;
/// Longest edge of the close-up used when zooming in while flipping.
pub const DETAIL_SIZE: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Thumb,
    Large,
    Detail,
}

impl Kind {
    fn max_side(self) -> u32 {
        match self {
            Kind::Thumb => THUMB_SIZE,
            Kind::Large => LARGE_SIZE,
            Kind::Detail => DETAIL_SIZE,
        }
    }
}

/// Where an image's bytes come from.
#[derive(Clone)]
pub enum Source {
    #[cfg(not(target_arch = "wasm32"))]
    Path(std::path::PathBuf),
    #[cfg(target_arch = "wasm32")]
    File(egui::DroppedFileHandle),
}

pub struct Done {
    pub name: String,
    pub kind: Kind,
    /// Which set of names it was asked for under (see `Images::generation`).
    pub generation: u64,
    pub image: Result<egui::ColorImage, String>,
}

pub struct Thumbnailer {
    results_rx: mpsc::Receiver<Done>,
    #[cfg(target_arch = "wasm32")]
    results_tx: mpsc::Sender<Done>,
    #[cfg(target_arch = "wasm32")]
    ctx: egui::Context,
    #[cfg(not(target_arch = "wasm32"))]
    queue: native::Queue,
}

impl Thumbnailer {
    pub fn new(ctx: &egui::Context) -> Self {
        let (results_tx, results_rx) = mpsc::channel();
        #[cfg(not(target_arch = "wasm32"))]
        {
            Self {
                results_rx,
                queue: native::start(ctx.clone(), results_tx),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self {
                results_rx,
                results_tx,
                ctx: ctx.clone(),
            }
        }
    }

    pub fn request(&self, name: &str, kind: Kind, source: &Source, generation: u64) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Source::Path(path) = source;
            self.queue.push(native::Job {
                name: name.to_string(),
                kind,
                generation,
                path: path.clone(),
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let Source::File(file) = source.clone();
            let tx = self.results_tx.clone();
            let ctx = self.ctx.clone();
            let name = name.to_string();
            if loom_core::instagram::valid_video(&name) {
                let complete = move |image| {
                    let _ = tx.send(Done {
                        name,
                        kind,
                        generation,
                        image,
                    });
                    ctx.request_repaint();
                };
                if let Some(file) = file.web_file() {
                    movie::request(file, complete);
                } else {
                    complete(Err("Video file unavailable.".into()));
                }
                return;
            }
            wasm_bindgen_futures::spawn_local(async move {
                let max = kind.max_side();
                let image = decode_file(&file, Some(max))
                    .await
                    .map(|decoded| color_image(&scale(decoded, max)));
                let _ = tx.send(Done {
                    name,
                    kind,
                    generation,
                    image,
                });
                ctx.request_repaint();
            });
        }
    }

    /// Thumbnails asked for that aren't wanted any more (scrolled or paged
    /// away): take them out of the queue if they haven't started.
    pub fn cancel(&self, names: &[String]) {
        #[cfg(not(target_arch = "wasm32"))]
        self.queue.cancel(names);
        #[cfg(target_arch = "wasm32")]
        let _ = names;
    }

    /// Finished images since the last call.
    pub fn poll(&self) -> impl Iterator<Item = Done> + '_ {
        self.results_rx.try_iter()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Thumbnailer {
    fn drop(&mut self) {
        self.queue.shutdown();
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::{Done, Kind, cache::Cache, color_image, preview};
    use eframe::egui;
    use std::collections::VecDeque;
    use std::sync::{Arc, Condvar, Mutex, mpsc};

    pub struct Job {
        pub name: String,
        pub kind: Kind,
        pub generation: u64,
        pub path: std::path::PathBuf,
    }

    #[derive(Default)]
    struct Pending {
        jobs: VecDeque<Job>,
        closed: bool,
    }

    #[derive(Clone)]
    pub struct Queue(Arc<(Mutex<Pending>, Condvar)>);

    impl Queue {
        pub fn push(&self, job: Job) {
            let (lock, cvar) = &*self.0;
            let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
            match job.kind {
                Kind::Large | Kind::Detail => q.jobs.push_front(job), // someone is looking at it now
                Kind::Thumb => q.jobs.push_back(job),
            }
            cvar.notify_one();
        }

        pub fn cancel(&self, names: &[String]) {
            let (lock, _) = &*self.0;
            let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
            q.jobs
                .retain(|j| j.kind != Kind::Thumb || !names.contains(&j.name));
        }

        pub fn shutdown(&self) {
            let (lock, cvar) = &*self.0;
            let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
            q.closed = true;
            q.jobs.clear();
            cvar.notify_all();
        }

        fn pop(&self) -> Option<Job> {
            let (lock, cvar) = &*self.0;
            let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
            while q.jobs.is_empty() && !q.closed {
                q = cvar.wait(q).unwrap_or_else(|e| e.into_inner());
            }
            q.jobs.pop_front()
        }
    }

    /// How many pictures to decode at once: all but one core (left for the
    /// interface), and no more than four, since each big photo takes a lot
    /// of memory while it's open.
    fn workers() -> usize {
        std::thread::available_parallelism()
            .map_or(1, |n| n.get().saturating_sub(1))
            .clamp(1, 4)
    }

    pub fn start(ctx: egui::Context, tx: mpsc::Sender<Done>) -> Queue {
        let queue = Queue(Arc::default());
        let cache = Cache::open();
        for i in 0..workers() {
            let (queue, tx, ctx, cache) = (queue.clone(), tx.clone(), ctx.clone(), cache.clone());
            std::thread::Builder::new()
                .name(format!("loom-images-{i}"))
                .spawn(move || {
                    while let Some(job) = queue.pop() {
                        let max_side = job.kind.max_side();
                        // Thumbnails come from the cache when they can.
                        let cached = (job.kind == Kind::Thumb)
                            .then(|| cache.as_ref().and_then(|c| c.key(&job.path)))
                            .flatten();
                        let hit = cached.as_ref().and_then(|key| cache.as_ref()?.load(key));
                        let fresh = hit.is_none();
                        let image = match hit {
                            Some(img) => Ok(img),
                            None if loom_core::instagram::valid_video(&job.name) => {
                                super::movie::frame(&job.path)
                            }
                            None => std::fs::read(&job.path)
                                .map_err(|e| e.to_string())
                                .and_then(|b| preview(&b, max_side)),
                        };
                        let done = Done {
                            name: job.name,
                            kind: job.kind,
                            generation: job.generation,
                            image: image.as_ref().map(color_image).map_err(Clone::clone),
                        };
                        if tx.send(done).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                        // Kept for next time, once the picture is on screen.
                        if let (true, Some(key), Some(cache), Ok(img)) =
                            (fresh, &cached, &cache, &image)
                        {
                            cache.store(key, img);
                        }
                    }
                })
                .expect("failed to start an image thread");
        }
        // Keep the cache from growing without end, out of everyone's way.
        if let Some(cache) = cache {
            let _ = std::thread::Builder::new()
                .name("loom-cache-tidy".into())
                .spawn(move || cache.tidy());
        }
        queue
    }
}

/// Thumbnails kept between sessions, in the system's cache folder. Each is
/// named after the picture's path, size and modification time, so an edited
/// picture gets a fresh one; the oldest are cleared away past a size limit.
#[cfg(not(target_arch = "wasm32"))]
mod cache {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Change when thumbnails are made differently, so old ones aren't used.
    const VERSION: u32 = 2; // Display thumbnails in sRGB for tagged originals.
    /// The cache stays under this size (about 20,000 thumbnails).
    const MAX_BYTES: u64 = 1 << 30;

    #[derive(Clone)]
    pub struct Cache {
        dir: PathBuf,
    }

    impl Cache {
        pub fn open() -> Option<Cache> {
            let dir = crate::recent::cache_dir()?.join("thumbnails");
            std::fs::create_dir_all(&dir).ok()?;
            Some(Cache { dir })
        }

        /// The name of a picture's thumbnail, as the file is now.
        pub fn key(&self, path: &Path) -> Option<String> {
            let meta = std::fs::metadata(path).ok()?;
            let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            let mut hash = Fnv::default();
            hash.write(&VERSION.to_le_bytes());
            hash.write(&super::THUMB_SIZE.to_le_bytes());
            hash.write(path.as_os_str().as_encoded_bytes());
            hash.write(&meta.len().to_le_bytes());
            hash.write(&modified.as_secs().to_le_bytes());
            hash.write(&modified.subsec_nanos().to_le_bytes());
            Some(format!("{:016x}", hash.0))
        }

        pub fn load(&self, key: &str) -> Option<image::RgbaImage> {
            ["jpg", "png"].into_iter().find_map(|ext| {
                let path = self.dir.join(format!("{key}.{ext}"));
                let bytes = std::fs::read(&path).ok()?;
                // Just used: the last to be cleared away.
                let _ = std::fs::File::options()
                    .write(true)
                    .open(&path)
                    .and_then(|f| f.set_modified(SystemTime::now()));
                Some(image::load_from_memory(&bytes).ok()?.into_rgba8())
            })
        }

        /// Save a thumbnail: JPEG, or PNG if it has see-through parts.
        /// Written aside first, so a half-written one is never read.
        pub fn store(&self, key: &str, img: &image::RgbaImage) {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let opaque = img.pixels().all(|p| p.0[3] == 255);
            let mut bytes = Vec::new();
            let written = if opaque {
                let rgb = image::DynamicImage::ImageRgba8(img.clone()).into_rgb8();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90)
                    .encode_image(&rgb)
            } else {
                img.write_to(
                    &mut std::io::Cursor::new(&mut bytes),
                    image::ImageFormat::Png,
                )
            };
            if written.is_err() {
                return;
            }
            let ext = if opaque { "jpg" } else { "png" };
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let tmp = self
                .dir
                .join(format!(".{key}.{}-{n}.saving", std::process::id()));
            if std::fs::write(&tmp, &bytes).is_ok()
                && std::fs::rename(&tmp, self.dir.join(format!("{key}.{ext}"))).is_err()
            {
                let _ = std::fs::remove_file(&tmp);
            }
        }

        /// Past the size limit, clear away the least recently used
        /// thumbnails, down to three quarters of it.
        pub fn tidy(&self) {
            let Ok(entries) = std::fs::read_dir(&self.dir) else {
                return;
            };
            let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
                .filter_map(Result::ok)
                .filter_map(|e| {
                    let meta = e.metadata().ok()?;
                    meta.is_file()
                        .then(|| (meta.modified().unwrap_or(UNIX_EPOCH), meta.len(), e.path()))
                })
                .collect();
            let mut total: u64 = files.iter().map(|f| f.1).sum();
            if total <= MAX_BYTES {
                return;
            }
            files.sort();
            for (_, len, path) in files {
                if total <= MAX_BYTES / 4 * 3 {
                    break;
                }
                if std::fs::remove_file(path).is_ok() {
                    total -= len;
                }
            }
        }
    }

    /// FNV-1a: a small hash that stays the same between versions of Rust.
    struct Fnv(u64);

    impl Default for Fnv {
        fn default() -> Self {
            Fnv(0xcbf2_9ce4_8422_2325)
        }
    }

    impl Fnv {
        fn write(&mut self, bytes: &[u8]) {
            for &b in bytes {
                self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn thumbnails_are_kept_and_found_again() {
            let dir = std::env::temp_dir().join(format!("loom-test-cache-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let cache = Cache { dir: dir.clone() };
            let picture = dir.join("picture.png");
            std::fs::write(&picture, b"pretend picture").unwrap();
            let key = cache.key(&picture).unwrap();
            assert_eq!(cache.key(&picture), Some(key.clone()));
            assert!(cache.load(&key).is_none());

            let opaque = image::RgbaImage::from_pixel(40, 30, image::Rgba([200, 100, 50, 255]));
            cache.store(&key, &opaque);
            let back = cache.load(&key).unwrap();
            assert_eq!(back.dimensions(), (40, 30));
            assert!(dir.join(format!("{key}.jpg")).is_file());

            // See-through pixels are kept exactly (PNG).
            let clear = image::RgbaImage::from_pixel(8, 8, image::Rgba([10, 20, 30, 0]));
            cache.store("clear", &clear);
            assert_eq!(cache.load("clear").unwrap(), clear);

            // An edited picture is a different thumbnail.
            std::fs::write(&picture, b"pretend picture, edited").unwrap();
            assert_ne!(cache.key(&picture).unwrap(), key);
            // No half-written files left lying around.
            assert!(std::fs::read_dir(&dir).unwrap().all(|e| {
                !e.unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".saving")
            }));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

pub use loom_reel::photo::{Decoded, decode};

/// A transparent master needs a deliberate background for a JPEG. Do
/// this before resampling so hidden RGB values don't bleed into the edges.
pub fn on_white(img: image::DynamicImage) -> image::RgbImage {
    if !img.color().has_alpha() {
        return img.into_rgb8();
    }
    flatten(&img)
}

pub fn flatten(img: &image::DynamicImage) -> image::RgbImage {
    let pixels;
    let rgba = match img.as_rgba8() {
        Some(p) => p,
        None => {
            pixels = img.to_rgba8();
            &pixels
        }
    };
    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let blend = |c: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32)) / 255) as u8;
        image::Rgb([blend(r), blend(g), blend(b)])
    })
}

/// Web AVIF is decoded asynchronously by the browser, which also applies
/// orientation and converts to the canvas's sRGB space. Share this path
/// with the ZIP writer so it sees the same picture as the preview.
#[cfg(target_arch = "wasm32")]
pub async fn decode_file(
    file: &egui::DroppedFileHandle,
    max_side: Option<u32>,
) -> Result<Decoded, String> {
    let bytes = file.bytes_async().await?;
    decode_browser(&bytes, file.web_file(), max_side).await
}

#[cfg(target_arch = "wasm32")]
pub async fn decode_browser(
    bytes: &[u8],
    file: Option<&web_sys::File>,
    max_side: Option<u32>,
) -> Result<Decoded, String> {
    if loom_reel::photo::is_avif(bytes)
        && let Some(blob) = file
        && let Ok(decoded) = canvas_avif(blob, max_side).await
    {
        return Ok(decoded);
    }
    // Fall back to Loom's AV1 reader on browsers without native AVIF.
    decode(bytes)
}

#[cfg(target_arch = "wasm32")]
async fn canvas_avif(blob: &web_sys::File, max_side: Option<u32>) -> Result<Decoded, String> {
    use eframe::wasm_bindgen::{JsCast as _, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{
        CanvasRenderingContext2d, HtmlCanvasElement, ImageBitmap, OffscreenCanvas,
        OffscreenCanvasRenderingContext2d, WorkerGlobalScope,
    };
    let window = web_sys::window();
    let unsupported =
        |_: JsValue| "This browser couldn't decode the AVIF. Try the desktop app.".to_owned();
    let promise = if let Some(window) = &window {
        window.create_image_bitmap_with_blob(blob)
    } else {
        web_sys::js_sys::global()
            .dyn_into::<WorkerGlobalScope>()
            .map_err(|_| "No browser image decoder.")?
            .create_image_bitmap_with_blob(blob)
    }
    .map_err(unsupported)?;
    let bitmap: ImageBitmap = JsFuture::from(promise)
        .await
        .map_err(unsupported)?
        .unchecked_into();
    let pixels = (|| -> Result<_, JsValue> {
        let (w, h) = (bitmap.width(), bitmap.height());
        let scale = max_side.map_or(1., |limit| (limit as f64 / w.max(h) as f64).min(1.));
        let w = (w as f64 * scale).round().max(1.) as u32;
        let h = (h as f64 * scale).round().max(1.) as u32;
        let Some(window) = window else {
            let canvas = OffscreenCanvas::new(w, h)?;
            let ctx = canvas
                .get_context("2d")?
                .ok_or(JsValue::NULL)?
                .dyn_into::<OffscreenCanvasRenderingContext2d>()?;
            ctx.draw_image_with_image_bitmap_and_dw_and_dh(&bitmap, 0., 0., w as f64, h as f64)?;
            let data = ctx.get_image_data(0., 0., w as f64, h as f64)?.data().0;
            return image::RgbaImage::from_raw(w, h, data).ok_or(JsValue::NULL);
        };
        let canvas = window
            .document()
            .ok_or(JsValue::NULL)?
            .create_element("canvas")?
            .dyn_into::<HtmlCanvasElement>()?;
        canvas.set_width(w);
        canvas.set_height(h);
        let ctx = canvas
            .get_context("2d")?
            .ok_or(JsValue::NULL)?
            .dyn_into::<CanvasRenderingContext2d>()?;
        ctx.draw_image_with_image_bitmap_and_dw_and_dh(&bitmap, 0., 0., w as f64, h as f64)?;
        let data = ctx.get_image_data(0., 0., w as f64, h as f64)?.data().0;
        image::RgbaImage::from_raw(w, h, data).ok_or(JsValue::NULL)
    })();
    bitmap.close();
    Ok(Decoded {
        image: image::DynamicImage::ImageRgba8(pixels.map_err(unsupported)?),
        icc: None,
        orientation: image::metadata::Orientation::NoTransforms,
    })
}

/// Decode `bytes`, scale down so neither side exceeds `max_side`, and turn
/// the right way up.
#[cfg(any(not(target_arch = "wasm32"), test))]
fn preview(bytes: &[u8], max_side: u32) -> Result<image::RgbaImage, String> {
    Ok(scale(decode(bytes)?, max_side))
}

fn scale(decoded: Decoded, max_side: u32) -> image::RgbaImage {
    let Decoded {
        image,
        orientation,
        icc,
    } = decoded;
    let mut img = if image.width() > max_side || image.height() > max_side {
        loom_reel::photo::resample(image, |img| img.thumbnail(max_side, max_side))
    } else {
        image
    };
    img.apply_orientation(orientation);
    loom_reel::photo::display_rgba(img, icc.as_deref())
}

fn color_image(rgba: &image::RgbaImage) -> egui::ColorImage {
    let size = [rgba.width() as usize, rgba.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
}

/// Decode `bytes` and scale down so neither side exceeds `max_side`.
#[cfg(test)]
pub fn make_image(bytes: &[u8], max_side: u32) -> Result<egui::ColorImage, String> {
    preview(bytes, max_side).map(|rgba| color_image(&rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn closing_the_thumbnailer_releases_all_idle_workers() {
        let mut worker = Thumbnailer::new(&egui::Context::default());
        let results = std::mem::replace(&mut worker.results_rx, mpsc::channel().1);
        drop(worker);
        assert!(matches!(
            results.recv_timeout(std::time::Duration::from_secs(2)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 10, 10, 255]));
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn scaled_down_keeping_shape() {
        let t = make_image(&png(1200, 600), THUMB_SIZE).unwrap();
        assert_eq!(t.size, [THUMB_SIZE as usize, THUMB_SIZE as usize / 2]);
    }

    #[test]
    fn small_images_are_not_enlarged() {
        let t = make_image(&png(300, 200), LARGE_SIZE).unwrap();
        assert_eq!(t.size, [300, 200]);
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(make_image(b"not an image", THUMB_SIZE).is_err());
    }

    /// A phone photo: stored sideways, with a note to turn it. Turning after
    /// scaling down gives a thumbnail the right way up.
    #[test]
    fn turned_the_right_way_up() {
        let img = image::RgbImage::from_fn(1200, 600, |x, _| {
            if x < 600 {
                image::Rgb([255, 0, 0])
            } else {
                image::Rgb([0, 0, 255])
            }
        });
        let mut plain = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut plain, 95)
            .encode_image(&img)
            .unwrap();
        // An EXIF block saying "turn 90° clockwise to view" (orientation 6),
        // put in right after the start-of-image marker, as cameras do.
        let tiff: &[u8] = &[
            b'M', b'M', 0, 42, 0, 0, 0, 8, 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0,
            0,
        ];
        let len = (2 + 6 + tiff.len()) as u16;
        let mut jpeg = plain[..2].to_vec();
        jpeg.extend_from_slice(&[0xFF, 0xE1]);
        jpeg.extend_from_slice(&len.to_be_bytes());
        jpeg.extend_from_slice(b"Exif\0\0");
        jpeg.extend_from_slice(tiff);
        jpeg.extend_from_slice(&plain[2..]);
        let t = preview(&jpeg, THUMB_SIZE).unwrap();
        // Standing up now: tall, red (the left half) on top.
        assert_eq!(t.dimensions(), (THUMB_SIZE / 2, THUMB_SIZE));
        let top = t.get_pixel(THUMB_SIZE / 4, 20).0;
        let bottom = t.get_pixel(THUMB_SIZE / 4, THUMB_SIZE - 20).0;
        assert!(top[0] > 200 && top[2] < 60, "{top:?}");
        assert!(bottom[2] > 200 && bottom[0] < 60, "{bottom:?}");
    }
}
