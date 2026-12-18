//! Desktop save, recovery and library-switching tests in isolated folders.

use super::*;
use std::fs;
use std::path::PathBuf;

struct Library(PathBuf);

impl Drop for Library {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn edited(case: &str) -> (Library, egui::Context, LoomApp) {
    let dir = std::env::temp_dir().join(format!("loom-reel-{case}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let ctx = egui::Context::default();
    let mut app = LoomApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut store = store::Store {
        folder: dir.clone(),
    };
    let reel = Reel {
        pictures: vec![Picture::new("../a.jpg")],
        ..Reel::default()
    };
    store::save_reel(&mut store, "first", &reel).unwrap();
    store::save_reel(&mut store, "other", &reel).unwrap();
    app.attach_store(store);
    app.open_reel(&ctx, "first");
    let view = app.reel.as_mut().unwrap();
    view.reel.seconds = 11.;
    view.changed_at = Some(0.);
    (Library(dir), ctx, app)
}

#[test]
fn renaming_and_consolidating_keep_edits_made_in_another_window() {
    for moving in [false, true] {
        let (dir, _, mut app) = edited(if moving {
            "move-external"
        } else {
            "rename-external"
        });
        assert!(app.save_reel());
        let mut outside = app.reel.as_ref().unwrap().reel.clone();
        outside.seconds = 7.0;
        store::save_reel(app.store.as_mut().unwrap(), "first", &outside).unwrap();
        let renames = HashMap::from([("a.jpg".to_owned(), "masters/new.jpg".to_owned())]);
        if moving {
            let folder = dir.0.join("new");
            fs::create_dir(&folder).unwrap();
            app.store = Some(store::Store { folder });
        }
        assert_eq!(app.carry_reels(&dir.0, &renames), 0);
        let view = app.reel.as_ref().unwrap();
        assert_eq!(view.reel.seconds, 7.0);
        assert_eq!(view.reel.pictures[0].file, "../masters/new.jpg");
        assert_eq!(
            view.seen,
            store::reel_seen(app.store.as_ref().unwrap(), "first")
        );
    }
}

#[test]
fn switching_libraries_inside_the_autosave_delay_saves_to_the_first_folder() {
    let (dir, ctx, mut app) = edited("switch");
    app.open_library(&ctx, dir.0.join("next"));
    let old = store::Store {
        folder: dir.0.clone(),
    };
    assert_eq!(store::load_reel(&old, "first").unwrap().seconds, 11.);
    assert!(app.reel.is_none());
    assert!(!dir.0.join("next/reels/first.reel").exists());
}

#[test]
fn relative_launch_arguments_resolve_outside_the_saved_library() {
    let (_dir, _, app) = edited("relative");
    let path = std::path::Path::new("art/bronze.png");
    let name = app.library_name(path);
    assert_eq!(
        app.path_of(&name).unwrap(),
        std::path::absolute(path).unwrap()
    );
}

#[test]
fn reopening_the_active_reel_keeps_the_latest_edit() {
    let (_dir, ctx, mut app) = edited("reopen");
    app.open_reel(&ctx, "first");
    assert_eq!(app.reel.as_ref().unwrap().reel.seconds, 11.);
}

#[test]
fn failed_saves_do_not_discard_the_editor_or_overwrite_unreadable_files() {
    let (dir, ctx, mut app) = edited("bad");
    let file = dir.0.join("reels/first.reel");
    fs::write(&file, [0xff, 0xfe]).unwrap();
    app.open_reel(&ctx, "other");
    app.open_library(&ctx, dir.0.join("next"));
    assert_eq!(fs::read(&file).unwrap(), [0xff, 0xfe]);
    let view = app.reel.as_ref().unwrap();
    assert_eq!(view.name, "first");
    assert_eq!(view.reel.seconds, 11.);
    assert!(view.changed_at.is_some() && view.problem.is_some());
    assert_eq!(app.store.as_ref().unwrap().folder, dir.0);
}

#[test]
fn repeated_conflicts_keep_each_outside_version_and_recover_the_last_edit() {
    let (dir, _, mut app) = edited("conflicts");
    let file = dir.0.join("reels/first.reel");
    fs::write(&file, "other edit one").unwrap();
    assert!(app.flush());
    app.reel.as_mut().unwrap().changed_at = Some(1.);
    fs::write(&file, "other edit two").unwrap();
    assert!(app.flush());
    assert_eq!(
        fs::read_to_string(file.with_extension("reel.outside")).unwrap(),
        "other edit one"
    );
    assert_eq!(
        fs::read_to_string(file.with_extension("reel.outside.2")).unwrap(),
        "other edit two"
    );
    app.reel.as_mut().unwrap().changed_at = Some(2.);
    fs::write(&file, [0xff]).unwrap();
    eframe::App::on_exit(&mut app, None);
    let recovered = fs::read_to_string(file.with_extension("reel.unsaved")).unwrap();
    assert_eq!(Reel::parse(&recovered).unwrap().seconds, 11.);
    assert_eq!(fs::read(file).unwrap(), [0xff]);
}

#[test]
fn desktop_screens_keep_the_library_reel_and_plan_separate_on_reopen() {
    let (dir, ctx, mut app) = edited("screens");
    let photos: Vec<_> = ('a'..='i').map(|c| format!("{c}.jpg")).collect();
    for name in &photos {
        image::RgbImage::new(12, 16).save(dir.0.join(name)).unwrap();
    }
    app.open_paths(photos.iter().map(|file| dir.0.join(file)).collect());
    let sequence = app.view.clone();
    assert_eq!(app.lib.move_to(&photos, &sequence, 0), 9);
    let original = app.lib.clone();
    let mut frame = eframe::Frame::_new_kittest();
    let mut paint = |app: &mut LoomApp| {
        for size in [vec2(1400., 880.), vec2(900., 600.)] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ui| eframe::App::ui(app, ui, &mut frame),
            );
            out.textures_delta.clear();
            assert!(!out.shapes.is_empty());
        }
    };
    app.go(sequence);
    paint(&mut app);
    app.open_website();
    paint(&mut app);
    app.open_reels();
    paint(&mut app);
    app.assign_instagram(&ctx, &photos);
    paint(&mut app);
    assert_eq!(app.instagram.plan.queue().len(), 9);
    let exhibition = app.instagram.plan.clone();
    app.open_library(&ctx, dir.0.clone());
    assert_eq!(app.instagram.plan, exhibition);
    assert_eq!(app.lib, original);
    app.open_reel(&ctx, "first");
    assert_eq!(app.reel.as_ref().unwrap().reel.seconds, 11.);
}

#[test]
fn an_idle_save_shows_the_conflict_and_keeps_both_versions() {
    use crate::app::{Dialog, SavedFile};
    let (dir, ctx, mut app) = edited("site-conflict");
    app.site.title = "Local title".into();
    app.site_dirty = true;
    let outside = "title: Other window\n";
    let path = dir.0.join("site.loom");
    fs::write(&path, outside).unwrap();
    for _ in 0..4 {
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
    }
    app.changed_at = Some(-10.);
    app.autosave(&ctx);
    assert!(matches!(app.dialog, Some(Dialog::Changed(SavedFile::Site))));
    assert!(ctx.has_requested_repaint());
    app.settle(&ctx, SavedFile::Site, false);
    assert!(app.problem.is_none() && app.dialog.is_none());
    assert_eq!(app.site.title, "Other window");
    assert_eq!(fs::read_to_string(&path).unwrap(), outside);
    let backup = fs::read_to_string(dir.0.join("site.loom.unsaved")).unwrap();
    assert_eq!(store::parse_site(&backup).unwrap().title, "Local title");
}

#[test]
fn declining_a_broken_site_file_can_still_keep_loom_settings() {
    use crate::app::SavedFile;
    let (dir, ctx, mut app) = edited("site-broken");
    app.site.title = "Keep me".into();
    app.site_dirty = true;
    let outside = "columns: 400\n";
    let path = dir.0.join("site.loom");
    fs::write(&path, outside).unwrap();
    assert!(!app.flush());
    app.settle(&ctx, SavedFile::Site, false);
    assert!(app.dialog.is_some());
    app.settle(&ctx, SavedFile::Site, true);
    assert!(app.site_problem.is_none() && !app.site_dirty);
    let saved = fs::read_to_string(path).unwrap();
    assert_eq!(store::parse_site(&saved).unwrap().title, "Keep me");
    assert_eq!(
        fs::read_to_string(dir.0.join("site.loom.outside")).unwrap(),
        outside
    );
}

#[test]
fn deletion_respects_edits_made_since_the_reel_was_opened() {
    let (dir, ctx, mut app) = edited("delete");
    let file = dir.0.join("reels/first.reel");
    fs::write(&file, "other edit").unwrap();
    app.delete_reel(&ctx, "first");
    assert_eq!(fs::read_to_string(&file).unwrap(), "other edit");
    assert_eq!(app.reel.as_ref().unwrap().reel.seconds, 11.);
    assert!(app.save_reel());
    app.delete_reel(&ctx, "first");
    assert!(!file.exists());
    assert!(app.reel.is_none());
    assert_eq!(
        fs::read_to_string(file.with_extension("reel.outside")).unwrap(),
        "other edit"
    );
}

#[test]
fn a_new_name_taken_after_opening_is_left_alone() {
    let (dir, _, mut app) = edited("occupied");
    let other = dir.0.join("reels/new.reel");
    fs::write(&other, "another editor").unwrap();
    app.reel.as_mut().unwrap().typed = "new".into();
    app.rename_reel();
    assert_eq!(fs::read_to_string(other).unwrap(), "another editor");
    assert_eq!(app.reel.as_ref().unwrap().name, "new 2");
    assert_eq!(
        store::load_reel(app.store.as_ref().unwrap(), "new 2")
            .unwrap()
            .seconds,
        11.
    );
    assert!(!dir.0.join("reels/first.reel").exists());
}

#[test]
fn renaming_never_replaces_a_new_or_externally_edited_reel() {
    let (dir, _, mut app) = edited("rename");
    let file = dir.0.join("reels/first.reel");
    let other = dir.0.join("reels/new.reel");
    fs::write(&other, "another editor").unwrap();
    fs::write(&file, "different edits").unwrap();
    app.reel.as_mut().unwrap().typed = "new".into();
    app.rename_reel();
    assert_eq!(fs::read_to_string(&other).unwrap(), "another editor");
    assert_eq!(fs::read_to_string(&file).unwrap(), "different edits");
    assert_eq!(app.reel.as_ref().unwrap().reel.seconds, 11.);
}
