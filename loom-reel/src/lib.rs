//! Reels: pictures shown one after another as a slow, moving video.
//!
//! The reel file and its timing and movement live in `loom_core::reel`, so
//! Loom's preview and these videos agree. This crate makes the videos
//! (desktop only: it needs threads, files and ffmpeg) and holds the fonts
//! and still-photo decoder shared by the editor and renderer.

pub mod fonts;
pub mod photo;
#[cfg(not(target_arch = "wasm32"))]
pub mod render;
