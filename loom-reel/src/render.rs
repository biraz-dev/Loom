//! Making a reel's videos. Every frame is drawn here: the pictures drift
//! with sub-pixel accuracy and dissolve in linear light, and the captions
//! are laid out by egui's own text engine. The frames go to ffmpeg, which
//! encodes them as H.264 MP4; without ffmpeg they are written as numbered
//! PNG files instead, which any video editor can take in.

use crate::fonts;
use epaint::text::{FontId, Fonts, Galley, LayoutJob, TextOptions};
use epaint::{Color32, FontColorTransferFunction};
use loom_core::reel::{DETAILS_GAP, DETAILS_SIZE, Layer, Reel, TITLE_LINES, TITLE_SIZE, Video};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

/// How a video is written out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// An MP4 file, encoded by ffmpeg.
    Movie,
    /// A folder of numbered PNG frames.
    Frames,
}

/// A distribution may ship ffmpeg without libx264. Prefer it when present,
/// otherwise use the software OpenH264 encoder (e.g. on Fedora).
fn h264_options(encoders: &str) -> Option<&'static [&'static str]> {
    let has = |name| {
        encoders
            .lines()
            .any(|line| line.split_whitespace().nth(1) == Some(name))
    };
    if has("libx264") {
        Some(&["-c:v", "libx264", "-preset", "medium", "-crf", "18"])
    } else if has("libopenh264") {
        Some(&["-c:v", "libopenh264", "-b:v", "8M"])
    } else {
        None
    }
}

fn encoder() -> Option<&'static [&'static str]> {
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
        .ok()?;
    h264_options(&String::from_utf8_lossy(&out.stdout))
}

pub fn ffmpeg_available() -> bool {
    encoder().is_some()
}

/// Where one of a reel's videos goes: beside the reel file, named after it
/// (`spring.reel` → `spring-4x5.mp4`, or a folder `spring-4x5` of frames).
pub fn output_path(reel_file: &Path, video: Video, output: Output) -> PathBuf {
    let stem = reel_file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "reel".into());
    let name = format!("{stem}-{}", video.suffix());
    let dir = reel_file.parent().unwrap_or(Path::new("."));
    match output {
        Output::Movie => dir.join(format!("{name}.mp4")),
        Output::Frames => dir.join(name),
    }
}

/// A picture of the reel, relative to the reel file's folder (or a full path).
pub fn resolve(folder: &Path, file: &str) -> PathBuf {
    let p = Path::new(file);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        folder.join(p)
    }
}

/// Make one of a reel's videos, beside the reel file. `progress` hears
/// (frames done, frames in all). Setting `stop` ends it early and leaves
/// nothing half-made behind.
pub fn make(
    reel: &Reel,
    reel_file: &Path,
    video: Video,
    output: Output,
    progress: &mut dyn FnMut(usize, usize),
    stop: &AtomicBool,
) -> Result<PathBuf, String> {
    if reel.pictures.is_empty() {
        return Err("the reel has no pictures".into());
    }
    let folder = reel_file.parent().unwrap_or(Path::new("."));
    let missing: Vec<&str> = reel
        .pictures
        .iter()
        .map(|p| p.file.as_str())
        .filter(|f| !resolve(folder, f).is_file())
        .collect();
    if let Some(first) = missing.first() {
        let more = match missing.len() {
            1 => String::new(),
            n => format!(" (and {} more)", n - 1),
        };
        return Err(format!("{first} can't be found{more}"));
    }
    if stop.load(Ordering::Relaxed) {
        return Err("Stopped.".into());
    }
    let mut canvas = Canvas::new(reel, video, folder);
    let target = output_path(reel_file, video, output);
    let frames = reel.frames().max(1);
    // Every render owns its staging directory. Never reuse or empty a
    // .making folder left by another process or an interrupted export.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let stage = loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = folder.join(format!(".loom-{}-{n}.making", std::process::id()));
        match std::fs::create_dir(&dir) {
            Ok(()) => break dir,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        }
    };
    let temp = stage.join("output");
    let result = match output {
        Output::Movie => movie(&mut canvas, frames, &target, &temp, progress, stop),
        Output::Frames => png_frames(&mut canvas, frames, &target, &temp, progress, stop),
    };
    // A failed swap can leave a prior render in 'previous'. Never clean
    // that up on failure, even if the target can no longer be restored.
    match output {
        Output::Movie => {
            let _ = std::fs::remove_file(&temp);
        }
        Output::Frames => {
            let _ = std::fs::remove_dir_all(&temp);
        }
    }
    let _ = std::fs::remove_dir(&stage);
    result
}

fn movie(
    canvas: &mut Canvas<'_>,
    frames: usize,
    target: &Path,
    tmp: &Path,
    progress: &mut dyn FnMut(usize, usize),
    stop: &AtomicBool,
) -> Result<PathBuf, String> {
    let stamp = || match std::fs::symlink_metadata(target) {
        Ok(m) if m.is_file() => m
            .modified()
            .map(|time| Some((time, m.len())))
            .map_err(|e| e.to_string()),
        Ok(_) => Err(format!("{} is not a regular movie file.", target.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    };
    let before = stamp()?;
    let size = format!("{}x{}", canvas.w, canvas.h);
    let fps = canvas.reel.fps.to_string();
    let mut child = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-n"])
        .args([
            "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &size, "-r", &fps, "-i", "-",
        ])
        // Plain sRGB pictures, tagged as the standard video colours, so
        // they look the same played back.
        .args([
            "-vf",
            "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
        ])
        .args(encoder().ok_or("ffmpeg needs libx264 or libopenh264 to write a movie")?)
        .args([
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-colorspace",
            "bt709",
        ])
        .args(["-movflags", "+faststart", "-f", "mp4"])
        .arg(tmp)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Couldn't start ffmpeg: {e}"))?;
    let mut input = child.stdin.take().expect("piped");
    let mut errors = child.stderr.take().expect("piped");
    let said = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = errors.read_to_string(&mut text);
        text
    });
    let mut rgb = vec![0u8; canvas.w * canvas.h * 3];
    let mut drawn = Ok(());
    for k in 0..frames {
        if stop.load(Ordering::Relaxed) {
            drawn = Err("Stopped.".to_string());
            break;
        }
        if let Err(e) = canvas.draw(k as f64 / f64::from(canvas.reel.fps), &mut rgb) {
            drawn = Err(e);
            break;
        }
        if let Err(e) = input.write_all(&rgb) {
            drawn = Err(format!("Couldn't send frame {} to ffmpeg. {e}", k + 1));
            break;
        }
        progress(k + 1, frames);
    }
    drop(input);
    if drawn.is_err() {
        // Stopped or failed: what ffmpeg has is thrown away, so don't let
        // it finish encoding.
        let _ = child.kill();
    }
    let status = child.wait();
    let said = said.join().unwrap_or_default();
    drawn?;
    if stop.load(Ordering::Relaxed) {
        return Err("Stopped.".into());
    }
    if !status.is_ok_and(|s| s.success()) {
        return Err(format!(
            "ffmpeg couldn't make the video: {}",
            said.lines()
                .last()
                .unwrap_or("it stopped without saying why")
        ));
    }
    if stamp()? != before {
        return Err(format!(
            "{} changed during rendering. It was left alone.",
            target.display()
        ));
    }
    std::fs::rename(tmp, target).map_err(|e| e.to_string())?;
    Ok(target.to_path_buf())
}

// An arbitrary directory of PNGs is not necessarily a previous render.
// A small index inside the sequence identifies the exact files we wrote.
const FRAME_INDEX: &str = ".loom-frames";

fn frame_digest(bytes: &[u8]) -> String {
    let mut digest = DefaultHasher::new();
    bytes.hash(&mut digest);
    format!("{} {:016x}\n", bytes.len(), digest.finish())
}

fn unchanged_frames(dir: &Path) -> std::io::Result<bool> {
    use std::fs;
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Ok(false);
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            return Ok(false);
        }
        if entry.file_name() != FRAME_INDEX {
            names.push(entry.file_name());
        }
    }
    names.sort();
    let index = fs::read_to_string(dir.join(FRAME_INDEX))?;
    let mut records = index.lines();
    if names.is_empty() || records.next() != Some("Loom PNG frames 1") {
        return Ok(false);
    }
    let digits = names.len().to_string().len().max(5);
    for (i, name) in names.iter().enumerate() {
        if *name != std::ffi::OsStr::new(&format!("{:0digits$}.png", i + 1)) {
            return Ok(false);
        }
        let Some(record) = records.next() else {
            return Ok(false);
        };
        let path = dir.join(name);
        if record
            .split_once(' ')
            .and_then(|(n, _)| n.parse::<u64>().ok())
            != Some(fs::metadata(&path)?.len())
            || frame_digest(&fs::read(path)?).trim_end() != record
        {
            return Ok(false);
        }
    }
    Ok(records.next().is_none())
}

fn png_frames(
    canvas: &mut Canvas<'_>,
    frames: usize,
    target: &Path,
    tmp: &Path,
    progress: &mut dyn FnMut(usize, usize),
    stop: &AtomicBool,
) -> Result<PathBuf, String> {
    use image::ImageEncoder as _;
    use std::fs;
    let occupied = || {
        format!(
            "{} contains other files or edited frames. Move it aside before rendering.",
            target.display()
        )
    };
    if target.try_exists().map_err(|e| e.to_string())? && !target.join(FRAME_INDEX).is_file() {
        return Err(occupied());
    }
    fs::create_dir(tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let mut index = String::from("Loom PNG frames 1\n");
    let mut png = Vec::new();
    let digits = frames.to_string().len().max(5);
    let mut rgb = vec![0u8; canvas.w * canvas.h * 3];
    for k in 0..frames {
        if stop.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        canvas.draw(k as f64 / f64::from(canvas.reel.fps), &mut rgb)?;
        let path = tmp.join(format!("{:0digits$}.png", k + 1));
        png.clear();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                &rgb,
                canvas.w as u32,
                canvas.h as u32,
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|e| format!("{}: {e}", path.display()))?;
        fs::write(&path, &png).map_err(|e| format!("{}: {e}", path.display()))?;
        index.push_str(&frame_digest(&png));
        progress(k + 1, frames);
    }
    fs::write(tmp.join(FRAME_INDEX), index).map_err(|e| e.to_string())?;
    if stop.load(Ordering::Relaxed) {
        return Err("Stopped.".into());
    }

    let previous = tmp.with_file_name("previous");
    let replacing = target.try_exists().map_err(|e| e.to_string())?;
    if replacing {
        fs::rename(target, &previous).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    let publish = (|| {
        if replacing && !unchanged_frames(&previous).unwrap_or(false) {
            return Err(occupied());
        }
        if stop.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        fs::rename(tmp, target).map_err(|e| format!("{}: {e}", target.display()))
    })();
    if replacing {
        if publish.is_ok() {
            let _ = fs::remove_dir_all(&previous);
        } else if fs::rename(&previous, target).is_err() {
            return Err(format!(
                "Could not restore {}. The previous files are in {}.",
                target.display(),
                previous.display()
            ));
        }
    }
    publish?;
    Ok(target.to_path_buf())
}

// ----- drawing -------------------------------------------------------------

/// A picture, scaled to what the video needs, in linear light.
struct Source {
    w: usize,
    h: usize,
    px: Vec<[f32; 3]>,
    aspect: f32,
}

/// A caption's ink: how strongly each pixel takes the text colour.
struct Caption {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    ink: Vec<f32>,
}

struct Canvas<'a> {
    reel: &'a Reel,
    folder: PathBuf,
    w: usize,
    h: usize,
    /// Where pictures go, in pixels: x, y, width, height.
    area: [f32; 4],
    background: [f32; 3],
    /// The caption colour, in sRGB (0–1): text is blended as it is in
    /// web pages, so it keeps its weight on light and dark alike.
    text: [f32; 3],
    captions: Vec<Option<Caption>>,
    sources: HashMap<usize, Source>,
    frame: Vec<[f32; 3]>,
}

impl<'a> Canvas<'a> {
    fn new(reel: &'a Reel, video: Video, folder: &Path) -> Self {
        let (w, h) = video.size(reel.width);
        let (w, h) = (w as usize, h as usize);
        let a = video.picture();
        let area = [
            (a.x * w as f32).round(),
            (a.y * h as f32).round(),
            (a.w * w as f32).round(),
            (a.h * h as f32).round(),
        ];
        let lin = |c: [u8; 3]| c.map(to_linear);
        Canvas {
            reel,
            folder: folder.to_path_buf(),
            w,
            h,
            area,
            background: lin(reel.background.0),
            text: reel.text.0.map(|v| f32::from(v) / 255.0),
            captions: captions(reel, video, w, h, folder),
            sources: HashMap::new(),
            frame: vec![[0.0; 3]; w * h],
        }
    }

    /// Draw the frame at time `t` into `rgb` (8-bit sRGB, row by row).
    fn draw(&mut self, t: f64, rgb: &mut [u8]) -> Result<(), String> {
        let layers = self.reel.layers_at(t);
        // Keep in memory only the pictures on screen now.
        self.sources
            .retain(|i, _| layers.iter().any(|l| l.picture == *i));
        for l in &layers {
            if !self.sources.contains_key(&l.picture) {
                let source = self.load(l.picture)?;
                self.sources.insert(l.picture, source);
            }
        }
        let [ax, ay, aw, ah] = self.area;
        let area_aspect = aw / ah;
        let paints: Vec<Paint<'_>> = layers
            .iter()
            .map(|l: &Layer| {
                let src = &self.sources[&l.picture];
                let view = self
                    .reel
                    .view(l.picture, src.aspect, area_aspect, l.progress);
                let place = view.placement();
                let x0 = ax + place.area.x * aw;
                let y0 = ay + place.area.y * ah;
                let (pw, ph) = (place.area.w * aw, place.area.h * ah);
                Paint {
                    src,
                    x0,
                    y0,
                    x1: x0 + pw,
                    y1: y0 + ph,
                    u0: place.uv.x,
                    v0: place.uv.y,
                    du: place.uv.w / pw.max(1e-3),
                    dv: place.uv.h / ph.max(1e-3),
                    opacity: l.opacity,
                }
            })
            .collect();
        let inked: Vec<(&Caption, f32)> = Reel::caption_opacities(&layers)
            .into_iter()
            .zip(&layers)
            .filter_map(|(opacity, l)| {
                let c = self.captions.get(l.picture)?.as_ref()?;
                (opacity > 0.0).then_some((c, opacity))
            })
            .collect();
        let (w, bg, text) = (self.w, self.background, self.text);
        let threads = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .clamp(1, 8);
        let rows = self.h.div_ceil(threads);
        let (paints, inked) = (&paints, &inked);
        std::thread::scope(|s| {
            for (k, (frame, out)) in self
                .frame
                .chunks_mut(rows * w)
                .zip(rgb.chunks_mut(rows * w * 3))
                .enumerate()
            {
                s.spawn(move || paint_rows(k * rows, frame, out, w, paints, inked, bg, text));
            }
        });
        Ok(())
    }

    /// Decode picture `i`, turn it the right way up, and scale it to what
    /// the video needs: at its closest, at least one pixel of picture for
    /// each pixel of video, and a little more.
    fn load(&self, i: usize) -> Result<Source, String> {
        use crate::photo::{Decoded, decode, display_rgba};
        use image::metadata::Orientation;
        let file = &self.reel.pictures[i].file;
        let path = resolve(&self.folder, file);
        let bytes = std::fs::read(&path).map_err(|e| format!("{file}: {e}"))?;
        let Decoded {
            image: mut img,
            orientation,
            icc,
        } = decode(&bytes).map_err(|e| format!("{file}: {e}"))?;
        let (sw, sh) = (img.width() as f32, img.height() as f32);
        let turned = matches!(
            orientation,
            Orientation::Rotate90
                | Orientation::Rotate270
                | Orientation::Rotate90FlipH
                | Orientation::Rotate270FlipH
        );
        let (tw, th) = if turned { (sh, sw) } else { (sw, sh) };
        let aspect = tw / th.max(1.0);
        let [_, _, aw, ah] = self.area;
        let start = self.reel.view(i, aspect, aw / ah, 0.0);
        let end = self.reel.view(i, aspect, aw / ah, 1.0);
        let (vw, vh) = (start.w.min(end.w).max(1e-3), start.h.min(end.h).max(1e-3));
        let scale = ((aw / vw * 1.1) / tw).max((ah / vh * 1.1) / th).min(1.0);
        if scale < 1.0 {
            let (nw, nh) = ((sw * scale).ceil() as u32, (sh * scale).ceil() as u32);
            img = crate::photo::resample(img, |photo| photo.thumbnail(nw.max(1), nh.max(1)));
        }
        img.apply_orientation(orientation);
        let rgba = display_rgba(img, icc.as_deref());
        let bg = self.background;
        let px = rgba
            .pixels()
            .map(|p| {
                let [r, g, b, a] = p.0;
                let a = f32::from(a) / 255.0;
                let c = [to_linear(r), to_linear(g), to_linear(b)];
                [0, 1, 2].map(|k| c[k] * a + bg[k] * (1.0 - a))
            })
            .collect();
        Ok(Source {
            w: rgba.width() as usize,
            h: rgba.height() as usize,
            px,
            aspect,
        })
    }
}

/// One picture to put on the frame: where (in pixels), which part of it,
/// and how opaque.
struct Paint<'s> {
    src: &'s Source,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    u0: f32,
    v0: f32,
    du: f32,
    dv: f32,
    opacity: f32,
}

#[allow(clippy::too_many_arguments)]
fn paint_rows(
    first_row: usize,
    frame: &mut [[f32; 3]],
    out: &mut [u8],
    w: usize,
    paints: &[Paint<'_>],
    captions: &[(&Caption, f32)],
    background: [f32; 3],
    text: [f32; 3],
) {
    for (r, line) in frame.chunks_mut(w).enumerate() {
        let y = first_row + r;
        line.fill(background);
        let yf = y as f32;
        for p in paints {
            // How much of this row the picture covers (soft edges where a
            // whole picture sits on the background).
            let cover_y = overlap(yf, yf + 1.0, p.y0, p.y1);
            if cover_y <= 0.0 {
                continue;
            }
            let v = p.v0 + (yf + 0.5 - p.y0) * p.dv;
            let from = p.x0.floor().max(0.0) as usize;
            let to = (p.x1.ceil().max(0.0) as usize).min(w);
            for (x, c) in line.iter_mut().enumerate().take(to).skip(from) {
                let xf = x as f32;
                let a = overlap(xf, xf + 1.0, p.x0, p.x1) * cover_y * p.opacity;
                if a <= 0.0 {
                    continue;
                }
                let s = sample(p.src, p.u0 + (xf + 0.5 - p.x0) * p.du, v);
                for k in 0..3 {
                    c[k] += (s[k] - c[k]) * a;
                }
            }
        }
        for (cap, opacity) in captions {
            if y < cap.y || y >= cap.y + cap.h {
                continue;
            }
            let ink = &cap.ink[(y - cap.y) * cap.w..(y - cap.y + 1) * cap.w];
            for (dx, &amount) in ink.iter().enumerate() {
                let a = amount * opacity;
                if a <= 0.0 || cap.x + dx >= w {
                    continue;
                }
                let c = &mut line[cap.x + dx];
                for k in 0..3 {
                    let now = to_srgb(c[k]);
                    c[k] = from_srgb(now + (text[k] - now) * a);
                }
            }
        }
        let row = &mut out[r * w * 3..(r + 1) * w * 3];
        for (x, c) in line.iter().enumerate() {
            for k in 0..3 {
                row[x * 3 + k] = to_srgb_u8(c[k]);
            }
        }
    }
}

/// How much of `[a0, a1]` lies inside `[b0, b1]`, as a fraction of `a`.
fn overlap(a0: f32, a1: f32, b0: f32, b1: f32) -> f32 {
    ((a1.min(b1) - a0.max(b0)) / (a1 - a0)).clamp(0.0, 1.0)
}

/// The picture's colour at `u`, `v` (fractions of its width and height),
/// blended between the four nearest pixels.
fn sample(src: &Source, u: f32, v: f32) -> [f32; 3] {
    let x = u * src.w as f32 - 0.5;
    let y = v * src.h as f32 - 0.5;
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let ix = |x: f32| (x as isize).clamp(0, src.w as isize - 1) as usize;
    let iy = |y: f32| (y as isize).clamp(0, src.h as isize - 1) as usize;
    let (x0, x1) = (ix(x.floor()), ix(x.floor() + 1.0));
    let (y0, y1) = (iy(y.floor()), iy(y.floor() + 1.0));
    let at = |x: usize, y: usize| src.px[y * src.w + x];
    let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
    [0, 1, 2].map(|k| {
        let top = a[k] + (b[k] - a[k]) * fx;
        let bottom = c[k] + (d[k] - c[k]) * fx;
        top + (bottom - top) * fy
    })
}

// ----- captions -------------------------------------------------------------

/// Each picture's caption, drawn once: its title (up to three lines), then
/// a line of details in a softer tone, under the picture.
fn captions(reel: &Reel, video: Video, w: usize, h: usize, folder: &Path) -> Vec<Option<Caption>> {
    let none = || reel.pictures.iter().map(|_| None).collect();
    let Some(area) = video.caption().filter(|_| reel.captions) else {
        return none();
    };
    // The website's own font, when it's a file Loom can draw.
    let own = (!reel.font_file.is_empty())
        .then(|| std::fs::read(resolve(folder, &reel.font_file)).ok())
        .flatten()
        .filter(|bytes| loom_core::font::inspect(bytes).is_ok_and(|info| info.kind.is_plain()));
    let options = TextOptions {
        // Plain coverage: blending is done here.
        color_transfer_function: FontColorTransferFunction::Off,
        ..TextOptions::default()
    };
    let family = fonts::family(reel.font, own.is_some());
    let mut fonts = Fonts::new(options, fonts::definitions(own));
    let fw = w as f32;
    let (x, y) = (
        (area.x * fw).round() as usize,
        (area.y * h as f32).round() as usize,
    );
    let width = (area.w * fw).round() as usize;
    let lay = |fonts: &mut Fonts, text: &str, size: f32, rows: usize| {
        let mut job = LayoutJob::simple(
            text.to_string(),
            FontId::new(size * fw, family.clone()),
            Color32::WHITE,
            width as f32,
        );
        job.wrap.max_rows = rows;
        job.wrap.overflow_character = Some('…');
        fonts.layout_uncached(1.0, Arc::new(job))
    };
    reel.pictures
        .iter()
        .map(|p| {
            let (title, details) = (p.title.trim(), p.details.trim());
            if title.is_empty() && details.is_empty() {
                return None;
            }
            let title =
                (!title.is_empty()).then(|| lay(&mut fonts, title, TITLE_SIZE, TITLE_LINES));
            let details = (!details.is_empty()).then(|| lay(&mut fonts, details, DETAILS_SIZE, 1));
            let title_h = title.as_ref().map_or(0.0, |g| g.size().y);
            let gap = if title.is_some() && details.is_some() {
                DETAILS_GAP * fw
            } else {
                0.0
            };
            let details_h = details.as_ref().map_or(0.0, |g| g.size().y);
            let rows = ((title_h + gap + details_h).ceil() as usize + 4).min(h.saturating_sub(y));
            let mut ink = vec![0.0; width * rows];
            if let Some(g) = &title {
                blit(&fonts, g, 0.0, 1.0, &mut ink, width);
            }
            if let Some(g) = &details {
                blit(&fonts, g, title_h + gap, 0.6, &mut ink, width);
            }
            Some(Caption {
                x,
                y,
                w: width,
                h: rows,
                ink,
            })
        })
        .collect()
}

/// Copy a laid-out text's glyphs from the font atlas into `ink`, `top`
/// pixels down, at `strength`.
fn blit(fonts: &Fonts, galley: &Galley, top: f32, strength: f32, ink: &mut [f32], width: usize) {
    let atlas = fonts.texture_atlas().image();
    let stride = atlas.size[0];
    let rows = ink.len() / width.max(1);
    for row in &galley.rows {
        for g in &row.row.glyphs {
            let uv = g.uv_rect;
            if uv.is_nothing() || g.is_color {
                continue;
            }
            let left = (row.pos.x + g.pos.x + uv.offset.x).round() as isize;
            let up = (top + row.pos.y + g.pos.y + uv.offset.y).round() as isize;
            for ty in uv.min[1]..uv.max[1] {
                let y = up + (ty - uv.min[1]) as isize;
                if y < 0 || y as usize >= rows {
                    continue;
                }
                for tx in uv.min[0]..uv.max[0] {
                    let x = left + (tx - uv.min[0]) as isize;
                    if x < 0 || x as usize >= width {
                        continue;
                    }
                    let a = f32::from(atlas.pixels[ty as usize * stride + tx as usize].a()) / 255.0;
                    let cell = &mut ink[y as usize * width + x as usize];
                    *cell = cell.max(a * strength);
                }
            }
        }
    }
}

// ----- colour -----------------------------------------------------------------

fn to_linear(v: u8) -> f32 {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            let c = i as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
    })[usize::from(v)]
}

/// Linear light (0–1) to sRGB, through a table fine enough for blending.
fn to_srgb(v: f32) -> f32 {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        (0..4096)
            .map(|i| {
                let c = i as f32 / 4095.0;
                if c <= 0.003_130_8 {
                    c * 12.92
                } else {
                    1.055 * c.powf(1.0 / 2.4) - 0.055
                }
            })
            .collect()
    });
    table[(v.clamp(0.0, 1.0) * 4095.0).round() as usize]
}

fn from_srgb(v: f32) -> f32 {
    to_linear((v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn to_srgb_u8(v: f32) -> u8 {
    (to_srgb(v) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_core::reel::{Move, Picture};

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("loom-reel-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn picture(dir: &Path, name: &str, rgb: [u8; 3]) {
        image::RgbImage::from_pixel(64, 80, image::Rgb(rgb))
            .save(dir.join(name))
            .unwrap();
    }

    /// Two plain pictures, one second each, half a second dissolving.
    fn tiny(dir: &Path) -> Reel {
        picture(dir, "red.png", [220, 20, 20]);
        picture(dir, "blue.png", [20, 20, 220]);
        let mut red = Picture::new("red.png");
        red.title = "Harbour at dawn".into();
        red.details = "2026 · oil".into();
        Reel {
            seconds: 1.0,
            dissolve: 0.5,
            looped: false,
            moves: Move::ZoomIn,
            width: 120,
            fps: 12,
            pictures: vec![red, Picture::new("blue.png")],
            ..Reel::default()
        }
    }

    fn pixel(path: &Path, x: u32, y: u32) -> [u8; 3] {
        image::open(path).unwrap().to_rgb8().get_pixel(x, y).0
    }

    #[test]
    fn png_export_does_not_delete_other_artwork_or_another_render() {
        let dir = temp("occupied");
        let reel = tiny(&dir);
        let file = dir.join("spring.reel");
        let other = dir.join(".spring-4x5.making");
        let target = dir.join("spring-4x5");
        for folder in [&other, &target] {
            std::fs::create_dir(folder).unwrap();
            picture(folder, "sculpture.png", [12, 15, 19]);
        }
        let rendered = make(
            &reel,
            &file,
            Video::Full,
            Output::Frames,
            &mut |_, _| {},
            &AtomicBool::new(false),
        );
        for folder in [&other, &target] {
            assert_eq!(pixel(&folder.join("sculpture.png"), 0, 0), [12, 15, 19]);
        }
        assert!(rendered.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stop_on_the_last_frame_still_cancels_publication() {
        let dir = temp("late-stop");
        let reel = tiny(&dir);
        let stop = AtomicBool::new(false);
        let result = make(
            &reel,
            &dir.join("spring.reel"),
            Video::Full,
            Output::Frames,
            &mut |done, total| stop.store(done == total, Ordering::Relaxed),
            &stop,
        );
        assert_eq!(result.unwrap_err(), "Stopped.");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rerender_replaces_only_unchanged_frames() {
        let dir = temp("rerender");
        let mut reel = tiny(&dir);
        let file = dir.join("spring.reel");
        let render = |reel: &Reel| {
            make(
                reel,
                &file,
                Video::Full,
                Output::Frames,
                &mut |_, _| {},
                &AtomicBool::new(false),
            )
        };
        let target = render(&reel).unwrap();
        assert!(target.join("00018.png").exists());
        reel.pictures.pop();
        assert_eq!(render(&reel).unwrap(), target);
        assert!(!target.join("00018.png").exists());
        let edited = target.join("00001.png");
        let mut bytes = std::fs::read(&edited).unwrap();
        bytes[15] ^= 1; // same size but edited
        std::fs::write(&edited, &bytes).unwrap();
        assert!(render(&reel).is_err());
        assert_eq!(std::fs::read(&edited).unwrap(), bytes);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn frames_go_from_the_first_picture_to_the_last() {
        let dir = temp("frames");
        let reel = tiny(&dir);
        let file = dir.join("spring.reel");
        let mut seen = 0;
        let out = make(
            &reel,
            &file,
            Video::Full,
            Output::Frames,
            &mut |done, _| seen = done,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(out, dir.join("spring-4x5"));
        let mut frames: Vec<PathBuf> = std::fs::read_dir(&out)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "png"))
            .collect();
        frames.sort();
        assert_eq!(frames.len(), 18); // 1.5 s at 12 a second
        assert_eq!(seen, 18);
        assert_eq!(image::image_dimensions(&frames[0]).unwrap(), (120, 150));
        let first = pixel(&frames[0], 60, 75);
        let last = pixel(&frames[17], 60, 75);
        assert!(first[0] > 200 && first[2] < 40, "{first:?}");
        assert!(last[2] > 200 && last[0] < 40, "{last:?}");
        // Halfway through the dissolve: some of each (in linear light, so
        // brighter than a plain average of the two).
        let mid = pixel(&frames[9], 60, 75);
        assert!(mid[0] > 110 && mid[2] > 110, "{mid:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_framed_video_has_its_caption_under_the_picture() {
        let dir = temp("caption");
        let mut reel = tiny(&dir);
        reel.width = 360;
        let file = dir.join("spring.reel");
        let out = make(
            &reel,
            &file,
            Video::Framed,
            Output::Frames,
            &mut |_, _| {},
            &AtomicBool::new(false),
        )
        .unwrap();
        let first = out.join("00001.png");
        let img = image::open(&first).unwrap().to_rgb8();
        assert_eq!(img.dimensions(), (360, 640));
        // The caption area holds light text on the dark background.
        let c = Video::Framed.caption().unwrap();
        let (x0, y0) = ((c.x * 360.0) as u32, (c.y * 640.0) as u32);
        let brightest = (y0..(y0 + 40).min(640))
            .flat_map(|y| (x0..x0 + 200).map(move |x| (x, y)))
            .map(|(x, y)| img.get_pixel(x, y).0[1])
            .max()
            .unwrap();
        assert!(brightest > 150, "no caption ink: {brightest}");
        // Above the picture is plain background.
        assert_eq!(img.get_pixel(5, 5).0, [0x12, 0x12, 0x12]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stopping_leaves_nothing_behind() {
        let dir = temp("stop");
        let reel = tiny(&dir);
        let file = dir.join("spring.reel");
        let e = make(
            &reel,
            &file,
            Video::Full,
            Output::Frames,
            &mut |_, _| {},
            &AtomicBool::new(true),
        )
        .unwrap_err();
        assert_eq!(e, "Stopped.");
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(left.len(), 2, "only the two pictures");
        // A missing picture is reported before anything is made.
        let mut broken = reel.clone();
        broken.pictures[1].file = "gone.png".into();
        let e = make(
            &broken,
            &file,
            Video::Full,
            Output::Frames,
            &mut |_, _| {},
            &AtomicBool::new(false),
        )
        .unwrap_err();
        assert!(e.contains("gone.png"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn choose_a_supported_software_encoder() {
        assert_eq!(
            h264_options(" V..... libopenh264 H.264\n V..... libx264 H.264").unwrap()[1],
            "libx264"
        );
        assert_eq!(
            h264_options(" V..... libopenh264 H.264").unwrap()[1],
            "libopenh264"
        );
        assert_eq!(h264_options(" V..... libx264rgb other"), None);
    }

    #[test]
    fn makes_an_mp4_with_ffmpeg() {
        if !ffmpeg_available() {
            eprintln!("no ffmpeg here: skipped");
            return;
        }
        let dir = temp("movie");
        let reel = tiny(&dir);
        let file = dir.join("spring.reel");
        let out = make(
            &reel,
            &file,
            Video::Full,
            Output::Movie,
            &mut |_, _| {},
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(out, dir.join("spring-4x5.mp4"));
        let probe = Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", "v:0", "-count_frames"])
            .args([
                "-show_entries",
                "stream=codec_name,width,height,nb_read_frames",
            ])
            .args(["-of", "csv=p=0"])
            .arg(&out)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&probe.stdout);
        assert_eq!(said.trim(), "h264,120,150,18");
        // Even a last-frame cancellation cannot replace a completed film.
        let original = std::fs::read(&out).unwrap();
        let stop = AtomicBool::new(false);
        let result = make(
            &reel,
            &file,
            Video::Full,
            Output::Movie,
            &mut |done, total| stop.store(done == total, Ordering::Relaxed),
            &stop,
        );
        assert_eq!(result.unwrap_err(), "Stopped.");
        assert_eq!(std::fs::read(&out).unwrap(), original);
        // An edit that arrives while ffmpeg is busy must also survive.
        let result = make(
            &reel,
            &file,
            Video::Full,
            Output::Movie,
            &mut |done, _| {
                if done == 2 {
                    std::fs::write(&out, b"another version").unwrap();
                }
            },
            &AtomicBool::new(false),
        );
        assert!(result.unwrap_err().contains("changed during rendering"));
        assert_eq!(std::fs::read(&out).unwrap(), b"another version");
        // Stopped part way: ffmpeg is ended, the video made before stays,
        // and nothing half-made is left beside it.
        let stop = AtomicBool::new(false);
        let e = make(
            &reel,
            &file,
            Video::Framed,
            Output::Movie,
            &mut |done, _| stop.store(done >= 3, Ordering::Relaxed),
            &stop,
        )
        .unwrap_err();
        assert_eq!(e, "Stopped.");
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["blue.png", "red.png", "spring-4x5.mp4"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
