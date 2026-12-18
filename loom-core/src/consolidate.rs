//! Planning a consolidated library.
//!
//! Consolidating gathers every image into one library folder:
//!
//! ```text
//! library.loom                      the sequences, inbox and unplaced
//! masters/2026/harbour-at-dawn.jpg  exact copies of the originals, with
//! masters/inbox/img-0042.jpg        stable names from each naming rule
//! web/2026/001.jpg                  made from the masters for the site,
//! web/2026/thumbs/001.jpg           numbered in sequence order
//! ```
//!
//! Master names follow each sequence's naming rule (see [`crate::naming`])
//! and never depend on order; images in the Inbox and Unplaced keep their own
//! names. Web images are numbered, so they always match the current order.
//! This module only decides the names. Copying, renaming and image work
//! happen in the front ends. Originals outside the library are never moved,
//! renamed or deleted.

use crate::library::{Library, ListId};
use crate::manifest::Entry;
use crate::naming::{self, Facts};
use crate::photo::WebFormat;
use std::collections::{HashMap, HashSet};

pub use crate::naming::{extension, file_stem, slug};

pub const MASTERS: &str = "masters";
pub const WEB: &str = "web";

/// One master copy to make: from the image's current location (as stored in
/// the library, relative to the library folder or absolute) to its new
/// place inside the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MasterCopy {
    pub from: String,
    pub to: String,
}

/// One pair of web images to make for an image on a sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebImage {
    /// The image as named in the library before consolidating.
    pub image: String,
    pub full: String,
    pub thumb: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// Images to copy in, in library order.
    pub copies: Vec<MasterCopy>,
    /// Images already in `masters/`, left as they are.
    pub kept: Vec<String>,
    /// Web images for every image on a sequence, in sequence order.
    pub web: Vec<WebImage>,
}

/// True for images already filed inside the library's masters folder.
pub fn is_master(path: &str) -> bool {
    path.strip_prefix("masters/").is_some_and(|relative| {
        relative
            .split(['/', '\\'])
            .all(|part| !matches!(part, "" | "." | ".."))
    })
}

/// The name a list goes by in file names.
fn list_name(id: &ListId) -> &str {
    match id {
        ListId::Sequence(name) => name,
        ListId::Inbox => "inbox",
        ListId::Unplaced => "unplaced",
    }
}

/// The name an image gets under its list's rule (no extension, no folder
/// prefix).
fn rule_name(lib: &Library, id: &ListId, entries: &[Entry], i: usize) -> String {
    naming::render(
        lib.naming(id),
        &Facts {
            sequence: list_name(id),
            number: i + 1,
            count: entries.len(),
            entry: &entries[i],
        },
    )
}

/// Decide where everything goes.
pub fn plan(lib: &Library) -> Plan {
    plan_with_format(lib, WebFormat::default())
}

/// Output format only affects the numbered web copies. The master always
/// keeps the original format and bytes.
pub fn plan_with_format(lib: &Library, format: WebFormat) -> Plan {
    let mut plan = Plan::default();
    let mut names = Names::default();

    // Keep existing masters first, so new copies never take their names.
    for (_, entries) in lib.lists() {
        for e in entries.iter().filter(|e| is_master(&e.filename)) {
            names.reserve(&e.filename);
            plan.kept.push(e.filename.clone());
        }
    }
    for (id, entries) in lib.lists() {
        for (i, e) in entries.iter().enumerate() {
            if is_master(&e.filename) {
                continue;
            }
            let base = format!("{MASTERS}/{}", rule_name(lib, &id, entries, i));
            let to = names.allocate(&base, &extension(&e.filename));
            plan.copies.push(MasterCopy {
                from: e.filename.clone(),
                to,
            });
        }
    }

    plan.web = web_images(lib, format);
    plan
}

/// Include only pictures in sequences, in order, with one folder per sequence.
pub fn web_images(lib: &Library, format: WebFormat) -> Vec<WebImage> {
    let mut images = Vec::new();
    let ext = format.extension();
    let mut folders = Names::default();
    for s in &lib.sequences {
        let folder = folders.allocate(&folder_name(&s.name), "");
        for (i, e) in s.entries.iter().enumerate() {
            let number = web_number(i + 1, s.entries.len());
            images.push(WebImage {
                image: e.filename.clone(),
                full: format!("{WEB}/{folder}/{number}.{ext}"),
                thumb: format!("{WEB}/{folder}/thumbs/{number}.{ext}"),
            });
        }
    }
    images
}

/// A web image's number: `001`, `002`… (wider for sequences over 999).
pub fn web_number(number: usize, count: usize) -> String {
    let width = (count.checked_ilog10().unwrap_or(0) as usize + 1).max(3);
    format!("{number:0width$}")
}

/// Where a sequence's web images go: `2026/001.jpg` (inside `web/`).
pub fn web_name(sequence: &str, number: usize, count: usize) -> String {
    web_name_in(sequence, number, count, WebFormat::default())
}

pub fn web_name_in(sequence: &str, number: usize, count: usize, format: WebFormat) -> String {
    let folder = folder_name(sequence);
    format!(
        "{folder}/{}.{}",
        web_number(number, count),
        format.extension()
    )
}

fn folder_name(sequence: &str) -> String {
    let base = naming::slug(sequence);
    if base.is_empty() {
        "sequence".to_string()
    } else {
        base
    }
}

/// Renaming one sequence's masters to follow its rule: `(old, new)` for each
/// image already in the library's masters folder whose name changes. Names
/// that already fit the rule are kept, so running it again (after
/// reordering, say) changes nothing. Images not in the library yet are named
/// by the rule when they're consolidated.
pub fn rename_plan(lib: &Library, sequence: &str) -> Vec<(String, String)> {
    let id = ListId::Sequence(sequence.to_string());
    let Some(entries) = lib.list(&id) else {
        return Vec::new();
    };
    // Names that other images keep.
    let mut names = Names::default();
    names.used.extend(
        lib.lists()
            .filter(|(other, _)| *other != id)
            .flat_map(|(_, l)| l.iter())
            .filter(|e| is_master(&e.filename))
            .map(|e| e.filename.to_lowercase()),
    );
    let wanted: Vec<Option<(String, String)>> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            is_master(&e.filename).then(|| {
                let base = format!("{MASTERS}/{}", rule_name(lib, &id, entries, i));
                (base, extension(&e.filename))
            })
        })
        .collect();
    // First keep every name that already fits ("title.jpg", "title-2.jpg").
    let mut keep = vec![false; entries.len()];
    for (i, e) in entries.iter().enumerate() {
        if let Some((base, ext)) = &wanted[i] {
            keep[i] = fits(&e.filename, base, ext) && names.reserve(&e.filename);
        }
    }
    // Then name the rest.
    let mut out = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        if let (Some((base, ext)), false) = (&wanted[i], keep[i]) {
            let new = names.allocate(base, ext);
            if new != e.filename {
                out.push((e.filename.clone(), new));
            }
        }
    }
    out
}

/// Does `name` already follow `base.ext`, or `base-N.ext`?
fn fits(name: &str, base: &str, ext: &str) -> bool {
    let name = name.to_lowercase();
    let end = if ext.is_empty() {
        String::new()
    } else {
        format!(".{}", ext.to_lowercase())
    };
    let Some(stem) = name.strip_suffix(&end) else {
        return false;
    };
    let base = base.to_lowercase();
    stem == base
        || stem
            .strip_prefix(&base)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// What a rule would name the first `limit` images of a sequence, for a
/// preview (with extensions, without the masters folder).
pub fn preview(lib: &Library, sequence: &str, rule: &str, limit: usize) -> Vec<(usize, String)> {
    let id = ListId::Sequence(sequence.to_string());
    let entries = lib.list(&id).unwrap_or(&[]);
    entries
        .iter()
        .take(limit)
        .enumerate()
        .map(|(i, e)| {
            let stem = naming::render(
                rule,
                &Facts {
                    sequence,
                    number: i + 1,
                    count: entries.len(),
                    entry: e,
                },
            );
            let ext = extension(&e.filename);
            let dot = if ext.is_empty() { "" } else { "." };
            (i, format!("{stem}{dot}{ext}"))
        })
        .collect()
}

/// The library with images renamed (old name → new name). Images not in
/// `renames` keep their names.
pub fn renamed(lib: &Library, renames: &HashMap<String, String>) -> Library {
    let mut out = lib.clone();
    let fix = |entries: &mut Vec<Entry>| {
        for e in entries {
            if let Some(new) = renames.get(&e.filename) {
                e.filename = new.clone();
            }
        }
    };
    for s in &mut out.sequences {
        fix(&mut s.entries);
    }
    fix(&mut out.inbox);
    fix(&mut out.unplaced);
    out
}

/// Reservations only grow within a plan. A shared title can resume at the
/// next suffix, while a literal title such as “Study 3” still owns its name.
#[derive(Default)]
struct Names {
    used: HashSet<String>,
    next: HashMap<String, usize>,
}

impl Names {
    fn reserve(&mut self, name: &str) -> bool {
        self.used.insert(name.to_lowercase())
    }

    fn allocate(&mut self, base: &str, ext: &str) -> String {
        let dot = if ext.is_empty() { "" } else { "." };
        let first = format!("{base}{dot}{ext}");
        if self.reserve(&first) {
            return first;
        }
        let n = self.next.entry(first.to_lowercase()).or_insert(2);
        loop {
            let candidate = format!("{base}-{n}{dot}{ext}");
            *n += 1;
            if self.used.insert(candidate.to_lowercase()) {
                return candidate;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(filename: &str, title: &str, year: Option<i32>) -> Entry {
        Entry {
            filename: filename.into(),
            title: title.into(),
            year,
            material: String::new(),
            copies: vec![],
        }
    }

    fn library() -> Library {
        let mut lib = Library::default();
        lib.add_sequence("2026").unwrap();
        lib.add_sequence("2025").unwrap();
        let s = &mut lib.sequences[0].entries; // 2026
        s.push(e(
            "/Volumes/Old drive/IMG_1.JPG",
            "Harbour at dawn",
            Some(2024),
        ));
        s.push(e("scans/harbour.jpeg", "Harbour at Dawn", Some(2024)));
        s.push(e("C:\\Phone\\IMG_2.png", "", None));
        lib.sequences[1].entries.push(e("old.tif", "Old", None));
        lib.inbox.push(e("/Downloads/IMG_0042.jpeg", "", None));
        lib
    }

    #[test]
    fn repeated_titles_fill_only_free_suffixes_per_format() {
        let mut names = Names::default();
        names.reserve("STUDY-3.JPG");
        assert_eq!(names.allocate("study", "jpg"), "study.jpg");
        assert_eq!(names.allocate("Study", "jpg"), "Study-2.jpg");
        assert_eq!(names.allocate("study", "jpg"), "study-4.jpg");
        assert_eq!(names.allocate("study-4", "jpg"), "study-4-2.jpg");
        assert_eq!(names.allocate("study", "png"), "study.png");
        assert_eq!(names.allocate("study", "png"), "study-2.png");
        names.reserve("study-5.jpg");
        assert_eq!(names.allocate("study", "jpg"), "study-6.jpg");
    }

    #[test]
    fn an_outside_path_is_never_used_as_a_master_destination() {
        assert!(!is_master("masters/../../drafts/original.jpg"));
        assert!(!is_master("masters/"));
        assert!(is_master("masters/2026/one..two.jpg"));
        let mut lib = Library::default();
        lib.inbox
            .push(Entry::new("masters/../../drafts/original.jpg"));
        let p = plan(&lib);
        assert!(p.kept.is_empty());
        assert_eq!(p.copies[0].to, "masters/inbox/original.jpg");
    }

    #[test]
    fn masters_follow_the_naming_rules() {
        let p = plan(&library());
        let to: Vec<&str> = p.copies.iter().map(|c| c.to.as_str()).collect();
        assert_eq!(
            to,
            [
                "masters/2026/harbour-at-dawn.jpg",
                "masters/2026/harbour-at-dawn-2.jpg",
                "masters/2026/img-2.png",
                "masters/2025/old.tif",
                "masters/inbox/img-0042.jpg",
            ]
        );
        assert_eq!(p.copies[0].from, "/Volumes/Old drive/IMG_1.JPG");
    }

    #[test]
    fn existing_masters_keep_their_names_and_are_never_taken() {
        let mut lib = library();
        lib.set_naming("2026", Some("{title}")).unwrap();
        lib.unplaced
            .push(e("masters/harbour-at-dawn.jpg", "Kept", None));
        let p = plan(&lib);
        assert_eq!(p.kept, ["masters/harbour-at-dawn.jpg"]);
        let to: Vec<&str> = p.copies.iter().take(2).map(|c| c.to.as_str()).collect();
        assert_eq!(
            to,
            [
                "masters/harbour-at-dawn-2.jpg",
                "masters/harbour-at-dawn-3.jpg"
            ]
        );
    }

    #[test]
    fn website_extension_never_changes_masters_or_includes_the_inbox() {
        let mut lib = library();
        lib.sequences[0].entries[0].filename = "studio/print.jpegxl".into();
        let original = plan(&lib);
        assert!(original.copies[0].to.ends_with(".jxl"));
        for format in WebFormat::ALL {
            let planned = plan_with_format(&lib, format);
            assert_eq!(planned.copies, original.copies);
            assert_eq!(planned.web.len(), 4);
            let name = web_name_in("2026", 1, 3, format);
            assert_eq!(planned.web[0].full, format!("web/{name}"));
            assert_eq!(
                planned.web[0].thumb,
                format!("web/2026/thumbs/001.{}", format.extension())
            );
            assert!(planned.web.iter().all(|w| !w.image.contains("0042")));
        }
    }

    #[test]
    fn web_images_are_numbered_in_sequence_order() {
        let mut lib = library();
        let p = plan(&lib);
        let full: Vec<&str> = p.web.iter().map(|w| w.full.as_str()).collect();
        assert_eq!(
            full,
            [
                "web/2026/001.jpg",
                "web/2026/002.jpg",
                "web/2026/003.jpg",
                "web/2025/001.jpg"
            ]
        );
        assert_eq!(p.web[0].thumb, "web/2026/thumbs/001.jpg");
        assert_eq!(p.web[0].image, "/Volumes/Old drive/IMG_1.JPG");
        // Inbox images aren't published.
        assert!(p.web.iter().all(|w| !w.image.contains("0042")));
        // Master rules don't change web names.
        lib.set_naming("2026", Some("{year}/{title}")).unwrap();
        assert_eq!(plan(&lib).web[0].full, "web/2026/001.jpg");
        // Sequences whose names make the same folder are kept apart.
        lib.add_sequence("Spring!").unwrap();
        lib.add_sequence("Spring?").unwrap();
        lib.sequences
            .iter_mut()
            .filter(|s| s.name.starts_with("Spring"))
            .for_each(|s| {
                s.entries
                    .push(e(&format!("{}.jpg", s.name.len()), "", None))
            });
        let folders: Vec<String> = plan(&lib)
            .web
            .iter()
            .filter(|w| w.full.contains("spring"))
            .map(|w| w.full.clone())
            .collect();
        assert_eq!(folders.len(), 2);
        assert_ne!(folders[0], folders[1]);
        assert_eq!(web_name("2026", 7, 12), "2026/007.jpg");
        assert_eq!(web_number(7, 1500), "0007");
    }

    #[test]
    fn renaming_masters_in_place_is_stable() {
        let mut lib = Library::default();
        lib.add_sequence("2026").unwrap();
        let s = &mut lib.sequences[0].entries;
        s.push(e("masters/2026/002-b.jpg", "B", None));
        s.push(e("masters/2026/001-a.jpg", "A", None));
        s.push(e("/elsewhere/c.jpg", "C", None));
        // Old numbered names become stable ones; the outside image isn't
        // touched here (Consolidate copies it in).
        let first = rename_plan(&lib, "2026");
        assert_eq!(
            first,
            [
                (
                    "masters/2026/002-b.jpg".to_string(),
                    "masters/2026/b.jpg".to_string()
                ),
                (
                    "masters/2026/001-a.jpg".to_string(),
                    "masters/2026/a.jpg".to_string()
                ),
            ]
        );
        let mut lib = renamed(&lib, &first.into_iter().collect());
        // Reordering changes nothing.
        lib.sequences[0].entries.swap(0, 1);
        assert!(rename_plan(&lib, "2026").is_empty());
        // Neither do two works with the same title, whichever comes first.
        let s = &mut lib.sequences[0].entries;
        s.push(e("masters/2026/study-2.jpg", "Study", None));
        s.push(e("masters/2026/study.jpg", "Study", None));
        assert!(rename_plan(&lib, "2026").is_empty());
        // A changed title is renamed to match.
        lib.sequences[0].entries[0].title = "Apple".into();
        assert_eq!(
            rename_plan(&lib, "2026"),
            [(
                "masters/2026/a.jpg".to_string(),
                "masters/2026/apple.jpg".to_string()
            )]
        );
        assert!(rename_plan(&lib, "nope").is_empty());
    }

    #[test]
    fn previews() {
        let lib = library();
        let names: Vec<String> = preview(&lib, "2026", "{year}/{title}", 2)
            .into_iter()
            .map(|(_, n)| n)
            .collect();
        assert_eq!(
            names,
            ["2024/harbour-at-dawn.jpg", "2024/harbour-at-dawn.jpg"]
        );
    }

    #[test]
    fn renaming_the_library() {
        let mut lib = Library::default();
        lib.add_sequence("2026").unwrap();
        lib.sequences[0]
            .entries
            .push(e("/x/a.jpg", "A", Some(2026)));
        lib.unplaced.push(e("/x/b.jpg", "B", None));
        let renames = HashMap::from([("/x/a.jpg".to_string(), "masters/2026/a.jpg".to_string())]);
        let out = renamed(&lib, &renames);
        assert_eq!(out.sequences[0].entries[0].filename, "masters/2026/a.jpg");
        assert_eq!(out.sequences[0].entries[0].title, "A");
        assert_eq!(out.unplaced[0].filename, "/x/b.jpg");
    }
}
