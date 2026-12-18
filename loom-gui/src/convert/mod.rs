//! Full-resolution copies made from the original, independent of website
//! sizing, sequence order, thumbnails and social media publishing.
#[cfg(target_arch = "wasm32")]
pub mod browser;
#[cfg(not(target_arch = "wasm32"))]
pub mod desktop;
mod encode;
#[cfg(test)]
mod tests;

use loom_core::copies::{Format, PhotoCopy};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug)]
pub struct Options {
    pub formats: Vec<Format>,
    pub max_edge: Option<u32>,
    pub quality: u8,
    pub lossless: bool,
    pub keep_exif: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            formats: vec![Format::WebP],
            max_edge: None,
            quality: 85,
            lossless: false,
            keep_exif: false,
        }
    }
}

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

struct Encoded {
    copy: PhotoCopy,
    bytes: Vec<u8>,
}

pub struct Input {
    pub name: String,
    pub source: crate::thumbs::Source,
    #[cfg(not(target_arch = "wasm32"))]
    pub known: Vec<PhotoCopy>,
}

pub struct Receipt {
    pub name: String,
    pub copy: PhotoCopy,
    pub exif: bool,
}

pub struct Prepared {
    pub files: Vec<Receipt>,
    #[cfg(not(target_arch = "wasm32"))]
    stage: desktop::Stage,
    #[cfg(target_arch = "wasm32")]
    archive: web_sys::Blob,
}

pub enum Update {
    Progress(usize, String),
    Prepared(Result<Prepared, String>),
    #[cfg(not(target_arch = "wasm32"))]
    Saved(Result<Vec<Receipt>, String>),
}

pub struct Task {
    pub queue: std::sync::mpsc::Receiver<Update>,
    #[cfg(target_arch = "wasm32")]
    _worker: browser::Worker,
}
