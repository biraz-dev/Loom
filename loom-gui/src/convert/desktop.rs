//! Stage each image on disk. Previewing a large selection needs memory for
//! one original and one output. Only the final Save makes the files visible.
use super::{Encoded, Input, Options, Prepared, Receipt, Update, encode::Picture};
use eframe::egui;
use loom_core::copies::PhotoCopy;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    time::SystemTime,
};

pub const FOLDER: &str = "conversions";

pub struct Stage {
    root: PathBuf,
    pending: PathBuf,
    written: HashMap<String, String>,
}

impl Stage {
    fn create(root: PathBuf) -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let pending = root.join(format!(".loom-convert-{}-{stamp}", std::process::id()));
        fs::create_dir(&pending)
            .map_err(|e| format!("Couldn't stage copies in {}. {e}", root.display()))?;
        Ok(Self {
            root,
            pending,
            written: HashMap::new(),
        })
    }

    fn put(&mut self, output: &Encoded) -> Result<(), String> {
        let file = output.copy.filename();
        if let Some(digest) = self.written.get(&file) {
            return if *digest == output.copy.digest {
                Ok(())
            } else {
                Err(format!(
                    "Two different pictures would have the name {file}."
                ))
            };
        }
        let mut dest = fs::File::create_new(self.pending.join(&file)).map_err(|e| e.to_string())?;
        self.written.insert(file, output.copy.digest.clone());
        dest.write_all(&output.bytes)
            .and_then(|_| dest.sync_all())
            .map_err(|e| e.to_string())
    }

    fn save(&self) -> Result<(), String> {
        let folder = directory(&self.root, true)?;
        let mut planned = Vec::new();
        // Preflight every existing file before publishing any of the batch.
        for (name, hash) in &self.written {
            let pending = self.pending.join(name);
            let dest = folder.join(name);
            if !matches_file(&dest, hash)? {
                if self.pending.is_symlink() || !matches_file(&pending, hash)? {
                    return Err(format!(
                        "{name} changed during preview. Prepare the copies again."
                    ));
                }
                planned.push((pending, dest));
            }
        }
        for (from, to) in planned {
            // On a normal desktop filesystem a hard link publishes the
            // complete file atomically, without replacing an existing file.
            if let Err(err) = fs::hard_link(&from, &to) {
                if err.kind() == io::ErrorKind::AlreadyExists {
                    return Err(format!("{} appeared during the save.", to.display()));
                }
                // Removable drives may not support links.
                copy_new(&from, &to)?;
            }
        }
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.pending.is_symlink() {
            for name in self.written.keys() {
                let _ = fs::remove_file(self.pending.join(name));
            }
            // An unexpected file in the folder is left alone.
            let _ = fs::remove_dir(&self.pending);
        }
    }
}

fn directory(root: &Path, create: bool) -> Result<PathBuf, String> {
    let dir = root.join(FOLDER);
    if create && !dir.try_exists().map_err(|e| e.to_string())? {
        fs::create_dir(&dir).map_err(|e| format!("Couldn't create {}. {e}", dir.display()))?;
    }
    if dir.is_symlink() || (dir.exists() && !dir.is_dir()) {
        return Err(format!(
            "{} must be a folder inside the library.",
            dir.display()
        ));
    }
    Ok(dir)
}

pub(crate) fn disk_digest(path: &Path) -> io::Result<String> {
    let mut sha = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut sha)?;
    Ok(format!("{:x}", sha.finalize()))
}

/// Reuse only a genuine copy. A retouched file with that name is protected.
fn matches_file(path: &Path, digest: &str) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
        Ok(m) if m.is_file() && disk_digest(path).map_err(|e| e.to_string())? == digest => Ok(true),
        Ok(_) => Err(format!(
            "{} is different or linked. It was left untouched.",
            path.display()
        )),
    }
}

fn copy_new(from: &Path, to: &Path) -> Result<(), String> {
    let mut src = fs::File::open(from).map_err(|e| e.to_string())?;
    let mut dest = fs::File::create_new(to).map_err(|e| e.to_string())?;
    io::copy(&mut src, &mut dest)
        .and_then(|_| dest.sync_all())
        .map_err(|e| e.to_string())
}

/// Consolidate carries only the files registered to the library. Web-only
/// downloads can have a record without a corresponding file on disk.
pub fn carry(from: &Path, to: &Path, copy: &PhotoCopy) -> Result<(), String> {
    let name = copy.filename();
    let src = directory(from, false)?.join(&name);
    if !matches_file(&src, &copy.digest)? {
        return Ok(());
    }
    let dest = directory(to, true)?.join(name);
    if !matches_file(&dest, &copy.digest)? {
        copy_new(&src, &dest)?;
    }
    Ok(())
}

pub fn prepare(
    root: PathBuf,
    inputs: Vec<Input>,
    options: Options,
    mut progress: impl FnMut(usize, &str, &str) -> Result<(), String>,
) -> Result<Prepared, String> {
    let mut stage = Stage::create(root)?;
    let mut files = Vec::new();
    for Input {
        name,
        source,
        known,
    } in inputs
    {
        let crate::thumbs::Source::Path(path) = source;
        progress(files.len(), &name, "Reading")?;
        let bytes = fs::read(path).map_err(|e| format!("{name} · {e}"))?;
        let picture = Picture::open(&bytes, &options).map_err(|e| format!("{name} · {e}"))?;
        drop(bytes);
        for &format in &options.formats {
            progress(files.len(), &name, format.label())?;
            let mut output = picture
                .encode(&name, format, &options)
                .map_err(|e| format!("{name} · {} · {e}", format.label()))?;
            if let Some(copy) = known.iter().find(|c| c.digest == output.copy.digest) {
                output.copy = copy.clone();
            }
            stage.put(&output)?;
            files.push(Receipt {
                name: name.clone(),
                copy: output.copy,
                exif: format.supports_exif() && picture.exif.is_some(),
            });
        }
    }
    Ok(Prepared { files, stage })
}

pub fn start(
    ctx: &egui::Context,
    root: PathBuf,
    inputs: Vec<Input>,
    options: Options,
) -> super::Task {
    let (tx, queue) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = prepare(root, inputs, options, |done, name, step| {
            tx.send(Update::Progress(
                done,
                format!("{step} · {}", crate::app::display_name(name)),
            ))
            .map_err(|_| "Cancelled.")?;
            ctx.request_repaint();
            Ok(())
        });
        let _ = tx.send(Update::Prepared(result));
        ctx.request_repaint();
    });
    super::Task { queue }
}

pub fn save(ctx: &egui::Context, batch: Prepared) -> super::Task {
    let (tx, queue) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let outcome = batch.stage.save().map(|_| batch.files);
        let _ = tx.send(Update::Saved(outcome));
        ctx.request_repaint();
    });
    super::Task { queue }
}
