//! `loom` — small command-line helpers for Loom library files.
//!
//! ```text
//! loom check <library>      parse, and report errors and missing images
//! loom list  <library>      print every sequence, the inbox and unplaced
//! loom fmt   <library>      rewrite the file in canonical form
//! loom init  <dir>          print a library with the images in <dir> in the inbox
//! ```
//!
//! A plain manifest (one image per line, no sections) is a library whose
//! images are all in the inbox, so these commands accept both.

mod instagram;

use loom_core::storage::save_library;
use loom_core::{Entry, Library, ListId, Storage};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage:
  loom check <library>    parse, and report errors and missing images
  loom list  <library>    print every sequence, the inbox and unplaced
  loom fmt   <library>    rewrite the file in canonical form
  loom init  <dir>        print a library with the images in <dir> in the inbox
  loom instagram <queue.zip>              validate and preview a queue offline
  loom instagram <queue.zip> --trypost    send the queue to the configured TryPost account";

/// Filesystem-backed storage rooted at a directory.
struct FsStorage {
    root: PathBuf,
    /// The exact input to `fmt`, checked again before replacing the file.
    original: Option<String>,
}

impl Storage for FsStorage {
    type Error = String;

    fn read_text(&self, key: &str) -> Result<String, String> {
        let p = self.root.join(key);
        std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))
    }

    fn write_text(&mut self, key: &str, text: &str) -> Result<(), String> {
        let p = self.root.join(key);
        let before = self
            .original
            .as_deref()
            .ok_or("Read the library before formatting it.")?;
        if before == text {
            return Ok(());
        }
        write_safely(&p, before.as_bytes(), text.as_bytes())
            .map_err(|e| format!("{}: {e}", p.display()))
    }

    fn read_bytes(&self, key: &str) -> Result<Vec<u8>, String> {
        let p = self.root.join(key);
        std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
    }
}

/// Write so that a crash, a full disk or a power cut leaves either the old
/// file or the new one, never a half-written one: written aside, flushed to
/// the disk, then put in its place.
fn write_safely(path: &Path, before: &[u8], bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let (tmp, file) = loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let tmp = dir.join(format!(".loom-fmt-{}-{n}.saving", std::process::id()));
        match std::fs::File::create_new(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let written = (|| -> std::io::Result<()> {
        {
            let mut output = file;
            output.write_all(bytes)?;
            output.sync_all()?;
        }
        if std::fs::read(path)? != before {
            return Err(std::io::Error::other(
                "The library changed while formatting. Its contents were left alone.",
            ));
        }
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    #[cfg(unix)]
    if let Ok(folder) = std::fs::File::open(dir) {
        let _ = folder.sync_all();
    }
    Ok(())
}

/// Load a library file. An empty one is an error: Loom always writes at
/// least a heading, so an empty file was cut short.
fn load(s: &mut FsStorage, key: &str, target: &str) -> Result<Library, String> {
    let text = s.read_text(key)?;
    if text.trim().is_empty() {
        return Err(format!(
            "{target}: the file is empty (cut short by a crash?)"
        ));
    }
    let lib = Library::parse(&text).map_err(|e| format!("{target}: {e}"))?;
    s.original = Some(text);
    Ok(lib)
}

/// Split a path into (storage rooted at its parent, file name key).
fn storage_for(path: &str) -> Result<(FsStorage, String), String> {
    let p = Path::new(path);
    let key = p
        .file_name()
        .ok_or_else(|| format!("{path}: not a file path"))?
        .to_string_lossy()
        .into_owned();
    let root = p.parent().map(Path::to_path_buf).unwrap_or_default();
    Ok((
        FsStorage {
            root,
            original: None,
        },
        key,
    ))
}

#[test]
fn formatting_does_not_truncate_another_save() {
    let dir = std::env::temp_dir().join(format!("loom-cli-format-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let active = dir.join(".library.loom.saving");
    std::fs::write(&active, "other save").unwrap();
    let library = dir.join("library.loom");
    std::fs::write(&library, "original").unwrap();
    write_safely(&library, b"original", b"formatted").unwrap();
    assert!(write_safely(&library, b"original", b"stale").is_err());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    assert_eq!(std::fs::read_to_string(active).unwrap(), "other save");
    assert_eq!(
        std::fs::read_to_string(dir.join("library.loom")).unwrap(),
        "formatted"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

fn run(args: &[String]) -> Result<(), String> {
    if let [cmd, target, options @ ..] = args
        && cmd == "instagram"
    {
        let send = match options {
            [] => false,
            [arg] if arg == "--dry-run" => false,
            [arg] if arg == "--trypost" => true,
            _ => return Err(USAGE.into()),
        };
        return instagram::run(Path::new(target), send);
    }
    let [cmd, target] = args else {
        return Err(USAGE.into());
    };
    match cmd.as_str() {
        "check" => {
            let (mut s, key) = storage_for(target)?;
            let lib = load(&mut s, &key, target)?;
            let missing: Vec<String> = lib
                .lists()
                .flat_map(|(_, l)| l.iter())
                // Images inside the library folder are named relative to it;
                // images elsewhere by their full path.
                .filter(|e| !s.root.join(Path::new(&e.filename)).is_file())
                .map(|e| e.filename.clone())
                .collect();
            println!(
                "{target}: {} images in {} sequences, {} in the inbox, {} unplaced",
                lib.image_count(),
                lib.sequences.len(),
                lib.inbox.len(),
                lib.unplaced.len()
            );
            for f in &missing {
                println!("  missing file: {f}");
            }
            if missing.is_empty() {
                Ok(())
            } else {
                Err(format!("{} missing files", missing.len()))
            }
        }
        "list" => {
            let (mut s, key) = storage_for(target)?;
            let lib = load(&mut s, &key, target)?;
            for (id, entries) in lib.lists() {
                if entries.is_empty() && !matches!(id, ListId::Sequence(_)) {
                    continue;
                }
                println!("{} ({})", id.label(), entries.len());
                for (i, e) in entries.iter().enumerate() {
                    let year = e.year.map(|y| y.to_string()).unwrap_or_else(|| "—".into());
                    let title = if e.title.is_empty() {
                        "(untitled)"
                    } else {
                        &e.title
                    };
                    println!(
                        "{:>4}. {title}, {year}. {}  [{}]",
                        i + 1,
                        e.material,
                        e.filename
                    );
                }
                println!();
            }
            Ok(())
        }
        "fmt" => {
            let (mut s, key) = storage_for(target)?;
            let lib = load(&mut s, &key, target)?;
            save_library(&mut s, &key, &lib)
        }
        "init" => {
            let mut names: Vec<String> = std::fs::read_dir(target)
                .map_err(|e| format!("{target}: {e}"))?
                .filter_map(Result::ok)
                .filter(|d| d.path().is_file())
                .map(|d| d.file_name().to_string_lossy().into_owned())
                .filter(|n| loom_core::photo::is_image(Path::new(n)))
                .collect();
            names.sort();
            let lib = Library {
                inbox: names.into_iter().map(Entry::new).collect(),
                ..Library::default()
            };
            print!("{}", lib.to_text());
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
