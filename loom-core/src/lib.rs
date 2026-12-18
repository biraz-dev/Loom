//! Core of Loom: the manifest format, sequencing and layout logic.
//!
//! This crate must compile for native targets and for `wasm32-unknown-unknown`.
//! It therefore does no filesystem access and spawns no threads; front ends
//! provide I/O through the traits in [`storage`].

pub mod consolidate;
pub mod copies;
pub mod font;
pub mod instagram;
pub mod layout;
pub mod library;
pub mod manifest;
pub mod naming;
pub mod photo;
pub mod reel;
pub mod sequence;
pub mod site;
pub mod storage;

pub use library::{Library, ListId};
pub use manifest::{Entry, Manifest, ParseError, TITLE_LIMIT, parse_year};
pub use sequence::{PAGE_SIZE, drop_slot_to_index, move_item, page_count, page_range};
pub use storage::Storage;
