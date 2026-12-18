//! The library: every image Loom knows about.
//!
//! Images live in exactly one place:
//! - a **sequence** (usually one per year, e.g. "2026"), shown newest first;
//! - the **inbox**, for new arrivals not placed yet;
//! - **unplaced**, for images taken off a sequence but kept around.
//!
//! Saved as one line-based text file. Section lines in square brackets say
//! where the following images belong:
//!
//! ```text
//! # Loom library
//! [sequence 2026]
//! harbour.jpg | Harbour at dawn | 2024 | oil on linen
//! [sequence 2025]
//! figure.jpg | Figure, turning | 2025 | charcoal on paper
//! [inbox]
//! scan-0001.jpg | | |
//! [unplaced]
//! study.jpg | Study | 2019 |
//! ```
//!
//! Lines before the first section belong to the inbox, so a plain manifest
//! (see [`crate::manifest`]) is also a valid library.

use crate::manifest::{Entry, ParseError, ParseErrorKind, parse_entry, write_entry};
use crate::naming;
use crate::sequence::PAGE_SIZE;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Which list an image is in.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ListId {
    Sequence(String),
    Inbox,
    Unplaced,
}

impl ListId {
    /// Name to show people.
    pub fn label(&self) -> &str {
        match self {
            ListId::Sequence(name) => name,
            ListId::Inbox => "Inbox",
            ListId::Unplaced => "Unplaced",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sequence {
    pub name: String,
    pub entries: Vec<Entry>,
    /// How this sequence's files are named; `None` follows
    /// [`naming::DEFAULT_RULE`]. Saved as an `@naming …` line.
    pub naming: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Library {
    /// Always kept newest first; see [`newest_first`].
    pub sequences: Vec<Sequence>,
    pub inbox: Vec<Entry>,
    pub unplaced: Vec<Entry>,
}

/// Why a sequence name can't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameProblem {
    Empty,
    BadCharacter,
    Taken(String),
}

impl fmt::Display for NameProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NameProblem::Empty => write!(f, "Give the sequence a name."),
            NameProblem::BadCharacter => write!(f, "A name can't contain [ ] or |."),
            NameProblem::Taken(n) => write!(f, "There's already a sequence called “{n}”."),
        }
    }
}

const HEADER: &str = "# Loom library: sequences newest first, then the inbox and unplaced images.\n\
                      # One image per line: filename | title | year | material\n";

impl Library {
    /// Parse library text. Accepts `\n` and `\r\n` line endings.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let mut lib = Library::default();
        let mut seen = HashSet::new();
        let mut current = ListId::Inbox;

        for (i, raw) in text.lines().enumerate() {
            let err = |kind| ParseError { line: i + 1, kind };
            let line = raw.trim();
            if let Some(record) = line.strip_prefix(crate::copies::COPY_LINE) {
                let owner = lib
                    .list_mut(&current)
                    .and_then(|entries| entries.last_mut());
                crate::copies::read_copy(owner, record).map_err(err)?;
                continue;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(section) = section_name(line) {
                current = match section {
                    s if s.eq_ignore_ascii_case("inbox") => ListId::Inbox,
                    s if s.eq_ignore_ascii_case("unplaced") => ListId::Unplaced,
                    s if s.eq_ignore_ascii_case("sequence") => {
                        return Err(err(ParseErrorKind::MissingSequenceName));
                    }
                    // (Compared without cutting into a letter: names can be
                    // in any script.)
                    s if s.len() > 9
                        && s.get(..9)
                            .is_some_and(|p| p.eq_ignore_ascii_case("sequence ")) =>
                    {
                        let name = s[9..].trim().to_string();
                        if lib
                            .sequences
                            .iter()
                            .any(|q| q.name.eq_ignore_ascii_case(&name))
                        {
                            return Err(err(ParseErrorKind::DuplicateSequence(name)));
                        }
                        lib.sequences.push(Sequence {
                            name: name.clone(),
                            entries: Vec::new(),
                            naming: None,
                        });
                        ListId::Sequence(name)
                    }
                    s => return Err(err(ParseErrorKind::UnknownSection(s.to_string()))),
                };
                continue;
            }
            // Settings: `@naming {sequence}/{number}-{title}`. Image lines
            // always contain `|`, so they're never mistaken for these.
            if let Some(setting) = line.strip_prefix('@').filter(|_| !line.contains('|')) {
                let (key, value) = setting
                    .split_once(char::is_whitespace)
                    .unwrap_or((setting, ""));
                match (key, &current) {
                    ("naming", ListId::Sequence(name)) => {
                        let rule = value.trim();
                        naming::check_rule_syntax(rule)
                            .map_err(|p| err(ParseErrorKind::BadRule(p.to_string())))?;
                        if let Some(s) = lib.sequences.iter_mut().find(|s| &s.name == name) {
                            s.naming = Some(rule.to_string());
                        }
                    }
                    ("naming", _) => {
                        return Err(err(ParseErrorKind::MisplacedDirective(key.to_string())));
                    }
                    _ => return Err(err(ParseErrorKind::UnknownDirective(key.to_string()))),
                }
                continue;
            }
            let entry = parse_entry(line).map_err(err)?;
            if !seen.insert(entry.filename.clone()) {
                return Err(err(ParseErrorKind::DuplicateImage(entry.filename)));
            }
            lib.list_mut(&current)
                .expect("current section always exists")
                .push(entry);
        }
        lib.sort();
        Ok(lib)
    }

    /// Render back to text. A library with only an inbox is written as a
    /// plain manifest.
    pub fn to_text(&self) -> String {
        let mut out = String::from(HEADER);
        if self.sequences.is_empty() && self.unplaced.is_empty() {
            for e in &self.inbox {
                write_entry(&mut out, e);
            }
            return out;
        }
        let section = |out: &mut String, title: &str, entries: &[Entry]| {
            out.push('\n');
            out.push('[');
            out.push_str(title);
            out.push_str("]\n");
            for e in entries {
                write_entry(out, e);
            }
        };
        for s in &self.sequences {
            out.push_str(&format!("\n[sequence {}]\n", s.name));
            if let Some(rule) = &s.naming {
                out.push_str(&format!("@naming {rule}\n"));
            }
            for e in &s.entries {
                write_entry(&mut out, e);
            }
        }
        if !self.inbox.is_empty() {
            section(&mut out, "inbox", &self.inbox);
        }
        if !self.unplaced.is_empty() {
            section(&mut out, "unplaced", &self.unplaced);
        }
        out
    }

    // ----- looking things up ---------------------------------------------

    pub fn list(&self, id: &ListId) -> Option<&[Entry]> {
        match id {
            ListId::Inbox => Some(&self.inbox),
            ListId::Unplaced => Some(&self.unplaced),
            ListId::Sequence(name) => self
                .sequences
                .iter()
                .find(|s| &s.name == name)
                .map(|s| s.entries.as_slice()),
        }
    }

    pub fn list_mut(&mut self, id: &ListId) -> Option<&mut Vec<Entry>> {
        match id {
            ListId::Inbox => Some(&mut self.inbox),
            ListId::Unplaced => Some(&mut self.unplaced),
            ListId::Sequence(name) => self
                .sequences
                .iter_mut()
                .find(|s| &s.name == name)
                .map(|s| &mut s.entries),
        }
    }

    /// Every list, sequences first (newest first), then inbox and unplaced.
    pub fn lists(&self) -> impl Iterator<Item = (ListId, &[Entry])> {
        self.sequences
            .iter()
            .map(|s| (ListId::Sequence(s.name.clone()), s.entries.as_slice()))
            .chain([
                (ListId::Inbox, self.inbox.as_slice()),
                (ListId::Unplaced, self.unplaced.as_slice()),
            ])
    }

    /// Walk the pictures without allocating a sequence name for each list.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.sequences
            .iter()
            .flat_map(|s| &s.entries)
            .chain(&self.inbox)
            .chain(&self.unplaced)
    }

    fn lists_mut(&mut self) -> impl Iterator<Item = &mut Vec<Entry>> {
        self.sequences
            .iter_mut()
            .map(|s| &mut s.entries)
            .chain([&mut self.inbox, &mut self.unplaced])
    }

    /// Where an image is: its list and position.
    pub fn locate(&self, filename: &str) -> Option<(ListId, usize)> {
        self.lists().find_map(|(id, entries)| {
            entries
                .iter()
                .position(|e| e.filename == filename)
                .map(|i| (id, i))
        })
    }

    pub fn contains(&self, filename: &str) -> bool {
        self.entry(filename).is_some()
    }

    pub fn entry(&self, filename: &str) -> Option<&Entry> {
        self.entries().find(|e| e.filename == filename)
    }

    pub fn entry_mut(&mut self, filename: &str) -> Option<&mut Entry> {
        self.lists_mut().flatten().find(|e| e.filename == filename)
    }

    /// The naming rule a list's images follow.
    pub fn naming(&self, id: &ListId) -> &str {
        match id {
            ListId::Sequence(name) => self
                .sequences
                .iter()
                .find(|s| &s.name == name)
                .and_then(|s| s.naming.as_deref())
                .unwrap_or(naming::DEFAULT_RULE),
            ListId::Inbox => naming::INBOX_RULE,
            ListId::Unplaced => naming::UNPLACED_RULE,
        }
    }

    /// Give a sequence its own naming rule, or `None` for the default.
    pub fn set_naming(
        &mut self,
        sequence: &str,
        rule: Option<&str>,
    ) -> Result<(), naming::RuleProblem> {
        let rule = rule.map(str::trim);
        if let Some(r) = rule {
            naming::check(r)?;
        }
        if let Some(s) = self.sequences.iter_mut().find(|s| s.name == sequence) {
            s.naming = rule
                .filter(|r| *r != naming::DEFAULT_RULE)
                .map(str::to_string);
        }
        Ok(())
    }

    /// The newest sequence, where new work usually goes.
    pub fn current(&self) -> Option<&str> {
        self.sequences.first().map(|s| s.name.as_str())
    }

    pub fn image_count(&self) -> usize {
        self.sequences
            .iter()
            .map(|s| s.entries.len())
            .sum::<usize>()
            + self.inbox.len()
            + self.unplaced.len()
    }

    // ----- changing things -----------------------------------------------

    /// Add a new image at position `at` of a list. Returns `false` (and does
    /// nothing) if the image is already in the library or the list is gone.
    pub fn insert(&mut self, to: &ListId, at: usize, entry: Entry) -> bool {
        if self.contains(&entry.filename) {
            return false;
        }
        let Some(list) = self.list_mut(to) else {
            return false;
        };
        let at = at.min(list.len());
        list.insert(at, entry);
        true
    }

    /// Insert one ordered drop in a single splice. The library wins over
    /// duplicates, then the first occurrence within this drop wins.
    pub fn insert_many(&mut self, to: &ListId, at: usize, mut entries: Vec<Entry>) -> usize {
        if entries.is_empty() || self.list(to).is_none() {
            return 0;
        }
        if entries.len() == 1 {
            return usize::from(self.insert(to, at, entries.pop().unwrap()));
        }
        let known: HashSet<_> = self.entries().map(|e| e.filename.as_str()).collect();
        let mut fresh = HashSet::with_capacity(entries.len());
        entries
            .retain(|e| !known.contains(e.filename.as_str()) && fresh.insert(e.filename.clone()));
        let count = entries.len();
        let list = self.list_mut(to).expect("checked above");
        let at = at.min(list.len());
        list.splice(at..at, entries);
        count
    }

    /// Move images (from wherever they are) to position `at` of a list,
    /// keeping the order given. `at` counts positions before the move.
    /// Returns how many moved.
    pub fn move_to(&mut self, filenames: &[String], to: &ListId, at: usize) -> usize {
        self.relocate(filenames, to, at, true)
    }

    /// Move images to the start of a page: the first of them lands at
    /// `page * PAGE_SIZE` of the list as it is afterwards, so they end up on
    /// that page even when they come from earlier in the same list.
    pub fn move_to_page(&mut self, filenames: &[String], to: &ListId, page: usize) -> usize {
        self.relocate(filenames, to, page.saturating_mul(PAGE_SIZE), false)
    }

    /// Take the images out, then put them in at `at`: a position counted
    /// before they were taken out (`counted_before`), or after.
    fn relocate(
        &mut self,
        filenames: &[String],
        to: &ListId,
        at: usize,
        counted_before: bool,
    ) -> usize {
        let Some(target) = self.list(to) else {
            return 0;
        };
        if filenames.is_empty() {
            return 0;
        }
        if let [one] = filenames {
            let Some((from, index)) = self.locate(one) else {
                return 0;
            };
            let at = at - usize::from(counted_before && &from == to && index < at);
            let entry = self.list_mut(&from).unwrap().remove(index);
            let list = self.list_mut(to).unwrap();
            list.insert(at.min(list.len()), entry);
            return 1;
        }
        // Compact each source only once. The requested order can differ
        // from both the source order and the order of the lists.
        let mut selected: HashMap<&str, Option<Entry>> =
            filenames.iter().map(|s| (s.as_str(), None)).collect();
        let at = if counted_before {
            at - target
                .iter()
                .take(at)
                .filter(|e| selected.contains_key(e.filename.as_str()))
                .count()
        } else {
            at
        };
        for list in self.lists_mut() {
            list.retain_mut(|e| {
                if let Some(slot) = selected.get_mut(e.filename.as_str()) {
                    *slot = Some(std::mem::take(e));
                    false
                } else {
                    true
                }
            });
        }
        let moving: Vec<_> = filenames
            .iter()
            .filter_map(|name| selected.remove(name.as_str()).flatten())
            .collect();
        let count = moving.len();
        let list = self.list_mut(to).expect("checked above");
        let at = at.min(list.len());
        list.splice(at..at, moving);
        count
    }

    /// Remove images from the library entirely. Returns how many.
    pub fn forget(&mut self, filenames: &[String]) -> usize {
        let mut remove: HashSet<_> = filenames.iter().map(String::as_str).collect();
        let count = remove.len();
        for list in self.lists_mut() {
            if remove.is_empty() {
                break;
            }
            list.retain(|e| !remove.remove(e.filename.as_str()));
        }
        count - remove.len()
    }

    /// Check a proposed sequence name. `renaming` is the sequence being
    /// renamed, which may keep its own name. Returns the tidied name.
    pub fn check_name(&self, name: &str, renaming: Option<&str>) -> Result<String, NameProblem> {
        let name = name.trim();
        if name.is_empty() {
            return Err(NameProblem::Empty);
        }
        if name.contains(['[', ']', '|', '\n', '\r']) {
            return Err(NameProblem::BadCharacter);
        }
        let taken = self
            .sequences
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(name) && Some(s.name.as_str()) != renaming);
        if taken {
            return Err(NameProblem::Taken(name.to_string()));
        }
        Ok(name.to_string())
    }

    pub fn add_sequence(&mut self, name: &str) -> Result<String, NameProblem> {
        let name = self.check_name(name, None)?;
        self.sequences.push(Sequence {
            name: name.clone(),
            entries: Vec::new(),
            naming: None,
        });
        self.sort();
        Ok(name)
    }

    pub fn rename_sequence(&mut self, old: &str, new: &str) -> Result<String, NameProblem> {
        let new = self.check_name(new, Some(old))?;
        if let Some(s) = self.sequences.iter_mut().find(|s| s.name == old) {
            s.name = new.clone();
        }
        self.sort();
        Ok(new)
    }

    /// Delete a sequence. Its images are kept, at the start of unplaced.
    pub fn delete_sequence(&mut self, name: &str) -> bool {
        let Some(i) = self.sequences.iter().position(|s| s.name == name) else {
            return false;
        };
        let s = self.sequences.remove(i);
        self.unplaced.splice(0..0, s.entries);
        true
    }

    /// A good name for the next sequence: this year, or the year after the
    /// newest sequence if that already exists.
    pub fn suggest_name(&self, this_year: i32) -> String {
        let newest = self
            .sequences
            .iter()
            .filter_map(|s| s.name.parse::<i32>().ok())
            .max();
        match newest {
            Some(n) if n >= this_year => (i64::from(n) + 1).to_string(),
            _ => this_year.to_string(),
        }
    }

    fn sort(&mut self) {
        self.sequences
            .sort_by(|a, b| newest_first(&a.name, &b.name));
    }
}

/// `[name]` → `Some("name")`. Entry lines always contain `|`, so they are
/// never mistaken for sections.
fn section_name(line: &str) -> Option<&str> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    (!inner.contains('|')).then(|| inner.trim())
}

/// Ordering of sequence names: names starting with a number (years) first,
/// largest first; then other names A–Z.
pub fn newest_first(a: &str, b: &str) -> Ordering {
    let starts_with_digit = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
    match (starts_with_digit(a), starts_with_digit(b)) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (true, true) => natural(b, a),
        (false, false) => natural(a, b),
    }
}

/// Compare strings with runs of digits compared as numbers ("9" < "10"),
/// ignoring letter case.
fn natural(a: &str, b: &str) -> Ordering {
    fn chunk(s: &str) -> (&str, &str) {
        let digits = s.starts_with(|c: char| c.is_ascii_digit());
        let end = s
            .find(|c: char| c.is_ascii_digit() != digits)
            .unwrap_or(s.len());
        s.split_at(end)
    }
    let is_num = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
    let (mut x, mut y) = (a, b);
    loop {
        match (x.is_empty(), y.is_empty()) {
            (true, true) => return a.cmp(b),
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
        let (cx, rx) = chunk(x);
        let (cy, ry) = chunk(y);
        let ord = match (is_num(cx), is_num(cy)) {
            (true, true) => {
                let (tx, ty) = (cx.trim_start_matches('0'), cy.trim_start_matches('0'));
                tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty))
            }
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => cx.to_lowercase().cmp(&cy.to_lowercase()),
        };
        if ord != Ordering::Equal {
            return ord;
        }
        (x, y) = (rx, ry);
    }
}

/// The calendar year (UTC) of a Unix timestamp. Front ends supply the clock;
/// this crate doesn't read it.
pub fn year_from_unix_seconds(secs: i64) -> i32 {
    // Howard Hinnant's days-to-civil algorithm.
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    year as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|e| e.filename.as_str()).collect()
    }

    fn seq(name: &str) -> ListId {
        ListId::Sequence(name.into())
    }

    const SAMPLE: &str = "\
# comment
loose.jpg | | |
[sequence 2025]
f.jpg | Figure | 2025 | charcoal
[Sequence 2026]
a.jpg | Harbour | 2024 | oil
b.jpg | | |
[sequence Drafts]
[inbox]
new.jpg | | |
[unplaced]
old.jpg | Study | 2019 |
";

    #[test]
    fn parses_sections_and_sorts_newest_first() {
        let lib = Library::parse(SAMPLE).unwrap();
        let order: Vec<_> = lib.sequences.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(order, ["2026", "2025", "Drafts"]);
        assert_eq!(names(lib.list(&seq("2026")).unwrap()), ["a.jpg", "b.jpg"]);
        assert_eq!(names(lib.list(&seq("Drafts")).unwrap()), Vec::<&str>::new());
        assert_eq!(names(&lib.inbox), ["loose.jpg", "new.jpg"]);
        assert_eq!(names(&lib.unplaced), ["old.jpg"]);
        assert_eq!(lib.current(), Some("2026"));
        assert_eq!(lib.image_count(), 6);
    }

    #[test]
    fn round_trip() {
        let lib = Library::parse(SAMPLE).unwrap();
        assert_eq!(Library::parse(&lib.to_text()).unwrap(), lib);
    }

    #[test]
    fn plain_manifest_is_an_inbox_and_stays_plain() {
        let text = "a.jpg | A | 2020 | ink\nb.jpg | | |\n";
        let lib = Library::parse(text).unwrap();
        assert_eq!(names(&lib.inbox), ["a.jpg", "b.jpg"]);
        let out = lib.to_text();
        assert!(!out.contains('['), "{out}");
        assert_eq!(Library::parse(&out).unwrap(), lib);
    }

    #[test]
    fn parse_errors() {
        let kind = |t: &str| Library::parse(t).unwrap_err();
        let e = kind("[sequence 1]\n[gallery]");
        assert_eq!(
            (e.line, e.kind),
            (2, ParseErrorKind::UnknownSection("gallery".into()))
        );
        assert_eq!(kind("[sequence]").kind, ParseErrorKind::MissingSequenceName);
        assert_eq!(
            kind("[sequence  ]").kind,
            ParseErrorKind::MissingSequenceName
        );
        assert_eq!(
            kind("[sequence 2026]\n[sequence 2026]").kind,
            ParseErrorKind::DuplicateSequence("2026".into())
        );
        let e = kind("a.jpg | | |\n[unplaced]\na.jpg | | |");
        assert_eq!(
            (e.line, e.kind),
            (3, ParseErrorKind::DuplicateImage("a.jpg".into()))
        );
        assert_eq!(
            kind("[inbox]\nbad line").kind,
            ParseErrorKind::FieldCount(1)
        );
    }

    #[test]
    fn naming_rules_live_with_their_sequence() {
        let text = "[sequence 2026]\n@naming {year}/{number}-{title}\na.jpg | | |\n[sequence 2025]\nb.jpg | | |\n";
        let mut lib = Library::parse(text).unwrap();
        assert_eq!(lib.naming(&seq("2026")), "{year}/{number}-{title}");
        assert_eq!(lib.naming(&seq("2025")), naming::DEFAULT_RULE);
        assert_eq!(lib.naming(&ListId::Inbox), naming::INBOX_RULE);
        // Saved and read back; renaming the sequence keeps its rule.
        assert_eq!(Library::parse(&lib.to_text()).unwrap(), lib);
        lib.rename_sequence("2026", "2026 spring").unwrap();
        assert_eq!(lib.naming(&seq("2026 spring")), "{year}/{number}-{title}");
        // Setting the default clears it; bad rules are refused.
        lib.set_naming("2026 spring", Some(naming::DEFAULT_RULE))
            .unwrap();
        assert_eq!(
            lib.sequences
                .iter()
                .find(|s| s.name == "2026 spring")
                .unwrap()
                .naming,
            None
        );
        assert!(lib.set_naming("2025", Some("{nope}")).is_err());
        assert!(!lib.to_text().contains("@naming"));
    }

    #[test]
    fn naming_errors() {
        let kind = |t: &str| Library::parse(t).unwrap_err().kind;
        assert_eq!(
            kind("@naming {title}"),
            ParseErrorKind::MisplacedDirective("naming".into())
        );
        assert_eq!(
            kind("[inbox]\n@naming {title}"),
            ParseErrorKind::MisplacedDirective("naming".into())
        );
        assert_eq!(
            kind("[sequence 1]\n@colour red"),
            ParseErrorKind::UnknownDirective("colour".into())
        );
        assert!(matches!(
            kind("[sequence 1]\n@naming {year}"),
            ParseErrorKind::BadRule(_)
        ));
        // A file name that starts with @ is still an image line.
        let lib = Library::parse("@home.jpg | | |").unwrap();
        assert_eq!(lib.inbox[0].filename, "@home.jpg");
    }

    #[test]
    fn ordered_drops_keep_original_labels_and_ignore_duplicates() {
        let mut lib = Library::parse(SAMPLE).unwrap();
        let batch = ["a.jpg", "one", "two", "one", "old.jpg", "three"].map(Entry::new);
        assert_eq!(lib.insert_many(&seq("2026"), 1, batch.into()), 3);
        assert_eq!(
            names(lib.list(&seq("2026")).unwrap()),
            ["a.jpg", "one", "two", "three", "b.jpg"]
        );
        assert_eq!(lib.entry("a.jpg").unwrap().title, "Harbour");
        assert_eq!(
            lib.insert_many(&seq("missing"), 0, vec![Entry::new("no")]),
            0
        );
        assert_eq!(
            lib.insert_many(&ListId::Inbox, usize::MAX, vec![Entry::new("four")]),
            1
        );
        assert_eq!(names(&lib.inbox), ["loose.jpg", "new.jpg", "four"]);
    }

    #[test]
    fn moving_between_lists_keeps_requested_order_across_the_drop_point() {
        let mut lib = Library::parse(SAMPLE).unwrap();
        let selection =
            ["b.jpg", "old.jpg", "a.jpg", "b.jpg", "gone", "loose.jpg"].map(String::from);
        assert_eq!(lib.move_to(&selection, &seq("2026"), 1), 4);
        assert_eq!(
            names(lib.list(&seq("2026")).unwrap()),
            ["b.jpg", "old.jpg", "a.jpg", "loose.jpg"]
        );
        assert_eq!(lib.entry("old.jpg").unwrap().title, "Study");
        assert_eq!(lib.forget(&selection), 4);
        assert_eq!(lib.forget(&selection), 0);
        assert_eq!(names(&lib.inbox), ["new.jpg"]);
        assert_eq!(lib.image_count(), 2);
    }

    #[test]
    fn insert_and_move() {
        let mut lib =
            Library::parse("[sequence 1]\na | | |\nb | | |\nc | | |\nd | | |\ne | | |").unwrap();
        // Within a list: move b and d to just before e.
        let n = lib.move_to(&["b".into(), "d".into()], &seq("1"), 4);
        assert_eq!(n, 2);
        assert_eq!(
            names(lib.list(&seq("1")).unwrap()),
            ["a", "c", "b", "d", "e"]
        );

        // Into another list, newest first.
        lib.inbox.push(Entry::new("x"));
        assert!(
            !lib.insert(&ListId::Inbox, 0, Entry::new("a")),
            "already in library"
        );
        assert!(lib.insert(&ListId::Inbox, 0, Entry::new("y")));
        lib.move_to(&["a".into(), "e".into()], &ListId::Inbox, 0);
        assert_eq!(names(&lib.inbox), ["a", "e", "y", "x"]);
        assert_eq!(names(lib.list(&seq("1")).unwrap()), ["c", "b", "d"]);

        // Unknown targets and images are ignored.
        assert_eq!(lib.move_to(&["c".into()], &seq("nope"), 0), 0);
        assert_eq!(lib.move_to(&["zzz".into()], &ListId::Inbox, 0), 0);
        assert_eq!(lib.locate("c"), Some((seq("1"), 0)));

        assert_eq!(lib.forget(&["b".into(), "zzz".into()]), 1);
        assert!(!lib.contains("b"));
    }

    #[test]
    fn sequences_add_rename_delete() {
        let mut lib = Library::default();
        assert_eq!(lib.add_sequence(" 2025 "), Ok("2025".into()));
        assert_eq!(lib.add_sequence("2026"), Ok("2026".into()));
        assert_eq!(lib.add_sequence("drafts"), Ok("drafts".into()));
        assert_eq!(
            lib.add_sequence("2026"),
            Err(NameProblem::Taken("2026".into()))
        );
        assert_eq!(
            lib.add_sequence("DRAFTS"),
            Err(NameProblem::Taken("DRAFTS".into()))
        );
        assert_eq!(lib.add_sequence("  "), Err(NameProblem::Empty));
        assert_eq!(lib.add_sequence("a|b"), Err(NameProblem::BadCharacter));
        let order: Vec<_> = lib.sequences.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(order, ["2026", "2025", "drafts"]);

        assert_eq!(lib.rename_sequence("drafts", "Drafts"), Ok("Drafts".into()));
        assert_eq!(
            lib.rename_sequence("2025", "2026"),
            Err(NameProblem::Taken("2026".into()))
        );
        assert_eq!(lib.rename_sequence("2025", "2027"), Ok("2027".into()));
        assert_eq!(lib.current(), Some("2027"));

        lib.insert(&seq("2026"), 0, Entry::new("p"));
        lib.insert(&seq("2026"), 1, Entry::new("q"));
        lib.unplaced.push(Entry::new("r"));
        assert!(lib.delete_sequence("2026"));
        assert!(!lib.delete_sequence("2026"));
        assert_eq!(names(&lib.unplaced), ["p", "q", "r"]);
    }

    #[test]
    fn suggested_names() {
        let mut lib = Library::default();
        assert_eq!(lib.suggest_name(2026), "2026");
        lib.add_sequence("2024").unwrap();
        assert_eq!(lib.suggest_name(2026), "2026");
        lib.add_sequence("2026").unwrap();
        assert_eq!(lib.suggest_name(2026), "2027");
    }

    #[test]
    fn natural_newest_first_order() {
        let mut v = vec!["2", "Zines", "10", "2026", "archive", "2025b", "2025"];
        v.sort_by(|a, b| newest_first(a, b));
        assert_eq!(v, ["2026", "2025b", "2025", "10", "2", "archive", "Zines"]);
    }

    #[test]
    fn years_from_timestamps() {
        assert_eq!(year_from_unix_seconds(0), 1970);
        assert_eq!(year_from_unix_seconds(-1), 1969);
        assert_eq!(year_from_unix_seconds(951_782_400), 2000); // 2000-02-29
        assert_eq!(year_from_unix_seconds(1_767_225_599), 2025); // last second of 2025
        assert_eq!(year_from_unix_seconds(1_767_225_600), 2026); // 2026-01-01
    }

    #[test]
    fn file_names_starting_with_a_hash_survive_saving() {
        let mut lib = Library::default();
        let id = ListId::Sequence(lib.add_sequence("2026").unwrap());
        let first = Entry {
            title: "Harbour".into(),
            year: Some(2024),
            material: "oil".into(),
            ..Entry::new("#12 harbour.jpg")
        };
        lib.insert(&id, 0, first);
        lib.insert(&id, 1, Entry::new("b.jpg"));
        let text = lib.to_text();
        assert!(
            text.contains("\\#12 harbour.jpg | Harbour | 2024 | oil"),
            "{text}"
        );
        assert_eq!(Library::parse(&text).unwrap(), lib);
        // A line starting with # is still a comment.
        let notes = Library::parse("# a note\n[inbox]\n# another\n").unwrap();
        assert_eq!(notes.image_count(), 0);
    }

    #[test]
    fn section_names_in_any_script_give_an_error_not_a_crash() {
        let e = Library::parse("[Ελλάδα]\na.jpg | | |").unwrap_err();
        assert!(matches!(e.kind, ParseErrorKind::UnknownSection(_)), "{e}");
        let lib = Library::parse("[sequence Ελλάδα]\na.jpg | | |\n").unwrap();
        assert_eq!(lib.sequences[0].name, "Ελλάδα");
    }

    #[test]
    fn move_to_page_lands_on_that_page() {
        let mut lib = Library::default();
        let id = ListId::Sequence(lib.add_sequence("2026").unwrap());
        for i in 0..200 {
            lib.insert(&id, i, Entry::new(format!("{i:03}")));
        }
        let first_ten: Vec<String> = (0..10).map(|i| format!("{i:03}")).collect();
        // Page 1 to page 2: the first of them starts page 2.
        assert_eq!(lib.move_to_page(&first_ten, &id, 1), 10);
        assert_eq!(lib.locate("000"), Some((id.clone(), PAGE_SIZE)));
        assert_eq!(lib.locate("009"), Some((id.clone(), PAGE_SIZE + 9)));
        // On to page 3, then back to page 1, in their order.
        lib.move_to_page(&first_ten, &id, 2);
        assert_eq!(lib.locate("000"), Some((id.clone(), 2 * PAGE_SIZE)));
        lib.move_to_page(&first_ten, &id, 0);
        assert_eq!(lib.locate("000"), Some((id.clone(), 0)));
        assert_eq!(lib.locate("009"), Some((id.clone(), 9)));
        // Past the end: they go last.
        lib.move_to_page(&first_ten, &id, 9);
        assert_eq!(lib.locate("009"), Some((id.clone(), 199)));
        // From another list, the same.
        lib.insert(&ListId::Inbox, 0, Entry::new("new"));
        lib.move_to_page(&["new".to_string()], &id, 1);
        assert_eq!(lib.locate("new"), Some((id.clone(), PAGE_SIZE)));
        assert_eq!(lib.image_count(), 201);
    }
}
