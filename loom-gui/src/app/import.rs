//! Keep an entire drop in order while checking only possible conversions.
//! A file with the same name, size or subject can still be a different work.
use super::{LoomApp, Source};
use eframe::egui;
use loom_core::Library;
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc,
};

/// A single lookup can scan directly. Build one borrowed index when a
/// folder or selection would otherwise scan the library for every file.
pub(super) fn membership(lib: &Library, count: usize) -> impl Fn(&str) -> bool + '_ {
    let index = (count > 8).then(|| {
        lib.entries()
            .map(|e| e.filename.as_str())
            .collect::<HashSet<_>>()
    });
    move |name| {
        index
            .as_ref()
            .map_or_else(|| lib.contains(name), |names| names.contains(name))
    }
}

#[derive(Default)]
pub(super) struct Copies(HashMap<u64, HashSet<String>>);

impl Copies {
    pub fn new(library: &Library) -> Self {
        let mut copies = Self::default();
        for copy in library.entries().flat_map(|e| &e.copies) {
            copies
                .0
                .entry(copy.bytes)
                .or_default()
                .insert(copy.digest.clone());
        }
        copies
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn includes(&self, path: &std::path::Path) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let Some(hashes) = std::fs::metadata(path)
            .ok()
            .and_then(|m| self.0.get(&m.len()))
        else {
            return false;
        };
        crate::convert::desktop::disk_digest(path).is_ok_and(|hash| hashes.contains(&hash))
    }

    fn candidate(&self, source: &Source) -> bool {
        match source {
            #[cfg(not(target_arch = "wasm32"))]
            Source::Path(path) => {
                std::fs::metadata(path).is_ok_and(|m| self.0.contains_key(&m.len()))
            }
            #[cfg(target_arch = "wasm32")]
            Source::File(file) => file
                .web_file()
                .is_some_and(|f| self.0.contains_key(&(f.size() as u64))),
        }
    }
}

pub(super) struct DropBatch {
    pub incoming: Vec<(String, Source)>,
    pub movies: Vec<String>,
    pub not_images: usize,
}

pub(super) struct Checking {
    batch: DropBatch,
    results: mpsc::Receiver<HashSet<usize>>,
}

impl LoomApp {
    pub(super) fn check_copies(&mut self, ctx: &egui::Context, batch: DropBatch) {
        let copies = Copies::new(&self.lib);
        let mut candidates = Vec::new();
        if !copies.0.is_empty() {
            let known = membership(&self.lib, batch.incoming.len());
            for (i, (name, source)) in batch.incoming.iter().enumerate() {
                if copies.candidate(source) && !known(name) {
                    candidates.push((i, source.clone()));
                }
            }
        }
        if candidates.is_empty() {
            self.import_batch(ctx, batch, 0);
            return;
        }
        let (tx, results) = mpsc::channel();
        self.checking = Some(Checking { batch, results });
        let ctx = ctx.clone();
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || {
            let matched = candidates
                .into_iter()
                .filter_map(|(i, Source::Path(path))| copies.includes(&path).then_some(i))
                .collect();
            let _ = tx.send(matched);
            ctx.request_repaint();
        });
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            let mut matched = HashSet::new();
            for (i, Source::File(file)) in candidates {
                if let Ok(bytes) = file.bytes_async().await
                    && let Some(known) = copies.0.get(&(bytes.len() as u64))
                    && known.contains(&crate::convert::digest(&bytes))
                {
                    matched.insert(i);
                }
            }
            let _ = tx.send(matched);
            ctx.request_repaint();
        });
    }

    pub(super) fn poll_imports(&mut self, ctx: &egui::Context) {
        let Some(check) = &self.checking else {
            return;
        };
        match check.results.try_recv() {
            Ok(matched) => {
                let mut batch = self.checking.take().unwrap().batch;
                batch.incoming = batch
                    .incoming
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, incoming)| (!matched.contains(&i)).then_some(incoming))
                    .collect();
                self.import_batch(ctx, batch, matched.len());
            }
            Err(mpsc::TryRecvError::Empty) => (),
            Err(_) => {
                self.checking = None;
                self.toast(ctx, "Couldn't check the copies. Drop the pictures again.");
            }
        }
    }

    pub(super) fn checking_window(&mut self, ctx: &egui::Context) {
        if self.checking.is_some() {
            let modal = egui::Modal::new(egui::Id::unique("checking-copies")).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Checking linked copies…");
                    ui.button("Cancel").clicked()
                })
                .inner
            });
            if modal.inner || modal.should_close() {
                self.checking = None;
            }
        }
    }
}
