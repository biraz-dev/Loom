//! The fonts Loom draws with: egui's own sans and mono, a bundled serif
//! (Liberation Serif, SIL OFL 1.1; see assets/fonts/OFL.txt), and the
//! website's own font file. Loom's screens and the reel videos use the same
//! ones, so a caption looks alike in both.

use epaint::text::{FontData, FontDefinitions, FontFamily};
use loom_core::site::Font;
use std::sync::Arc;

/// Family name for the serif.
pub const SERIF: &str = "serif";
/// Family name for the website's own font file. With no file it is the
/// same as the sans, so it is always safe to draw with.
pub const SITE_FONT: &str = "site-font";

/// The bundled serif.
pub const SERIF_BYTES: &[u8] = include_bytes!("../assets/fonts/LiberationSerif-Regular.ttf");

/// egui's fonts, the serif, and `site_font` (a TrueType or OpenType file's
/// bytes, already checked with `loom_core::font::inspect`, because egui
/// stops on a file it can't read). Each family falls back to egui's fonts
/// for characters it doesn't have.
pub fn definitions(site_font: Option<Vec<u8>>) -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let fallbacks = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let family = |first: Option<&str>| -> Vec<String> {
        first
            .map(str::to_string)
            .into_iter()
            .chain(fallbacks.iter().cloned())
            .collect()
    };
    defs.font_data.insert(
        "liberation-serif".into(),
        Arc::new(FontData::from_static(SERIF_BYTES)),
    );
    defs.families.insert(
        FontFamily::Name(SERIF.into()),
        family(Some("liberation-serif")),
    );
    let site = site_font.map(|bytes| {
        defs.font_data.insert(
            "site-font-file".into(),
            Arc::new(FontData::from_owned(bytes)),
        );
        "site-font-file"
    });
    defs.families
        .insert(FontFamily::Name(SITE_FONT.into()), family(site));
    defs
}

/// The family to draw a built-in font with, or the site's own file when
/// it's there (`own`).
pub fn family(font: Font, own: bool) -> FontFamily {
    if own {
        return FontFamily::Name(SITE_FONT.into());
    }
    match font {
        Font::Sans => FontFamily::Proportional,
        Font::Serif => FontFamily::Name(SERIF.into()),
        Font::Mono => FontFamily::Monospace,
    }
}
