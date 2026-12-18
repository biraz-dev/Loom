//! Desktop: Consolidate — gather every image into one library folder.
//!
//! Exact copies of the originals go into `masters/`, renamed and filed by
//! year; web images for the site are made from them into `web/`; the
//! library file is written alongside. Originals are only ever read: nothing
//! is moved, renamed, changed or deleted, and no existing file is
//! overwritten. The names themselves are decided in `loom_core::consolidate`.

use crate::store::{self, Store};
use crate::{thumbs, web_images};
use eframe::egui;
use loom_core::Library;
use loom_core::consolidate::{self as names, MASTERS, WEB};
use loom_core::photo::WebFormat;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

/// Marks a `web/` folder as Loom's own, so it can be rebuilt.
const WEB_MARKER: &str = ".loom-web";
const WEB_NOTE: &str = "Made by Loom; rebuilt each time you consolidate.\n";

pub struct Request {
    /// Destination manifest read by the editor, or None for a new library.
    pub expected_library: Option<u64>,
    pub library: Library,
    /// The folder the library's relative names start from.
    pub from: PathBuf,
    /// The consolidated library folder (new, or the current one).
    pub to: PathBuf,
    pub web: Option<WebFormat>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Copying,
    Web,
}

pub enum Message {
    Step {
        stage: Stage,
        done: usize,
        total: usize,
        item: String,
    },
    Done(Result<Outcome, String>),
}

pub struct Outcome {
    /// The library as it now reads, in `folder`.
    pub library: Library,
    pub folder: PathBuf,
    /// Old name → new name for every image that moved.
    pub renames: HashMap<String, String>,
    pub copied: usize,
    pub kept: usize,
    pub missing: usize,
    pub web: usize,
    pub web_failed: usize,
    pub web_problem: Option<String>,
    pub web_backup: Option<PathBuf>,
    /// Stopped while copying: nothing switched, the copies so far remain.
    pub stopped_copying: bool,
    /// Stopped while making web images: the library is complete.
    pub stopped_web: bool,
}

/// A consolidation running in the background.
pub struct Task {
    rx: mpsc::Receiver<Message>,
    cancel: Arc<AtomicBool>,
}

impl Task {
    pub fn start(ctx: &egui::Context, request: Request) -> Task {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("loom-consolidate".into())
            .spawn(move || {
                let mut report = |stage, done, total, item: &str| {
                    let _ = tx.send(Message::Step {
                        stage,
                        done,
                        total,
                        item: item.to_string(),
                    });
                    ctx.request_repaint();
                };
                let result = run(&request, &stop, &mut report);
                let _ = tx.send(Message::Done(result));
                ctx.request_repaint();
            })
            .expect("failed to start consolidation");
        Task { rx, cancel }
    }

    pub fn poll(&self) -> Vec<Message> {
        self.rx.try_iter().collect()
    }

    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Where an image named in the library is on disk.
pub fn resolve(name: &str, from: &Path) -> PathBuf {
    let p = Path::new(name);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        from.join(p)
    }
}

// A directory named masters/ can contain links to an artist's source
// folders. Never move or create files through those links.
fn local_master(folder: &Path, name: &str) -> bool {
    let mut path = folder.to_owned();
    names::is_master(name)
        && Path::new(name).components().all(|part| {
            path.push(part);
            !path.is_symlink()
        })
}

/// Do the work. `report` hears about each step.
pub fn run(
    req: &Request,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(Stage, usize, usize, &str),
) -> Result<Outcome, String> {
    let to = &req.to;
    // A web folder Loom didn't make is someone's own: never write into it
    // (and so never clear it later). Checked before anything is done.
    let web = to.join(WEB);
    if req.web.is_some()
        && (web.is_symlink() || (!web.join(WEB_MARKER).is_file() && !is_empty_dir(&web)))
    {
        return Err(format!(
            "There's already a folder called “{WEB}” in {} that Loom didn't make, so Loom \
             won't touch it. Move or rename it, then consolidate again.",
            to.display()
        ));
    }
    fs::create_dir_all(to.join(MASTERS))
        .map_err(|e| format!("Couldn't create {}: {e}", to.display()))?;
    let plan = names::plan_with_format(&req.library, req.web.unwrap_or_default());
    // Masters already in a library stay put when consolidating in place;
    // into a new folder they come along, under the same names.
    let elsewhere = fs::canonicalize(&req.from).ok() != fs::canonicalize(to).ok();
    let carried: Vec<names::MasterCopy> = if elsewhere {
        plan.kept
            .iter()
            .map(|m| names::MasterCopy {
                from: m.clone(),
                to: m.clone(),
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut out = Outcome {
        library: req.library.clone(),
        folder: to.clone(),
        renames: HashMap::new(),
        copied: 0,
        kept: if elsewhere { 0 } else { plan.kept.len() },
        missing: 0,
        web: 0,
        web_failed: 0,
        web_problem: None,
        web_backup: None,
        stopped_copying: false,
        stopped_web: false,
    };

    // 1. Masters.
    let conversions: Vec<_> = req
        .library
        .lists()
        .flat_map(|(_, entries)| entries)
        .filter(|_| elsewhere)
        .flat_map(|e| &e.copies)
        .collect();
    let master_count = carried.len() + plan.copies.len();
    let total = master_count + conversions.len();
    for (i, c) in carried.iter().chain(&plan.copies).enumerate() {
        if cancel.load(Ordering::Relaxed) {
            out.stopped_copying = true;
            return Ok(out);
        }
        report(Stage::Copying, i, total, crate::app::display_name(&c.from));
        let src = resolve(&c.from, &req.from);
        if !src.is_file() {
            out.missing += 1;
            // Keep pointing at where it was, by full path, so it can be
            // found again when that drive or folder comes back.
            if !Path::new(&c.from).is_absolute() {
                out.renames
                    .insert(c.from.clone(), src.to_string_lossy().into_owned());
            }
            continue;
        }
        let rel = free_name(to, &c.to);
        if !local_master(to, &rel) {
            return Err(format!(
                "Couldn't copy to {rel}. Masters must stay inside the library without following links."
            ));
        }
        copy_new(&src, &to.join(&rel))
            .map_err(|e| format!("Couldn't copy {}: {e}", src.display()))?;
        out.renames.insert(c.from.clone(), rel);
        out.copied += 1;
    }
    for (i, copy) in conversions.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            out.stopped_copying = true;
            return Ok(out);
        }
        report(Stage::Copying, master_count + i, total, &copy.filename());
        crate::convert::desktop::carry(&req.from, to, copy)?;
    }
    report(Stage::Copying, total, total, "");

    if cancel.load(Ordering::Relaxed) {
        out.stopped_copying = true;
        return Ok(out);
    }

    // 2. The library file, then a note about the folder.
    out.library = names::renamed(&req.library, &out.renames);
    let mut store = Store { folder: to.clone() };
    let current = store::read(&store, store::LIBRARY_FILE)?;
    if store::fingerprint(current.as_deref()) != req.expected_library {
        return Err(
            "The destination library changed outside Loom. Reopen it before consolidating.".into(),
        );
    }
    if current.is_some() {
        store::save(&mut store, &out.library)?;
    } else {
        store.create_text(store::LIBRARY_FILE, &out.library.to_text())?;
    }
    if !to.join("README.txt").exists() {
        let _ = store.create_text("README.txt", README);
    }

    // 3. The library is committed. A failure building the website should
    // never leave the editor pointing at the old library or a partial site.
    if let Some(format) = req.web
        && let Err(error) = build_web(&mut out, &plan.web, format, cancel, report)
    {
        out.web_problem = Some(error);
    }
    Ok(out)
}

fn build_web(
    out: &mut Outcome,
    images: &[names::WebImage],
    format: WebFormat,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(Stage, usize, usize, &str),
) -> Result<(), String> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let to = &out.folder;
    let web = to.join(WEB);
    let stage = loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = to.join(format!(".loom-web-{}-{n}.building", std::process::id()));
        match fs::create_dir(&dir) {
            Ok(()) => break dir,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Couldn't prepare web images. {e}")),
        }
    };
    let next = stage.join(WEB);
    let result = (|| {
        fs::create_dir(&next).map_err(|e| e.to_string())?;
        // Each web image stands alone, so several are made at once (each big
        // photo takes a lot of memory while open, so no more than four).
        let total = images.len();
        report(Stage::Web, 0, total, "");
        let workers = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .clamp(1, 4);
        let cursor = AtomicUsize::new(0);
        let renames = &out.renames;
        let build = &stage;
        let (made, failed) = std::thread::scope(|scope| {
            let (tx, rx) = std::sync::mpsc::channel::<(&str, bool)>();
            for _ in 0..workers {
                let (tx, next) = (tx.clone(), &cursor);
                scope.spawn(move || {
                    while !cancel.load(Ordering::Relaxed) {
                        let Some(w) = images.get(next.fetch_add(1, Ordering::Relaxed)) else {
                            break;
                        };
                        let master = renames.get(&w.image).unwrap_or(&w.image);
                        let made = make_web(
                            &resolve(master, to),
                            &build.join(&w.full),
                            &build.join(&w.thumb),
                            format,
                        );
                        if tx.send((master, made.is_ok())).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            // Progress is told from here, as each one is finished.

            let (mut made, mut failed) = (0, 0);
            for (master, ok) in rx {
                if ok {
                    made += 1;
                } else {
                    failed += 1;
                }
                report(
                    Stage::Web,
                    made + failed,
                    total,
                    crate::app::display_name(master),
                );
            }
            (made, failed)
        });
        out.web_failed = failed;
        out.stopped_web = cancel.load(Ordering::Relaxed) || made + failed < total;
        if out.stopped_web {
            return Ok(());
        }
        let record =
            web_record(&next).map_err(|e| format!("Couldn't verify new web images. {e}"))?;
        fs::write(next.join(WEB_MARKER), record).map_err(|e| e.to_string())?;
        // Never replace a working export with an incomplete one. On a first
        // export, keep the usable pictures even if one master was missing.
        let replacing = web.try_exists().map_err(|e| e.to_string())?;
        if failed > 0 && web.join(WEB_MARKER).is_file() {
            return Err("Kept the previous web images because the new set was incomplete.".into());
        }
        let backup = replacing && web_backup_needed(&web)?;
        let previous = if backup {
            to.join(free_name(to, "web-before-update"))
        } else {
            stage.join("previous")
        };
        if cancel.load(Ordering::Relaxed) {
            out.stopped_web = true;
            return Ok(());
        }
        if replacing {
            fs::rename(&web, &previous)
                .map_err(|e| format!("Couldn't move the previous web images. {e}"))?;
        }
        if let Err(e) = fs::rename(&next, &web) {
            if replacing && fs::rename(&previous, &web).is_err() {
                return Err(format!(
                    "The previous web images are in {}. {e}",
                    previous.display()
                ));
            }
            return Err(format!("Couldn't put the new web images in place. {e}"));
        }
        out.web = made;
        if backup {
            out.web_backup = Some(previous);
        } else if replacing {
            fs::remove_dir_all(&previous)
                .map_err(|e| format!("Previous files remain in {}. {e}", previous.display()))?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(next);
    // Non-recursive so a previous web folder survives a failed rollback.
    let _ = fs::remove_dir(stage);
    result
}

// A marker alone doesn't mean every file still belongs to Loom. Only inspect
// the numbered pictures and thumbnails we generate. No links or other media.
fn web_record(root: &Path) -> io::Result<String> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut dirs = vec![(root.to_owned(), 0)];
    let mut pictures = Vec::new();
    while let Some((folder, depth)) = dirs.pop() {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            let name = entry.file_name();
            if kind.is_dir() && (depth == 0 || depth == 1 && name == "thumbs") {
                dirs.push((path, depth + 1));
            } else if kind.is_file() && (name == ".DS_Store" || depth == 0 && name == WEB_MARKER) {
                continue;
            } else if kind.is_file()
                && depth > 0
                && name
                    .to_str()
                    .and_then(|s| s.rsplit_once('.'))
                    .is_some_and(|(n, ext)| {
                        WebFormat::ALL.iter().any(|f| f.extension() == ext)
                            && n.len() >= 3
                            && n.bytes().all(|b| b.is_ascii_digit())
                    })
            {
                pictures.push(path);
            } else {
                return Err(io::Error::other(format!(
                    "Unrecognized entry {}",
                    path.display()
                )));
            }
        }
    }
    pictures.sort();
    let mut stamp = DefaultHasher::new();
    for path in pictures {
        path.strip_prefix(root)
            .expect("inside web")
            .hash(&mut stamp);
        fs::read(path)?.hash(&mut stamp);
    }
    Ok(format!("{WEB_NOTE}{:016x}\n", stamp.finish()))
}

/// Old web exports had a marker and no record of the original bytes.
/// Preserve that edition once. For newer ones, only rebuild an intact set.
fn web_backup_needed(web: &Path) -> Result<bool, String> {
    let marker = web.join(WEB_MARKER);
    if !web.is_symlink() {
        if is_empty_dir(web) {
            return Ok(false);
        }
        if !marker.is_symlink()
            && marker.is_file()
            && let Ok(saved) = fs::read_to_string(marker)
            && let Ok(now) = web_record(web)
        {
            if saved == WEB_NOTE {
                return Ok(true);
            }
            if saved == now {
                return Ok(false);
            }
        }
    }
    Err(format!(
        "Kept {} because it contains new or edited files. Move it aside before rebuilding.",
        web.display()
    ))
}

/// No folder there, or one with nothing in it (a stray .DS_Store aside).
fn is_empty_dir(dir: &Path) -> bool {
    match fs::read_dir(dir) {
        Ok(mut entries) => entries.all(|e| e.is_ok_and(|e| e.file_name() == ".DS_Store")),
        Err(_) => !dir.exists(),
    }
}

/// What renaming masters did.
pub struct Renamed {
    /// Old name → new name, for every file that was renamed.
    pub done: HashMap<String, String>,
    /// Files that couldn't be renamed (left as they were).
    pub failed: usize,
}

/// Rename masters inside the library to follow a plan of `(old, new)` names
/// (from `loom_core::consolidate::rename_plan`). Only files inside the
/// library's masters folder are ever touched. Files are first moved aside,
/// so names can swap; nothing is overwritten; a file that can't take its
/// new name is put back.
pub fn rename_masters(folder: &Path, plan: &[(String, String)]) -> Renamed {
    let mut aside = Vec::new();
    let mut failed = 0;
    // Names the library will still use: those of images that keep theirs
    // because they couldn't be moved (their file may not even be there).
    // Nobody else may take them.
    let mut taken: HashSet<String> = HashSet::new();
    for (i, (old, new)) in plan.iter().enumerate() {
        let safe = local_master(folder, old) && local_master(folder, new);
        let src = folder.join(old);
        let (Some(dir), Some(file)) = (src.parent(), src.file_name()) else {
            failed += 1;
            taken.insert(old.to_lowercase());
            continue;
        };
        let temp = dir.join(format!(".loom-renaming-{i}-{}", file.to_string_lossy()));
        if !safe
            || !src.is_file()
            || temp.symlink_metadata().is_ok()
            || fs::rename(&src, &temp).is_err()
        {
            failed += 1;
            taken.insert(old.to_lowercase());
            continue;
        }
        aside.push((old, new, temp));
    }
    let mut done = HashMap::new();
    for (old, new, temp) in aside {
        let rel = free_name_besides(folder, new, &taken);
        let dst = folder.join(&rel);
        let moved = dst
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::rename(&temp, &dst));
        if moved.is_ok() {
            taken.insert(rel.to_lowercase());
            done.insert(old.clone(), rel);
        } else {
            // Back where it was; or beside it, if that name has been taken
            // meanwhile (never over another file).
            failed += 1;
            let back = free_name_besides(folder, old, &taken);
            if fs::rename(&temp, folder.join(&back)).is_ok() {
                taken.insert(back.to_lowercase());
                if back != *old {
                    done.insert(old.clone(), back);
                }
            }
        }
    }
    // Remove folders the renames left empty (only ever empty ones).
    let masters = folder.join(MASTERS);
    for old in done.keys() {
        let mut dir = folder.join(old).parent().map(Path::to_path_buf);
        while let Some(d) = dir {
            if d == masters || !d.starts_with(&masters) || fs::remove_dir(&d).is_err() {
                break;
            }
            dir = d.parent().map(Path::to_path_buf);
        }
    }
    Renamed { done, failed }
}

/// `rel`, or `rel` with "-2", "-3"… if something is already there.
fn free_name(to: &Path, rel: &str) -> String {
    free_name_besides(to, rel, &HashSet::new())
}

/// Like [`free_name`], also passing over names in `taken` (lower case).
fn free_name_besides(to: &Path, rel: &str, taken: &HashSet<String>) -> String {
    let free = |name: &str| {
        to.join(name).symlink_metadata().is_err() && !taken.contains(&name.to_lowercase())
    };
    if free(rel) {
        return rel.to_string();
    }
    let (stem, ext) = match rel.rfind('.') {
        Some(dot) if dot > rel.rfind('/').unwrap_or(0) => (&rel[..dot], &rel[dot..]),
        _ => (rel, ""),
    };
    (2..)
        .map(|n| format!("{stem}-{n}{ext}"))
        .find(|candidate| free(candidate))
        .expect("some name is free")
}

/// Copy into a file that must not exist yet, keeping the modified date, and
/// check the size afterwards.
fn copy_new(src: &Path, dst: &Path) -> io::Result<()> {
    if let Some(dir) = dst.parent() {
        fs::create_dir_all(dir)?;
    }
    let meta = fs::metadata(src)?;
    let mut input = File::open(src)?;
    let mut output = File::create_new(dst)?;
    io::copy(&mut input, &mut output)?;
    if let Ok(modified) = meta.modified() {
        let _ = output.set_modified(modified);
    }
    output.sync_all()?;
    if output.metadata()?.len() != meta.len() {
        return Err(io::Error::other("the copy is a different size"));
    }
    Ok(())
}

/// Write into the staging tree. Both encodes must succeed before either file is created.
fn make_web(master: &Path, full: &Path, thumb: &Path, format: WebFormat) -> Result<(), String> {
    let decoded = thumbs::decode(&fs::read(master).map_err(|e| e.to_string())?)?;
    let (large, small) = web_images::make(decoded, format)?;
    for (path, data) in [(full, large), (thumb, small)] {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::write(path, data).map_err(|e| e.to_string())?;
    }
    Ok(())
}

const README: &str = "This folder is a Loom library.

library.loom   Your sequences in order, with titles, years and materials,
               plus the Inbox and the images not on any page.
masters/       Exact copies of your original images, with stable names
               from each sequence's naming rule (by default
               2026/harbour-at-dawn.jpg). Reordering never renames them.
               Your originals were not moved, renamed or changed.
web/           Images made from the masters for the site, numbered in
               sequence order using the site's format (JPEG, JPEG XL, WebP
               or AVIF). Pictures are up to 2048 px on the long side and
               thumbnails up to 600 px. Loom rebuilds this folder when
               you consolidate, so keep your own files elsewhere.
site.loom      How the website looks: colours, type and layout.
fonts/         The website's own font file, if it has one.

Open this folder in Loom to keep working, and back it up as one.
";

#[cfg(test)]
mod tests {
    use super::*;
    use loom_core::{Entry, ListId};

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("loom-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn write_png(path: &Path, w: u32, h: u32) {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 60, 30, 255]));
        img.save(path).unwrap();
    }

    #[test]
    fn consolidates_into_a_new_folder_without_touching_originals() {
        let base = temp_dir("consolidate");
        let here = base.join("gallery");
        let elsewhere = base.join("old drive");
        fs::create_dir_all(&here).unwrap();
        fs::create_dir_all(&elsewhere).unwrap();
        write_png(&here.join("a.png"), 3000, 2000);
        write_png(&elsewhere.join("IMG_7.png"), 400, 500);

        let mut lib = Library::default();
        lib.add_sequence("2026").unwrap();
        let seq = ListId::Sequence("2026".into());
        let elsewhere_name = elsewhere.join("IMG_7.png").to_string_lossy().into_owned();
        lib.insert(
            &seq,
            0,
            Entry {
                title: "Harbour at dawn".into(),
                year: Some(2024),
                ..Entry::new("a.png")
            },
        );
        lib.insert(&seq, 1, Entry::new(elsewhere_name.clone()));
        lib.inbox.push(Entry::new("gone.png"));

        let to = base.join("Gallery Library");
        let req = Request {
            expected_library: None,
            library: lib,
            from: here.clone(),
            to: to.clone(),
            web: Some(WebFormat::Jpeg),
        };
        let mut steps = 0;
        let out = run(&req, &AtomicBool::new(false), &mut |_, _, _, _| steps += 1).unwrap();

        assert_eq!(
            (out.copied, out.missing, out.web, out.web_failed),
            (2, 1, 2, 0)
        );
        assert!(steps > 0);
        // Originals are still there, unchanged.
        assert!(here.join("a.png").is_file() && elsewhere.join("IMG_7.png").is_file());
        // Masters are exact copies, named by the sequence's rule.
        let a = to.join("masters/2026/harbour-at-dawn.png");
        assert_eq!(fs::read(&a).unwrap(), fs::read(here.join("a.png")).unwrap());
        assert!(to.join("masters/2026/img-7.png").is_file());
        // The library now points at the masters; the missing one keeps its
        // full original path so it can be found later.
        let saved = Library::parse(&fs::read_to_string(to.join("library.loom")).unwrap()).unwrap();
        let names: Vec<_> = saved.sequences[0]
            .entries
            .iter()
            .map(|e| e.filename.as_str())
            .collect();
        assert_eq!(
            names,
            ["masters/2026/harbour-at-dawn.png", "masters/2026/img-7.png"]
        );
        assert_eq!(
            saved.inbox[0].filename,
            here.join("gone.png").to_string_lossy()
        );
        // Web images, scaled to fit.
        let full = image::open(to.join("web/2026/001.jpg")).unwrap();
        assert_eq!((full.width(), full.height()), (2048, 1365));
        let thumb = image::open(to.join("web/2026/thumbs/001.jpg")).unwrap();
        assert_eq!(thumb.width(), 600);
        assert!(to.join("web/2026/002.jpg").is_file());
        assert!(to.join("README.txt").is_file());

        // Running again in place copies nothing new and never overwrites.
        let again = Request {
            expected_library: store::fingerprint(Some(&saved.to_text())),
            library: saved,
            from: to.clone(),
            to: to.clone(),
            web: Some(WebFormat::Jpeg),
        };
        let out = run(&again, &AtomicBool::new(false), &mut |_, _, _, _| {}).unwrap();
        assert_eq!((out.copied, out.kept), (0, 2));
        assert!(!to.join("masters/2026/harbour-at-dawn-2.png").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn never_overwrites_an_existing_file() {
        let base = temp_dir("free-name");
        fs::create_dir_all(base.join("masters/2024")).unwrap();
        fs::write(base.join("masters/2024/a.jpg"), b"someone else's").unwrap();
        assert_eq!(
            free_name(&base, "masters/2024/a.jpg"),
            "masters/2024/a-2.jpg"
        );
        assert_eq!(free_name(&base, "masters/2024/b.jpg"), "masters/2024/b.jpg");
        let src = base.join("src.bin");
        fs::write(&src, b"new").unwrap();
        assert!(copy_new(&src, &base.join("masters/2024/a.jpg")).is_err());
        assert_eq!(
            fs::read(base.join("masters/2024/a.jpg")).unwrap(),
            b"someone else's"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    #[cfg(unix)]
    fn a_linked_photo_folder_is_not_a_place_to_rename_originals_or_write_masters() {
        let base = temp_dir("linked-masters");
        let originals = base.join("originals");
        fs::create_dir(&originals).unwrap();
        write_png(&originals.join("original.png"), 20, 15);
        fs::create_dir(base.join(MASTERS)).unwrap();
        std::os::unix::fs::symlink(&originals, base.join("masters/inbox")).unwrap();
        let result = rename_masters(
            &base,
            &[(
                "masters/inbox/original.png".into(),
                "masters/inbox/renamed.png".into(),
            )],
        );
        assert_eq!(result.failed, 1);
        assert!(originals.join("original.png").exists());
        write_png(&base.join("another.png"), 10, 9);
        let mut library = Library::default();
        library.inbox.push(Entry::new("another.png"));
        let req = Request {
            expected_library: None,
            library,
            from: base.clone(),
            to: base.clone(),
            web: None,
        };
        assert!(run(&req, &AtomicBool::new(false), &mut |_, _, _, _| {}).is_err());
        assert!(!originals.join("another.png").exists());
        assert!(!base.join(store::LIBRARY_FILE).exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn renaming_masters_can_swap_names_and_never_overwrites() {
        let base = temp_dir("rename");
        let dir = base.join("masters/2026");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("001-a.jpg"), b"A").unwrap();
        fs::write(dir.join("002-b.jpg"), b"B").unwrap();
        fs::create_dir_all(base.join("masters/inbox")).unwrap();
        fs::write(base.join("masters/inbox/c.jpg"), b"C").unwrap();
        // Someone else's file sits where c wants to go.
        fs::write(dir.join("003-c.jpg"), b"not ours").unwrap();
        let plan = vec![
            (
                "masters/2026/001-a.jpg".to_string(),
                "masters/2026/002-a.jpg".to_string(),
            ),
            (
                "masters/2026/002-b.jpg".to_string(),
                "masters/2026/001-b.jpg".to_string(),
            ),
            (
                "masters/inbox/c.jpg".to_string(),
                "masters/2026/003-c.jpg".to_string(),
            ),
            (
                "/outside/d.jpg".to_string(),
                "masters/2026/004-d.jpg".to_string(),
            ),
        ];
        let out = rename_masters(&base, &plan);
        assert_eq!(out.failed, 1, "files outside the library are never renamed");
        assert_eq!(fs::read(dir.join("002-a.jpg")).unwrap(), b"A");
        assert_eq!(fs::read(dir.join("001-b.jpg")).unwrap(), b"B");
        assert_eq!(fs::read(dir.join("003-c-2.jpg")).unwrap(), b"C");
        assert_eq!(fs::read(dir.join("003-c.jpg")).unwrap(), b"not ours");
        assert_eq!(out.done["masters/inbox/c.jpg"], "masters/2026/003-c-2.jpg");
        // The emptied folder is tidied away; no temporary files remain.
        assert!(!base.join("masters/inbox").exists());
        let leftovers = fs::read_dir(&dir)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".loom")
            })
            .count();
        assert_eq!(leftovers, 0);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn late_stop_or_an_outside_edit_does_not_replace_the_library() {
        let base = temp_dir("late-copy-stop");
        let req = Request {
            expected_library: None,
            library: Library::default(),
            from: base.clone(),
            to: base.clone(),
            web: None,
        };
        let cancel = AtomicBool::new(false);
        let out = run(&req, &cancel, &mut |_, _, _, _| {
            cancel.store(true, Ordering::Relaxed)
        })
        .unwrap();
        assert!(out.stopped_copying);
        let file = base.join("library.loom");
        assert!(!file.exists());
        let result = run(&req, &AtomicBool::new(false), &mut |_, _, _, _| {
            fs::write(&file, "outside").unwrap()
        });
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "outside");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_cancelled_or_failed_rebuild_keeps_the_last_good_web_images() {
        for stop in [false, true] {
            let base = temp_dir(if stop { "stop-web" } else { "failed-web" });
            let web = base.join(WEB);
            fs::create_dir_all(web.join("2026")).unwrap();
            fs::write(web.join(WEB_MARKER), "Made by Loom").unwrap();
            let last = web.join("2026/001.jpg");
            fs::write(&last, "previous web image").unwrap();
            let mut library = Library::default();
            let seq = ListId::Sequence(library.add_sequence("2026").unwrap());
            library.insert(&seq, 0, Entry::new("masters/missing.png"));
            let req = Request {
                expected_library: None,
                library,
                from: base.clone(),
                to: base.clone(),
                web: Some(WebFormat::Jpeg),
            };
            let cancel = AtomicBool::new(false);
            let out = run(&req, &cancel, &mut |stage, _, _, _| {
                if stop && matches!(stage, Stage::Web) {
                    cancel.store(true, Ordering::Relaxed);
                }
            })
            .unwrap();
            assert_eq!(fs::read_to_string(&last).unwrap(), "previous web image");
            assert!(out.stopped_web || out.web_failed > 0);
            assert_eq!(out.web, 0);
            assert!(base.join("library.loom").is_file());
            fs::remove_dir_all(base).unwrap();
        }
    }

    #[test]
    fn switching_the_website_format_rebuilds_only_the_numbered_copies() {
        let source = temp_dir("mixed-masters");
        let dest = source.join("collection");
        let mut library = Library::default();
        let seq = ListId::Sequence(library.add_sequence("2026").unwrap());
        let mut originals = Vec::new();
        for (i, format) in WebFormat::ALL.into_iter().enumerate() {
            let filename = format!("piece-{i}.{}", ["JPEG", "JPGXL", "WebP", "AVIF"][i]);
            let picture = thumbs::Decoded {
                image: image::RgbImage::from_pixel(48, 36, image::Rgb([120, 38, 73])).into(),
                icc: None,
                orientation: image::metadata::Orientation::NoTransforms,
            };
            let (bytes, _) = web_images::make(picture, format).unwrap();
            fs::write(source.join(&filename), &bytes).unwrap();
            originals.push((filename.clone(), format.extension(), bytes));
            library.insert(&seq, i, Entry::new(filename));
        }
        let mut req = Request {
            expected_library: None,
            library,
            from: source.clone(),
            to: dest.clone(),
            web: None,
        };
        for format in WebFormat::ALL {
            req.web = Some(format);
            let out = run(&req, &AtomicBool::new(false), &mut |_, _, _, _| {}).unwrap();
            assert_eq!(out.web_problem, None);
            assert_eq!((out.web, out.web_failed), (4, 0));
            assert!(out.web_backup.is_none());
            assert_eq!(fs::read_dir(dest.join("web/2026")).unwrap().count(), 5);
            for (i, (filename, ext, bytes)) in originals.iter().enumerate() {
                assert_eq!(&fs::read(source.join(filename)).unwrap(), bytes);
                let master = dest.join(format!("masters/2026/piece-{i}.{ext}"));
                assert_eq!(&fs::read(master).unwrap(), bytes);
                let name = format!("{:03}.{}", i + 1, format.extension());
                for dir in ["web/2026", "web/2026/thumbs"] {
                    let data = fs::read(dest.join(dir).join(&name)).unwrap();
                    let img = thumbs::decode(&data).unwrap().image;
                    assert_eq!((img.width(), img.height()), (48, 36));
                }
            }
            req.library = out.library;
            req.from = dest.clone();
            req.expected_library = store::fingerprint(Some(&req.library.to_text()));
        }
        // Even a numbered image in a supported format must be protected
        // when it wasn't part of the last web export.
        let extra = dest.join("web/2026/100.jxl");
        fs::write(&extra, b"private").unwrap();
        let out = run(&req, &AtomicBool::new(false), &mut |_, _, _, _| {}).unwrap();
        assert!(out.web_problem.is_some());
        assert_eq!(fs::read(extra).unwrap(), b"private");
        fs::remove_dir_all(source).unwrap();
    }

    #[test]
    fn a_web_rebuild_does_not_discard_added_files_or_retouched_photos() {
        let base = temp_dir("retouched");
        let master = base.join("masters/work.png");
        fs::create_dir(base.join(MASTERS)).unwrap();
        write_png(&master, 15, 12);
        let mut library = Library::default();
        let seq = ListId::Sequence(library.add_sequence("2026").unwrap());
        library.insert(&seq, 0, Entry::new("masters/work.png"));
        let mut req = Request {
            expected_library: None,
            library,
            from: base.clone(),
            to: base.clone(),
            web: Some(WebFormat::Jpeg),
        };
        let build =
            |req: &Request| run(req, &AtomicBool::new(false), &mut |_, _, _, _| {}).unwrap();
        assert_eq!(build(&req).web, 1);
        req.expected_library = store::fingerprint(Some(&req.library.to_text()));
        // The previous version of Loom left a note without a checksum.
        fs::write(base.join("web/.loom-web"), WEB_NOTE).unwrap();
        fs::write(base.join("web/2026/001.jpg"), "retouched before the update").unwrap();
        fs::create_dir(base.join("web-before-update")).unwrap();
        assert_eq!(build(&req).web, 1);
        assert_eq!(
            fs::read_to_string(base.join("web-before-update-2/2026/001.jpg")).unwrap(),
            "retouched before the update"
        );
        assert_eq!(build(&req).web, 1);
        assert!(!base.join("web-before-update-3").exists());
        let art = base.join("web/2026/other-artwork.png");
        fs::write(&art, b"original").unwrap();
        assert!(build(&req).web_problem.is_some());
        assert_eq!(fs::read(&art).unwrap(), b"original");
        fs::rename(art, base.join("other-artwork.png")).unwrap();
        let photo = base.join("web/2026/001.jpg");
        let mut edited = fs::read(&photo).unwrap();
        edited[10] ^= 1;
        fs::write(&photo, &edited).unwrap();
        assert!(build(&req).web_problem.is_some());
        assert_eq!(fs::read(&photo).unwrap(), edited);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn stopping_while_copying_writes_no_library() {
        let base = temp_dir("stop");
        write_png(&base.join("a.png"), 10, 10);
        let mut lib = Library::default();
        lib.inbox.push(Entry::new("a.png"));
        let req = Request {
            expected_library: None,
            library: lib,
            from: base.clone(),
            to: base.join("new"),
            web: None,
        };
        let out = run(&req, &AtomicBool::new(true), &mut |_, _, _, _| {}).unwrap();
        assert!(out.stopped_copying);
        assert!(!base.join("new/library.loom").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn into_a_new_folder_the_masters_come_along() {
        let base = temp_dir("carry-masters");
        let old = base.join("Gallery Library");
        fs::create_dir_all(old.join("masters/2026")).unwrap();
        write_png(&old.join("masters/2026/harbour.png"), 20, 20);
        write_png(&old.join("new-scan.png"), 20, 20);
        let mut lib = Library::default();
        let id = ListId::Sequence(lib.add_sequence("2026").unwrap());
        lib.insert(&id, 0, Entry::new("masters/2026/harbour.png"));
        lib.insert(&ListId::Inbox, 0, Entry::new("new-scan.png"));
        let to = base.join("Gallery Library 2");
        let req = Request {
            expected_library: None,
            library: lib,
            from: old.clone(),
            to: to.clone(),
            web: Some(WebFormat::Jpeg),
        };
        let out = run(&req, &AtomicBool::new(false), &mut |_, _, _, _| {}).unwrap();
        // Everything the new library names is in the new folder.
        let saved = Library::parse(&fs::read_to_string(to.join("library.loom")).unwrap()).unwrap();
        for (_, entries) in saved.lists() {
            for e in entries {
                assert!(
                    resolve(&e.filename, &to).is_file(),
                    "{} isn't there",
                    e.filename
                );
            }
        }
        assert!(to.join("masters/2026/harbour.png").is_file());
        assert_eq!((out.copied, out.kept, out.web_failed), (2, 0, 0));
        // And the old library is untouched.
        assert!(old.join("masters/2026/harbour.png").is_file());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_web_folder_loom_didnt_make_is_never_touched() {
        let base = temp_dir("own-web");
        let lib_dir = base.join("site");
        fs::create_dir_all(lib_dir.join("web/2026")).unwrap();
        fs::write(lib_dir.join("web/my-notes.txt"), b"mine").unwrap();
        fs::write(lib_dir.join("web/2026/001.jpg"), b"my own picture").unwrap();
        let elsewhere = base.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        write_png(&elsewhere.join("a.png"), 20, 20);
        let mut lib = Library::default();
        let id = ListId::Sequence(lib.add_sequence("2026").unwrap());
        let picture = elsewhere.join("a.png").to_string_lossy().into_owned();
        lib.insert(&id, 0, Entry::new(picture));
        let req = Request {
            expected_library: None,
            library: lib,
            from: lib_dir.clone(),
            to: lib_dir.clone(),
            web: Some(WebFormat::Jpeg),
        };
        let e = run(&req, &AtomicBool::new(false), &mut |_, _, _, _| {})
            .err()
            .unwrap();
        assert!(e.contains("didn't make"), "{e}");
        assert_eq!(
            fs::read(lib_dir.join("web/2026/001.jpg")).unwrap(),
            b"my own picture"
        );
        assert!(lib_dir.join("web/my-notes.txt").is_file());
        assert!(!lib_dir.join("library.loom").exists(), "nothing was done");
        // An empty web folder is fine to use.
        fs::remove_dir_all(lib_dir.join("web")).unwrap();
        fs::create_dir_all(lib_dir.join("web")).unwrap();
        assert!(run(&req, &AtomicBool::new(false), &mut |_, _, _, _| {}).is_ok());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_missing_master_keeps_its_name_from_being_given_away() {
        use loom_core::consolidate::{rename_plan, renamed};
        let base = temp_dir("rename-missing");
        fs::create_dir_all(base.join("masters/2026")).unwrap();
        // A's file is gone (deleted outside Loom); B's file is there.
        fs::write(base.join("masters/2026/untitled.jpg"), b"B").unwrap();
        let mut lib = Library::default();
        let id = ListId::Sequence(lib.add_sequence("2026").unwrap());
        let a = Entry {
            title: "Harbour at dawn".into(),
            ..Entry::new("masters/2026/harbour.jpg")
        };
        let b = Entry {
            title: "Harbour".into(),
            ..Entry::new("masters/2026/untitled.jpg")
        };
        lib.insert(&id, 0, a);
        lib.insert(&id, 1, b);
        let out = rename_masters(&base, &rename_plan(&lib, "2026"));
        assert_eq!(out.failed, 1);
        let lib = renamed(&lib, &out.done);
        // B didn't take A's name, and the library still reads back.
        let names: Vec<&str> = lib.sequences[0]
            .entries
            .iter()
            .map(|e| e.filename.as_str())
            .collect();
        assert_eq!(names[0], "masters/2026/harbour.jpg");
        assert_ne!(names[1], names[0]);
        assert!(base.join(names[1]).is_file());
        assert!(Library::parse(&lib.to_text()).is_ok());
        let _ = fs::remove_dir_all(&base);
    }
}
