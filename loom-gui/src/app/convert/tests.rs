use super::*;
use crate::{
    app::{Screen, import::DropBatch},
    consolidate,
    convert::desktop,
    store::{LIBRARY_FILE, Store},
    thumbs::Source,
};
use loom_core::{Library, ListId};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::{Duration, SystemTime},
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let n = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("loom-convert-test-{}-{n}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(ctx: &Context, path: &Path) -> LoomApp {
    let mut app = LoomApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.attach_store(Store {
        folder: path.to_path_buf(),
    });
    app.find_pictures();
    app
}

fn study() -> (Scratch, Context, LoomApp) {
    let scratch = Scratch::new();
    let ctx = Context::default();
    let mut app = open(&ctx, &scratch.0);
    let original = scratch.0.join("study.png");
    image::RgbaImage::from_pixel(95, 56, image::Rgba([188, 71, 92, 255]))
        .save(&original)
        .unwrap();
    app.open_paths(vec![original]);
    app.view = ListId::Inbox;
    app.selection = vec!["study.png".into()];
    assert!(app.flush());
    (scratch, ctx, app)
}

fn preview(app: &mut LoomApp, ctx: &Context) -> Prepared {
    app.open_conversion(app.selection_in_order());
    let mut dialog = app.converting.take().unwrap();
    dialog.options.formats = Format::ALL.to_vec();
    let task = app.prepare_copies(ctx, &dialog).unwrap();
    loop {
        match task.queue.recv_timeout(Duration::from_secs(15)).unwrap() {
            Update::Progress(_, _) => continue,
            Update::Prepared(result) => return result.unwrap(),
            Update::Saved(_) => panic!("a preview cannot commit"),
        }
    }
}

fn save(ctx: &Context, batch: Prepared) -> Result<Vec<Receipt>, String> {
    let task = desktop::save(ctx, batch);
    let Update::Saved(result) = task.queue.recv_timeout(Duration::from_secs(15)).unwrap() else {
        panic!()
    };
    result
}

fn drop_files(app: &mut LoomApp, ctx: &Context, paths: Vec<PathBuf>) {
    let incoming = paths
        .into_iter()
        .map(|p| (app.library_name(&p), Source::Path(p)))
        .collect();
    app.check_copies(
        ctx,
        DropBatch {
            incoming,
            movies: vec![],
            not_images: 0,
        },
    );
    for _ in 0..200 {
        app.poll_imports(ctx);
        if app.checking.is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("import did not finish")
}

#[test]
fn overlapping_drops_reconnect_known_photos_and_add_each_new_one_once() {
    let (dir, ctx, mut app) = study();
    let first = dir.0.join("study.png");
    let paths: Vec<_> = (0..12)
        .map(|i| dir.0.join(format!("work-{i}.png")))
        .collect();
    for path in &paths {
        fs::copy(&first, path).unwrap();
    }
    app.images.forget("study.png");
    app.lib.inbox[0].title = "Original".into();
    let mut incoming = paths.clone();
    incoming.extend([first, paths[0].clone()]);
    drop_files(&mut app, &ctx, incoming);
    assert_eq!(app.lib.image_count(), 13);
    assert!(app.images.has_picture("study.png"));
    assert_eq!(app.lib.inbox[12].title, "Original");
    for (i, entry) in app.lib.inbox[..12].iter().enumerate() {
        assert_eq!(entry.filename, format!("work-{i}.png"));
    }
    app.selection = app.lib.entries().map(|e| e.filename.clone()).collect();
    app.selection.reverse();
    app.selection.push("missing".into());
    app.keep_view_valid();
    assert_eq!(app.selection.len(), 13);
    assert_eq!(app.selection_in_order()[0], "work-0.png");
    assert!(app.flush());
    let reopened = open(&ctx, &dir.0);
    assert_eq!(reopened.lib, app.lib);
}

#[test]
fn cancellation_and_repeated_saves_keep_a_single_original() {
    let (dir, ctx, mut app) = study();
    let original = fs::read(dir.0.join("study.png")).unwrap();
    let folder = dir.0.join(desktop::FOLDER);
    let index = dir.0.join(LIBRARY_FILE);
    let before = fs::read(&index).unwrap();
    let batch = preview(&mut app, &ctx);
    assert!(!folder.exists());
    assert_eq!(batch.files.len(), 8);
    drop(batch);
    assert!(!folder.exists());
    assert_eq!(fs::read(&index).unwrap(), before);
    assert!(fs::read_dir(&dir.0).unwrap().all(|e| {
        !e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".loom-convert-")
    }));
    for _ in 0..2 {
        let batch = preview(&mut app, &ctx);
        app.remember_copies(&ctx, save(&ctx, batch).unwrap());
        assert_eq!(app.lib.image_count(), 1);
        assert_eq!(app.lib.inbox[0].copies.len(), 8);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 8);
        assert_eq!(fs::read(dir.0.join("study.png")).unwrap(), original);
        assert_eq!(
            Library::parse(&fs::read_to_string(&index).unwrap()).unwrap(),
            app.lib
        );
    }
    let mut app = open(&ctx, &dir.0);
    let copies: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    app.open_paths(copies.clone());
    assert_eq!(app.lib.image_count(), 1);
    let plan = app.instagram.plan.to_text();
    app.screen = Screen::Instagram;
    drop_files(&mut app, &ctx, copies);
    assert_eq!(app.lib.image_count(), 1);
    assert_eq!(app.instagram.plan.to_text(), plan);
    app.screen = Screen::Library;
    let entry = &app.lib.inbox[0];
    let webp = entry
        .copies
        .iter()
        .find(|copy| copy.format == Format::WebP)
        .unwrap();
    let linked = folder.join(webp.filename());
    let renamed = dir.0.join("new-name.webp");
    fs::copy(&linked, &renamed).unwrap();
    // Keep the export's name and byte length, but change its contents.
    let mut edited = fs::read(&linked).unwrap();
    edited[10] ^= 1;
    fs::write(&linked, &edited).unwrap();
    let other = dir.0.join("study.jpg");
    image::RgbImage::new(10, 10).save(&other).unwrap();
    drop_files(&mut app, &ctx, vec![other, renamed, linked.clone()]);
    assert_eq!(app.lib.image_count(), 3);
    assert_eq!(app.view_entries()[0].filename, "study.jpg");
    assert_eq!(app.view_entries()[1].filename, app.library_name(&linked));
    assert!(!app.lib.contains("new-name.webp"));
    app.view = ListId::Inbox;
    app.selection = vec!["study.png".into()];
    let batch = preview(&mut app, &ctx);
    assert!(save(&ctx, batch).is_err());
    assert_eq!(fs::read(&linked).unwrap(), edited);
}

#[test]
fn consolidate_brings_only_registered_copies_to_the_new_library() {
    let (dir, ctx, mut app) = study();
    let batch = preview(&mut app, &ctx);
    app.remember_copies(&ctx, save(&ctx, batch).unwrap());
    fs::write(
        dir.0.join(desktop::FOLDER).join("another-work.png"),
        b"unrelated",
    )
    .unwrap();
    let target = dir.0.join("new");
    let request = consolidate::Request {
        expected_library: None,
        library: app.lib.clone(),
        from: dir.0.clone(),
        to: target.clone(),
        web: None,
    };
    let outcome =
        consolidate::run(&request, &AtomicBool::new(false), &mut |_, _, _, _| {}).unwrap();
    assert_eq!(outcome.library.image_count(), 1);
    let entry = &outcome.library.inbox[0];
    assert_ne!(entry.filename, "study.png");
    assert_eq!(entry.copies, app.lib.inbox[0].copies);
    assert_eq!(
        fs::read_dir(target.join(desktop::FOLDER)).unwrap().count(),
        8
    );
    for copy in &entry.copies {
        let name = target.join(desktop::FOLDER).join(copy.filename());
        assert_eq!(desktop::disk_digest(&name).unwrap(), copy.digest);
    }
}

#[cfg(unix)]
#[test]
fn linked_destination_never_receives_files() {
    let (dir, ctx, mut app) = study();
    let other = Scratch::new();
    std::os::unix::fs::symlink(&other.0, dir.0.join(desktop::FOLDER)).unwrap();
    let batch = preview(&mut app, &ctx);
    assert!(save(&ctx, batch).is_err());
    assert_eq!(fs::read_dir(&other.0).unwrap().count(), 0);
    assert_eq!(app.lib.image_count(), 1);
    assert!(app.lib.inbox[0].copies.is_empty());
}
