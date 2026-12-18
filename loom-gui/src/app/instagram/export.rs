//! A snapshot of only the planned posts. Never write back to masters or
//! include private library paths, reference material or profile metadata.
use super::{LoomApp, calendar};
use crate::archive::{self, put};
use crate::thumbs;
use chrono::{DateTime, Local};
use eframe::egui;
use loom_core::instagram::{CELLS, Frame, Marquee, Plan, TRYPOST_SLIDES, caption};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hasher},
    io::{Seek, Write},
    sync::mpsc,
};
use tinyjson::JsonValue as Json;
use zip::ZipWriter;

pub(super) fn check(plan: &Plan) -> Result<Vec<DateTime<Local>>, String> {
    if plan
        .queue()
        .iter()
        .any(|p| p.pictures.len() > TRYPOST_SLIDES)
    {
        return Err("TryPost allows up to 10 slides per post. Use the manual carousel ZIP in Marquee for larger sets.".into());
    }
    let dates = calendar::ready(plan)?;
    let handle = plan.profile.username.trim().trim_start_matches('@');
    if !loom_core::instagram::valid_username(handle) {
        return Err("Check the username on the Profile tab.".into());
    }
    caption(&plan.tags).map_err(|e| format!("Timing · {e}"))?;
    Ok(dates)
}

#[derive(Clone, Debug)]
struct Asset {
    original: String,
    name: String,
    image: Option<([u8; 2], bool)>,
    sheet: Option<Box<Cuts>>,
}

/// Queue paths can be separated by unrelated slides. Group the nine
/// destinations before decoding. No temporary masters enter the archive.
#[derive(Clone, Debug)]
struct Cuts {
    frame: Frame,
    reel: bool,
    names: [String; CELLS],
}
fn add_cut(
    assets: &mut Vec<Asset>,
    original: &str,
    frame: Frame,
    cell: u8,
    name: String,
    reel: bool,
) {
    let index = cell as usize;
    for asset in assets.iter_mut() {
        if let Some(sheet) = &mut asset.sheet
            && asset.original == original
            && sheet.frame == frame
            && sheet.reel == reel
            && sheet.names[index].is_empty()
        {
            sheet.names[index] = name;
            return;
        }
    }
    let mut sheet = Cuts {
        frame,
        reel,
        names: Default::default(),
    };
    sheet.names[index] = name;
    assets.push(Asset {
        original: original.into(),
        name: String::new(),
        image: Some((frame.focus, reel)),
        sheet: Some(Box::new(sheet)),
    });
}

fn standalone(original: String, frame: Frame, reel: bool) -> Vec<Asset> {
    let mut assets = Vec::new();
    for cell in 0..CELLS {
        let kind = if reel { "reel" } else { "post" };
        let name = format!(
            "{:02}-{kind}-row-{}-col-{}.jpg",
            CELLS - cell,
            cell / 3 + 1,
            cell % 3 + 1
        );
        add_cut(&mut assets, &original, frame, cell as u8, name, reel);
    }
    assets
}

/// One numbered folder per post, each with its own numbered slides. This
/// export has no queue manifest, private labels or filenames.
fn albums(plan: &Plan, sheet: &Marquee, group: Option<u64>) -> Result<Vec<Asset>, String> {
    sheet.validate()?;
    let mut assets = Vec::new();
    for n in 0..CELLS {
        let cell = CELLS - 1 - n;
        let focus = group
            .and_then(|g| plan.get(g + n as u64))
            .filter(|p| p.project() == Some(sheet.projects[cell].as_str()))
            .map_or([50; 2], |p| p.focus);
        for (index, (original, frame)) in sheet.photos(cell).into_iter().enumerate() {
            let name = format!(
                "{:02}-row-{}-col-{}/{:02}.jpg",
                n + 1,
                cell / 3 + 1,
                cell % 3 + 1,
                index + 1
            );
            if let Some(crop) = frame {
                add_cut(&mut assets, original, crop, cell as u8, name, false);
            } else {
                assets.push(Asset {
                    original: original.into(),
                    name,
                    image: Some((focus, false)),
                    sheet: None,
                });
            }
        }
    }
    Ok(assets)
}

fn object<const N: usize>(props: [(&str, Json); N]) -> Json {
    Json::Object(props.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// Export the planned entries in the same profile, oldest release first.
fn package(plan: &Plan) -> Result<(String, Vec<Asset>), String> {
    let dates = check(plan)?;
    let mut assets = Vec::new();
    let mut entries = Vec::new();
    let tags = caption(&plan.tags)?;
    for (i, (post, date)) in plan.queue().iter().zip(dates).enumerate() {
        let base = format!("media/{:04}", i + 1);
        let mut files = Vec::new();
        let mut cover = Json::Null;
        if let Some(video) = &post.video {
            let ext = if video.to_ascii_lowercase().ends_with(".mov") {
                "mov"
            } else {
                "mp4"
            };
            let name = format!("{base}.{ext}");
            files.push(Json::from(name.clone()));
            assets.push(Asset {
                original: video.clone(),
                name,
                image: None,
                sheet: None,
            });
        }
        for (j, original) in post.pictures.iter().enumerate() {
            let reel = post.video.is_some();
            let name = if reel {
                format!("{base}-cover.jpg")
            } else {
                format!("{base}-{:02}.jpg", j + 1)
            };
            if reel {
                cover = name.clone().into()
            } else {
                files.push(name.clone().into())
            }
            if let Some((frame, cell)) = post.frame_for(j) {
                add_cut(&mut assets, original, frame, cell, name, reel);
                continue;
            }
            assets.push(Asset {
                original: original.clone(),
                name,
                image: Some((post.focus, reel)),
                sheet: None,
            });
        }
        entries.push(object([
            ("id", post.id.to_string().into()),
            ("content", tags.clone().into()),
            ("content_type", post.media_type().to_string().into()),
            ("scheduled_at", date.to_rfc3339().into()),
            ("ai_label", post.ai_label.into()),
            ("share_to_feed", (!post.reels_only).into()),
            ("files", Json::Array(files)),
            ("cover", cover),
        ]));
    }
    let manifest = object([
        ("format", "loom-instagram-3".to_string().into()),
        (
            "username",
            plan.profile
                .username
                .trim()
                .trim_start_matches('@')
                .to_owned()
                .into(),
        ),
        ("posts", Json::Array(entries)),
    ])
    .format()
    .map_err(|e| e.to_string())?;
    Ok((manifest, assets))
}

fn jpeg(mut decoded: thumbs::Decoded, focus: [u8; 2], reel: bool) -> Result<Vec<u8>, String> {
    use image::imageops::FilterType;
    decoded.image.apply_orientation(decoded.orientation);
    let source = decoded.image;
    let (tw, th) = (1080u32, if reel { 1920u32 } else { 1440u32 });
    let (w, h) = (source.width(), source.height());
    if w == 0 || h == 0 {
        return Err("The picture has no pixels.".into());
    }
    let width = (h as f64 * tw as f64 / th as f64)
        .round()
        .clamp(1., w as f64) as u32;
    let height = (w as f64 * th as f64 / tw as f64)
        .round()
        .clamp(1., h as f64) as u32;
    let x = ((w - width) as f64 * focus[0] as f64 / 100.).round() as u32;
    let y = ((h - height) as f64 * focus[1] as f64 / 100.).round() as u32;
    let crop = source.crop_imm(x, y, width, height);
    let rgb = image::imageops::resize(&thumbs::on_white(crop), tw, th, FilterType::Triangle);
    encode_jpeg(&rgb, decoded.icc)
}

fn encode_jpeg(rgb: &image::RgbImage, profile: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    use image::{ImageEncoder as _, codecs::jpeg::JpegEncoder};
    let mut bytes = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut bytes, 92);
    if let Some(icc) = profile {
        let _ = encoder.set_icc_profile(icc);
    }
    encoder.encode_image(rgb).map_err(|e| e.to_string())?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("Prepared JPEG exceeds 8 MB.".into());
    }
    Ok(bytes)
}

/// Render one continuous 3240 × 4320 image before separating tiles. With
/// exact input dimensions this path has no interpolation or off-by-one seams.
fn render_sheet(source: image::DynamicImage, frame: Frame) -> Result<image::RgbImage, String> {
    use image::{GenericImageView, imageops::FilterType};
    let (w, h) = source.dimensions();
    if w == 0 || h == 0 || !frame.valid() {
        return Err("Invalid master or crop.".into());
    }
    let [left, top, width, height] = frame.bounds(w as f64 / h as f64);
    let sx = (width * w as f64).round().clamp(1., w as f64) as u32;
    let sy = (height * h as f64).round().clamp(1., h as f64) as u32;
    let x = ((left * w as f64).round() as u32).min(w - sx);
    let y = ((top * h as f64).round() as u32).min(h - sy);
    let cropped = if (sx, sy) == (w, h) {
        source
    } else {
        source.crop_imm(x, y, sx, sy)
    };
    if (sx, sy) == (3240, 4320) {
        return Ok(cropped.into_rgb8());
    }
    Ok(cropped
        .resize_exact(3240, 4320, FilterType::Triangle)
        .into_rgb8())
}

/// A portrait Reel has a 240 px mat above and below its central grid tile.
/// At a centered 3:4 crop the nine pieces line up with the photo export.
fn tile_rgb(whole: &image::RgbImage, i: usize, reel: bool) -> image::RgbImage {
    let tile = image::imageops::crop_imm(
        whole,
        (i as u32 % 3) * 1080,
        (i as u32 / 3) * 1440,
        1080,
        1440,
    );
    if !reel {
        return tile.to_image();
    }
    let mut cover = image::RgbImage::from_pixel(1080, 1920, image::Rgb([32, 33, 31]));
    image::imageops::replace(&mut cover, &*tile, 0, 240);
    cover
}

fn write_sheet<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    cuts: &Cuts,
    mut decoded: thumbs::Decoded,
) -> Result<(), String> {
    if !cuts.reel && cuts.names.iter().any(String::is_empty) {
        return Err("The cut is missing one or more tiles.".into());
    }
    decoded.image.apply_orientation(decoded.orientation);
    let whole = render_sheet(thumbs::on_white(decoded.image).into(), cuts.frame)?;
    for i in (0..CELLS).rev() {
        // Previously published Reels may have left the queue already.
        if cuts.names[i].is_empty() {
            continue;
        }
        let tile = tile_rgb(&whole, i, cuts.reel);
        let data = encode_jpeg(&tile, decoded.icc.clone())?;
        put(zip, &cuts.names[i], &data)?;
    }
    Ok(())
}

/// Catch identical movies saved under several names before handing off
/// a local queue. This is a duplicate check, not a content classifier.
#[derive(Default)]
struct Films(HashMap<(u64, u64), String>);
impl Films {
    fn check(&mut self, name: &str, key: (u64, u64)) -> Result<(), String> {
        if let Some(first) = self.0.get(&key) {
            return Err(format!(
                "{} and {} appear to be the same film. Check the two releases.",
                crate::app::display_name(first),
                crate::app::display_name(name)
            ));
        }
        self.0.insert(key, name.to_string());
        Ok(())
    }
}

fn write_picture<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    asset: &Asset,
    decoded: Result<thumbs::Decoded, String>,
) -> Result<(), String> {
    let prepare = |e: String| format!("{} · {e}", crate::app::display_name(&asset.original));
    let decoded = decoded.map_err(prepare)?;
    if let Some(sheet) = &asset.sheet {
        return write_sheet(zip, sheet, decoded).map_err(prepare);
    }
    let (focus, reel) = asset.image.ok_or("Missing picture crop.")?;
    let out = jpeg(decoded, focus, reel).map_err(prepare)?;
    put(zip, &asset.name, &out)
}

const MOVIE_LIMIT: u64 = 300 * 1024 * 1024;
const MOVIE_ERROR: &str = "Use a finished MP4 or MOV up to 300 MB.";

// The ZIP is private until archive::save succeeds. Stream once, rejecting the
// entire export if a movie changes length or duplicates an earlier release.
fn film_chunk<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    asset: &Asset,
    first: bool,
    bytes: &[u8],
    digest: &mut DefaultHasher,
) -> Result<(), String> {
    if first {
        if bytes.get(4..8) != Some(b"ftyp") {
            return Err(MOVIE_ERROR.into());
        }
        archive::start(zip, &asset.name)?;
    }
    digest.write(bytes);
    zip.write_all(bytes).map_err(|e| e.to_string())
}

fn stream_movie<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    asset: &Asset,
    mut movie: impl std::io::Read,
    len: u64,
    films: &mut Films,
) -> Result<(), String> {
    let error = |e: std::io::Error| format!("{} · {e}", crate::app::display_name(&asset.original));
    if !(12..=MOVIE_LIMIT).contains(&len) {
        return Err(MOVIE_ERROR.into());
    }
    let mut buffer = [0; 64 * 1024];
    let mut digest = DefaultHasher::new();
    let mut remaining = len;
    while remaining > 0 {
        let chunk = &mut buffer[..(remaining as usize).min(64 * 1024)];
        movie.read_exact(chunk).map_err(error)?;
        film_chunk(zip, asset, remaining == len, chunk, &mut digest)?;
        remaining -= chunk.len() as u64;
    }
    if movie.read(&mut buffer[..1]).map_err(error)? != 0 {
        return Err("A film changed during export. Please try again.".into());
    }
    films.check(&asset.original, (len, digest.finish()))
}

#[cfg(any(test, target_arch = "wasm32"))]
fn write_asset<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    asset: &Asset,
    bytes: &[u8],
    films: &mut Films,
) -> Result<(), String> {
    if asset.image.is_some() {
        write_picture(zip, asset, thumbs::decode(bytes))
    } else {
        stream_movie(zip, asset, bytes, bytes.len() as u64, films)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn save(folder: &std::path::Path, manifest: String, assets: Vec<Asset>) -> Result<String, String> {
    let dir = folder.join("instagram-queue");
    let name = filename(manifest.is_empty());
    let path = archive::save(&dir, &name, |zip| {
        if !manifest.is_empty() {
            put(zip, "queue.json", manifest.as_bytes())?;
        }
        let mut films = Films::default();
        for asset in assets {
            let path = folder.join(&asset.original);
            let read_error = |e| format!("{} · {e}", path.display());
            if asset.image.is_none() {
                let movie = std::fs::File::open(&path).map_err(read_error)?;
                let len = movie.metadata().map_err(read_error)?.len();
                stream_movie(zip, &asset, movie, len, &mut films)?;
            } else {
                let bytes = std::fs::read(&path).map_err(read_error)?;
                write_picture(zip, &asset, thumbs::decode(&bytes))?;
            }
        }
        Ok(())
    })?;
    Ok(format!("Saved {}. No posts sent.", path.display()))
}

fn filename(tiles: bool) -> String {
    let prefix = if tiles { "marquee" } else { "instagram" };
    format!("{prefix}-{}.zip", Local::now().format("%Y%m%d-%H%M%S-%3f"))
}

// Read one slice at a time. Awaiting the browser between slices also lets the
// artist keep using the editor while a long queue is being packed.
#[cfg(target_arch = "wasm32")]
async fn web_movie(
    zip: &mut archive::web::Archive,
    asset: &Asset,
    file: &web_sys::File,
    films: &mut Films,
) -> Result<(), String> {
    use wasm_bindgen_futures::JsFuture;
    use web_sys::js_sys::Uint8Array;
    let len = file.size() as u64;
    if !(12..=MOVIE_LIMIT).contains(&len) {
        return Err(MOVIE_ERROR.into());
    }
    let error = |_| {
        format!(
            "Couldn't read {}. Select it again.",
            crate::app::display_name(&asset.original)
        )
    };
    let mut digest = DefaultHasher::new();
    let mut offset = 0;
    while offset < len {
        let end = (offset + 1024 * 1024).min(len);
        let part = file
            .slice_with_f64_and_f64(offset as f64, end as f64)
            .map_err(error)?;
        let data = JsFuture::from(part.array_buffer()).await.map_err(error)?;
        let chunk = Uint8Array::new(&data).to_vec();
        if chunk.len() as u64 != end - offset {
            return Err("A film changed during export. Please try again.".into());
        }
        film_chunk(zip, asset, offset == 0, &chunk, &mut digest)?;
        offset = end;
    }
    films.check(&asset.original, (len, digest.finish()))
}

#[cfg(target_arch = "wasm32")]
async fn prepare_web(
    manifest: String,
    files: Vec<(Asset, egui::DroppedFileHandle)>,
) -> Result<String, String> {
    let mut zip = archive::web::create();
    if !manifest.is_empty() {
        put(&mut zip, "queue.json", manifest.as_bytes())?;
    }
    let mut films = Films::default();
    for (asset, file) in files {
        if asset.image.is_some() {
            write_picture(&mut zip, &asset, thumbs::decode_file(&file, None).await)?;
        } else if let Some(source) = file.web_file() {
            web_movie(&mut zip, &asset, source, &mut films).await?;
        } else {
            let bytes = file.bytes_async().await?;
            write_asset(&mut zip, &asset, &bytes, &mut films)?;
        }
    }
    let data = archive::web::finish(zip)?;
    archive::download_blob(&data, &filename(manifest.is_empty()))?;
    Ok("Download requested. No posts sent.".into())
}

impl LoomApp {
    pub(super) fn prepare_instagram(&mut self, ctx: &egui::Context) {
        if !self.flush() || self.instagram.exporting.is_some() {
            return;
        }
        let (manifest, assets) = match package(&self.instagram.plan) {
            Ok(data) => data,
            Err(e) => {
                self.instagram.view.message = e;
                return;
            }
        };
        self.run_export(ctx, manifest, assets)
    }

    pub(super) fn prepare_albums(&mut self, ctx: &egui::Context, sheet: &Marquee) {
        if self.instagram.exporting.is_some() {
            return;
        }
        match albums(&self.instagram.plan, sheet, self.instagram.view.cut.group) {
            Ok(assets) => self.run_export(ctx, String::new(), assets),
            Err(e) => self.instagram.view.message = e,
        }
    }

    pub(super) fn prepare_tiles(
        &mut self,
        ctx: &egui::Context,
        original: String,
        frame: Frame,
        reel: bool,
    ) {
        if self.instagram.exporting.is_none() {
            self.run_export(ctx, String::new(), standalone(original, frame, reel));
        }
    }

    fn run_export(&mut self, ctx: &egui::Context, manifest: String, assets: Vec<Asset>) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        for a in &assets {
            if a.image.is_some() && !self.lib.contains(&a.original) {
                self.instagram.view.message = format!(
                    "Add {} back to your library first.",
                    crate::app::display_name(&a.original)
                );
                return;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(store) = &self.store else {
                self.instagram.view.message = "Choose a library folder first.".into();
                return;
            };
            let folder = store.folder.clone();
            std::thread::spawn(move || {
                let _ = tx.send(save(&folder, manifest, assets));
                ctx.request_repaint();
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut files = Vec::new();
            for a in assets {
                let file = if a.image.is_some() {
                    self.images.original(&a.original)
                } else {
                    self.instagram.clips.get(&a.original).cloned()
                };
                let Some(file) = file else {
                    self.instagram.view.message =
                        format!("Drop {} again to reconnect the original.", a.original);
                    return;
                };
                files.push((a, file));
            }
            wasm_bindgen_futures::spawn_local(async move {
                let _ = tx.send(prepare_web(manifest, files).await);
                ctx.request_repaint();
            });
        }
        self.instagram.view.message.clear();
        self.instagram.exporting = Some(rx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_core::instagram::{Plan, Section};
    use std::io::{Cursor, Read};

    fn sample() -> Plan {
        let mut p = Plan::default();
        p.profile.username = "@artist_name".into();
        p.profile.name = "Private name".into();
        p.profile.website = "example.invalid".into();
        p.profile.avatar = "private/face.jpg".into();
        p.start = calendar::tomorrow();
        p.times[1] = "12:30".into();
        p.tags = "shape land negative_space étude stone".into();
        p.assign(&["private/old.jpg".into()], Section::Current);
        p.assign(&["private/detail.tiff".into()], Section::Queue);
        p
    }

    #[test]
    fn package_is_a_queue_not_a_library_backup() {
        let mut p = sample();
        let id = p.add_reel("private/01.png", "private/film.MOV").unwrap();
        p.get_mut(id).unwrap().ai_label = true;
        p.add_carousel(&["private/a.jpg".into(), "private/b.jpg".into()])
            .unwrap();
        let (manifest, files) = package(&p).unwrap();
        assert!(!manifest.to_lowercase().contains("private"));
        assert!(!manifest.contains("example.invalid"));
        let obj: Json = manifest.parse().unwrap();
        assert_eq!(obj["username"].get::<String>().unwrap(), "artist_name");
        assert_eq!(obj["posts"].get::<Vec<Json>>().unwrap().len(), 3);
        assert_eq!(
            obj["posts"][0]["content"].get::<String>().unwrap(),
            ".\n.\n.\n.\n.\n#shape #land #negative_space #étude #stone"
        );
        assert_eq!(
            obj["posts"][1]["files"][0].get::<String>().unwrap(),
            "media/0002.mov"
        );
        assert_eq!(
            obj["posts"][1]["cover"].get::<String>().unwrap(),
            "media/0002-cover.jpg"
        );
        assert_eq!(obj["posts"][1]["ai_label"], Json::Boolean(true));
        assert_eq!(
            obj["posts"][2]["files"][1].get::<String>().unwrap(),
            "media/0003-02.jpg"
        );
        assert_eq!(files.len(), 5);
        assert!(files[1].image.is_none());
        assert_eq!(files[2].image, Some(([50, 50], true)));
        assert!(files.iter().all(|a| !a.original.contains("old")));
    }

    #[test]
    fn a_new_movie_can_use_the_video_frame_without_a_cover_upload() {
        let mut plan = sample();
        plan.new_reels_only = true;
        plan.add_video("private/fire.mp4", None).unwrap();
        let (manifest, assets) = package(&plan).unwrap();
        let doc: Json = manifest.parse().unwrap();
        assert_eq!(doc["format"].get::<String>().unwrap(), "loom-instagram-3");
        let reel = &doc["posts"][1];
        assert_eq!(reel["share_to_feed"], Json::Boolean(false));
        assert_eq!(reel["cover"], Json::Null);
        assert_eq!(reel["content"], doc["posts"][0]["content"]);
        assert_eq!(assets.len(), 2);
        assert_eq!(assets[1].name, "media/0002.mp4");
    }

    fn split_image() -> Vec<u8> {
        let image = image::RgbImage::from_fn(128, 48, |x, _| {
            if x < 64 {
                image::Rgb([225, 22, 0])
            } else {
                image::Rgb([0, 22, 225])
            }
        });
        let mut buf = Cursor::new(Vec::new());
        image.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        buf.into_inner()
    }

    #[test]
    fn jpg_follows_the_visible_crop_for_a_photo_and_reel_cover() {
        let bytes = split_image();
        for (reel, focus, height, index) in [(false, [0, 50], 1440, 0), (true, [100, 50], 1920, 2)]
        {
            let out = jpeg(thumbs::decode(&bytes).unwrap(), focus, reel).unwrap();
            let image = image::load_from_memory(&out).unwrap().into_rgb8();
            assert_eq!(image.dimensions(), (1080, height));
            assert!(image.get_pixel(540, height / 2)[index] > 200);
        }
    }

    #[test]
    fn do_not_hand_off_incomplete_work() {
        let mut p = sample();
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let data = package(&p).unwrap();
        assert!(write_asset(&mut zip, &data.1[0], b"missing", &mut Films::default()).is_err());
        let reel = Asset {
            original: "a.mov".into(),
            name: "media/0001.mov".into(),
            image: None,
            sheet: None,
        };
        assert!(write_asset(&mut zip, &reel, b"wrong file type", &mut Films::default()).is_err());
        p.tags.clear();
        assert!(package(&p).is_err());
        p = sample();
        p.profile.username.clear();
        assert!(package(&p).is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn export_is_atomic_and_leaves_the_master_intact() {
        let root = std::env::temp_dir().join(format!(
            "loom-ig-export-{}-{}",
            std::process::id(),
            Local::now().timestamp_micros()
        ));
        std::fs::create_dir(&root).unwrap();
        let bytes = split_image();
        let asset = Asset {
            original: "master.png".into(),
            name: "media/0001-01.jpg".into(),
            image: Some(([0, 50], false)),
            sheet: None,
        };
        assert!(save(&root, "{}".into(), vec![asset.clone()]).is_err());
        let dir = root.join("instagram-queue");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let master = root.join("master.png");
        std::fs::write(&master, &bytes).unwrap();
        save(&root, "{}".into(), vec![asset]).unwrap();
        assert_eq!(std::fs::read(&master).unwrap(), bytes);
        let file = std::fs::read_dir(&dir)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&file).unwrap()).unwrap();
        assert_eq!(zip.len(), 2);
        let mut contents = String::new();
        zip.by_name("queue.json")
            .unwrap()
            .read_to_string(&mut contents)
            .unwrap();
        assert_eq!(contents, "{}");
        drop(zip);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn streaming_checks_both_ends_and_preserves_every_byte() {
        let mut film = b"\0\0\0\x16ftypmp42".to_vec();
        film.extend((0..170_000).map(|i| (i % 239) as u8));
        let asset = Asset {
            original: "film.mp4".into(),
            name: "media/0001.mp4".into(),
            image: None,
            sheet: None,
        };
        let len = film.len() as u64;
        let mut seen = Films::default();
        let mut export = |size| {
            let mut zip = ZipWriter::new(Cursor::new(Vec::<u8>::new()));
            stream_movie(&mut zip, &asset, film.as_slice(), size, &mut seen)?;
            Ok::<_, String>(zip.finish().unwrap())
        };
        for invalid in [0, 11, len - 1, len + 1, MOVIE_LIMIT + 1] {
            assert!(export(invalid).is_err());
        }
        let mut archive = zip::ZipArchive::new(export(len).unwrap()).unwrap();
        let mut contents = Vec::new();
        archive
            .by_name(&asset.name)
            .unwrap()
            .read_to_end(&mut contents)
            .unwrap();
        assert_eq!(film, contents);
        assert!(export(len).unwrap_err().contains("same film"));
    }

    #[test]
    fn a_second_filename_cannot_sneak_the_same_movie_into_the_queue() {
        let mut seen = Films::default();
        let mut zip = ZipWriter::new(Cursor::new(Vec::<u8>::new()));
        let mut a = Asset {
            original: "film.mp4".into(),
            name: "media/0001.mp4".into(),
            image: None,
            sheet: None,
        };
        let body = b"\0\0\0\x16ftypmp42....";
        write_asset(&mut zip, &a, body, &mut seen).unwrap();
        a.original = "duplicate.mov".into();
        a.name = "media/0002.mov".into();
        let err = write_asset(&mut zip, &a, body, &mut seen).unwrap_err();
        assert!(err.contains("same film"));
        let mut zip = ZipWriter::new(Cursor::new(Vec::<u8>::new()));
        write_asset(&mut zip, &a, b"\0\0\0\x16ftypmp42...X", &mut seen).unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_duplicate_at_the_end_leaves_no_partial_queue_or_lost_export() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let exports = root.join("instagram-queue");
        std::fs::create_dir(&exports).unwrap();
        std::fs::write(exports.join("earlier.zip"), b"previous").unwrap();
        let mut body = b"\0\0\0\x16ftypmp42".to_vec();
        body.resize(1_100_000, 1);
        let assets = ["first.mp4", "renamed.mov"].map(|name| {
            std::fs::write(root.join(name), &body).unwrap();
            Asset {
                original: name.into(),
                name: format!("media/{name}"),
                image: None,
                sheet: None,
            }
        });
        let err = save(root, "{}".into(), assets.to_vec()).unwrap_err();
        assert!(err.contains("same film"));
        assert_eq!(std::fs::read_dir(&exports).unwrap().count(), 1);
        assert_eq!(
            std::fs::read(exports.join("earlier.zip")).unwrap(),
            b"previous"
        );
        for asset in assets {
            assert_eq!(std::fs::read(root.join(asset.original)).unwrap(), body);
        }
    }

    #[test]
    fn gallery_export_and_scheduler_agree_on_all_ninety_destinations() {
        use loom_core::instagram::{Cover, Design};
        let mut p = sample();
        p.transfer(p.queue()[0].id, Section::Current).unwrap();
        let mut sheet = Marquee::nine(std::array::from_fn(|i| format!("photo{i}.jpg")));
        let group = p.set_marquee(&sheet, None).unwrap();
        p.get_mut(group).unwrap().focus = [31, 66];
        for cover in [
            Cover::Works,
            Cover::Design(8),
            Cover::Design(3),
            Cover::Works,
        ] {
            sheet.present(cover).unwrap();
            p.present_marquee(group, cover).unwrap();
            let assets = albums(&p, &sheet, Some(group)).unwrap();
            let (queue, scheduled) = package(&p).unwrap();
            let manifest: Json = queue.parse().unwrap();
            let posts = manifest["posts"].get::<Vec<Json>>().unwrap();
            assert_eq!(posts.len(), 9);
            assert_eq!(assets.len(), 18);
            assert_eq!(scheduled.len(), assets.len());
            let mut names = std::collections::HashSet::new();
            for (a, b) in assets.iter().zip(scheduled.iter()) {
                assert_eq!(a.original, b.original);
                assert_eq!(a.image, b.image);
                if let Some(cuts) = &a.sheet {
                    for (cell, file) in cuts.names.iter().enumerate() {
                        let q = 8 - cell;
                        let index = p.queue()[q]
                            .pictures
                            .iter()
                            .enumerate()
                            .position(|(i, path)| {
                                path == &a.original && p.queue()[q].frame_for(i).is_some()
                            })
                            .unwrap();
                        assert_eq!(
                            file,
                            &format!(
                                "{:02}-row-{}-col-{}/{:02}.jpg",
                                q + 1,
                                cell / 3 + 1,
                                cell % 3 + 1,
                                index + 1
                            )
                        );
                        assert_eq!(
                            posts[q]["files"][index].get::<String>().unwrap(),
                            &b.sheet.as_ref().unwrap().names[cell]
                        );
                        assert!(names.insert(file.clone()));
                    }
                } else {
                    assert!(names.insert(a.name.clone()));
                    if a.name.starts_with("01-") {
                        assert_eq!(a.image, Some(([31, 66], false)))
                    }
                }
            }
            assert_eq!(names.len(), 90);
        }
        sheet.designs.push(Design::new("ten.jpg"));
        p.set_marquee(&sheet, Some(group)).unwrap();
        assert!(check(&p).unwrap_err().contains("TryPost"));
        assert_eq!(albums(&p, &sheet, Some(group)).unwrap().len(), 19);
    }

    #[test]
    fn existing_portfolio_is_absent_from_nine_new_reel_releases() {
        use loom_core::instagram::{Cover, Design};
        let mut p = sample();
        let old = p.queue()[0].id;
        p.transfer(old, Section::Current).unwrap();
        let sheet = Marquee {
            designs: vec![
                Design::new("private/cover.png"),
                Design::new("private/other.png"),
            ],
            projects: std::array::from_fn(|i| format!("private/show{i}.png")),
            ..Default::default()
        };
        let first = p.set_marquee(&sheet, None).unwrap();
        let (queue, assets) = package(&p).unwrap();
        let encoded: Json = queue.parse().unwrap();
        // Each of the two masters is read once, along with 9 separate projects.
        assert_eq!(assets.len(), 11);
        assert_eq!(assets.iter().filter(|a| a.sheet.is_some()).count(), 2);
        let posts = encoded["posts"].get::<Vec<Json>>().unwrap();
        assert_eq!(posts.len(), 9);
        for (i, post) in posts.iter().enumerate() {
            assert_eq!(
                post["content_type"].get::<String>().unwrap(),
                "instagram_feed"
            );
            assert_eq!(post["files"].get::<Vec<Json>>().unwrap().len(), 3);
            assert_eq!(
                post["files"][1].get::<String>().unwrap(),
                &format!("media/{:04}-02.jpg", i + 1)
            );
            assert_eq!(post["share_to_feed"], Json::Boolean(true))
        }
        p.transfer(first, Section::Current).unwrap();
        p.present_marquee(first, Cover::Design(1)).unwrap();
        assert!(package(&p).is_err());
        let films: Vec<_> = (0..9).map(|i| format!("private/f{i}.mp4")).collect();
        let start = p
            .add_reel_series("new.jpg", Frame::default(), &films)
            .unwrap();
        let (queue, assets) = package(&p).unwrap();
        assert!(!queue.contains("private"));
        assert_eq!(assets.len(), 10);
        assert!(
            assets
                .iter()
                .all(|a| a.original == "new.jpg" || films.contains(&a.original))
        );
        let q: Json = queue.parse().unwrap();
        for post in q["posts"].get::<Vec<Json>>().unwrap() {
            assert_eq!(
                post["content_type"].get::<String>().unwrap(),
                "instagram_reel"
            );
            assert_eq!(post["share_to_feed"], Json::Boolean(false));
            assert_eq!(post["files"].get::<Vec<Json>>().unwrap().len(), 1);
        }
        p.transfer(start, Section::Current).unwrap();
        let (_, assets) = package(&p).unwrap();
        let parts = assets.iter().find_map(|a| a.sheet.as_ref()).unwrap();
        assert!(parts.names[8].is_empty());
        assert_eq!(parts.names[7], "media/0001-cover.jpg");
        assert_eq!(parts.names[0], "media/0008-cover.jpg");
        assert_eq!(assets.len(), 9);
    }

    #[test]
    fn all_nine_stills_have_exact_shared_edges_and_centered_reel_margins() {
        use image::{Rgb, RgbImage};
        let mut whole = RgbImage::new(3240, 4320);
        // Put markers on both sides of each seam, including all outer edges.
        let edges = |n: u32| [(0, 0), (1079, 0), (0, 1439), (1079, 1439), (n, 511)];
        for i in 0..9u32 {
            for (j, (x, y)) in edges(i).into_iter().enumerate() {
                whole.put_pixel(
                    i % 3 * 1080 + x,
                    i / 3 * 1440 + y,
                    Rgb([i as u8, j as u8, 198]),
                );
            }
        }
        let result = render_sheet(image::DynamicImage::ImageRgb8(whole), Frame::default()).unwrap();
        for i in 0..9 {
            let still = tile_rgb(&result, i, false);
            let cover = tile_rgb(&result, i, true);
            assert_eq!(still.dimensions(), (1080, 1440));
            assert_eq!(cover.dimensions(), (1080, 1920));
            for (j, (x, y)) in edges(i as u32).into_iter().enumerate() {
                let marker = &Rgb([i as u8, j as u8, 198]);
                assert_eq!(still.get_pixel(x, y), marker);
                assert_eq!(cover.get_pixel(x, y + 240), marker);
            }
            for y in [0, 239, 1680, 1919] {
                assert_eq!(cover.get_pixel(199, y), &Rgb([32, 33, 31]))
            }
        }
    }

    #[test]
    fn cut_zip_is_only_nine_images_in_release_order() {
        let mut zip = ZipWriter::new(Cursor::new(Vec::<u8>::new()));
        let out = standalone("test.png".into(), Frame::default(), false);
        assert_eq!(out.len(), 1);
        write_asset(&mut zip, &out[0], &split_image(), &mut Films::default()).unwrap();
        let mut archive = zip::ZipArchive::new(zip.finish().unwrap()).unwrap();
        assert_eq!(archive.len(), CELLS);
        for i in 0..CELLS {
            let mut file = archive.by_index(i).unwrap();
            let cell = 8 - i;
            assert_eq!(
                file.name(),
                format!(
                    "{:02}-post-row-{}-col-{}.jpg",
                    i + 1,
                    cell / 3 + 1,
                    cell % 3 + 1
                )
            );
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            let size = image::ImageReader::new(Cursor::new(&bytes))
                .with_guessed_format()
                .unwrap()
                .into_dimensions()
                .unwrap();
            assert_eq!(size, (1080, 1440))
        }
    }
}
