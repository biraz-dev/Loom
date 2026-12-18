//! Font files, read from their bytes: what kind of file it is, the family
//! name inside it, and the `data:` address that carries a font inside a web
//! page. Nothing here touches the filesystem.
//!
//! The site is plain HTML and CSS, with no JavaScript. A font reaches a page
//! in one of three ways:
//!
//! - built in: a font stack every visitor already has;
//! - a file kept with the library, either beside the pages (`fonts/…`) or
//!   inside each page as a `data:` address, so that a page is one file
//!   holding everything it needs;
//! - a link to a font served by another site (Google Fonts and the like).

use std::fmt;
use std::ops::Range;

/// The kinds of font file a web page can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontKind {
    /// `.ttf`: TrueType outlines.
    TrueType,
    /// `.otf`: OpenType with PostScript (CFF) outlines.
    OpenType,
    /// `.woff`: a compressed wrapper made for the web.
    Woff,
    /// `.woff2`: the newer, smaller web wrapper.
    Woff2,
}

impl FontKind {
    /// From the first bytes of a file.
    pub fn sniff(bytes: &[u8]) -> Option<FontKind> {
        match bytes.get(..4)? {
            [0, 1, 0, 0] | b"true" => Some(FontKind::TrueType),
            b"OTTO" => Some(FontKind::OpenType),
            b"wOFF" => Some(FontKind::Woff),
            b"wOF2" => Some(FontKind::Woff2),
            _ => None,
        }
    }

    /// From a file name or path: `Fraunces.woff2`. Case doesn't matter.
    pub fn from_name(name: &str) -> Option<FontKind> {
        let (_, ext) = name.rsplit_once('.')?;
        match ext.to_ascii_lowercase().as_str() {
            "ttf" => Some(FontKind::TrueType),
            "otf" => Some(FontKind::OpenType),
            "woff" => Some(FontKind::Woff),
            "woff2" => Some(FontKind::Woff2),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            FontKind::TrueType => "ttf",
            FontKind::OpenType => "otf",
            FontKind::Woff => "woff",
            FontKind::Woff2 => "woff2",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            FontKind::TrueType => "font/ttf",
            FontKind::OpenType => "font/otf",
            FontKind::Woff => "font/woff",
            FontKind::Woff2 => "font/woff2",
        }
    }

    /// The name CSS gives it in `format(…)`.
    pub fn css_format(self) -> &'static str {
        match self {
            FontKind::TrueType => "truetype",
            FontKind::OpenType => "opentype",
            FontKind::Woff => "woff",
            FontKind::Woff2 => "woff2",
        }
    }

    /// Plain fonts (not the web wrappers), which Loom can draw itself.
    pub fn is_plain(self) -> bool {
        matches!(self, FontKind::TrueType | FontKind::OpenType)
    }
}

/// What's in a font file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontInfo {
    pub kind: FontKind,
    /// The family name inside the file, when it can be read (it can't from
    /// WOFF2, whose insides are compressed).
    pub family: Option<String>,
}

/// Why a file can't be used as the site's font.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontProblem {
    NotAFont,
    /// A collection of several fonts (`.ttc`), which pages can't use.
    Collection,
    /// Letters made of pictures (a colour emoji font), not outlines.
    NoOutlines,
    /// A font file with parts missing or out of place.
    Damaged,
}

impl fmt::Display for FontProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            FontProblem::NotAFont => "it isn't a font file (.ttf, .otf, .woff or .woff2)",
            FontProblem::Collection => {
                "it's a collection of several fonts (.ttc); use a single font file"
            }
            FontProblem::NoOutlines => {
                "its letters are pictures, not outlines (like a colour emoji font)"
            }
            FontProblem::Damaged => "the font file is damaged",
        })
    }
}

impl std::error::Error for FontProblem {}

/// Look inside a font file. A plain font (`.ttf`, `.otf`) that passes has
/// everything a renderer needs: characters, metrics and outlines.
pub fn inspect(bytes: &[u8]) -> Result<FontInfo, FontProblem> {
    if bytes.get(..4) == Some(b"ttcf") {
        return Err(FontProblem::Collection);
    }
    let kind = FontKind::sniff(bytes).ok_or(FontProblem::NotAFont)?;
    let family = match kind {
        FontKind::TrueType | FontKind::OpenType => {
            let tables = sfnt_tables(bytes).ok_or(FontProblem::Damaged)?;
            let has = |tag: &[u8; 4]| tables.iter().any(|t| &t.tag == tag);
            let outlines = (has(b"glyf") && has(b"loca")) || has(b"CFF ") || has(b"CFF2");
            let metrics = [b"cmap", b"head", b"hhea", b"hmtx", b"maxp"]
                .into_iter()
                .all(has);
            if !metrics {
                return Err(FontProblem::Damaged);
            }
            if !outlines {
                return Err(FontProblem::NoOutlines);
            }
            tables
                .iter()
                .find(|t| &t.tag == b"name")
                .and_then(|t| family_name(&bytes[t.range.clone()]))
        }
        FontKind::Woff => {
            let tables = woff_tables(bytes).ok_or(FontProblem::Damaged)?;
            // Tables that didn't shrink are stored as they are; a
            // compressed name table would need unpacking, so it's skipped.
            tables
                .iter()
                .find(|t| &t.tag == b"name" && t.stored_plain)
                .and_then(|t| family_name(&bytes[t.range.clone()]))
        }
        FontKind::Woff2 => {
            // The header says how long the file is; a shorter file was cut off.
            let length = u32_at(bytes, 8).ok_or(FontProblem::Damaged)? as usize;
            if bytes.len() < 48 || length > bytes.len() {
                return Err(FontProblem::Damaged);
            }
            None
        }
    };
    Ok(FontInfo { kind, family })
}

/// A family name from the address of a font stylesheet, such as
/// `https://fonts.googleapis.com/css2?family=Playfair+Display:wght@400`
/// (→ "Playfair Display"). `None` if the address doesn't say.
pub fn family_from_link(url: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    let query = query.split('#').next().unwrap_or(query);
    let value = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("family="))?;
    // "Name:wght@400" or the older "Name|Other".
    let first = value.split(['|', ':']).next().unwrap_or(value);
    let name = percent_decode(&first.replace('+', " "));
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Bytes as base64 (with padding), as `data:` addresses use.
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (b(0) << 16) | (b(1) << 8) | b(2);
        let digit = |shift: u32| ALPHABET[((n >> shift) & 63) as usize] as char;
        out.push(digit(18));
        out.push(digit(12));
        out.push(if chunk.len() > 1 { digit(6) } else { '=' });
        out.push(if chunk.len() > 2 { digit(0) } else { '=' });
    }
    out
}

/// Base64 back to bytes. Spaces and line breaks are ignored; anything else
/// that isn't base64 gives `None`.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(u32::from(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        }))
    };
    let clean: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !clean.len().is_multiple_of(4) {
        return None;
    }
    let chunks = clean.len() / 4;
    let mut out = Vec::with_capacity(chunks * 3);
    for (k, chunk) in clean.chunks(4).enumerate() {
        let pad = chunk.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 || (pad > 0 && k + 1 != chunks) {
            return None;
        }
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n = (n << 6) | if i >= 4 - pad { 0 } else { value(c)? };
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

/// A `data:` address holding the whole font, for carrying it inside a page.
pub fn data_url(kind: FontKind, bytes: &[u8]) -> String {
    format!("data:{};base64,{}", kind.mime(), base64(bytes))
}

// ----- reading the file ----------------------------------------------------

struct Table {
    tag: [u8; 4],
    range: Range<usize>,
    /// WOFF: stored uncompressed.
    stored_plain: bool,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let b = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn tag_at(bytes: &[u8], at: usize) -> Option<[u8; 4]> {
    bytes.get(at..at.checked_add(4)?)?.try_into().ok()
}

fn within(bytes: &[u8], offset: u32, length: u32) -> Option<Range<usize>> {
    let start = offset as usize;
    let end = start.checked_add(length as usize)?;
    (end <= bytes.len()).then_some(start..end)
}

/// The table directory of a TrueType or OpenType file; `None` if any table
/// lies outside the file.
fn sfnt_tables(bytes: &[u8]) -> Option<Vec<Table>> {
    let count = usize::from(u16_at(bytes, 4)?);
    (0..count)
        .map(|i| {
            let at = 12 + i * 16;
            Some(Table {
                tag: tag_at(bytes, at)?,
                range: within(bytes, u32_at(bytes, at + 8)?, u32_at(bytes, at + 12)?)?,
                stored_plain: true,
            })
        })
        .collect()
}

/// The table directory of a WOFF file.
fn woff_tables(bytes: &[u8]) -> Option<Vec<Table>> {
    let length = u32_at(bytes, 8)? as usize;
    if bytes.len() < 44 || length > bytes.len() {
        return None;
    }
    let count = usize::from(u16_at(bytes, 12)?);
    (0..count)
        .map(|i| {
            let at = 44 + i * 20;
            let compressed = u32_at(bytes, at + 8)?;
            let original = u32_at(bytes, at + 12)?;
            Some(Table {
                tag: tag_at(bytes, at)?,
                range: within(bytes, u32_at(bytes, at + 4)?, compressed)?,
                stored_plain: compressed == original,
            })
        })
        .collect()
}

/// The family name from a `name` table: the typographic family (ID 16)
/// before the older family (ID 1), and English Windows names first.
fn family_name(table: &[u8]) -> Option<String> {
    let count = usize::from(u16_at(table, 2)?);
    let strings = usize::from(u16_at(table, 4)?);
    let mut best: Option<(u32, String)> = None;
    for i in 0..count {
        let at = 6 + i * 12;
        let (Some(platform), Some(encoding), Some(language), Some(id), Some(len), Some(off)) = (
            u16_at(table, at),
            u16_at(table, at + 2),
            u16_at(table, at + 4),
            u16_at(table, at + 6),
            u16_at(table, at + 8),
            u16_at(table, at + 10),
        ) else {
            break;
        };
        if id != 1 && id != 16 {
            continue;
        }
        let start = strings + usize::from(off);
        let Some(raw) = table.get(start..start + usize::from(len)) else {
            continue;
        };
        let text = match (platform, encoding) {
            (0, _) | (3, 0 | 1 | 10) => utf16be(raw),
            // Mac Roman: keep the plain letters.
            (1, 0) => Some(
                raw.iter()
                    .map(|&b| if b.is_ascii() { char::from(b) } else { '?' })
                    .collect(),
            ),
            _ => None,
        };
        let Some(text) = text.map(|t| clean(&t)).filter(|t| !t.is_empty()) else {
            continue;
        };
        let score = if id == 16 { 100 } else { 0 }
            + match (platform, language) {
                (3, 0x0409) => 10,
                (3, _) => 5,
                (0, _) => 4,
                _ => 1,
            };
        if best.as_ref().is_none_or(|(s, _)| score > *s) {
            best = Some((score, text));
        }
    }
    best.map(|(_, name)| name)
}

fn utf16be(raw: &[u8]) -> Option<String> {
    let (pairs, remainder) = raw.as_chunks::<2>();
    if !remainder.is_empty() {
        return None;
    }
    let units = pairs.iter().copied().map(u16::from_be_bytes);
    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .ok()
}

/// Control characters become spaces; runs of spaces become one.
fn clean(text: &str) -> String {
    let spaced: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A font file with these tables (the bodies are placeholders).
    pub(crate) fn sfnt(version: &[u8; 4], tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let n = tables.len();
        let mut head = Vec::new();
        head.extend_from_slice(version);
        head.extend_from_slice(&(n as u16).to_be_bytes());
        head.extend_from_slice(&[0; 6]);
        let mut body = Vec::new();
        for (tag, data) in tables {
            let offset = 12 + 16 * n + body.len();
            head.extend_from_slice(*tag);
            head.extend_from_slice(&0u32.to_be_bytes());
            head.extend_from_slice(&(offset as u32).to_be_bytes());
            head.extend_from_slice(&(data.len() as u32).to_be_bytes());
            body.extend_from_slice(data);
            while body.len() % 4 != 0 {
                body.push(0);
            }
        }
        head.extend(body);
        head
    }

    /// A `name` table: (platform, encoding, language, name id, text).
    pub(crate) fn name_table(records: &[(u16, u16, u16, u16, &str)]) -> Vec<u8> {
        let mut strings = Vec::new();
        let mut table = Vec::new();
        table.extend_from_slice(&0u16.to_be_bytes());
        table.extend_from_slice(&(records.len() as u16).to_be_bytes());
        table.extend_from_slice(&(6 + 12 * records.len() as u16).to_be_bytes());
        for &(platform, encoding, language, id, text) in records {
            let raw: Vec<u8> = if platform == 1 {
                text.bytes().collect()
            } else {
                text.encode_utf16().flat_map(u16::to_be_bytes).collect()
            };
            for v in [platform, encoding, language, id, raw.len() as u16] {
                table.extend_from_slice(&v.to_be_bytes());
            }
            table.extend_from_slice(&(strings.len() as u16).to_be_bytes());
            strings.extend(raw);
        }
        table.extend(strings);
        table
    }

    /// A TrueType font that has what a renderer needs, plus a name table.
    pub(crate) fn truetype(name: Vec<u8>) -> Vec<u8> {
        let mut tables: Vec<(&[u8; 4], Vec<u8>)> = [
            b"cmap", b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp",
        ]
        .into_iter()
        .map(|t| (t, vec![0u8; 8]))
        .collect();
        tables.push((b"name", name));
        sfnt(&[0, 1, 0, 0], &tables)
    }

    #[test]
    fn kinds() {
        assert_eq!(FontKind::sniff(&[0, 1, 0, 0, 9]), Some(FontKind::TrueType));
        assert_eq!(FontKind::sniff(b"OTTO...."), Some(FontKind::OpenType));
        assert_eq!(FontKind::sniff(b"wOF2...."), Some(FontKind::Woff2));
        assert_eq!(FontKind::sniff(b"\x89PNG"), None);
        assert_eq!(FontKind::sniff(b"wO"), None);
        assert_eq!(
            FontKind::from_name("fonts/Fraunces.WOFF2"),
            Some(FontKind::Woff2)
        );
        assert_eq!(FontKind::from_name("a.otf"), Some(FontKind::OpenType));
        assert_eq!(FontKind::from_name("notes.txt"), None);
        assert_eq!(FontKind::from_name("woff2"), None);
        assert_eq!(FontKind::Woff2.mime(), "font/woff2");
        assert_eq!(FontKind::TrueType.css_format(), "truetype");
    }

    #[test]
    fn truncated_utf16_does_not_become_a_different_name() {
        assert_eq!(utf16be(&[0, b'A', 0]), None);
        assert_eq!(utf16be(&[0, b'A']).as_deref(), Some("A"));
    }

    #[test]
    fn reads_the_family_name() {
        let font = truetype(name_table(&[
            (1, 0, 0, 1, "Gallery Mac"),
            (3, 1, 0x0407, 1, "Gallery Deutsch"),
            (3, 1, 0x0409, 1, "Gallery Sans Light"),
            (3, 1, 0x0409, 2, "Light"),
        ]));
        let info = inspect(&font).unwrap();
        assert_eq!(info.kind, FontKind::TrueType);
        assert_eq!(info.family.as_deref(), Some("Gallery Sans Light"));

        // The typographic family wins over the older style-linked one.
        let font = truetype(name_table(&[
            (3, 1, 0x0409, 1, "Gallery Sans Light"),
            (3, 1, 0x0409, 16, "Gallery Sans"),
        ]));
        assert_eq!(
            inspect(&font).unwrap().family.as_deref(),
            Some("Gallery Sans")
        );

        // Only a Mac name: still read.
        let font = truetype(name_table(&[(1, 0, 0, 1, "Old Face")]));
        assert_eq!(inspect(&font).unwrap().family.as_deref(), Some("Old Face"));

        // No name table at all is fine; the family is just unknown.
        let tables: Vec<(&[u8; 4], Vec<u8>)> =
            [b"cmap", b"CFF ", b"head", b"hhea", b"hmtx", b"maxp"]
                .into_iter()
                .map(|t| (t, vec![0u8; 4]))
                .collect();
        let info = inspect(&sfnt(b"OTTO", &tables)).unwrap();
        assert_eq!((info.kind, info.family), (FontKind::OpenType, None));
    }

    #[test]
    fn refuses_what_it_cant_use() {
        assert_eq!(inspect(b"hello, world"), Err(FontProblem::NotAFont));
        assert_eq!(inspect(b""), Err(FontProblem::NotAFont));
        assert_eq!(inspect(b"ttcf\0\x01\0\0"), Err(FontProblem::Collection));
        // Pictures for letters (as colour emoji fonts have), no outlines.
        let tables: Vec<(&[u8; 4], Vec<u8>)> = [
            b"CBDT", b"CBLC", b"cmap", b"head", b"hhea", b"hmtx", b"maxp",
        ]
        .into_iter()
        .map(|t| (t, vec![0u8; 4]))
        .collect();
        assert_eq!(
            inspect(&sfnt(&[0, 1, 0, 0], &tables)),
            Err(FontProblem::NoOutlines)
        );
        // Outlines but no character map.
        let tables: Vec<(&[u8; 4], Vec<u8>)> =
            [b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp"]
                .into_iter()
                .map(|t| (t, vec![0u8; 4]))
                .collect();
        assert_eq!(
            inspect(&sfnt(&[0, 1, 0, 0], &tables)),
            Err(FontProblem::Damaged)
        );
        // Cut short: the last table runs past the end.
        let font = truetype(name_table(&[(3, 1, 0x0409, 1, "Cut")]));
        assert_eq!(inspect(&font[..font.len() - 8]), Err(FontProblem::Damaged));
        // A directory that promises more tables than there are.
        assert_eq!(inspect(&[0, 1, 0, 0, 0, 9]), Err(FontProblem::Damaged));
    }

    #[test]
    fn web_wrappers() {
        // WOFF with its name table stored as it is.
        let name = name_table(&[(3, 1, 0x0409, 1, "Wrapped")]);
        let mut woff = Vec::new();
        woff.extend_from_slice(b"wOFF");
        woff.extend_from_slice(&[0, 1, 0, 0]);
        let total = 44 + 20 + name.len();
        woff.extend_from_slice(&(total as u32).to_be_bytes());
        woff.extend_from_slice(&1u16.to_be_bytes());
        woff.resize(44, 0);
        woff.extend_from_slice(b"name");
        woff.extend_from_slice(&64u32.to_be_bytes());
        woff.extend_from_slice(&(name.len() as u32).to_be_bytes());
        woff.extend_from_slice(&(name.len() as u32).to_be_bytes());
        woff.extend_from_slice(&0u32.to_be_bytes());
        woff.extend_from_slice(&name);
        let info = inspect(&woff).unwrap();
        assert_eq!(info.kind, FontKind::Woff);
        assert_eq!(info.family.as_deref(), Some("Wrapped"));

        // Compressed (stored smaller than it is): the name can't be read.
        let mut packed = woff.clone();
        packed[64 + 12..64 + 16].copy_from_slice(&999u32.to_be_bytes());
        assert_eq!(inspect(&packed).unwrap().family, None);

        // WOFF2: known by its header; cut short is damaged.
        let mut woff2 = b"wOF2\0\x01\0\0".to_vec();
        woff2.extend_from_slice(&60u32.to_be_bytes());
        woff2.resize(60, 0);
        let info = inspect(&woff2).unwrap();
        assert_eq!((info.kind, info.family), (FontKind::Woff2, None));
        assert_eq!(inspect(&woff2[..50]), Err(FontProblem::Damaged));
    }

    #[test]
    fn base64_both_ways() {
        for (plain, coded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(plain.as_bytes()), coded);
            assert_eq!(base64_decode(coded).unwrap(), plain.as_bytes());
        }
        let all: Vec<u8> = (0..=255).chain((0..=255).rev()).collect();
        assert_eq!(base64_decode(&base64(&all)).unwrap(), all);
        assert_eq!(base64_decode("Zm9v\nYmFy").unwrap(), b"foobar");
        assert_eq!(base64_decode("Zm9"), None);
        assert_eq!(base64_decode("Zm9!"), None);
        assert_eq!(base64_decode("Zg==Zm9v"), None);
        assert_eq!(
            data_url(FontKind::Woff2, b"foo"),
            "data:font/woff2;base64,Zm9v"
        );
    }

    #[test]
    fn family_names_from_links() {
        let google = "https://fonts.googleapis.com/css2?family=Playfair+Display:ital,wght@0,400;1,700&display=swap";
        assert_eq!(
            family_from_link(google).as_deref(),
            Some("Playfair Display")
        );
        assert_eq!(
            family_from_link("https://fonts.googleapis.com/css?family=Roboto|Open+Sans").as_deref(),
            Some("Roboto")
        );
        assert_eq!(
            family_from_link("https://example.com/css?display=swap&family=Noto%20Serif%20JP")
                .as_deref(),
            Some("Noto Serif JP")
        );
        assert_eq!(family_from_link("https://example.com/fonts.css"), None);
        assert_eq!(family_from_link("https://example.com/css?family="), None);
    }
}
