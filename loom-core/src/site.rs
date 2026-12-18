//! Website settings: how the site's pages look.
//!
//! Saved as `site.loom` next to the library, one setting per line:
//!
//! ```text
//! # Loom website settings. One per line: name: value
//! title: Gallery
//! background: #121212
//! font: serif
//! columns: 5
//! ```
//!
//! Settings this version doesn't know are kept exactly as they are, so later
//! versions (and hand edits) never lose anything. The page exporter turns
//! these into the site's stylesheet ([`Site::css`]) and, for a font of its
//! own, what goes in each page's `<head>` ([`Site::font_head`]).
//!
//! The site is plain HTML and CSS: no JavaScript, and nothing fetched from
//! elsewhere unless you link a font on another site.

use crate::font::{self, FontKind};
use crate::photo::WebFormat;
use std::fmt;

mod gallery;
pub use gallery::{Caption, Gallery, GalleryPlan, Page, pages};

pub const SITE_FILE: &str = "site.loom";

/// A small, self-contained copy that travels with the design. Store only
/// display pixels. No original filename, metadata or markup goes into it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Favicon(std::sync::Arc<[u8]>);

impl Favicon {
    pub const SIDE: u32 = 64;
    const LEN: usize = (Self::SIDE * Self::SIDE * 4) as usize;

    pub fn from_rgba(pixels: Vec<u8>) -> Option<Self> {
        (pixels.len() == Self::LEN).then(|| Self(pixels.into()))
    }

    pub fn pixels(&self) -> &[u8] {
        &self.0
    }

    fn parse(value: &str) -> Option<Self> {
        if value.len() != Self::LEN.div_ceil(3) * 4 {
            return None;
        }
        Self::from_rgba(font::base64_decode(value)?)
    }
}

/// A colour, `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub [u8; 3]);

impl Color {
    /// `#rrggbb` or `#rgb`.
    pub fn parse(s: &str) -> Option<Color> {
        let hex = s.trim().strip_prefix('#')?;
        let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        let bytes = hex.as_bytes();
        match bytes.len() {
            6 => {
                let mut out = [0u8; 3];
                for (i, pair) in bytes.chunks(2).enumerate() {
                    out[i] = digit(pair[0])? * 16 + digit(pair[1])?;
                }
                Some(Color(out))
            }
            3 => {
                let mut out = [0u8; 3];
                for (i, &c) in bytes.iter().enumerate() {
                    out[i] = digit(c)? * 17;
                }
                Some(Color(out))
            }
            _ => None,
        }
    }

    pub fn hex(&self) -> String {
        let [r, g, b] = self.0;
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

/// The family of type the site is set in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Sans,
    Serif,
    Mono,
}

impl Font {
    pub const ALL: [Font; 3] = [Font::Sans, Font::Serif, Font::Mono];

    pub fn name(self) -> &'static str {
        match self {
            Font::Sans => "sans",
            Font::Serif => "serif",
            Font::Mono => "mono",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Font::Sans => "Sans",
            Font::Serif => "Serif",
            Font::Mono => "Mono",
        }
    }

    /// The CSS font stack the site uses.
    pub fn css(self) -> &'static str {
        match self {
            Font::Sans => {
                "system-ui, -apple-system, \"Segoe UI\", \"Helvetica Neue\", Arial, sans-serif"
            }
            Font::Serif => "Georgia, \"Times New Roman\", Times, serif",
            Font::Mono => "ui-monospace, Menlo, Consolas, \"Liberation Mono\", monospace",
        }
    }

    pub(crate) fn parse(s: &str) -> Option<Font> {
        Font::ALL
            .into_iter()
            .find(|f| f.name().eq_ignore_ascii_case(s.trim()))
    }
}

/// Where the site's typeface comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontSource {
    /// A font every visitor already has ([`Site::font`]).
    BuiltIn,
    /// A font file kept with the library, in `fonts/`.
    File,
    /// A font served by another site, such as Google Fonts.
    Link,
}

impl FontSource {
    pub const ALL: [FontSource; 3] = [FontSource::BuiltIn, FontSource::File, FontSource::Link];

    pub fn name(self) -> &'static str {
        match self {
            FontSource::BuiltIn => "built-in",
            FontSource::File => "file",
            FontSource::Link => "link",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FontSource::BuiltIn => "Built in",
            FontSource::File => "File",
            FontSource::Link => "Link",
        }
    }

    fn parse(s: &str) -> Option<FontSource> {
        FontSource::ALL
            .into_iter()
            .find(|f| f.name().eq_ignore_ascii_case(s.trim()))
    }
}

/// How a page reaches the site's font file.
#[derive(Debug, Clone, Copy)]
pub enum FontFile<'a> {
    /// Carried inside the page: the file's bytes.
    Inside(&'a [u8]),
    /// Beside the page, at this address (`fonts/Fraunces.woff2`).
    Beside(&'a str),
}

/// The shape of the pictures in the site's grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Portrait,
    Square,
    Original,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Portrait, Shape::Square, Shape::Original];

    pub fn name(self) -> &'static str {
        match self {
            Shape::Portrait => "4:5",
            Shape::Square => "1:1",
            Shape::Original => "original",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Shape::Portrait => "4:5",
            Shape::Square => "1:1",
            Shape::Original => "Original",
        }
    }

    /// Width / height, or `None` to keep each picture's own shape.
    pub fn aspect(self) -> Option<f32> {
        match self {
            Shape::Portrait => Some(0.8),
            Shape::Square => Some(1.0),
            Shape::Original => None,
        }
    }

    fn parse(s: &str) -> Option<Shape> {
        Shape::ALL
            .into_iter()
            .find(|f| f.name().eq_ignore_ascii_case(s.trim()))
    }
}

/// Allowed ranges for the number settings.
pub const FONT_SIZES: (u32, u32) = (12, 24);
pub const COLUMNS: (u32, u32) = (1, 10);
pub const TABLET_COLUMNS: (u32, u32) = (1, 6);
/// Page widths; `0` means the full width of the window.
pub const WIDTHS: (u32, u32) = (640, 2400);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub title: String,
    pub tagline: String,
    pub favicon: Option<Favicon>,
    pub background: Color,
    pub text: Color,
    pub accent: Color,
    /// The built-in font, and the stand-in for a font file or link while it
    /// loads (or if it can't).
    pub font: Font,
    pub font_source: FontSource,
    /// The font file, from the library folder: `fonts/Fraunces.ttf`.
    pub font_file: String,
    /// A font on another site: a stylesheet (like Google Fonts) or a file.
    pub font_link: String,
    /// The family name pages ask for: what the font calls itself.
    pub font_name: String,
    /// Embed the font once in index.html or place it beside the document.
    pub font_embed: bool,
    /// Base text size, in CSS pixels.
    pub font_size: u32,
    /// Desktop and tablet grids have independent densities. A phone always
    /// shows one photograph across, even with an older site's settings.
    pub columns: u32,
    pub tablet_columns: u32,
    /// Phones normally use a full-width feed at each photo's natural height.
    /// An explicit crop uses one edge-to-edge photo per screen instead.
    pub phone_crop: bool,
    pub shape: Shape,
    /// File format for the site's numbered pictures and thumbnails.
    pub web_format: WebFormat,
    /// Widest the page gets, in CSS pixels; `0` for the full window.
    pub width: u32,
    /// Only the open lightbox shows these fields. The grid is always image-only.
    pub show_number: bool,
    pub show_title: bool,
    pub show_year: bool,
    pub show_material: bool,
    /// Settings this version doesn't know, kept as they are.
    pub extra: Vec<(String, String)>,
}

impl Default for Site {
    fn default() -> Self {
        Site {
            title: String::new(),
            tagline: String::new(),
            favicon: None,
            background: Color([0x12, 0x12, 0x12]),
            text: Color([0xec, 0xec, 0xec]),
            accent: Color([0xe2, 0x61, 0x2d]),
            font: Font::Sans,
            font_source: FontSource::BuiltIn,
            font_file: String::new(),
            font_link: String::new(),
            font_name: String::new(),
            font_embed: true,
            font_size: 15,
            columns: 3,
            tablet_columns: 2,
            phone_crop: false,
            shape: Shape::Portrait,
            web_format: WebFormat::default(),
            width: 1200,
            show_number: false,
            show_title: true,
            show_year: true,
            show_material: true,
            extra: Vec::new(),
        }
    }
}

/// A line in `site.loom` that couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for SiteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for SiteError {}

fn number(value: &str, (low, high): (u32, u32)) -> Option<u32> {
    value
        .trim()
        .trim_end_matches("px")
        .trim()
        .parse()
        .ok()
        .filter(|n| (low..=high).contains(n))
}

fn yes_no(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "yes" | "true" | "on" => Some(true),
        "no" | "false" | "off" => Some(false),
        _ => None,
    }
}

impl Site {
    pub fn parse(text: &str) -> Result<Site, SiteError> {
        let mut site = Site::default();
        let mut legacy_fill = true;
        for (i, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let err = |message: String| SiteError {
                line: i + 1,
                message,
            };
            let Some((key, value)) = line.split_once(':') else {
                return Err(err("expected “name: value”".into()));
            };
            let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
            let range = |(low, high): (u32, u32)| {
                format!("{key} should be a whole number from {low} to {high}")
            };
            let colour = || err(format!("{key} should be a colour like #121212"));
            let toggle = || err(format!("{key} should be yes or no"));
            match key.as_str() {
                "title" => site.title = value.to_string(),
                "tagline" => site.tagline = value.to_string(),
                "favicon-rgba" => {
                    site.favicon = Some(
                        Favicon::parse(value)
                            .ok_or_else(|| err("invalid 64 × 64 favicon pixels".into()))?,
                    );
                }
                "background" => site.background = Color::parse(value).ok_or_else(colour)?,
                "text" => site.text = Color::parse(value).ok_or_else(colour)?,
                "accent" => site.accent = Color::parse(value).ok_or_else(colour)?,
                "font" => {
                    site.font = Font::parse(value)
                        .ok_or_else(|| err("font should be sans, serif or mono".into()))?
                }
                "font-source" => {
                    site.font_source = FontSource::parse(value)
                        .ok_or_else(|| err("font-source should be built-in, file or link".into()))?
                }
                "font-file" => site.font_file = value.to_string(),
                "font-link" => site.font_link = value.to_string(),
                "font-name" => site.font_name = value.to_string(),
                "font-embed" => site.font_embed = yes_no(value).ok_or_else(toggle)?,
                "font-size" => {
                    site.font_size =
                        number(value, FONT_SIZES).ok_or_else(|| err(range(FONT_SIZES)))?
                }
                "columns" => {
                    site.columns = number(value, COLUMNS).ok_or_else(|| err(range(COLUMNS)))?
                }
                "tablet-columns" => {
                    site.tablet_columns =
                        number(value, TABLET_COLUMNS).ok_or_else(|| err(range(TABLET_COLUMNS)))?
                }
                "phone-fill" => legacy_fill = yes_no(value).ok_or_else(toggle)?,
                "phone-crop" => site.phone_crop = yes_no(value).ok_or_else(toggle)?,
                // Validate older files as before, but never restore the old
                // gutters, rounded corners or multi-column phone layout.
                "phone-columns" | "gap" | "radius" => {
                    let bounds = match key.as_str() {
                        "phone-columns" => (1, 4),
                        "gap" => (0, 64),
                        _ => (0, 32),
                    };
                    number(value, bounds).ok_or_else(|| err(range(bounds)))?;
                }
                "web-format" => {
                    site.web_format = WebFormat::from_extension(value)
                        .ok_or_else(|| err("web-format should be jpg, jxl, webp or avif".into()))?
                }
                "shape" => {
                    site.shape = Shape::parse(value)
                        .ok_or_else(|| err("shape should be 4:5, 1:1 or original".into()))?
                }
                "width" => {
                    site.width = if value.eq_ignore_ascii_case("full") {
                        0
                    } else {
                        number(value, WIDTHS).ok_or_else(|| {
                            err(format!(
                                "width should be full, or {} to {} pixels",
                                WIDTHS.0, WIDTHS.1
                            ))
                        })?
                    }
                }
                "show-number" => site.show_number = yes_no(value).ok_or_else(toggle)?,
                "show-title" => site.show_title = yes_no(value).ok_or_else(toggle)?,
                "show-year" => site.show_year = yes_no(value).ok_or_else(toggle)?,
                "show-material" => site.show_material = yes_no(value).ok_or_else(toggle)?,
                _ => {
                    // Not known here: keep it for whoever does know it.
                    site.extra.retain(|(k, _)| *k != key);
                    site.extra.push((key, value.to_string()));
                }
            }
        }
        // In older designs a disabled crop checkbox could still be stored as
        // checked in continuous mode. Only carry an active crop forward.
        site.phone_crop &= legacy_fill;
        Ok(site)
    }

    pub fn to_text(&self) -> String {
        let yn = |b: bool| if b { "yes" } else { "no" };
        let width = if self.width == 0 {
            "full".to_string()
        } else {
            self.width.to_string()
        };
        let mut out = String::from("# Loom website settings. One per line: name: value\n");
        let mut lines: Vec<(&str, String)> = vec![
            ("title", self.title.clone()),
            ("tagline", self.tagline.clone()),
            ("background", self.background.hex()),
            ("text", self.text.hex()),
            ("accent", self.accent.hex()),
            ("font", self.font.name().into()),
            ("font-source", self.font_source.name().into()),
        ];
        for (key, value) in [
            ("font-file", &self.font_file),
            ("font-link", &self.font_link),
            ("font-name", &self.font_name),
        ] {
            if !value.is_empty() {
                lines.push((key, value.clone()));
            }
        }
        lines.extend([
            ("font-embed", yn(self.font_embed).into()),
            ("font-size", self.font_size.to_string()),
            ("columns", self.columns.to_string()),
            ("tablet-columns", self.tablet_columns.to_string()),
            // Earlier builds need both keys to reproduce the same framing.
            ("phone-fill", yn(self.phone_crop).into()),
            ("phone-crop", yn(self.phone_crop).into()),
            // Older builds still read these three settings.
            ("phone-columns", "1".into()),
            ("gap", "0".into()),
            ("shape", self.shape.name().into()),
            ("radius", "0".into()),
            ("width", width),
            ("show-number", yn(self.show_number).into()),
            ("show-title", yn(self.show_title).into()),
            ("show-year", yn(self.show_year).into()),
            ("show-material", yn(self.show_material).into()),
        ]);
        if self.web_format != WebFormat::default() {
            lines.push(("web-format", self.web_format.extension().into()));
        }
        if let Some(icon) = &self.favicon {
            lines.push(("favicon-rgba", font::base64(icon.pixels())));
        }
        for (key, value) in &lines {
            out.push_str(&format!("{key}: {value}\n"));
        }
        for (key, value) in &self.extra {
            out.push_str(&format!("{key}: {value}\n"));
        }
        out
    }

    /// The settings as CSS custom properties, for the site's stylesheet.
    pub fn css(&self) -> String {
        let width = if self.width == 0 {
            "100%".to_string()
        } else {
            format!("{}px", self.width)
        };
        let aspect = match self.shape {
            Shape::Portrait => "4 / 5",
            Shape::Square => "1 / 1",
            Shape::Original => "auto",
        };
        format!(
            ":root {{\n  --site-background: {};\n  --site-text: {};\n  --site-accent: {};\n  \
             --site-font: {};\n  --site-font-size: {}px;\n  --site-columns: {};\n  \
             --site-tablet-columns: {};\n  \
             --site-width: {width};\n  --site-tile-aspect: {aspect};\n}}\n",
            self.background.hex(),
            self.text.hex(),
            self.accent.hex(),
            self.font_family(),
            self.font_size,
            self.columns,
            self.tablet_columns,
        )
    }

    /// The CSS `font-family`: the site's own font first, if it has one,
    /// then the built-in stack to stand in for it.
    pub fn font_family(&self) -> String {
        let name = self.font_name.trim();
        if self.font_source == FontSource::BuiltIn || name.is_empty() {
            return self.font.css().to_string();
        }
        format!("{}, {}", css_string(name), self.font.css())
    }

    /// An `@font-face` rule naming the site's font, found at `src`: a path
    /// beside the page, a link, or a `data:` address that carries it inside
    /// the page ([`font::data_url`]).
    pub fn font_face(&self, src: &str, kind: Option<FontKind>) -> String {
        let format = kind
            .map(|k| format!(" format(\"{}\")", k.css_format()))
            .unwrap_or_default();
        format!(
            "@font-face {{\n  font-family: {};\n  src: url({}){format};\n  font-display: swap;\n}}\n",
            css_string(self.font_name.trim()),
            css_string(src),
        )
    }

    /// What a page's `<head>` needs for the type, as plain HTML and CSS:
    /// nothing for a built-in font; a `<style>` with `@font-face` for a font
    /// file (`file` says how the page reaches it) or a linked font file; a
    /// `<link>` for a font stylesheet.
    pub fn font_head(&self, file: Option<FontFile<'_>>) -> String {
        if self.font_name.trim().is_empty() {
            return String::new();
        }
        let style = |rule: String| format!("<style>\n{rule}</style>\n");
        match self.font_source {
            FontSource::BuiltIn => String::new(),
            FontSource::File => match file {
                Some(FontFile::Inside(bytes)) => match FontKind::sniff(bytes) {
                    Some(kind) => style(self.font_face(&font::data_url(kind, bytes), Some(kind))),
                    None => String::new(),
                },
                Some(FontFile::Beside(path)) => {
                    style(self.font_face(path, FontKind::from_name(path)))
                }
                None => String::new(),
            },
            FontSource::Link => {
                let url = self.font_link.trim();
                let path = url.split(['?', '#']).next().unwrap_or(url);
                if !url.starts_with("https://") && !url.starts_with("http://") {
                    String::new()
                } else if let Some(kind) = FontKind::from_name(path) {
                    style(self.font_face(url, Some(kind)))
                } else {
                    format!("<link rel=\"stylesheet\" href=\"{}\">\n", html_attr(url))
                }
            }
        }
    }
}

/// A quoted CSS string: `"Fraunces"`.
fn css_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            // A string inside an HTML style element cannot contain a literal
            // closing tag, even if the CSS parser would treat it as quoted.
            '<' => out.push_str("\\3c "),
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Text that's safe inside an HTML attribute.
fn html_attr(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours() {
        assert_eq!(Color::parse("#121212"), Some(Color([0x12, 0x12, 0x12])));
        assert_eq!(Color::parse(" #E2612D "), Some(Color([0xe2, 0x61, 0x2d])));
        assert_eq!(Color::parse("#fff"), Some(Color([255, 255, 255])));
        assert_eq!(Color::parse("121212"), None);
        assert_eq!(Color::parse("#12121"), None);
        assert_eq!(Color::parse("#gggggg"), None);
        assert_eq!(Color([0xe2, 0x61, 0x2d]).hex(), "#e2612d");
    }

    #[test]
    fn defaults_round_trip() {
        let site = Site::default();
        assert_eq!(Site::parse(&site.to_text()).unwrap(), site);
        assert_eq!(Site::parse("").unwrap(), site);
    }

    #[test]
    fn old_sites_open_flush_without_changing_the_desktop_composition() {
        let mut site = Site::parse(
            "columns: 5\nphone-columns: 3\ngap: 12px\nradius: 8px\nwidth: 884px\nshape: 1:1\nshow-title: no\n",
        ).unwrap();
        assert_eq!((site.columns, site.tablet_columns, site.width), (5, 2, 884));
        assert_eq!(site.shape, Shape::Square);
        assert!(!site.phone_crop && !site.show_title);
        let text = site.to_text();
        for setting in ["gap: 0\n", "radius: 0\n", "phone-columns: 1\n"] {
            assert!(text.contains(setting));
        }
        site.tablet_columns = 4;
        let text = site.to_text();
        assert!(text.contains("tablet-columns: 4\nphone-fill: no"));
        assert_eq!(Site::parse(&text).unwrap(), site);
        for invalid in [
            "gap: -2",
            "radius: 60",
            "phone-columns: 0",
            "tablet-columns: 7",
            "phone-fill: maybe",
            "phone-crop: up",
        ] {
            assert!(Site::parse(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn old_phone_settings_use_the_feed_unless_cropping_was_active() {
        for (text, crop) in [
            ("", false),
            ("phone-fill: yes", false),
            ("phone-fill: yes\nphone-crop: no", false),
            ("phone-fill: no\nphone-crop: yes", false),
            ("phone-crop: yes\nphone-fill: no", false),
            ("phone-crop: yes\nphone-fill: yes", true),
            ("phone-crop: yes", true),
        ] {
            let site = Site::parse(text).unwrap();
            assert_eq!(site.phone_crop, crop, "{text}");
            assert_eq!(Site::parse(&site.to_text()).unwrap(), site);
        }
    }

    #[test]
    fn reads_settings_and_keeps_unknown_ones() {
        let text = "\
# hand-written
title: Gallery
tagline: A visual diary: one image a day
background: #f4f1ea
font: Serif
font-size: 17px
columns: 4
width: full
shape: original
show-number: yes
future-thing: 42
";
        let site = Site::parse(text).unwrap();
        assert_eq!(site.title, "Gallery");
        assert_eq!(site.tagline, "A visual diary: one image a day");
        assert_eq!(site.background.hex(), "#f4f1ea");
        assert_eq!(
            (site.font, site.font_size, site.columns),
            (Font::Serif, 17, 4)
        );
        assert_eq!(
            (site.width, site.shape, site.show_number),
            (0, Shape::Original, true)
        );
        assert_eq!(site.extra, [("future-thing".to_string(), "42".to_string())]);
        // Nothing is lost on the way back out.
        let again = Site::parse(&site.to_text()).unwrap();
        assert_eq!(again, site);
        assert!(site.to_text().contains("future-thing: 42"));
    }

    #[test]
    fn explains_what_is_wrong() {
        let e = Site::parse("title: x\ncolumns: 40").unwrap_err();
        assert_eq!(e.line, 2);
        assert!(e.message.contains("1 to 10"), "{e}");
        assert!(
            Site::parse("background: red")
                .unwrap_err()
                .message
                .contains("colour")
        );
        assert!(Site::parse("font: comic").is_err());
        assert!(Site::parse("show-title: maybe").is_err());
        assert!(Site::parse("width: 100").is_err());
        assert!(
            Site::parse("just words")
                .unwrap_err()
                .message
                .contains("name: value")
        );
    }

    #[test]
    fn font_settings_round_trip() {
        let site = Site {
            font: Font::Serif,
            font_source: FontSource::File,
            font_file: "fonts/Fraunces.ttf".into(),
            font_link: "https://fonts.googleapis.com/css2?family=Fraunces&display=swap".into(),
            font_name: "Fraunces".into(),
            font_embed: false,
            ..Site::default()
        };
        let text = site.to_text();
        assert!(text.contains("font-source: file\n"));
        assert!(text.contains("font-file: fonts/Fraunces.ttf\n"));
        assert!(text.contains("font-embed: no\n"));
        assert_eq!(Site::parse(&text).unwrap(), site);
        // Empty ones aren't written.
        assert!(!Site::default().to_text().contains("font-file"));
        assert!(Site::parse("font-source: comic").is_err());
        assert!(Site::parse("font-embed: perhaps").is_err());
    }

    #[test]
    fn font_family_puts_the_sites_own_font_first() {
        let mut site = Site {
            font: Font::Serif,
            font_name: "Fraunces".into(),
            ..Site::default()
        };
        // Built in: the name isn't used.
        assert_eq!(site.font_family(), Font::Serif.css());
        site.font_source = FontSource::File;
        assert_eq!(
            site.font_family(),
            format!("\"Fraunces\", {}", Font::Serif.css())
        );
        assert!(site.css().contains("--site-font: \"Fraunces\", Georgia"));
        site.font_name = "Odd \"Name\"\\".into();
        assert!(site.font_family().starts_with(r#""Odd \"Name\"\\", "#));
        site.font_name = "  ".into();
        assert_eq!(site.font_family(), Font::Serif.css());
    }

    #[test]
    fn font_head_is_plain_html_and_css() {
        let font = crate::font::tests::truetype(crate::font::tests::name_table(&[(
            3, 1, 0x0409, 1, "Fraunces",
        )]));
        let mut site = Site {
            font_source: FontSource::File,
            font_file: "fonts/Fraunces.ttf".into(),
            font_name: "Fraunces".into(),
            ..Site::default()
        };
        // Inside the page: the whole font as a data: address.
        let inside = site.font_head(Some(FontFile::Inside(&font)));
        assert!(inside.starts_with("<style>\n@font-face {"), "{inside}");
        assert!(inside.contains("font-family: \"Fraunces\";"));
        assert!(inside.contains(&format!(
            "src: url(\"data:font/ttf;base64,{}\") format(\"truetype\");",
            crate::font::base64(&font)
        )));
        // Beside the page.
        let beside = site.font_head(Some(FontFile::Beside("fonts/Fraunces.ttf")));
        assert!(beside.contains("src: url(\"fonts/Fraunces.ttf\") format(\"truetype\");"));
        assert_eq!(site.font_head(None), "");
        assert_eq!(site.font_head(Some(FontFile::Inside(b"not a font"))), "");

        // A font stylesheet on another site: a <link>, with & escaped.
        site.font_source = FontSource::Link;
        site.font_link = "https://fonts.googleapis.com/css2?family=Fraunces&display=swap".into();
        assert_eq!(
            site.font_head(None),
            "<link rel=\"stylesheet\" href=\"https://fonts.googleapis.com/css2?family=Fraunces&amp;display=swap\">\n"
        );
        // A font file on another site: @font-face pointing at it.
        site.font_link = "https://example.com/type/Fraunces.woff2?v=2".into();
        let linked = site.font_head(None);
        assert!(
            linked
                .contains("url(\"https://example.com/type/Fraunces.woff2?v=2\") format(\"woff2\")")
        );

        // Built in, or no name to ask for: nothing.
        site.font_source = FontSource::BuiltIn;
        assert_eq!(site.font_head(None), "");
        site.font_source = FontSource::File;
        site.font_name.clear();
        assert_eq!(site.font_head(Some(FontFile::Inside(&font))), "");

        // Never any script.
        for head in [inside, beside, linked] {
            assert!(!head.contains("<script"));
        }
    }

    #[test]
    fn website_picture_format_round_trips_and_old_sites_keep_jpeg() {
        let mut site = Site::parse("title: Studio\n").unwrap();
        assert_eq!(site.web_format, WebFormat::Jpeg);
        assert!(!site.to_text().contains("web-format:"));
        for format in WebFormat::ALL {
            site.web_format = format;
            assert_eq!(Site::parse(&site.to_text()).unwrap(), site);
        }
        assert_eq!(
            Site::parse("web-format: JPGXL").unwrap().web_format,
            WebFormat::JpegXl
        );
        assert!(Site::parse("web-format: mov").is_err());
    }

    #[test]
    fn css_variables() {
        let site = Site {
            font: Font::Serif,
            width: 0,
            shape: Shape::Square,
            ..Site::default()
        };
        let css = site.css();
        assert!(css.starts_with(":root {"));
        assert!(css.contains("--site-background: #121212;"));
        assert!(css.contains("--site-font: Georgia"));
        assert!(css.contains("--site-columns: 3;"));
        assert!(css.contains("--site-tablet-columns: 2;"));
        assert!(css.contains("--site-width: 100%;"));
        assert!(css.contains("--site-tile-aspect: 1 / 1;"));
        assert!(Site::default().css().contains("--site-tile-aspect: 4 / 5;"));
    }
}
