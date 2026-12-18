//! Naming rules: how master files are named.
//!
//! Each sequence has a rule (the Renamer edits it), a little template:
//! pieces in braces are filled in for each image; everything else is kept as
//! written; slashes make folders.
//!
//! | piece        | becomes                                         |
//! |--------------|-------------------------------------------------|
//! | `{sequence}` | the sequence's name: `2026`                     |
//! | `{title}`    | its title as a plain name (about 60 characters) |
//! | `{year}`     | the year of the work, or `undated`              |
//! | `{material}` | its material                                    |
//! | `{original}` | the name of the file it came from               |
//!
//! Master names are stable: they never depend on an image's place in the
//! sequence, so reordering never renames anything. Web images for the site
//! are simply numbered in sequence order instead (see
//! [`crate::consolidate::web_name`]).
//!
//! The default, `{sequence}/{title}`, gives `2026/harbour-at-dawn.jpg`.

use crate::manifest::Entry;
use crate::sequence::PAGE_SIZE;
use std::fmt;

/// The rule a sequence follows until it's given its own.
pub const DEFAULT_RULE: &str = "{sequence}/{title}";
/// Images not on a sequence keep their own names, filed by where they are.
pub const INBOX_RULE: &str = "inbox/{original}";
pub const UNPLACED_RULE: &str = "unplaced/{original}";

/// The pieces a master rule can use, in the order they're offered.
pub const PIECES: [&str; 5] = ["sequence", "title", "year", "material", "original"];

/// Pieces that depend on an image's place in the sequence. Rules saved by
/// earlier versions of Loom may still use them; new rules can't.
const POSITION_PIECES: [&str; 2] = ["number", "page"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleProblem {
    Empty,
    UnknownPiece(String),
    Unclosed,
    BadCharacter(char),
    UpFolder,
    /// Nothing tells one image from the next.
    NoIdentity,
    /// `{number}` or `{page}`: they change when you reorder.
    MovesWithOrder(String),
}

impl fmt::Display for RuleProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RuleProblem::Empty => write!(f, "Write a rule, for example {DEFAULT_RULE}."),
            RuleProblem::UnknownPiece(p) => write!(
                f,
                "There's no {{{p}}}. Use {{sequence}}, {{title}}, {{year}}, {{material}} \
                 or {{original}}."
            ),
            RuleProblem::Unclosed => write!(f, "A {{ is missing its }}."),
            RuleProblem::BadCharacter(c) => write!(f, "“{c}” can't be used in file names."),
            RuleProblem::UpFolder => write!(f, "A rule can't step outside its folder (..)."),
            RuleProblem::NoIdentity => write!(
                f,
                "Include {{title}} or {{original}} so each image gets its own name."
            ),
            RuleProblem::MovesWithOrder(p) => write!(
                f,
                "Master names stay put when you reorder, so they don't use {{{p}}}. \
                 Web images are numbered for you."
            ),
        }
    }
}

/// One part of a rule.
enum Part<'a> {
    Text(&'a str),
    Piece(&'a str),
}

fn parts(rule: &str) -> Result<Vec<Part<'_>>, RuleProblem> {
    let mut out = Vec::new();
    let mut rest = rule;
    while !rest.is_empty() {
        match rest.find('{') {
            Some(0) => {
                let end = rest.find('}').ok_or(RuleProblem::Unclosed)?;
                let name = &rest[1..end];
                if !PIECES.contains(&name) && !POSITION_PIECES.contains(&name) {
                    return Err(RuleProblem::UnknownPiece(name.to_string()));
                }
                out.push(Part::Piece(name));
                rest = &rest[end + 1..];
            }
            Some(i) => {
                out.push(Part::Text(&rest[..i]));
                rest = &rest[i..];
            }
            None => {
                out.push(Part::Text(rest));
                rest = "";
            }
        }
    }
    Ok(out)
}

/// Is this a rule for master names? They mustn't depend on an image's
/// place, so reordering never renames anything.
pub fn check(rule: &str) -> Result<(), RuleProblem> {
    let parts = check_syntax(rule)?;
    if let Some(p) = parts.iter().find_map(|p| match p {
        Part::Piece(name) if POSITION_PIECES.contains(name) => Some(*name),
        _ => None,
    }) {
        return Err(RuleProblem::MovesWithOrder(p.to_string()));
    }
    Ok(())
}

/// Is this rule well formed? Lenient enough to read rules saved by earlier
/// versions of Loom, which allowed `{number}` and `{page}`.
pub fn check_rule_syntax(rule: &str) -> Result<(), RuleProblem> {
    check_syntax(rule).map(|_| ())
}

fn check_syntax(rule: &str) -> Result<Vec<Part<'_>>, RuleProblem> {
    let rule = rule.trim();
    if rule.is_empty() {
        return Err(RuleProblem::Empty);
    }
    let parts = parts(rule)?;
    for part in &parts {
        if let Part::Text(text) = part {
            if text.contains('}') {
                return Err(RuleProblem::BadCharacter('}'));
            }
            if let Some(c) = text.chars().find(|&c| literal(c).is_none()) {
                return Err(RuleProblem::BadCharacter(c));
            }
        }
    }
    if rule.split('/').any(|seg| seg.trim() == "..") {
        return Err(RuleProblem::UpFolder);
    }
    let identifies = parts
        .iter()
        .any(|p| matches!(p, Part::Piece("number" | "title" | "original")));
    if !identifies {
        return Err(RuleProblem::NoIdentity);
    }
    Ok(parts)
}

/// What a rule is filled in with, for one image.
pub struct Facts<'a> {
    /// The sequence's name ("inbox" / "unplaced" for those).
    pub sequence: &'a str,
    /// Place in the sequence, counting from 1.
    pub number: usize,
    /// How many images the sequence has (sets the width of `{number}`).
    pub count: usize,
    pub entry: &'a Entry,
}

/// The name a rule gives an image: a relative path without extension, e.g.
/// `2026/001-harbour-at-dawn`. Rules that don't pass [`check`] fall back to
/// the image's own name.
pub fn render(rule: &str, facts: &Facts) -> String {
    let Ok(parts) = parts(rule.trim()) else {
        return fallback(facts.entry);
    };
    let mut out = String::new();
    for part in parts {
        match part {
            Part::Text(text) => {
                for c in text.chars() {
                    if let Some(s) = literal(c) {
                        out.push_str(&s);
                    }
                }
            }
            Part::Piece(name) => out.push_str(&piece(name, facts)),
        }
    }
    let tidy: Vec<String> = out
        .split('/')
        .map(tidy_segment)
        .filter(|s| !s.is_empty())
        .collect();
    if tidy.is_empty() {
        fallback(facts.entry)
    } else {
        tidy.join("/")
    }
}

fn piece(name: &str, f: &Facts) -> String {
    match name {
        "sequence" => non_empty(slug(f.sequence), "sequence"),
        "number" => {
            let width = f.count.to_string().len().max(3);
            format!("{:0width$}", f.number)
        }
        "page" => ((f.number.max(1) - 1) / PAGE_SIZE + 1).to_string(),
        "title" => {
            let t = slug(&f.entry.title);
            if t.is_empty() { fallback(f.entry) } else { t }
        }
        "year" => f
            .entry
            .year
            .map_or_else(|| "undated".into(), |y| y.to_string()),
        "material" => slug(&f.entry.material),
        "original" => fallback(f.entry),
        _ => String::new(),
    }
}

/// The image's own file name, as a plain name.
fn fallback(e: &Entry) -> String {
    non_empty(slug(file_stem(&e.filename)), "image")
}

fn non_empty(s: String, or: &str) -> String {
    if s.is_empty() { or.to_string() } else { s }
}

/// How a character written in a rule appears in a name: kept, spelled in
/// plain letters, a dash for a space, dropped (empty), or not allowed
/// (`None`) because file systems reject it.
fn literal(c: char) -> Option<String> {
    match c {
        'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' | '/' => Some(c.to_string()),
        ' ' => Some("-".into()),
        '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '{' | '}' => None,
        c if c.is_control() => None,
        _ => Some(c.to_lowercase().map(fold).collect()),
    }
}

/// Collapse repeated separators and trim them from the ends of a folder or
/// file name.
fn tidy_segment(seg: &str) -> String {
    let mut out = String::new();
    for c in seg.chars() {
        let sep = matches!(c, '-' | '_' | '.');
        if sep && out.ends_with(c) {
            continue;
        }
        out.push(c);
    }
    out.trim_matches(|c| matches!(c, '-' | '_' | '.'))
        .to_string()
}

/// The last part of a path, without its extension. Handles `/` and `\`.
pub fn file_stem(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

/// Lower-case extension. Give alternate spellings the same canonical master name.
pub fn extension(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) if i > 0 => {
            let ext = &name[i + 1..];
            crate::photo::WebFormat::from_extension(ext)
                .map_or_else(|| ext.to_ascii_lowercase(), |f| f.extension().into())
        }
        _ => String::new(),
    }
}

/// A plain, web-safe version of a title: "Çini, ışık & gölge" → "cini-isik-golge".
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in text.chars().flat_map(char::to_lowercase) {
        // Accents left over from lower-casing (İ → i + ◌̇) and apostrophes
        // belong to the word around them.
        if matches!(c, '\u{300}'..='\u{36f}' | '\'' | '’') {
            continue;
        }
        let folded = fold(c);
        if folded.is_empty() {
            gap = true;
            continue;
        }
        if gap && !out.is_empty() {
            out.push('-');
        }
        gap = false;
        out.push_str(folded);
    }
    // Keep names a sensible length, cutting at a word.
    if out.len() > 60 {
        let cut = out[..60].rfind('-').unwrap_or(60);
        out.truncate(cut);
    }
    out
}

/// ASCII spelling of a lower-case character; empty for anything that should
/// become a word break.
fn fold(c: char) -> &'static str {
    const ASCII: [&str; 36] = [
        "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "a", "b", "c", "d", "e", "f", "g", "h",
        "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z",
    ];
    match c {
        '0'..='9' => ASCII[c as usize - '0' as usize],
        'a'..='z' => ASCII[10 + c as usize - 'a' as usize],
        'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        'ß' => "ss",
        'æ' => "ae",
        'œ' => "oe",
        'þ' => "th",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(filename: &str, title: &str, year: Option<i32>, material: &str) -> Entry {
        Entry {
            filename: filename.into(),
            title: title.into(),
            year,
            material: material.into(),
            copies: vec![],
        }
    }

    fn name(rule: &str, number: usize, e: &Entry) -> String {
        render(
            rule,
            &Facts {
                sequence: "2026",
                number,
                count: 12,
                entry: e,
            },
        )
    }

    #[test]
    fn default_rule() {
        let e = entry(
            "/Old drive/IMG_7.JPG",
            "Harbour at dawn",
            Some(2024),
            "oil on linen",
        );
        assert_eq!(name(DEFAULT_RULE, 1, &e), "2026/harbour-at-dawn");
        // Untitled images use their own file name.
        let e = entry("scans/IMG_7.JPG", "", None, "");
        assert_eq!(name(DEFAULT_RULE, 12, &e), "2026/img-7");
    }

    #[test]
    fn every_piece() {
        let e = entry("a/IMG_7.jpg", "Çini, ışık", Some(2019), "ink on paper");
        let rule = "{sequence}-{title}-{year}-{material}-{original}";
        assert_eq!(name(rule, 91, &e), "2026-cini-isik-2019-ink-on-paper-img-7");
        // Rules from earlier versions may still number things.
        assert_eq!(name("{number}-{page}", 91, &e), "091-2");
        let wide = render(
            "{number}",
            &Facts {
                sequence: "x",
                number: 7,
                count: 1200,
                entry: &e,
            },
        );
        assert_eq!(wide, "0007");
    }

    #[test]
    fn written_text_and_folders() {
        let e = entry("x.jpg", "Night walk", None, "");
        assert_eq!(
            name("Gallery {title} — {year}", 3, &e),
            "Gallery-night-walk-undated"
        );
        assert_eq!(name("{year}/{title}", 3, &e), "undated/night-walk");
        // Empty pieces leave no stray dashes or empty folders.
        assert_eq!(name("{material}/{title}--{material}", 3, &e), "night-walk");
        assert_eq!(name("Journée-{title}", 3, &e), "Journee-night-walk");
    }

    #[test]
    fn checking_rules() {
        assert_eq!(check(DEFAULT_RULE), Ok(()));
        assert_eq!(check("  "), Err(RuleProblem::Empty));
        assert_eq!(
            check("{titel}"),
            Err(RuleProblem::UnknownPiece("titel".into()))
        );
        assert_eq!(check("{title"), Err(RuleProblem::Unclosed));
        assert_eq!(check("{year}|{title}"), Err(RuleProblem::BadCharacter('|')));
        assert_eq!(check("a:{title}"), Err(RuleProblem::BadCharacter(':')));
        assert_eq!(check("../{title}"), Err(RuleProblem::UpFolder));
        assert_eq!(check("{sequence}-{year}"), Err(RuleProblem::NoIdentity));
        assert_eq!(check("{original}"), Ok(()));
        assert_eq!(
            check("Gallery — {title}"),
            Ok(()),
            "unusual symbols are just dropped"
        );
        // Master names never depend on order …
        assert_eq!(
            check("{sequence}/{number}-{title}"),
            Err(RuleProblem::MovesWithOrder("number".into()))
        );
        assert_eq!(
            check("{page}/{title}"),
            Err(RuleProblem::MovesWithOrder("page".into()))
        );
        // … but rules saved by earlier versions still read.
        assert_eq!(check_rule_syntax("{sequence}/{number}-{title}"), Ok(()));
        assert!(
            RuleProblem::UnknownPiece("x".into())
                .to_string()
                .contains("{x}")
        );
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("Harbour at dawn"), "harbour-at-dawn");
        assert_eq!(slug("Çini, ışık & gölge"), "cini-isik-golge");
        assert_eq!(slug("  --Study #3--  "), "study-3");
        assert_eq!(slug("Unter der Straße"), "unter-der-strasse");
        assert_eq!(slug("İstanbul"), "istanbul");
        assert_eq!(slug("The artist’s room"), "the-artists-room");
        assert_eq!(slug("雪"), "");
        let long = slug(&"word ".repeat(30));
        assert!(long.len() <= 60 && !long.ends_with('-'), "{long}");
    }

    #[test]
    fn stems_and_extensions() {
        assert_eq!(file_stem("/archive/Scans/IMG_0042.JPEG"), "IMG_0042");
        assert_eq!(file_stem(r"C:\Pictures\old.study.tif"), "old.study");
        assert_eq!(file_stem("noext"), "noext");
        assert_eq!(extension("a/B.JPEG"), "jpg");
        assert_eq!(extension(r"C:\x\y.Tif"), "tif");
        assert_eq!(extension(".hidden"), "");
    }
}
