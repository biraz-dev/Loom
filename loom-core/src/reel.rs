//! A reel: pictures shown one after another as a slow, moving video, each
//! drifting (zooming or panning gently) and dissolving into the next.
//!
//! A reel is a plain text file, `reels/NAME.reel` in a library, holding
//! everything needed to make its videos apart from the pictures themselves:
//!
//! ```text
//! # Loom reel. Settings, then one picture per line:
//! # file | seconds | move | title | details
//! seconds: 5
//! dissolve: 1.5
//! move: varied
//! loop: yes
//! videos: 4:5, 9:16
//!
//! ../masters/2026/harbour-at-dawn.jpg | | | Harbour at dawn | 2026 · oil
//! ../masters/2026/night-walk.jpg | 8 | zoom-out | Night walk | 2026
//! ```
//!
//! Paths are relative to the reel file. An empty seconds or move means the
//! reel's own. The timing and movement worked out here are used by both
//! Loom's preview and the renderer, so the two always agree.

use crate::manifest::{escape, escape_filename, split_fields};
use crate::site::{Color, Font};
use std::fmt;

pub const EXTENSION: &str = "reel";

/// How a picture moves while it's on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// Chosen for each picture: a pan along a picture shaped differently
    /// from the frame, otherwise zooming in and out by turns.
    Varied,
    ZoomIn,
    ZoomOut,
    /// Drift across, along the picture's longer side.
    Pan,
    Still,
}

impl Move {
    pub const ALL: [Move; 5] = [
        Move::Varied,
        Move::ZoomIn,
        Move::ZoomOut,
        Move::Pan,
        Move::Still,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Move::Varied => "varied",
            Move::ZoomIn => "zoom-in",
            Move::ZoomOut => "zoom-out",
            Move::Pan => "pan",
            Move::Still => "still",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Move::Varied => "Varied",
            Move::ZoomIn => "In",
            Move::ZoomOut => "Out",
            Move::Pan => "Pan",
            Move::Still => "Still",
        }
    }

    fn parse(s: &str) -> Option<Move> {
        Move::ALL
            .into_iter()
            .find(|m| m.name().eq_ignore_ascii_case(s.trim()))
    }
}

/// How far pictures move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strength {
    Subtle,
    Medium,
    Bold,
}

impl Strength {
    pub const ALL: [Strength; 3] = [Strength::Subtle, Strength::Medium, Strength::Bold];

    pub fn name(self) -> &'static str {
        match self {
            Strength::Subtle => "subtle",
            Strength::Medium => "medium",
            Strength::Bold => "bold",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Strength::Subtle => "Subtle",
            Strength::Medium => "Medium",
            Strength::Bold => "Bold",
        }
    }

    /// How much closer a zoom gets: 0.06 is 6%.
    pub fn zoom(self) -> f32 {
        match self {
            Strength::Subtle => 0.06,
            Strength::Medium => 0.12,
            Strength::Bold => 0.2,
        }
    }

    fn parse(s: &str) -> Option<Strength> {
        Strength::ALL
            .into_iter()
            .find(|m| m.name().eq_ignore_ascii_case(s.trim()))
    }
}

/// How a picture sits in its frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// Cropped to fill the frame.
    Fill,
    /// The whole picture, on the background colour.
    Whole,
}

impl Fit {
    pub const ALL: [Fit; 2] = [Fit::Fill, Fit::Whole];

    pub fn name(self) -> &'static str {
        match self {
            Fit::Fill => "fill",
            Fit::Whole => "whole",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Fit::Fill => "Fill the frame",
            Fit::Whole => "Whole picture",
        }
    }

    fn parse(s: &str) -> Option<Fit> {
        Fit::ALL
            .into_iter()
            .find(|m| m.name().eq_ignore_ascii_case(s.trim()))
    }
}

/// A part of something, in fractions of its width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// The videos a reel can make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Video {
    /// 4:5, the picture filling the frame.
    Full,
    /// 9:16, a 4:5 picture set like a print on the background, with its
    /// caption beneath.
    Framed,
}

impl Video {
    pub const ALL: [Video; 2] = [Video::Full, Video::Framed];

    pub fn name(self) -> &'static str {
        match self {
            Video::Full => "4:5",
            Video::Framed => "9:16",
        }
    }

    /// For file names: `spring-4x5.mp4`.
    pub fn suffix(self) -> &'static str {
        match self {
            Video::Full => "4x5",
            Video::Framed => "9x16",
        }
    }

    /// The frame's width over its height.
    pub fn aspect(self) -> f32 {
        match self {
            Video::Full => 4.0 / 5.0,
            Video::Framed => 9.0 / 16.0,
        }
    }

    /// The frame size for a width, in pixels (even, as video needs).
    pub fn size(self, width: u32) -> (u32, u32) {
        let w = width.max(2) & !1;
        let h = ((w as f32 / self.aspect()).round() as u32).max(2) & !1;
        (w, h)
    }

    /// Where the picture goes in the frame.
    pub fn picture(self) -> Area {
        match self {
            Video::Full => Area {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            // 840 × 1050 at 120, 240 in a 1080 × 1920 frame: a 4:5 print,
            // high up, with room for its caption beneath.
            Video::Framed => Area {
                x: 120.0 / 1080.0,
                y: 240.0 / 1920.0,
                w: 840.0 / 1080.0,
                h: 1050.0 / 1920.0,
            },
        }
    }

    /// Where the caption goes, if this video has one: under the picture,
    /// as wide as it. (`h` runs to the bottom of the frame.)
    pub fn caption(self) -> Option<Area> {
        match self {
            Video::Full => None,
            Video::Framed => {
                let p = self.picture();
                let y = p.y + p.h + 36.0 / 1920.0;
                Some(Area {
                    x: p.x,
                    y,
                    w: p.w,
                    h: 1.0 - y,
                })
            }
        }
    }

    fn parse(s: &str) -> Option<Video> {
        Video::ALL.into_iter().find(|v| v.name() == s.trim())
    }
}

/// Caption sizes, in fractions of the frame's width.
pub const TITLE_SIZE: f32 = 42.0 / 1080.0;
pub const DETAILS_SIZE: f32 = 30.0 / 1080.0;
/// Space between the title and the details line.
pub const DETAILS_GAP: f32 = 12.0 / 1080.0;
/// Longest a title runs, in lines.
pub const TITLE_LINES: usize = 3;

/// Allowed ranges.
pub const SECONDS: (f32, f32) = (1.0, 30.0);
pub const DISSOLVES: (f32, f32) = (0.0, 5.0);
pub const WIDTHS: (u32, u32) = (360, 3840);
pub const FRAME_RATES: (u32, u32) = (12, 60);

#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// Where it is, relative to the reel file (or a full path).
    pub file: String,
    /// How long it shows, if not the reel's usual.
    pub seconds: Option<f32>,
    /// How it moves, if not the reel's usual.
    pub moves: Option<Move>,
    /// Its caption: the title, then a line of details.
    pub title: String,
    pub details: String,
}

impl Picture {
    pub fn new(file: impl Into<String>) -> Self {
        Picture {
            file: file.into(),
            seconds: None,
            moves: None,
            title: String::new(),
            details: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reel {
    /// How long each picture shows, dissolves included.
    pub seconds: f32,
    /// How long one picture takes to dissolve into the next.
    pub dissolve: f32,
    pub moves: Move,
    pub strength: Strength,
    /// The last picture dissolves into the first, and the video starts
    /// and ends on the same frame, so it can play round and round.
    pub looped: bool,
    pub fit: Fit,
    /// Which videos to make.
    pub videos: Vec<Video>,
    /// Frame width, in pixels.
    pub width: u32,
    pub fps: u32,
    /// Captions under the pictures (in the videos that have room).
    pub captions: bool,
    pub background: Color,
    pub text: Color,
    pub font: Font,
    /// A font file for the captions, relative to the reel file; or none.
    pub font_file: String,
    pub pictures: Vec<Picture>,
    /// Settings this version doesn't know, kept as they are.
    pub extra: Vec<(String, String)>,
}

impl Default for Reel {
    fn default() -> Self {
        Reel {
            seconds: 5.0,
            dissolve: 1.5,
            moves: Move::Varied,
            strength: Strength::Subtle,
            looped: true,
            fit: Fit::Fill,
            videos: Video::ALL.to_vec(),
            width: 1080,
            fps: 30,
            captions: true,
            background: Color([0x12, 0x12, 0x12]),
            text: Color([0xec, 0xec, 0xec]),
            font: Font::Sans,
            font_file: String::new(),
            pictures: Vec::new(),
            extra: Vec::new(),
        }
    }
}

/// A line in a reel file that couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReelError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ReelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ReelError {}

/// What's on screen at a moment: one picture, how opaque, and how far
/// through its movement (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layer {
    pub picture: usize,
    pub opacity: f32,
    pub progress: f32,
}

/// The part of a picture in view, in fractions of its width and height.
/// It reaches past the picture's edges when the whole picture is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Where a picture lands in its area, and which part of it shows there:
/// both in fractions (of the area, and of the picture).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub area: Area,
    pub uv: Area,
}

impl View {
    /// Where the picture lands in the area showing this view, clipped to it.
    pub fn placement(&self) -> Placement {
        let axis = |start: f32, size: f32| {
            let from = (-start / size).max(0.0);
            let to = ((1.0 - start) / size).min(1.0);
            (from, to, start + from * size, start + to * size)
        };
        let (x0, x1, u0, u1) = axis(self.x, self.w);
        let (y0, y1, v0, v1) = axis(self.y, self.h);
        Placement {
            area: Area {
                x: x0,
                y: y0,
                w: (x1 - x0).max(0.0),
                h: (y1 - y0).max(0.0),
            },
            uv: Area {
                x: u0,
                y: v0,
                w: (u1 - u0).max(0.0),
                h: (v1 - v0).max(0.0),
            },
        }
    }
}

fn number<T: std::str::FromStr + PartialOrd + Copy>(value: &str, (low, high): (T, T)) -> Option<T> {
    let v: T = value.trim().trim_end_matches('s').trim().parse().ok()?;
    (v >= low && v <= high).then_some(v)
}

fn yes_no(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "yes" | "true" | "on" => Some(true),
        "no" | "false" | "off" => Some(false),
        _ => None,
    }
}

impl Reel {
    pub fn parse(text: &str) -> Result<Reel, ReelError> {
        let mut reel = Reel::default();
        for (i, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let err = |message: String| ReelError {
                line: i + 1,
                message,
            };
            // Pictures always have `|`; settings never do.
            if line.contains('|') {
                let mut fields = split_fields(line)
                    .map_err(|_| err("a \\ should come before |, \\ or # only".into()))?
                    .into_iter();
                let file = fields.next().unwrap_or_default();
                if file.is_empty() {
                    return Err(err("a picture line needs a file first".into()));
                }
                let mut picture = Picture::new(file);
                let seconds = fields.next().unwrap_or_default();
                if !seconds.is_empty() {
                    picture.seconds = Some(number(&seconds, SECONDS).ok_or_else(|| {
                        err(format!("seconds should be {} to {}", SECONDS.0, SECONDS.1))
                    })?);
                }
                let moves = fields.next().unwrap_or_default();
                if !moves.is_empty() {
                    picture.moves = Some(Move::parse(&moves).ok_or_else(|| {
                        err("move should be varied, zoom-in, zoom-out, pan or still".into())
                    })?);
                }
                picture.title = fields.next().unwrap_or_default();
                picture.details = fields.next().unwrap_or_default();
                if fields.next().is_some() {
                    return Err(err(
                        "a picture has at most five fields. Escape a literal | as \\|".into(),
                    ));
                }
                reel.pictures.push(picture);
                continue;
            }
            let Some((key, value)) = line.split_once(':') else {
                return Err(err(
                    "expected “name: value”, or a picture line with |".into()
                ));
            };
            let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
            let toggle = || err(format!("{key} should be yes or no"));
            match key.as_str() {
                "seconds" => {
                    reel.seconds = number(value, SECONDS).ok_or_else(|| {
                        err(format!("seconds should be {} to {}", SECONDS.0, SECONDS.1))
                    })?
                }
                "dissolve" => {
                    reel.dissolve = number(value, DISSOLVES).ok_or_else(|| {
                        err(format!(
                            "dissolve should be {} to {} seconds",
                            DISSOLVES.0, DISSOLVES.1
                        ))
                    })?
                }
                "move" => {
                    reel.moves = Move::parse(value).ok_or_else(|| {
                        err("move should be varied, zoom-in, zoom-out, pan or still".into())
                    })?
                }
                "strength" => {
                    reel.strength = Strength::parse(value)
                        .ok_or_else(|| err("strength should be subtle, medium or bold".into()))?
                }
                "loop" => reel.looped = yes_no(value).ok_or_else(toggle)?,
                "fit" => {
                    reel.fit = Fit::parse(value)
                        .ok_or_else(|| err("fit should be fill or whole".into()))?
                }
                "videos" => {
                    let mut videos = Vec::new();
                    for v in value.split(',').filter(|v| !v.trim().is_empty()) {
                        let v =
                            Video::parse(v).ok_or_else(|| err("videos are 4:5 and 9:16".into()))?;
                        if !videos.contains(&v) {
                            videos.push(v);
                        }
                    }
                    reel.videos = videos;
                }
                "width" => {
                    reel.width = number(value.trim_end_matches("px"), WIDTHS).ok_or_else(|| {
                        err(format!(
                            "width should be {} to {} pixels",
                            WIDTHS.0, WIDTHS.1
                        ))
                    })?
                }
                "fps" => {
                    reel.fps = number(value, FRAME_RATES).ok_or_else(|| {
                        err(format!(
                            "fps should be {} to {} frames a second",
                            FRAME_RATES.0, FRAME_RATES.1
                        ))
                    })?
                }
                "captions" => reel.captions = yes_no(value).ok_or_else(toggle)?,
                "background" => {
                    reel.background = Color::parse(value)
                        .ok_or_else(|| err("background should be a colour like #121212".into()))?
                }
                "text" => {
                    reel.text = Color::parse(value)
                        .ok_or_else(|| err("text should be a colour like #ececec".into()))?
                }
                "font" => {
                    reel.font = Font::parse(value)
                        .ok_or_else(|| err("font should be sans, serif or mono".into()))?
                }
                "font-file" => reel.font_file = value.to_string(),
                _ => {
                    reel.extra.retain(|(k, _)| *k != key);
                    reel.extra.push((key, value.to_string()));
                }
            }
        }
        Ok(reel)
    }

    pub fn to_text(&self) -> String {
        let yn = |b: bool| if b { "yes" } else { "no" };
        let videos: Vec<&str> = self.videos.iter().map(|v| v.name()).collect();
        let mut out = String::from(
            "# Loom reel. Settings, then one picture per line:\n\
             # file | seconds | move | title | details\n",
        );
        let mut lines = vec![
            ("seconds", self.seconds.to_string()),
            ("dissolve", self.dissolve.to_string()),
            ("move", self.moves.name().into()),
            ("strength", self.strength.name().into()),
            ("loop", yn(self.looped).into()),
            ("fit", self.fit.name().into()),
            ("videos", videos.join(", ")),
            ("width", self.width.to_string()),
            ("fps", self.fps.to_string()),
            ("captions", yn(self.captions).into()),
            ("background", self.background.hex()),
            ("text", self.text.hex()),
            ("font", self.font.name().into()),
        ];
        if !self.font_file.is_empty() {
            lines.push(("font-file", self.font_file.clone()));
        }
        for (key, value) in lines {
            out.push_str(&format!("{key}: {value}\n"));
        }
        for (key, value) in &self.extra {
            out.push_str(&format!("{key}: {value}\n"));
        }
        out.push('\n');
        for p in &self.pictures {
            let mut fields = vec![
                p.seconds.map(|s| s.to_string()).unwrap_or_default(),
                p.moves.map(|m| m.name().to_string()).unwrap_or_default(),
                escape(&p.title),
                escape(&p.details),
            ];
            // Only as far as the last field used, but always one `|`: that's
            // what marks a picture line.
            while fields.len() > 1 && fields.last().is_some_and(String::is_empty) {
                fields.pop();
            }
            let mut line = escape_filename(&p.file);
            for field in fields {
                line.push_str(" |");
                if !field.is_empty() {
                    line.push(' ');
                    line.push_str(&field);
                }
            }
            out.push_str(&line);
            out.push('\n');
        }
        out
    }

    // ----- time -----------------------------------------------------------

    /// How long picture `i` shows, dissolves included.
    pub fn seconds_of(&self, i: usize) -> f32 {
        self.pictures[i].seconds.unwrap_or(self.seconds)
    }

    /// The dissolve, kept to at most half the shortest picture's time.
    pub fn dissolve_seconds(&self) -> f32 {
        let shortest = (0..self.pictures.len())
            .map(|i| self.seconds_of(i))
            .fold(f32::INFINITY, f32::min);
        self.dissolve.min(shortest / 2.0).max(0.0)
    }

    /// When each picture is on screen: it starts fading in at the first
    /// time and is gone by the second. In a loop, the first picture's
    /// fade-in is at the end of the previous time round, so it begins
    /// before 0.
    pub fn spans(&self) -> Vec<(f64, f64)> {
        let d = f64::from(self.dissolve_seconds());
        let mut start = if self.looped { -d } else { 0.0 };
        (0..self.pictures.len())
            .map(|i| {
                let end = start + f64::from(self.seconds_of(i));
                let span = (start, end);
                start = end - d;
                span
            })
            .collect()
    }

    /// How long the video runs (one time round, for a loop).
    pub fn duration(&self) -> f64 {
        self.spans().last().map_or(0.0, |&(_, end)| end)
    }

    /// How many frames the video has.
    pub fn frames(&self) -> usize {
        (self.duration() * f64::from(self.fps)).round() as usize
    }

    /// What's on screen at time `t`, bottom first: the picture that came
    /// earlier underneath, the next fading in over it.
    pub fn layers_at(&self, t: f64) -> Vec<Layer> {
        let total = self.duration();
        if self.pictures.is_empty() || total <= 0.0 {
            return Vec::new();
        }
        let t = if self.looped {
            t.rem_euclid(total)
        } else {
            t.clamp(0.0, total - 1e-6)
        };
        let d = f64::from(self.dissolve_seconds());
        let spans = self.spans();
        let mut layers = Vec::new();
        let mut at = |picture: usize, (start, end): (f64, f64)| {
            if t >= start && t < end {
                let opacity = if d > 0.0 {
                    ((t - start) / d).min(1.0) as f32
                } else {
                    1.0
                };
                layers.push(Layer {
                    picture,
                    opacity,
                    progress: ((t - start) / (end - start)) as f32,
                });
            }
        };
        for (i, &span) in spans.iter().enumerate() {
            at(i, span);
        }
        if self.looped {
            // The first picture again, dissolving in as the loop closes.
            let (start, end) = spans[0];
            at(0, (start + total, end + total));
        }
        if let Some(bottom) = layers.first_mut() {
            bottom.opacity = 1.0; // nothing shows through underneath
        }
        layers
    }

    /// How visible each layer's caption is. Words laid over words can't be
    /// read, so captions take turns: in the first half of a dissolve the
    /// old caption fades out, in the second half the new one fades in.
    pub fn caption_opacities(layers: &[Layer]) -> Vec<f32> {
        match layers {
            [_, top] => vec![
                (1.0 - 2.0 * top.opacity).max(0.0),
                (2.0 * top.opacity - 1.0).max(0.0),
            ],
            _ => layers.iter().map(|l| l.opacity).collect(),
        }
    }

    // ----- movement ---------------------------------------------------------

    /// The view at the start (s = 1): the picture fills its area (cropped),
    /// or fits inside it whole.
    fn base(&self, picture_aspect: f32, area_aspect: f32) -> (f32, f32) {
        let wider = picture_aspect > area_aspect;
        match (self.fit, wider) {
            (Fit::Fill, true) => (area_aspect / picture_aspect, 1.0),
            (Fit::Fill, false) => (1.0, picture_aspect / area_aspect),
            (Fit::Whole, true) => (1.0, picture_aspect / area_aspect),
            (Fit::Whole, false) => (area_aspect / picture_aspect, 1.0),
        }
    }

    /// The move picture `i` makes: its own, the reel's, or for `Varied`
    /// one chosen from its shape. A picture with room to spare along one
    /// side drifts along it; others zoom, in and out by turns.
    pub fn move_of(&self, i: usize, picture_aspect: f32, area_aspect: f32) -> Move {
        let chosen = self
            .pictures
            .get(i)
            .and_then(|p| p.moves)
            .unwrap_or(self.moves);
        if chosen != Move::Varied {
            return chosen;
        }
        let (w, h) = self.base(picture_aspect, area_aspect);
        let room = (1.0 - w).max(1.0 - h);
        if self.fit == Fit::Fill && room > 0.12 {
            Move::Pan
        } else if i.is_multiple_of(2) {
            Move::ZoomIn
        } else {
            Move::ZoomOut
        }
    }

    /// The part of picture `i` in view, `progress` (0 to 1) of the way
    /// through its move. Movement is steady, so it carries on unbroken
    /// through the dissolves.
    pub fn view(&self, i: usize, picture_aspect: f32, area_aspect: f32, progress: f32) -> View {
        let p = progress.clamp(0.0, 1.0);
        let (w0, h0) = self.base(picture_aspect.max(1e-3), area_aspect.max(1e-3));
        let close = 1.0 / (1.0 + self.strength.zoom());
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        let (scale, cx, cy) = match self.move_of(i, picture_aspect, area_aspect) {
            Move::Varied | Move::Still => (1.0, 0.5, 0.5),
            Move::ZoomIn => (lerp(1.0, close), 0.5, 0.5),
            Move::ZoomOut => (lerp(close, 1.0), 0.5, 0.5),
            Move::Pan => {
                let (w, h) = (w0 * close, h0 * close);
                let (room_x, room_y) = ((1.0 - w).max(0.0), (1.0 - h).max(0.0));
                // Every other picture drifts the other way.
                let q = if i.is_multiple_of(2) { p } else { 1.0 - p };
                if room_x >= room_y {
                    (close, w.min(1.0) / 2.0 + room_x * q, 0.5)
                } else {
                    (close, 0.5, h.min(1.0) / 2.0 + room_y * q)
                }
            }
        };
        let (w, h) = (w0 * scale, h0 * scale);
        View {
            x: cx - w / 2.0,
            y: cy - h / 2.0,
            w,
            h,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reel(n: usize) -> Reel {
        Reel {
            pictures: (0..n).map(|i| Picture::new(format!("{i}.jpg"))).collect(),
            ..Reel::default()
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn round_trip() {
        let mut r = reel(2);
        r.pictures[0].title = "Harbour | at dawn".into();
        r.pictures[0].details = "2026 · oil".into();
        r.pictures[1] = Picture {
            seconds: Some(8.0),
            moves: Some(Move::ZoomOut),
            ..Picture::new("#odd name.jpg")
        };
        r.font_file = "../fonts/Caladea.ttf".into();
        r.extra.push(("future".into(), "1".into()));
        let text = r.to_text();
        assert!(
            text.contains("0.jpg | | | Harbour \\| at dawn | 2026 · oil\n"),
            "{text}"
        );
        assert!(text.contains("\\#odd name.jpg | 8 | zoom-out\n"), "{text}");
        assert_eq!(Reel::parse(&text).unwrap(), r);
        assert_eq!(Reel::parse("").unwrap(), Reel::default());
        assert_eq!(
            Reel::parse(&Reel::default().to_text()).unwrap(),
            Reel::default()
        );
    }

    #[test]
    fn saving_fractional_timing_keeps_the_frame_count() {
        let mut original = reel(18);
        original.seconds = 2.334;
        original.dissolve = 0.667;
        original.pictures[0].seconds = Some(3.125);
        let loaded = Reel::parse(&original.to_text()).unwrap();
        assert_eq!(loaded.frames(), original.frames());
        assert_eq!(loaded, original);
    }

    #[test]
    fn an_extra_column_is_not_silently_discarded() {
        assert!(Reel::parse("a.jpg | 3.5 | still | A | B | important note").is_err());
    }

    #[test]
    fn explains_what_is_wrong() {
        assert_eq!(Reel::parse("seconds: 5\nmove: wobble").unwrap_err().line, 2);
        assert!(Reel::parse("seconds: 99").is_err());
        assert!(Reel::parse("videos: 16:9").is_err());
        assert!(Reel::parse(" | 5 |").is_err());
        assert!(Reel::parse("a.jpg | five |").is_err());
        assert!(Reel::parse("loop: maybe").is_err());
    }

    #[test]
    fn spans_and_length() {
        // Three pictures of 5 s, dissolving for 1 s.
        let mut r = Reel {
            dissolve: 1.0,
            looped: false,
            ..reel(3)
        };
        assert_eq!(r.spans(), [(0.0, 5.0), (4.0, 9.0), (8.0, 13.0)]);
        assert!(close(r.duration(), 13.0));
        assert_eq!(r.frames(), 390);
        // A loop is one dissolve shorter, and starts with the first picture
        // already in (its fade-in closes the loop).
        r.looped = true;
        assert_eq!(r.spans(), [(-1.0, 4.0), (3.0, 8.0), (7.0, 12.0)]);
        assert!(close(r.duration(), 12.0));
        // A dissolve longer than half a picture is kept to half.
        r.dissolve = 4.0;
        assert_eq!(r.dissolve_seconds(), 2.5);
        assert!(reel(0).layers_at(1.0).is_empty());
    }

    #[test]
    fn layers_fade_in_over_each_other() {
        let r = Reel {
            dissolve: 1.0,
            looped: false,
            ..reel(2)
        };
        let one = r.layers_at(2.0);
        assert_eq!(one.len(), 1);
        assert_eq!((one[0].picture, one[0].opacity), (0, 1.0));
        assert!(close(f64::from(one[0].progress), 0.4));
        let both = r.layers_at(4.5);
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].picture, 0);
        assert_eq!(both[1].picture, 1);
        assert!(close(f64::from(both[1].opacity), 0.5));
        // Captions take turns rather than overlap.
        assert_eq!(Reel::caption_opacities(&both), [0.0, 0.0]);
        let early = r.layers_at(4.25);
        assert_eq!(Reel::caption_opacities(&early), [0.5, 0.0]);
        let late = r.layers_at(4.75);
        assert_eq!(Reel::caption_opacities(&late), [0.0, 0.5]);
        // The first frame shows the first picture, fully.
        assert_eq!(r.layers_at(0.0)[0].opacity, 1.0);
    }

    #[test]
    fn a_loop_comes_back_to_where_it_began() {
        let r = Reel {
            dissolve: 1.0,
            ..reel(2)
        };
        let total = r.duration();
        assert!(close(total, 8.0));
        let start = r.layers_at(0.0);
        let again = r.layers_at(total);
        assert_eq!(start, again);
        // At the very end, the first picture is fading back in on top.
        let closing = r.layers_at(total - 0.25);
        assert_eq!(closing.len(), 2);
        assert_eq!(closing[1].picture, 0);
        assert!(close(f64::from(closing[1].opacity), 0.75));
        // …and its movement carries on from there into frame 0.
        let move_end = closing[1].progress;
        assert!(move_end < start[0].progress);
    }

    #[test]
    fn zooms_and_pans() {
        let mut r = Reel {
            moves: Move::ZoomIn,
            strength: Strength::Bold,
            ..reel(2)
        };
        // A 4:5 picture in a 4:5 frame: the whole picture, then 20% closer.
        let start = r.view(0, 0.8, 0.8, 0.0);
        assert_eq!((start.x, start.y, start.w, start.h), (0.0, 0.0, 1.0, 1.0));
        let end = r.view(0, 0.8, 0.8, 1.0);
        assert!((end.w - 1.0 / 1.2).abs() < 1e-5);
        assert!((end.x + end.w / 2.0 - 0.5).abs() < 1e-5, "stays centred");
        // A wide picture in a tall frame: cropped to the frame's shape, and
        // panning goes along its length, the other way on the next picture.
        r.moves = Move::Pan;
        let a = r.view(0, 2.0, 0.8, 0.0);
        let b = r.view(0, 2.0, 0.8, 1.0);
        assert!(a.x.abs() < 1e-5 && (b.x + b.w - 1.0).abs() < 1e-5);
        assert_eq!(a.y, b.y);
        let c = r.view(1, 2.0, 0.8, 0.0);
        assert!((c.x + c.w - 1.0).abs() < 1e-5);
        // Varied: wide pictures pan, others zoom in and out by turns.
        r.moves = Move::Varied;
        assert_eq!(r.move_of(0, 2.0, 0.8), Move::Pan);
        assert_eq!(r.move_of(0, 0.8, 0.8), Move::ZoomIn);
        assert_eq!(r.move_of(1, 0.8, 0.8), Move::ZoomOut);
        r.pictures[0].moves = Some(Move::Still);
        assert_eq!(r.move_of(0, 2.0, 0.8), Move::Still);
    }

    #[test]
    fn the_whole_picture_sits_on_the_background() {
        let r = Reel {
            fit: Fit::Whole,
            moves: Move::Still,
            ..reel(1)
        };
        // A wide picture in a 4:5 area: full width, bands above and below.
        let view = r.view(0, 2.0, 0.8, 0.5);
        assert!((view.w - 1.0).abs() < 1e-5 && view.h > 1.0);
        let place = view.placement();
        assert!((place.area.w - 1.0).abs() < 1e-5);
        assert!((place.area.h - 0.4).abs() < 1e-4, "{place:?}");
        assert!((place.area.y - 0.3).abs() < 1e-4);
        assert_eq!(
            (place.uv.x, place.uv.y, place.uv.w, place.uv.h),
            (0.0, 0.0, 1.0, 1.0)
        );
        // Filling, it's all picture.
        let fill = Reel {
            fit: Fit::Fill,
            ..r
        };
        let place = fill.view(0, 2.0, 0.8, 0.5).placement();
        assert_eq!(
            (place.area.x, place.area.y, place.area.w, place.area.h),
            (0.0, 0.0, 1.0, 1.0)
        );
        assert!((place.uv.w - 0.4).abs() < 1e-5);
    }

    #[test]
    fn video_sizes_and_layout() {
        assert_eq!(Video::Full.size(1080), (1080, 1350));
        assert_eq!(Video::Framed.size(1080), (1080, 1920));
        assert_eq!(Video::Framed.size(2160), (2160, 3840));
        assert_eq!(Video::Full.size(1081), (1080, 1350));
        // The framed picture is 4:5 too.
        let p = Video::Framed.picture();
        let (w, h) = (p.w * 1080.0, p.h * 1920.0);
        assert!((w / h - 0.8).abs() < 1e-4);
        let c = Video::Framed.caption().unwrap();
        assert!(c.y > p.y + p.h && (c.x - p.x).abs() < 1e-6);
        assert!(Video::Full.caption().is_none());
    }
}
