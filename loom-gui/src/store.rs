//! Where the library is kept between sessions. Saving is automatic.
//!
//! - Desktop: a `library.loom` text file in the folder with the images,
//!   `site.loom` beside it, and the website's font file in `fonts/`.
//! - Web: the browser's own storage (localStorage) for this site.
//!
//! Both implement `loom_core::Storage`, so `loom-core` never touches files.

use loom_core::site::{SITE_FILE, Site};
use loom_core::storage::{LoadError, load_manifest};
use loom_core::{Library, ListId, Storage};
use std::hash::{DefaultHasher, Hash, Hasher};

pub const LIBRARY_FILE: &str = "library.loom";
/// Saved by the first version of Loom, which had a single sequence.
const OLD_SEQUENCE_FILE: &str = "sequence.loom";

#[cfg(not(target_arch = "wasm32"))]
pub use disk::DiskStore as Store;
#[cfg(target_arch = "wasm32")]
pub use web::BrowserStore as Store;

/// A fingerprint of a saved file's text (`None`: no file), so a change made
/// outside Loom (a text editor, `loom fmt`, a sync service, another Loom) is
/// noticed instead of written over.
pub fn fingerprint(text: Option<&str>) -> Option<u64> {
    text.map(|t| {
        let mut h = DefaultHasher::new();
        t.hash(&mut h);
        h.finish()
    })
}

/// A saved text file as it is now: its text, or `None` if it isn't there.
pub fn read(store: &Store, key: &str) -> Result<Option<String>, String> {
    store.read_optional(key)
}

/// A previous recovery copy may still be the only copy of someone else's work.
pub fn preserve(store: &mut Store, base: &str, text: &str) -> Result<String, String> {
    let mut key = base.to_owned();
    for n in 2.. {
        match read(store, &key)? {
            Some(existing) if existing == text => return Ok(key),
            Some(_) => key = format!("{base}.{n}"),
            None => {
                store.create_text(&key, text)?;
                return Ok(key);
            }
        }
    }
    unreachable!()
}

/// What came of reading a saved file, and the fingerprint of what it held.
pub struct Loaded<T> {
    pub value: Result<Option<T>, String>,
    pub seen: Option<u64>,
}

/// Load the saved library. `Ok(None)` if nothing has been saved yet.
pub fn load(store: &Store, this_year: i32) -> Loaded<Library> {
    match read(store, LIBRARY_FILE) {
        Err(e) => Loaded {
            value: Err(e),
            seen: None,
        },
        Ok(Some(text)) => Loaded {
            seen: fingerprint(Some(&text)),
            value: parse_library(&text).map(Some),
        },
        Ok(None) => Loaded {
            value: load_first_version(store, this_year),
            seen: None,
        },
    }
}

/// Read library.loom's text. Loom always writes at least a heading, so an
/// empty file was cut short (a crash or power cut while saving): it is
/// reported rather than taken for an empty library and saved over.
pub fn parse_library(text: &str) -> Result<Library, String> {
    if text.trim().is_empty() {
        return Err(format!(
            "{LIBRARY_FILE} is empty, so it may have been cut short by a crash. Loom won't \
             save over it. If you meant to start again, delete it."
        ));
    }
    Library::parse(text).map_err(|e| format!("{LIBRARY_FILE}, {e}"))
}

/// The first version of Loom kept a single sequence in `sequence.loom`.
fn load_first_version(store: &Store, this_year: i32) -> Result<Option<Library>, String> {
    if !store.has(OLD_SEQUENCE_FILE) {
        return Ok(None);
    }
    let old = load_manifest(store, OLD_SEQUENCE_FILE).map_err(|e| match e {
        LoadError::Storage(e) => e,
        LoadError::Parse(e) => format!("{OLD_SEQUENCE_FILE}, {e}"),
    })?;
    let mut lib = Library::default();
    let name = lib
        .add_sequence(&this_year.to_string())
        .expect("a year is a valid name");
    let id = ListId::Sequence(name);
    for entry in old.entries {
        lib.insert(&id, usize::MAX, entry);
    }
    Ok(Some(lib))
}

/// Save the library; returns the fingerprint of what was written.
pub fn save(store: &mut Store, lib: &Library) -> Result<Option<u64>, String> {
    let text = lib.to_text();
    store.write_text(LIBRARY_FILE, &text)?;
    Ok(fingerprint(Some(&text)))
}

/// Load the website settings. `Ok(None)` if none have been saved yet.
pub fn load_site(store: &Store) -> Loaded<Site> {
    match read(store, SITE_FILE) {
        Err(e) => Loaded {
            value: Err(e),
            seen: None,
        },
        Ok(None) => Loaded {
            value: Ok(None),
            seen: None,
        },
        Ok(Some(text)) => Loaded {
            seen: fingerprint(Some(&text)),
            value: parse_site(&text).map(Some),
        },
    }
}

pub fn parse_site(text: &str) -> Result<Site, String> {
    Site::parse(text).map_err(|e| format!("{SITE_FILE}, {e}"))
}

/// Save the website settings; returns the fingerprint of what was written.
pub fn save_site(store: &mut Store, site: &Site) -> Result<Option<u64>, String> {
    let text = site.to_text();
    store.write_text(SITE_FILE, &text)?;
    Ok(fingerprint(Some(&text)))
}

/// Where a library keeps its reels (and the videos made from them).
pub const REELS_FOLDER: &str = "reels";

pub(crate) fn reel_key(name: &str) -> String {
    format!("{REELS_FOLDER}/{name}.{}", loom_core::reel::EXTENSION)
}

/// The library's reels, by name, A–Z.
pub fn reel_names(store: &Store) -> Vec<String> {
    let suffix = format!(".{}", loom_core::reel::EXTENSION);
    let mut names: Vec<String> = store
        .list(REELS_FOLDER)
        .into_iter()
        .filter_map(|file| file.strip_suffix(&suffix).map(str::to_string))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub fn load_reel(store: &Store, name: &str) -> Result<loom_core::reel::Reel, String> {
    let key = reel_key(name);
    let text = store.read_text(&key)?;
    loom_core::reel::Reel::parse(&text).map_err(|e| format!("{key}, {e}"))
}

/// Save a reel. Gives the fingerprint of what was written.
pub fn save_reel(
    store: &mut Store,
    name: &str,
    reel: &loom_core::reel::Reel,
) -> Result<Option<u64>, String> {
    let text = reel.to_text();
    store.write_text(&reel_key(name), &text)?;
    Ok(fingerprint(Some(&text)))
}

/// The fingerprint of a reel's file as it is now (`None`: it isn't there).
#[cfg(all(test, not(target_arch = "wasm32")))]
pub fn reel_seen(store: &Store, name: &str) -> Option<u64> {
    fingerprint(read(store, &reel_key(name)).ok().flatten().as_deref())
}

pub fn delete_reel(store: &mut Store, name: &str) -> Result<(), String> {
    store.remove(&reel_key(name))
}

/// Desktop: where a reel's file is (its videos are made beside it).
#[cfg(not(target_arch = "wasm32"))]
pub fn reel_path(store: &Store, name: &str) -> std::path::PathBuf {
    store.folder.join(reel_key(name))
}

/// Where a library keeps the website's font files.
pub const FONTS_FOLDER: &str = "fonts";

/// Keep a font file with the library as `fonts/<name>`, and say where. A
/// different file already there under that name leaves it be, and this one
/// becomes "name-2.ttf"; the very same file is simply used again.
pub fn save_font(store: &mut Store, file_name: &str, bytes: &[u8]) -> Result<String, String> {
    let file_name = file_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(file_name)
        .trim();
    let (stem, ext) = file_name.rsplit_once('.').unwrap_or((file_name, "ttf"));
    for n in 1..1000 {
        let name = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{n}.{ext}")
        };
        let path = format!("{FONTS_FOLDER}/{name}");
        if !store.has(&path) {
            store.write_file(&path, bytes)?;
            return Ok(path);
        }
        if store.read_file(&path).is_ok_and(|b| b == bytes) {
            return Ok(path);
        }
    }
    Err("too many fonts with that name".into())
}

/// A font file kept with the library.
pub fn load_font(store: &Store, path: &str) -> Result<Vec<u8>, String> {
    store.read_file(path)
}

/// The current calendar year, from the system clock.
pub fn this_year() -> i32 {
    #[cfg(not(target_arch = "wasm32"))]
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    #[cfg(target_arch = "wasm32")]
    let secs = (web_sys::js_sys::Date::now() / 1000.0) as i64;
    loom_core::library::year_from_unix_seconds(secs)
}

#[cfg(not(target_arch = "wasm32"))]
mod disk {
    use std::path::{Path, PathBuf};

    pub struct DiskStore {
        pub folder: PathBuf,
    }

    impl DiskStore {
        pub fn read_optional(&self, key: &str) -> Result<Option<String>, String> {
            let path = self.folder.join(key);
            match std::fs::read_to_string(&path) {
                Ok(text) => Ok(Some(text)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(format!("{}: {e}", path.display())),
            }
        }

        /// Creation only. A stale list of names must never authorize replacement.
        pub fn create_text(&mut self, key: &str, text: &str) -> Result<(), String> {
            let path = self.folder.join(key);
            write_file(&path, text.as_bytes(), false)
                .map_err(|e| format!("{}: {e}", path.display()))
        }

        pub fn has(&self, key: &str) -> bool {
            self.folder.join(key).is_file()
        }

        /// The folder's name, shown at the top of the sidebar.
        pub fn name(&self) -> String {
            self.folder
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Loom".into())
        }

        pub fn describe(&self) -> String {
            format!("Saved automatically in {}", self.folder.display())
        }

        /// A file inside the library folder, such as `fonts/Fraunces.ttf`.
        pub fn read_file(&self, key: &str) -> Result<Vec<u8>, String> {
            let p = self.folder.join(key);
            std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
        }

        /// The names of the files in a folder of the library.
        pub fn list(&self, folder: &str) -> Vec<String> {
            std::fs::read_dir(self.folder.join(folder))
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .filter(|e| e.path().is_file())
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default()
        }

        pub fn remove(&mut self, key: &str) -> Result<(), String> {
            let p = self.folder.join(key);
            std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))
        }

        /// Write a file inside the library folder, making its folder if
        /// needed.
        pub fn write_file(&mut self, key: &str, bytes: &[u8]) -> Result<(), String> {
            let p = self.folder.join(key);
            write_safely(&p, bytes).map_err(|e| format!("{}: {e}", p.display()))
        }
    }

    /// Write so that a crash or power cut leaves either the old file or the
    /// new one, never a half-written or empty one: written aside, flushed
    /// to the disk, then put in its place.
    pub fn write_safely(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        write_file(path, bytes, true)
    }

    fn write_file(path: &Path, bytes: &[u8], replace: bool) -> std::io::Result<()> {
        use std::io::Write as _;
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir)?;
        // Other windows may be saving here too. Only remove our own temporary file.
        let (tmp, mut file) = loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let tmp = dir.join(format!(".loom-{}-{id}.saving", std::process::id()));
            match std::fs::File::create_new(&tmp) {
                Ok(file) => break (tmp, file),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        };
        let written = (|| {
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            if replace {
                std::fs::rename(&tmp, path)
            } else {
                match std::fs::hard_link(&tmp, path) {
                    // Some removable drives don't support hard links. Keep
                    // the original until the new copy is fully written.
                    Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                        let mut out = std::fs::File::create_new(path)?;
                        let result = out.write_all(bytes).and_then(|()| out.sync_all());
                        drop(out);
                        if result.is_err() {
                            let _ = std::fs::remove_file(path);
                        }
                        result
                    }
                    result => result,
                }
            }
        })();
        if !replace || written.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        written?;
        // So that the new name lasts too.
        #[cfg(unix)]
        if let Ok(folder) = std::fs::File::open(dir) {
            let _ = folder.sync_all();
        }
        Ok(())
    }

    impl loom_core::Storage for DiskStore {
        type Error = String;

        fn read_text(&self, key: &str) -> Result<String, String> {
            let p = self.folder.join(key);
            std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))
        }

        fn write_text(&mut self, key: &str, text: &str) -> Result<(), String> {
            let p = self.folder.join(key);
            write_safely(&p, text.as_bytes()).map_err(|e| format!("{}: {e}", p.display()))
        }

        fn read_bytes(&self, key: &str) -> Result<Vec<u8>, String> {
            let p = self.folder.join(key);
            std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    fn prefix() -> &'static str {
        match web_sys::window()
            .and_then(|w| w.location().search().ok())
            .as_deref()
        {
            Some("?nine=1") => "loom-nine/",
            Some("?formats=1") => "loom-formats/",
            Some("?highlights=1") => "loom-highlights/",
            Some("?marquee=1") => "loom-marquee/",
            _ => "loom/",
        }
    }

    pub struct BrowserStore;

    fn local() -> Option<web_sys::Storage> {
        let window = web_sys::window()?;
        // A tab-scoped example cannot read or replace the artist's library.
        if matches!(
            window.location().search().as_deref(),
            Ok("?example=1" | "?marquee=1" | "?highlights=1" | "?nine=1" | "?formats=1")
        ) {
            window.session_storage().ok().flatten()
        } else {
            window.local_storage().ok().flatten()
        }
    }

    impl BrowserStore {
        pub fn read_optional(&self, key: &str) -> Result<Option<String>, String> {
            local()
                .ok_or_else(|| "this browser does not allow storage".to_string())?
                .get_item(&format!("{}{key}", prefix()))
                .map_err(|_| format!("Could not read {key} in this browser"))
        }

        pub fn create_text(&mut self, key: &str, text: &str) -> Result<(), String> {
            use loom_core::Storage;
            if self.read_optional(key)?.is_some() {
                return Err(format!("{key} already exists"));
            }
            self.write_text(key, text)
        }

        pub fn has(&self, key: &str) -> bool {
            local()
                .and_then(|s| s.get_item(&format!("{}{key}", prefix())).ok().flatten())
                .is_some()
        }

        pub fn name(&self) -> String {
            "Loom".into()
        }

        pub fn describe(&self) -> String {
            "Saved automatically in this browser".into()
        }

        /// The names of what's kept under a folder name.
        pub fn list(&self, folder: &str) -> Vec<String> {
            let Some(local) = local() else {
                return Vec::new();
            };
            let prefix = format!("{}{folder}/", prefix());
            (0..local.length().unwrap_or(0))
                .filter_map(|i| local.key(i).ok().flatten())
                .filter_map(|key| key.strip_prefix(&prefix).map(str::to_string))
                .filter(|name| !name.contains('/'))
                .collect()
        }

        pub fn remove(&mut self, key: &str) -> Result<(), String> {
            local()
                .ok_or_else(|| "this browser does not allow saving".to_string())?
                .remove_item(&format!("{}{key}", prefix()))
                .map_err(|_| "the browser refused".to_string())
        }

        /// A file kept in the browser (stored as base64 text).
        pub fn read_file(&self, key: &str) -> Result<Vec<u8>, String> {
            use loom_core::Storage;
            let text = self.read_text(key)?;
            loom_core::font::base64_decode(&text)
                .ok_or_else(|| format!("{key}: what's saved in this browser is damaged"))
        }

        pub fn write_file(&mut self, key: &str, bytes: &[u8]) -> Result<(), String> {
            use loom_core::Storage;
            self.write_text(key, &loom_core::font::base64(bytes))
        }
    }

    impl loom_core::Storage for BrowserStore {
        type Error = String;

        fn read_text(&self, key: &str) -> Result<String, String> {
            local()
                .and_then(|s| s.get_item(&format!("{}{key}", prefix())).ok().flatten())
                .ok_or_else(|| format!("{key}: nothing saved in this browser"))
        }

        fn write_text(&mut self, key: &str, text: &str) -> Result<(), String> {
            local()
                .ok_or_else(|| "this browser does not allow saving".to_string())?
                .set_item(&format!("{}{key}", prefix()), text)
                .map_err(|_| "the browser refused to save (storage full?)".to_string())
        }

        fn read_bytes(&self, key: &str) -> Result<Vec<u8>, String> {
            self.read_text(key).map(String::into_bytes)
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn fonts_are_kept_once_and_never_overwritten() {
        let folder = std::env::temp_dir().join(format!("loom-test-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut store = Store {
            folder: folder.clone(),
        };
        let a = b"first font".to_vec();
        let b = b"another font".to_vec();
        assert_eq!(
            save_font(&mut store, "/somewhere/Fraunces.ttf", &a).unwrap(),
            "fonts/Fraunces.ttf"
        );
        // The same file again: used as it is.
        assert_eq!(
            save_font(&mut store, "Fraunces.ttf", &a).unwrap(),
            "fonts/Fraunces.ttf"
        );
        // A different file with the same name: kept beside it.
        assert_eq!(
            save_font(&mut store, "Fraunces.ttf", &b).unwrap(),
            "fonts/Fraunces-2.ttf"
        );
        assert_eq!(load_font(&store, "fonts/Fraunces.ttf").unwrap(), a);
        assert_eq!(load_font(&store, "fonts/Fraunces-2.ttf").unwrap(), b);
        assert!(load_font(&store, "fonts/Missing.ttf").is_err());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn saving_replaces_the_whole_file_and_leaves_nothing_behind() {
        let folder = std::env::temp_dir().join(format!("loom-test-safe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut store = Store {
            folder: folder.clone(),
        };
        let mut lib = Library::default();
        lib.add_sequence("2026").unwrap();
        let seen = save(&mut store, &lib).unwrap();
        let text = std::fs::read_to_string(folder.join(LIBRARY_FILE)).unwrap();
        assert_eq!(seen, fingerprint(Some(&text)));
        assert_eq!(
            read(&store, LIBRARY_FILE).unwrap().as_deref(),
            Some(text.as_str())
        );
        let loaded = load(&store, 2026);
        assert_eq!(loaded.value.unwrap(), Some(lib));
        assert_eq!(loaded.seen, seen);
        // Only the library itself: no half-saved file left lying around.
        let names: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, [LIBRARY_FILE]);
        assert_eq!(read(&store, "nothing.loom").unwrap(), None);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn an_empty_library_file_is_an_error_not_an_empty_library() {
        assert!(parse_library("").unwrap_err().contains("empty"));
        assert!(parse_library("  \n\n").is_err());
        assert!(parse_library("# Loom library\n[inbox]\n").is_ok());
        assert_ne!(fingerprint(Some("a")), fingerprint(Some("b")));
        assert_eq!(fingerprint(None), None);
    }

    #[test]
    fn the_bundled_serif_passes_the_font_check() {
        let info = loom_core::font::inspect(loom_reel::fonts::SERIF_BYTES).unwrap();
        assert_eq!(info.kind, loom_core::font::FontKind::TrueType);
        assert_eq!(info.family.as_deref(), Some("Liberation Serif"));
    }
}
