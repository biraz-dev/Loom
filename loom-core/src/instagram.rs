//! An Instagram plan is a second ordering of references, never a library list.
//! The release queue reads first to last. The profile reads newest first.
//! Current work and pinned references must never enter a scheduler export.

mod marquee;
pub use marquee::{CELLS, Cover, Design, Frame, Marquee, SIDE, Tile};

use crate::manifest::{escape, split_fields};
use crate::move_item;
use std::collections::{HashMap, HashSet};

pub const FILE: &str = "instagram.loom";
/// Instagram supports 20 in the app. The optional scheduler accepts ten.
pub const MAX_SLIDES: usize = 20;
pub const TRYPOST_SLIDES: usize = 10;
pub const MAX_PINS: usize = 3;
/// TryPost's schedule cutoff is 2038-01-19 00:00:00 UTC, exclusive.
pub const SCHEDULE_CUTOFF: i64 = 2_147_472_000;

pub fn valid_username(handle: &str) -> bool {
    !handle.is_empty()
        && handle.len() <= 30
        && !handle.starts_with('.')
        && !handle.ends_with('.')
        && !handle.contains("..")
        && handle
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
}

/// A photo, a swipeable group of photos, or a video with an optional cover image.
/// The key stays unchanged when the library renames its masters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Post {
    pub id: u64,
    pub pictures: Vec<String>,
    pub video: Option<String>,
    /// Position in the available crop range, 0–100 on each axis.
    pub focus: [u8; 2],
    pub ai_label: bool,
    pub tile: Option<Tile>,
    /// An individual Reel can come off the main grid without its neighbours.
    pub reel_cell: Option<(Frame, u8)>,
    pub reels_only: bool,
}

impl Post {
    pub fn cover(&self) -> &str {
        // A Reel without a custom cover uses its local video frame for previews.
        self.pictures
            .first()
            .map(String::as_str)
            .or(self.video.as_deref())
            .unwrap_or_default()
    }

    pub fn kind(&self) -> &'static str {
        if self.video.is_some() {
            "Reel"
        } else if self.pictures.len() > 1 {
            "Carousel"
        } else {
            "Photo"
        }
    }

    pub fn media_type(&self) -> &'static str {
        if self.video.is_some() {
            "instagram_reel"
        } else {
            "instagram_feed"
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Queue,
    Current,
    Pins,
}

impl Section {
    pub const ALL: [Self; 3] = [Self::Queue, Self::Current, Self::Pins];
    pub fn name(self) -> &'static str {
        match self {
            Self::Queue => "queue",
            Self::Current => "current",
            Self::Pins => "pinned",
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Profile {
    pub username: String,
    pub name: String,
    pub bio: String,
    pub website: String,
    pub avatar: String,
    pub followers: String,
    pub following: String,
}

/// A circular Story Highlight is independent of pinned posts, Reels and
/// carousel slides. These are private preview labels or cover references.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Highlight {
    pub letter: String,
    pub title: String,
    pub cover: String,
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Plan {
    pub highlights: Vec<Highlight>,
    pub profile: Profile,
    pub tags: String,
    pub new_reels_only: bool,
    /// Last cover crop in the studio. It is never a publishable post.
    pub poster: Option<(String, Frame)>,
    /// The first calendar day to consider, in the operator's time zone.
    pub start: String,
    /// Monday first. An empty string means skip the day.
    pub times: [String; 7],
    last_id: u64,
    queue: Vec<Post>,
    current: Vec<Post>,
    pins: Vec<Post>,
}

impl Plan {
    pub fn posts(&self, section: Section) -> &[Post] {
        match section {
            Section::Queue => &self.queue,
            Section::Current => &self.current,
            Section::Pins => &self.pins,
        }
    }

    fn posts_mut(&mut self, section: Section) -> &mut Vec<Post> {
        match section {
            Section::Queue => &mut self.queue,
            Section::Current => &mut self.current,
            Section::Pins => &mut self.pins,
        }
    }

    pub fn queue(&self) -> &[Post] {
        &self.queue
    }

    /// The same iterator drives thumbnails, full-screen browsing and counts.
    pub fn profile_at(&self, releases: usize) -> impl Iterator<Item = &Post> {
        self.pins
            .iter()
            .chain(self.queue.iter().take(releases).rev())
            .chain(&self.current)
    }

    pub fn locate(&self, id: u64) -> Option<(Section, usize)> {
        Section::ALL.into_iter().find_map(|s| {
            self.posts(s)
                .iter()
                .position(|post| post.id == id)
                .map(|i| (s, i))
        })
    }

    pub fn get(&self, id: u64) -> Option<&Post> {
        let (section, index) = self.locate(id)?;
        self.posts(section).get(index)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Post> {
        let (section, index) = self.locate(id)?;
        self.posts_mut(section).get_mut(index)
    }

    /// Assign a selection in the order in which the artist wants to see it.
    /// The bottom right image is released first. Dropping the same files
    /// again (e.g. reconnecting a browser session) doesn't make new posts.
    pub fn assign(&mut self, names: &[String], section: Section) -> usize {
        if section == Section::Pins {
            return 0;
        }
        let mut used: HashSet<String> = self
            .profile_at(usize::MAX)
            .filter(|p| p.video.is_none())
            .flat_map(|p| p.pictures.iter().cloned())
            .collect();
        let mut added = Vec::new();
        for name in names {
            if valid_file(name) && used.insert(name.clone()) {
                added.push(self.new_post(vec![name.clone()], None));
            }
        }
        let n = added.len();
        if section == Section::Queue {
            self.queue.extend(added.into_iter().rev());
        } else {
            self.current.splice(0..0, added);
        }
        n
    }

    fn new_post(&mut self, pictures: Vec<String>, video: Option<String>) -> Post {
        self.last_id += 1;
        Post {
            id: self.last_id,
            pictures,
            reels_only: video.is_some() && self.new_reels_only,
            tile: None,
            reel_cell: None,
            video,
            focus: [50; 2],
            ai_label: false,
        }
    }

    pub fn add_carousel(&mut self, pictures: &[String]) -> Result<u64, String> {
        if !(2..=MAX_SLIDES).contains(&pictures.len()) {
            return Err(format!("Choose 2 to {MAX_SLIDES} pictures for a carousel."));
        }
        if pictures.iter().any(|n| !valid_file(n))
            || pictures.iter().collect::<HashSet<_>>().len() != pictures.len()
        {
            return Err("Choose distinct pictures.".into());
        }
        if self
            .profile_at(usize::MAX)
            .any(|p| p.video.is_none() && p.pictures == pictures)
        {
            return Err("That carousel is already in this plan.".into());
        }
        let p = self.new_post(pictures.to_vec(), None);
        let id = p.id;
        self.queue.push(p);
        Ok(id)
    }

    /// A cover can be shared with a different post. The actual outgoing
    /// media is the MP4/MOV, not a photo post of its cover.
    pub fn add_reel(&mut self, cover: &str, video: &str) -> Result<u64, String> {
        self.add_video(video, Some(cover))
    }

    /// With no custom cover, the movie is the only file sent to the scheduler.
    pub fn add_video(&mut self, video: &str, cover: Option<&str>) -> Result<u64, String> {
        if cover.is_some_and(|c| !valid_file(c)) || !valid_video(video) {
            return Err("Choose a finished MP4 or MOV and an optional cover photo.".into());
        }
        if self
            .profile_at(usize::MAX)
            .any(|p| p.video.as_deref() == Some(video))
        {
            return Err("This video is already in the plan.".into());
        }
        let p = self.new_post(
            cover.into_iter().map(String::from).collect(),
            Some(video.into()),
        );
        let id = p.id;
        self.queue.push(p);
        Ok(id)
    }

    pub fn remove(&mut self, id: u64) -> Option<Post> {
        let (section, index) = self.locate(id)?;
        if self.posts(section)[index].tile.is_some() {
            return None;
        }
        Some(self.posts_mut(section).remove(index))
    }

    /// Move one item within its list. Dropping across the live/planned
    /// boundary would silently change the publication set, so refuse it.
    pub fn move_to(&mut self, from: u64, target: u64) -> bool {
        let (Some((a, i)), Some((b, j))) = (self.locate(from), self.locate(target)) else {
            return false;
        };
        let linked =
            |post: &Post| post.tile.is_some() || (a == Section::Queue && post.reel_cell.is_some());
        if a != b || i == j || linked(&self.posts(a)[i]) || linked(&self.posts(b)[j]) {
            return false;
        }
        move_item(self.posts_mut(a), i, j);
        true
    }

    pub fn transfer(&mut self, id: u64, section: Section) -> Result<(), String> {
        if self.locate(id).map(|p| p.0) == Some(section) {
            return Ok(());
        }
        if let Some(tile) = self.get(id).and_then(|p| p.tile.as_ref()) {
            return self.transfer_marquee(tile.group, section);
        }
        if section == Section::Queue && self.get(id).is_some_and(|p| p.reel_cell.is_some()) {
            return Err(
                "This film is already on the profile. Open it to change its grid visibility."
                    .into(),
            );
        }
        if section == Section::Pins && self.pins.len() >= MAX_PINS {
            return Err("Unpin a post first. There are three pin positions.".into());
        }
        let mut post = self
            .remove(id)
            .ok_or("This post is no longer in the plan.")?;
        match section {
            Section::Queue => self.queue.push(post),
            Section::Current => self.current.insert(0, post),
            Section::Pins => {
                post.reels_only = false;
                self.pins.push(post)
            }
        }
        Ok(())
    }

    pub fn follow(&mut self, renames: &HashMap<String, String>) -> bool {
        let mut changed = false;
        let mut update = |name: &mut String| {
            if let Some(new) = renames.get(name)
                && new != name
            {
                name.clone_from(new);
                changed = true;
            }
        };
        update(&mut self.profile.avatar);
        for h in &mut self.highlights {
            update(&mut h.cover)
        }
        if let Some((file, _)) = &mut self.poster {
            update(file)
        }
        for section in Section::ALL {
            for post in self.posts_mut(section) {
                for name in &mut post.pictures {
                    update(name)
                }
                if let Some(video) = &mut post.video {
                    update(video)
                }
            }
        }
        changed
    }
}

/// Keep formatting out of the editable tags and the line-based library file.
pub const CAPTION_PREFIX: &str = ".\n.\n.\n.\n.\n";

/// The only public text in a new scheduler payload. UI and export use the
/// same well-defined format, with real newlines, never HTML or private notes.
pub fn caption(tags: &str) -> Result<String, String> {
    let tags = hashtags(tags)?;
    let text = format!("{CAPTION_PREFIX}{tags}");
    if text.chars().count() > 2200 {
        return Err("Shorten the five hashtags to fit the caption.".into());
    }
    Ok(text)
}

/// Canonical single-line representation, also used to read legacy packages.
pub fn hashtags(raw: &str) -> Result<String, String> {
    let mut seen = HashSet::new();
    let mut tags = Vec::new();
    for part in raw
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|p| !p.is_empty())
    {
        let tag = part.strip_prefix('#').unwrap_or(part);
        if tag.is_empty() || !tag.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Err("Use letters, numbers or underscores in a tag.".into());
        }
        if !seen.insert(tag.to_lowercase()) {
            return Err("Use five distinct hashtags.".into());
        }
        tags.push(format!("#{tag}"));
    }
    if tags.len() != 5 {
        return Err(format!("{} of 5 themes chosen", tags.len()));
    }
    let text = tags.join(" ");
    if text.chars().count() > 2200 {
        return Err("Shorten the five hashtags.".into());
    }
    Ok(text)
}

fn valid_file(name: &str) -> bool {
    !name.is_empty() && name.trim() == name && !name.chars().any(char::is_control)
}

pub fn valid_video(name: &str) -> bool {
    valid_file(name)
        && name.rsplit_once('.').is_some_and(|(_, ext)| {
            ext.eq_ignore_ascii_case("mp4") || ext.eq_ignore_ascii_case("mov")
        })
}

// One line per post. Version and end marker make a partial save an error.
// Handles and timing may be incomplete while someone is editing the plan.
impl Plan {
    pub fn to_text(&self) -> String {
        let mut text = String::from("# Loom Instagram · a local profile plan\n");
        let mut line = |fields: &[&str]| {
            let parts = fields
                .iter()
                .map(|s| escape(&s.replace(['\r', '\n'], " ")))
                .collect::<Vec<_>>();
            text.push_str(&parts.join(" | "));
            text.push('\n');
        };
        let frame = |f: Frame| format!("{},{},{}", f.focus[0], f.focus[1], f.zoom);
        let auto_cover = self.profile_at(usize::MAX).any(|p| p.pictures.is_empty());
        let multi = auto_cover
            || self.profile_at(usize::MAX).any(|p| {
                p.pictures.len() > TRYPOST_SLIDES
                    || p.tile
                        .as_ref()
                        .is_some_and(|t| t.works_first || t.frames.len() > 2)
            });
        let extended = !self.highlights.is_empty()
            || self.poster.is_some()
            || self.new_reels_only
            || self
                .profile_at(usize::MAX)
                .any(|p| p.tile.is_some() || p.reel_cell.is_some() || p.reels_only);
        line(&[
            "instagram",
            if auto_cover {
                "4"
            } else if multi {
                "3"
            } else if extended {
                "2"
            } else {
                "1"
            },
            &self.last_id.to_string(),
        ]);
        if self.new_reels_only {
            line(&["new-reels", "separate"])
        }
        if let Some((file, crop)) = &self.poster {
            line(&["poster", file, &frame(*crop)]);
        }
        for h in &self.highlights {
            line(&["highlight", &h.letter, &h.title, &h.cover]);
        }
        let p = &self.profile;
        line(&[
            "profile",
            &p.username,
            &p.name,
            &p.website,
            &p.avatar,
            &p.followers,
            &p.following,
        ]);
        for s in p.bio.split('\n') {
            line(&["bio", s])
        }
        line(&["tags", &self.tags]);
        let mut schedule = vec!["calendar", self.start.as_str()];
        schedule.extend(self.times.iter().map(String::as_str));
        line(&schedule);
        for section in Section::ALL {
            for item in self.posts(section) {
                let id = item.id.to_string();
                let [x, y] = item.focus.map(|v| v.to_string());
                let mut row = vec![
                    section.name(),
                    &id,
                    &x,
                    &y,
                    if item.ai_label { "ai" } else { "original" },
                    item.video.as_deref().unwrap_or(""),
                ];
                row.extend(item.pictures.iter().map(String::as_str));
                line(&row);
                if item.reels_only {
                    line(&["reels-only", &id]);
                }
                if let Some((crop, pos)) = item.reel_cell {
                    line(&["reel-tile", &id, &pos.to_string(), &frame(crop)]);
                }
                if let Some(t) = &item.tile {
                    let group = t.group.to_string();
                    let cell = t.cell.to_string();
                    let crops: Vec<_> = t.frames.iter().copied().map(frame).collect();
                    if multi {
                        let mut tile = vec![
                            "mosaic",
                            &id,
                            &group,
                            &cell,
                            if t.works_first { "works" } else { "design" },
                        ];
                        tile.extend(crops.iter().map(String::as_str));
                        line(&tile);
                    } else {
                        line(&[
                            "tile",
                            &id,
                            &group,
                            &cell,
                            &crops[0],
                            crops.get(1).map_or("", String::as_str),
                        ]);
                    }
                }
            }
        }
        text.push_str("end\n");
        text
    }

    pub fn parse(input: &str) -> Result<Self, String> {
        let mut plan = Self::default();
        let mut keys = HashSet::new();
        let mut ids = HashSet::new();
        let frame = |s: &str| -> Option<Frame> {
            let mut parts = s.split(',');
            let focus = [parts.next()?.parse().ok()?, parts.next()?.parse().ok()?];
            let f = Frame {
                focus,
                zoom: parts.next()?.parse().ok()?,
            };
            (parts.next().is_none() && f.valid()).then_some(f)
        };

        let mut groups = HashMap::<u64, usize>::new();
        let mut extended = false;
        let mut multi = false;
        let mut auto_cover = false;
        let mut bios = Vec::new();
        let mut ended = false;
        for (i, raw) in input.lines().enumerate() {
            let raw = raw.trim();
            if raw.is_empty() || raw.starts_with('#') {
                continue;
            }
            let bad = || format!("{FILE}, line {} is invalid", i + 1);
            let cells = split_fields(raw).map_err(|_| bad())?;
            let fields = cells.iter().map(String::as_str).collect::<Vec<_>>();
            if ended || (keys.is_empty() && fields.first() != Some(&"instagram")) {
                return Err(bad());
            }
            if matches!(fields[0], "instagram" | "profile" | "tags" | "calendar")
                && !keys.insert(fields[0].to_owned())
            {
                return Err(bad());
            }
            match fields.as_slice() {
                ["instagram", version @ ("1" | "2" | "3" | "4"), n] => {
                    auto_cover = *version == "4";
                    multi = auto_cover || *version == "3";
                    extended = *version != "1";
                    plan.last_id = n.parse::<u64>().map_err(|_| bad())?;
                    // Reserve headroom for new IDs even when opening hand-edited plans.
                    if plan.last_id >= u64::MAX / 2 {
                        return Err(bad());
                    }
                }
                [
                    "profile",
                    username,
                    name,
                    website,
                    avatar,
                    followers,
                    following,
                ] => {
                    plan.profile = Profile {
                        username: username.to_string(),
                        name: name.to_string(),
                        website: website.to_string(),
                        avatar: avatar.to_string(),
                        followers: followers.to_string(),
                        following: following.to_string(),
                        bio: String::new(),
                    };
                }
                ["bio", s] => bios.push(s.to_string()),
                ["tags", tags] => plan.tags = tags.to_string(),
                ["calendar", start, slots @ ..] if slots.len() == 7 => {
                    plan.start = start.to_string();
                    plan.times = std::array::from_fn(|i| slots[i].to_string());
                }
                ["highlight", letter, title, cover]
                    if extended && (cover.is_empty() || valid_file(cover)) =>
                {
                    plan.highlights.push(Highlight {
                        letter: letter.to_string(),
                        title: title.to_string(),
                        cover: cover.to_string(),
                    });
                }
                ["poster", file, crop] if extended && plan.poster.is_none() && valid_file(file) => {
                    plan.poster = Some((file.to_string(), frame(crop).ok_or_else(bad)?));
                }
                ["reel-tile", key, pos, crop] if extended => {
                    let id = key.parse().map_err(|_| bad())?;
                    let cell = pos.parse::<u8>().map_err(|_| bad())?;
                    let p = plan.get_mut(id).ok_or_else(bad)?;
                    if p.video.is_none()
                        || p.pictures.len() != 1
                        || p.reel_cell.is_some()
                        || cell as usize >= CELLS
                    {
                        return Err(bad());
                    }
                    p.reel_cell = Some((frame(crop).ok_or_else(bad)?, cell));
                }
                ["new-reels", "separate"] if extended && !plan.new_reels_only => {
                    plan.new_reels_only = true
                }
                ["reels-only", key] if extended => {
                    let id = key.parse().map_err(|_| bad())?;
                    if plan.locate(id).is_some_and(|p| p.0 == Section::Pins) {
                        return Err(bad());
                    }
                    let p = plan.get_mut(id).ok_or_else(bad)?;
                    if p.video.is_none() || p.reels_only {
                        return Err(bad());
                    }
                    p.reels_only = true;
                }
                [kind @ ("tile" | "mosaic"), key, set, pos, details @ ..] if extended => {
                    let (works_first, crops) = match (*kind, details) {
                        ("tile", [_, ""]) if !multi => (false, &details[..1]),
                        ("tile", [_, _]) if !multi => (false, details),
                        ("mosaic", [layout @ ("works" | "design"), rest @ ..])
                            if multi && (1..=MAX_SLIDES).contains(&rest.len()) =>
                        {
                            (*layout == "works", rest)
                        }
                        _ => return Err(bad()),
                    };
                    let group = set.parse().map_err(|_| bad())?;
                    let cell = pos.parse().map_err(|_| bad())?;
                    let id = key.parse().map_err(|_| bad())?;
                    if group == 0 || group > plan.last_id || cell as usize >= CELLS {
                        return Err(bad());
                    }
                    let p = plan.get_mut(id).ok_or_else(bad)?;
                    if p.video.is_some() || p.tile.is_some() {
                        return Err(bad());
                    }
                    p.tile = Some(Tile {
                        group,
                        cell,
                        works_first,
                        frames: crops
                            .iter()
                            .map(|s| frame(s).ok_or_else(bad))
                            .collect::<Result<_, _>>()?,
                    });
                    *groups.entry(group).or_default() += 1;
                }
                ["end"] => ended = true,
                [section, id, x, y, label, clip, images @ ..] => {
                    let dest = Section::ALL
                        .into_iter()
                        .find(|a| a.name() == *section)
                        .ok_or_else(bad)?;
                    let id = id.parse::<u64>().map_err(|_| bad())?;
                    let focus = [
                        x.parse::<u8>().map_err(|_| bad())?,
                        y.parse::<u8>().map_err(|_| bad())?,
                    ];
                    if id == 0
                        || id > plan.last_id
                        || !ids.insert(id)
                        || focus.iter().any(|d| *d > 100)
                        || images.len() > MAX_SLIDES
                        || (images.is_empty() && (clip.is_empty() || !auto_cover))
                        || (!multi && images.len() > TRYPOST_SLIDES)
                        || !images.iter().all(|s| valid_file(s))
                        || (!clip.is_empty() && (images.len() > 1 || !valid_video(clip)))
                        || !matches!(*label, "ai" | "original")
                        || (dest == Section::Pins && plan.pins.len() >= MAX_PINS)
                    {
                        return Err(bad());
                    }
                    plan.posts_mut(dest).push(Post {
                        id,
                        focus,
                        ai_label: *label == "ai",
                        reels_only: false,
                        tile: None,
                        reel_cell: None,
                        video: (!clip.is_empty()).then(|| clip.to_string()),
                        pictures: images.iter().map(|s| s.to_string()).collect(),
                    });
                }
                _ => return Err(bad()),
            }
        }
        if !ended || keys.len() != 4 {
            return Err(format!("{FILE} is incomplete or uses a different format"));
        }
        for (group, n) in groups {
            if n != CELLS {
                return Err(format!("{FILE} has an incomplete marquee."));
            }
            plan.marquee(group)?;
        }
        plan.profile.bio = bios.join("\n");
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Section::*;

    fn names(s: &str) -> Vec<String> {
        s.chars().map(|c| format!("{c}.jpg")).collect()
    }
    fn grid(plan: &Plan, n: usize) -> String {
        plan.profile_at(n)
            .map(|p| p.cover().chars().next().unwrap())
            .collect()
    }

    #[test]
    fn work_backward_from_the_desired_profile() {
        let mut p = Plan::default();
        p.assign(&names("efgh"), Current);
        p.transfer(p.current[0].id, Pins).unwrap();
        p.assign(&names("abcd"), Queue);
        assert_eq!(p.queue[0].cover(), "d.jpg");
        assert_eq!(grid(&p, 0), "efgh");
        assert_eq!(grid(&p, 1), "edfgh");
        assert_eq!(grid(&p, 2), "ecdfgh");
        assert_eq!(grid(&p, 99), "eabcdfgh");
        let next = p.queue[0].id;
        p.transfer(next, Current).unwrap();
        assert_eq!(grid(&p, 0), "edfgh");
        assert_eq!(grid(&p, 3), "eabcdfgh");
        assert_eq!(p.assign(&names("bd"), Queue), 0);
    }

    #[test]
    fn drag_cannot_republish_or_pin() {
        let mut p = Plan::default();
        p.assign(&names("ab"), Queue);
        p.assign(&names("cdef"), Current);
        assert!(p.move_to(p.queue[0].id, p.queue[1].id));
        assert_eq!(grid(&p, 2), "bacdef");
        assert!(!p.move_to(p.current[0].id, p.queue[0].id));
        for _ in 0..3 {
            p.transfer(p.current[0].id, Pins).unwrap();
        }
        assert!(p.transfer(p.current[0].id, Pins).is_err());
        assert_eq!(grid(&p, 2), "cdebaf");
    }

    #[test]
    fn grouped_posts_keep_one_position_and_their_own_order() {
        let mut p = Plan::default();
        let first = p.add_carousel(&names("abc")).unwrap();
        let second = p.add_reel("b.jpg", "reels/work-9x16.mp4").unwrap();
        assert_eq!(p.queue().len(), 2);
        assert_eq!(grid(&p, 2), "ba");
        assert!(p.add_reel("c.jpg", "reels/work-9x16.mp4").is_err());
        assert!(p.add_carousel(&names("abc")).is_err());
        p.profile.avatar = "a.jpg".into();
        p.follow(&HashMap::from([
            ("a.jpg".into(), "b.jpg".into()),
            ("b.jpg".into(), "a.jpg".into()),
        ]));
        assert_eq!(p.get(first).unwrap().pictures, names("bac"));
        assert_eq!(p.profile.avatar, "b.jpg");
        assert_eq!(p.get(second).unwrap().cover(), "a.jpg");
    }

    #[test]
    fn plan_round_trips_and_reports_damage() {
        let mut p = Plan::default();
        p.profile.name = "Studio | Land".into();
        p.profile.bio = "First line\n\nA path \\ home".into();
        p.start = "2027-03-05".into();
        p.times[5] = "12:00".into();
        p.tags = "#a #é #art #d #e".into();
        p.assign(&names("ab"), Queue);
        p.add_reel("# clay | \\ test.jpg", "folder/x.MOV").unwrap();
        p.queue[0].ai_label = true;
        p.queue[1].focus = [5, 93];
        let s = p.to_text();
        assert_eq!(Plan::parse(&s).unwrap(), p);
        for bad in [
            "",
            s.trim_end_matches("end\n"),
            &s.replace("original", "bad"),
            &s.replace("queue | 2", "queue | 1"),
            &s.replace("93 |", "133 |"),
        ] {
            assert!(Plan::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn dotted_caption_only_uses_the_five_themes_and_counts_each_line_break() {
        assert_eq!(
            caption("art, #process 3dprinting dream sculpture").unwrap(),
            ".\n.\n.\n.\n.\n#art #process #3dprinting #dream #sculpture"
        );
        assert!(caption(".\n.\n#one #two #three #four #five").is_err());
        assert!(caption("#one #One #three #four #five").is_err());
        let exact = format!("{} b c d e", "a".repeat(2177));
        assert_eq!(caption(&exact).unwrap().chars().count(), 2200);
        assert!(caption(&format!("a{exact}")).is_err());
    }

    #[test]
    fn only_video_posts_may_omit_a_cover() {
        let mut p = Plan {
            new_reels_only: true,
            ..Default::default()
        };
        let id = p.add_video("Workshop cut.mov", None).unwrap();
        assert!(p.add_video("Workshop cut.mov", None).is_err());
        assert!(p.add_video("cover.jpg", None).is_err());
        assert!(p.add_video("another.mp4", Some("")).is_err());
        assert_eq!(p.get(id).unwrap().cover(), "Workshop cut.mov");
        assert!(p.get(id).unwrap().reels_only);
        let text = p.to_text();
        assert_eq!(Plan::parse(&text).unwrap(), p);
        assert!(Plan::parse(&text.replace("instagram | 4", "instagram | 3")).is_err());
        assert!(Plan::parse(&text.replace("Workshop cut.mov", "")).is_err());
        assert!(
            Plan::parse(&text.replace("end\n", "reel-tile | 1 | 2 | 50,50,100\nend\n")).is_err()
        );
    }

    #[test]
    fn no_title_or_notes_in_caption() {
        assert_eq!(hashtags("A, #é a_b c 1990").unwrap(), "#A #é #a_b #c #1990");
        for s in [
            "",
            "one two three four",
            "A a B c d",
            "one two three four five six",
            "one # two three four",
            "one two three four !",
        ] {
            assert!(hashtags(s).is_err())
        }
    }
}
