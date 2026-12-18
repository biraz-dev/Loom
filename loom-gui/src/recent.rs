//! Desktop: remembers which library was open last, so Loom reopens it, and
//! knows Loom's default home for a new library.

use std::path::{Path, PathBuf};

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Where a new library lives when no folder has been chosen: Pictures/Loom.
pub fn default_home() -> PathBuf {
    home()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Pictures")
        .join("Loom")
}

fn config_dir() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library/Application Support/Loom"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Loom"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|h| h.join(".config")))
            .map(|c| c.join("loom"))
    }
}

/// Where Loom keeps things it can always make again, such as thumbnails:
/// the system's cache folder, never the library.
pub fn cache_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None; // A test window must never tidy the artist's thumbnail cache.
    }
    if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library/Caches/Loom"))
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|a| PathBuf::from(a).join("Loom"))
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| home().map(|h| h.join(".cache")))
            .map(|c| c.join("loom"))
    }
}

fn file() -> Option<PathBuf> {
    config_dir().map(|d| d.join("last-library.txt"))
}

/// The library opened last time, if it's still there.
pub fn load() -> Option<PathBuf> {
    let text = std::fs::read_to_string(file()?).ok()?;
    let folder = PathBuf::from(text.trim());
    folder.is_dir().then_some(folder)
}

pub fn save(folder: &Path) {
    if cfg!(test) {
        return; // Test libraries must not become the next startup folder.
    }
    let Some(f) = file() else { return };
    if let Some(dir) = f.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(f, folder.to_string_lossy().as_bytes());
}
