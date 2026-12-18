//! The Loom manifest: a plain, line-based text file.
//!
//! One image per line, in sequence order, with four `|`-separated fields:
//!
//! ```text
//! # Loom manifest — lines starting with '#' are comments.
//! # filename | title | year | material
//! harbour-04.jpg | Harbour at dawn | 2024 | oil on linen
//! notebook-p12.png | Untitled \| study | 2023 | ink on paper
//! scan-0001.jpg | | |
//! ```
//!
//! Rules:
//! - Blank lines and `#` comments are ignored. Reserved `#@loom-copy-v1`
//!   annotations describe copies of the preceding original.
//! - Whitespace around each field is trimmed.
//! - `filename` is required; `title`, `year` and `material` may be empty.
//! - `year`, when present, is a whole number (e.g. `2024`).
//! - A literal `|` inside a field is written `\|`, a literal backslash `\\`.
//! - The order of lines is the order of the sequence.

use std::fmt;

/// How long a title can be: one line of story. The file format itself
/// doesn't enforce it (older, longer titles still read); the apps do.
pub const TITLE_LIMIT: usize = 81;

/// One image in the sequence.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Entry {
    pub filename: String,
    pub title: String,
    pub year: Option<i32>,
    pub material: String,
    /// Other files generated from this picture by Convert.
    pub copies: Vec<crate::copies::PhotoCopy>,
}

impl Entry {
    /// An entry with only a filename; other fields left empty.
    pub fn new(filename: impl Into<String>) -> Self {
        Self {
            filename: filename.into(),
            ..Self::default()
        }
    }
}

/// An ordered list of entries.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Manifest {
    pub entries: Vec<Entry>,
}

/// What went wrong while parsing, and on which (1-based) line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub kind: ParseErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseErrorKind {
    /// The line did not have exactly four fields.
    FieldCount(usize),
    /// The filename field was empty.
    MissingFilename,
    /// The year field was not a whole number.
    BadYear(String),
    /// A backslash was followed by something other than `|` or `\`.
    BadEscape(char),
    /// The line ended with a lone backslash.
    TrailingBackslash,
    /// Library files only: a `[...]` line that isn't a known section.
    UnknownSection(String),
    /// Library files only: `[sequence]` without a name.
    MissingSequenceName,
    /// Library files only: two sequences with the same name.
    DuplicateSequence(String),
    /// Library files only: the same image listed twice.
    DuplicateImage(String),
    /// Library files only: an `@` line Loom doesn't know.
    UnknownDirective(String),
    /// Library files only: an `@` line in a section it doesn't apply to.
    MisplacedDirective(String),
    /// Library files only: a naming rule that can't be used.
    BadRule(String),
    BadCopy,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match &self.kind {
            ParseErrorKind::FieldCount(n) => write!(
                f,
                "expected 4 fields (filename | title | year | material), found {n}"
            ),
            ParseErrorKind::MissingFilename => write!(f, "filename is empty"),
            ParseErrorKind::BadYear(y) => write!(f, "year {y:?} is not a whole number"),
            ParseErrorKind::BadEscape(c) => {
                write!(f, "unknown escape \\{c} (use \\| or \\\\)")
            }
            ParseErrorKind::TrailingBackslash => write!(f, "line ends with a lone backslash"),
            ParseErrorKind::UnknownSection(s) => write!(
                f,
                "unknown section [{s}] (expected [sequence NAME], [inbox] or [unplaced])"
            ),
            ParseErrorKind::MissingSequenceName => write!(f, "[sequence] needs a name"),
            ParseErrorKind::DuplicateSequence(n) => write!(f, "sequence {n:?} appears twice"),
            ParseErrorKind::DuplicateImage(n) => write!(f, "{n:?} is listed twice"),
            ParseErrorKind::UnknownDirective(d) => write!(f, "unknown setting @{d}"),
            ParseErrorKind::MisplacedDirective(d) => {
                write!(f, "@{d} belongs under a [sequence …] line")
            }
            ParseErrorKind::BadRule(problem) => write!(f, "naming rule: {problem}"),
            ParseErrorKind::BadCopy => write!(f, "invalid or misplaced converted picture"),
        }
    }
}

impl std::error::Error for ParseError {}

impl Manifest {
    /// Parse manifest text. Accepts `\n` and `\r\n` line endings.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let mut entries = Vec::new();
        for (i, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if let Some(record) = line.strip_prefix(crate::copies::COPY_LINE) {
                crate::copies::read_copy(entries.last_mut(), record)
                    .map_err(|kind| ParseError { line: i + 1, kind })?;
                continue;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            entries.push(parse_entry(line).map_err(|kind| ParseError { line: i + 1, kind })?);
        }
        Ok(Self { entries })
    }

    /// Render the manifest back to text. `Manifest::parse(&m.to_text()) == Ok(m)`
    /// for any manifest whose fields have no leading/trailing whitespace or
    /// line breaks.
    pub fn to_text(&self) -> String {
        let mut out = String::from("# filename | title | year | material\n");
        for e in &self.entries {
            write_entry(&mut out, e);
        }
        out
    }
}

/// Parse one non-blank, non-comment line into an entry.
pub(crate) fn parse_entry(line: &str) -> Result<Entry, ParseErrorKind> {
    let fields = split_fields(line)?;
    if fields.len() != 4 {
        return Err(ParseErrorKind::FieldCount(fields.len()));
    }
    let mut it = fields.into_iter();
    let filename = it.next().unwrap();
    let title = it.next().unwrap();
    let year_text = it.next().unwrap();
    let material = it.next().unwrap();

    if filename.is_empty() {
        return Err(ParseErrorKind::MissingFilename);
    }
    let year = if year_text.is_empty() {
        None
    } else {
        Some(parse_year(&year_text).ok_or(ParseErrorKind::BadYear(year_text))?)
    };
    Ok(Entry {
        filename,
        title,
        year,
        material,
        copies: Vec::new(),
    })
}

/// Append one entry as a line of text.
pub(crate) fn write_entry(out: &mut String, e: &Entry) {
    let year = e.year.map(|y| y.to_string()).unwrap_or_default();
    out.push_str(&escape_filename(&e.filename));
    for field in [escape(&e.title), year, escape(&e.material)] {
        out.push_str(" |");
        if !field.is_empty() {
            out.push(' ');
            out.push_str(&field);
        }
    }
    out.push('\n');
    for copy in &e.copies {
        out.push_str(&copy.record());
    }
}

/// Split a line on unescaped `|`, unescape, and trim each field.
pub(crate) fn split_fields(line: &str) -> Result<Vec<String>, ParseErrorKind> {
    let mut fields = Vec::with_capacity(4);
    let mut current = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some(c @ ('|' | '\\' | '#')) => current.push(c),
                Some(other) => return Err(ParseErrorKind::BadEscape(other)),
                None => return Err(ParseErrorKind::TrailingBackslash),
            },
            '|' => fields.push(std::mem::take(&mut current).trim().to_string()),
            c => current.push(c),
        }
    }
    fields.push(current.trim().to_string());
    Ok(fields)
}

/// A year: a whole number with an optional leading minus sign. Stricter than
/// `str::parse` (which also accepts a leading `+`).
pub fn parse_year(s: &str) -> Option<i32> {
    let digits = s.strip_prefix('-').unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// A file name is the start of its line, and a line starting with `#` is a
/// comment: write a leading `#` as `\#` so the image isn't lost.
pub(crate) fn escape_filename(name: &str) -> String {
    let escaped = escape(name);
    let indent = escaped.len() - escaped.trim_start().len();
    if escaped[indent..].starts_with('#') {
        format!("{}\\{}", &escaped[..indent], &escaped[indent..])
    } else {
        escaped
    }
}

pub(crate) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c == '|' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out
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

    #[test]
    fn parses_basic_lines_in_order() {
        let text = "a.jpg | Harbour at dawn | 2024 | oil on linen\n\
                    b.png | Notebook | 2023 | ink on paper\n";
        let m = Manifest::parse(text).unwrap();
        assert_eq!(
            m.entries,
            vec![
                entry("a.jpg", "Harbour at dawn", Some(2024), "oil on linen"),
                entry("b.png", "Notebook", Some(2023), "ink on paper"),
            ]
        );
    }

    #[test]
    fn skips_blank_lines_and_comments() {
        let text = "\n# heading\n   \n  # indented comment\na.jpg | t | 2020 | m\n\n";
        let m = Manifest::parse(text).unwrap();
        assert_eq!(m.entries.len(), 1);
    }

    #[test]
    fn empty_input_is_empty_manifest() {
        assert_eq!(Manifest::parse("").unwrap(), Manifest::default());
    }

    #[test]
    fn optional_fields_may_be_empty() {
        let m = Manifest::parse("scan.jpg | | |").unwrap();
        assert_eq!(m.entries, vec![Entry::new("scan.jpg")]);
    }

    #[test]
    fn trims_whitespace_and_handles_crlf() {
        let m = Manifest::parse("  a.jpg|  Title  |2001|  paper \r\nb.jpg | | | \r\n").unwrap();
        assert_eq!(m.entries[0], entry("a.jpg", "Title", Some(2001), "paper"));
        assert_eq!(m.entries[1], Entry::new("b.jpg"));
    }

    #[test]
    fn hash_inside_a_field_is_not_a_comment() {
        let m = Manifest::parse("a.jpg | Study #3 | | ").unwrap();
        assert_eq!(m.entries[0].title, "Study #3");
    }

    #[test]
    fn escapes() {
        let m = Manifest::parse(r"a\|b.jpg | Untitled \| study | | C:\\paint").unwrap();
        assert_eq!(
            m.entries[0],
            entry("a|b.jpg", "Untitled | study", None, r"C:\paint")
        );
    }

    #[test]
    fn unicode_fields() {
        let m = Manifest::parse("yol.jpg | Yolculuk — gün 1 | 2026 | çini").unwrap();
        assert_eq!(m.entries[0].title, "Yolculuk — gün 1");
        assert_eq!(m.entries[0].material, "çini");
    }

    #[test]
    fn error_wrong_field_count() {
        let err = Manifest::parse("ok.jpg | | |\na.jpg | title | 2020").unwrap_err();
        assert_eq!(err.line, 2);
        assert_eq!(err.kind, ParseErrorKind::FieldCount(3));

        let err = Manifest::parse("a | b | 1 | c | d").unwrap_err();
        assert_eq!(err.kind, ParseErrorKind::FieldCount(5));
    }

    #[test]
    fn error_missing_filename() {
        let err = Manifest::parse(" | title | 2020 | m").unwrap_err();
        assert_eq!(err.kind, ParseErrorKind::MissingFilename);
    }

    #[test]
    fn error_bad_year() {
        for bad in ["twenty", "2020.5", "+2020", "-", "20 20", "99999999999"] {
            let err = Manifest::parse(&format!("a.jpg | t | {bad} | m")).unwrap_err();
            assert_eq!(err.kind, ParseErrorKind::BadYear(bad.into()), "{bad}");
        }
    }

    #[test]
    fn error_bad_escapes() {
        let err = Manifest::parse(r"a.jpg | \n | | ").unwrap_err();
        assert_eq!(err.kind, ParseErrorKind::BadEscape('n'));
        let err = Manifest::parse("a.jpg | | | m\\").unwrap_err();
        assert_eq!(err.kind, ParseErrorKind::TrailingBackslash);
    }

    #[test]
    fn error_message_mentions_line() {
        let err = Manifest::parse("\n\nnope").unwrap_err();
        assert!(err.to_string().starts_with("line 3:"), "{err}");
    }

    #[test]
    fn round_trip() {
        let m = Manifest {
            entries: vec![
                entry("a.jpg", "Harbour", Some(2024), "oil"),
                entry(r"we\ird|name.png", "a | b", None, r"back\slash"),
                Entry::new("bare.jpg"),
                entry("old.jpg", "", Some(-300), ""),
            ],
        };
        let text = m.to_text();
        assert_eq!(Manifest::parse(&text).unwrap(), m);
    }

    #[test]
    fn to_text_is_tidy() {
        let m = Manifest {
            entries: vec![Entry::new("bare.jpg"), entry("a.jpg", "T", Some(2020), "m")],
        };
        assert_eq!(
            m.to_text(),
            "# filename | title | year | material\nbare.jpg | | |\na.jpg | T | 2020 | m\n"
        );
    }

    #[test]
    fn a_leading_hash_is_escaped_not_taken_for_a_comment() {
        let m = Manifest {
            entries: vec![
                entry("#1.jpg", "One # of many", None, ""),
                entry("b.jpg", "", None, ""),
            ],
        };
        let text = m.to_text();
        assert!(text.contains("\\#1.jpg | One # of many | |"), "{text}");
        assert_eq!(Manifest::parse(&text).unwrap(), m);
        // Only the first character needs it; \# anywhere still reads as #.
        let back = Manifest::parse("a\\#b.jpg | x | |").unwrap();
        assert_eq!(back.entries[0].filename, "a#b.jpg");
    }
}
