//! One-shot handoff. By default this does a full local preflight with no
//! network or credentials. Only an explicit --trypost sends the snapshot.
mod trypost;
use chrono::{DateTime, FixedOffset, Utc};
use loom_core::instagram::{CAPTION_PREFIX, TRYPOST_SLIDES, caption, hashtags};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    hash::{DefaultHasher, Hasher},
    io::{Read, Seek},
    path::Path,
};
use tinyjson::JsonValue as Json;
use zip::{CompressionMethod, ZipArchive};

type Result<T> = std::result::Result<T, String>;
type Dict = HashMap<String, Json>;

fn prop<'a>(v: &'a Json, k: &str) -> Result<&'a Json> {
    v.get::<Dict>()
        .and_then(|d| d.get(k))
        .ok_or_else(|| format!("Missing field {k}."))
}
fn string<'a>(v: &'a Json, k: &str) -> Result<&'a str> {
    prop(v, k)?
        .get::<String>()
        .map(String::as_str)
        .ok_or_else(|| format!("Expected text for {k}."))
}
fn array<'a>(v: &'a Json, k: &str) -> Result<&'a [Json]> {
    prop(v, k)?
        .get::<Vec<Json>>()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("Expected a list for {k}."))
}

#[derive(Debug)]
struct Release {
    id: u64,
    at: DateTime<FixedOffset>,
    kind: String,
    content: String,
    label: bool,
    share_to_feed: bool,
    files: Vec<String>,
    cover: Option<String>,
    fingerprint: String,
}

#[derive(Debug)]
struct Queue {
    username: String,
    releases: Vec<Release>,
}

/// Only generated, flat media names are accepted. Never extract an archive
/// into the filesystem or pass a path from a manifest to another program.
fn verify_media<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    name: &str,
    video: bool,
) -> Result<(String, u64)> {
    let mut file = zip.by_name(name).map_err(|_| format!("Missing {name}."))?;
    let limit = if video { 300 } else { 8 } * 1024 * 1024;
    if file.size() < 12 || file.size() > limit || file.compression() != CompressionMethod::Stored {
        return Err(format!("Invalid size or compression for {name}."));
    }
    let mut header = [0u8; 12];
    file.read_exact(&mut header).map_err(|e| e.to_string())?;
    if if video {
        &header[4..8] != b"ftyp"
    } else {
        !header.starts_with(&[0xff, 0xd8, 0xff])
    } {
        return Err(format!("Unexpected media format in {name}."));
    }
    // Read to EOF so the zip reader verifies the checksum before uploads.
    // Check movie duplicates while streaming. Keep the existing CRC receipt
    // format intact so a previously confirmed handoff stays confirmed.
    let mut digest = DefaultHasher::new();
    digest.write(&header);
    let mut len = header.len() as u64;
    let mut buffer = [0; 64 * 1024];
    loop {
        let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        len += n as u64;
        if video {
            digest.write(&buffer[..n]);
        }
    }
    if len != file.size() {
        return Err(format!("Incomplete {name}."));
    }
    Ok((format!("{:08x}", file.crc32()), digest.finish()))
}

fn inspect<R: Read + Seek>(archive: &mut ZipArchive<R>) -> Result<Queue> {
    let mut manifest = String::new();
    {
        let file = archive
            .by_name("queue.json")
            .map_err(|_| "Missing queue.json.")?;
        if file.size() > 1024 * 1024 || file.compression() != CompressionMethod::Stored {
            return Err("Unexpected queue manifest.".into());
        }
        file.take(1024 * 1024 + 1)
            .read_to_string(&mut manifest)
            .map_err(|e| e.to_string())?;
    }
    let doc: Json = manifest.parse().map_err(|_| "Invalid queue.json.")?;
    let version = match string(&doc, "format")? {
        "loom-instagram-1" => 1,
        "loom-instagram-2" => 2,
        "loom-instagram-3" => 3,
        _ => return Err("Unsupported Loom queue version.".into()),
    };
    let username = string(&doc, "username")?;
    if !loom_core::instagram::valid_username(username) {
        return Err("Invalid username.".into());
    }
    let mut releases: Vec<Release> = Vec::new();
    let mut ids = HashSet::new();
    let mut films = HashSet::new();
    let mut names = 1usize;
    for (i, item) in array(&doc, "posts")?.iter().enumerate() {
        let id = string(item, "id")?
            .parse()
            .map_err(|_| "Invalid post number.")?;
        if id == 0 || !ids.insert(id) {
            return Err("Invalid or repeated post number.".into());
        }
        let at = DateTime::parse_from_rfc3339(string(item, "scheduled_at")?)
            .map_err(|_| "Invalid release date.")?;
        if at.timestamp() >= loom_core::instagram::SCHEDULE_CUTOFF
            || releases.last().is_some_and(|prev| prev.at >= at)
        {
            return Err(
                "Check that release dates are in increasing order and before 19 January 2038."
                    .into(),
            );
        }
        let content = string(item, "content")?.to_string();
        let expected = if version == 3 {
            caption(
                content
                    .strip_prefix(CAPTION_PREFIX)
                    .ok_or("Expected five dot lines before the hashtags.")?,
            )?
        } else {
            hashtags(&content)?
        };
        if expected != content
            || releases
                .first()
                .is_some_and(|first| first.content != content)
        {
            return Err("Every post must use the same five hashtags.".into());
        }
        let label = *prop(item, "ai_label")?
            .get::<bool>()
            .ok_or("Missing media disclosure setting.")?;
        let kind = string(item, "content_type")?;
        let raw = array(item, "files")?;
        let reel = match (kind, raw.len()) {
            ("instagram_reel", 1) => true,
            ("instagram_feed", 1..=TRYPOST_SLIDES) => false,
            ("instagram_feed", n) if n > TRYPOST_SLIDES => return Err(
                "TryPost accepts up to 10 slides per carousel. Use the manual Instagram export."
                    .into(),
            ),
            _ => return Err("Unexpected Instagram post type or media count.".into()),
        };
        let share_to_feed = if version >= 2 {
            *prop(item, "share_to_feed")?
                .get::<bool>()
                .ok_or("Invalid placement.")?
        } else {
            true
        };
        if !reel && !share_to_feed {
            return Err("Only a Reel can be kept off the profile grid.".into());
        }
        let prefix = format!("media/{:04}", i + 1);
        let mut files = Vec::new();
        let mut fingerprint = String::new();
        for (j, f) in raw.iter().enumerate() {
            let filename = f.get::<String>().ok_or("Expected a media name.")?;
            let valid = if reel {
                filename == &format!("{prefix}.mp4") || filename == &format!("{prefix}.mov")
            } else {
                filename == &format!("{prefix}-{:02}.jpg", j + 1)
            };
            if !valid {
                return Err(format!("Unexpected file for post {id}."));
            }
            let (checksum, digest) = verify_media(archive, filename, reel)?;
            if reel && !films.insert(digest) {
                return Err(format!(
                    "Post {id} contains the same film as an earlier release."
                ));
            }
            fingerprint.push_str(&checksum);
            files.push(filename.clone());
        }
        let cover = match (reel, prop(item, "cover")?) {
            (true, Json::String(c)) if c == &format!("{prefix}-cover.jpg") => {
                verify_media(archive, c, false)?;
                Some(c.clone())
            }
            (false, Json::Null) => None,
            (true, Json::Null) if version == 3 => None,
            _ => return Err(format!("Check the cover for post {id}.")),
        };
        names += files.len() + usize::from(cover.is_some());
        releases.push(Release {
            id,
            at,
            kind: kind.to_string(),
            content,
            label,
            share_to_feed,
            files,
            cover,
            fingerprint,
        });
    }
    if releases.is_empty() || names != archive.len() {
        return Err("Empty queue or unreferenced files.".into());
    }
    Ok(Queue {
        username: username.into(),
        releases,
    })
}

pub(super) fn run(path: &Path, send: bool) -> Result<()> {
    let file = File::open(path).map_err(|e| format!("{} · {e}", path.display()))?;
    let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
    let queue = inspect(&mut archive)?;
    println!(
        "@{}   {} release(s)\n{}",
        queue.username,
        queue.releases.len(),
        queue.releases[0].content
    );
    for (i, item) in queue.releases.iter().enumerate() {
        let label = if item.label {
            "   AI disclosure on"
        } else {
            ""
        };
        let cover = if !item.share_to_feed && item.cover.is_none() {
            "   REELS TAB ONLY"
        } else if !item.share_to_feed {
            " + cover   REELS TAB ONLY"
        } else if item.cover.is_some() {
            " + cover"
        } else {
            ""
        };
        let past = if item.at <= Utc::now() {
            "   TIME PASSED"
        } else {
            ""
        };
        println!(
            "{:02}   {}   {}   {}{cover}{label}{past}",
            i + 1,
            item.at.to_rfc3339(),
            item.kind,
            item.files.join(", ")
        );
    }
    if !send {
        println!("Offline preview. No media uploaded and no posts scheduled.");
        return Ok(());
    }
    trypost::send(&queue, &mut archive)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};
    const DOC: &str = r##"{
        "format":"loom-instagram-1","username":"demo.artist","posts":[
        {"id":"5","content_type":"instagram_feed","scheduled_at":"2035-06-05T10:20:00+02:00",
         "content":"#a #b #c #d #e","ai_label":false,"files":["media/0001-01.jpg"],"cover":null},
        {"id":"6","content_type":"instagram_reel","scheduled_at":"2035-06-05T16:20:00+02:00",
         "content":"#a #b #c #d #e","ai_label":true,"files":["media/0002.mp4"],"cover":"media/0002-cover.jpg"}
        ]}"##;

    fn example(doc: &str, skip: &str) -> ZipArchive<Cursor<Vec<u8>>> {
        let mut w = ZipWriter::new(Cursor::new(Vec::new()));
        for name in [
            "queue.json",
            "media/0001-01.jpg",
            "media/0002.mp4",
            "media/0002-cover.jpg",
        ] {
            if name == skip {
                continue;
            }
            w.start_file(
                name,
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .unwrap();
            let data: &[u8] = match name {
                "queue.json" => doc.as_bytes(),
                "media/0002.mp4" => b"\x00\x00\x00\x16ftypmp42....",
                _ => b"\xff\xd8\xff\xd9............",
            };
            w.write_all(data).unwrap()
        }
        ZipArchive::new(w.finish().unwrap()).unwrap()
    }

    #[test]
    fn a_repeated_film_cannot_be_queued_twice_by_renaming_it() {
        let doc = DOC
            .replace("instagram_feed", "instagram_reel")
            .replace("0001-01.jpg", "0001.mov")
            .replace("\"cover\":null", "\"cover\":\"media/0001-cover.jpg\"");
        let mut w = ZipWriter::new(Cursor::new(Vec::new()));
        for name in [
            "queue.json",
            "media/0001.mov",
            "media/0002.mp4",
            "media/0001-cover.jpg",
            "media/0002-cover.jpg",
        ] {
            w.start_file(
                name,
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .unwrap();
            let data: &[u8] = match name {
                "queue.json" => doc.as_bytes(),
                n if n.ends_with(".jpg") => b"\xff\xd8\xff\xd9............",
                _ => b"\x00\x00\x00\x16ftypmp42....",
            };
            w.write_all(data).unwrap();
        }
        let mut archive = ZipArchive::new(w.finish().unwrap()).unwrap();
        assert!(inspect(&mut archive).unwrap_err().contains("same film"));
    }

    #[test]
    fn load_ordered_media_before_any_connection() {
        let order = inspect(&mut example(DOC, "")).unwrap();
        assert_eq!(order.username, "demo.artist");
        assert_eq!(order.releases.len(), 2);
        assert_eq!(order.releases[0].id, 5);
        assert!(order.releases[1].label);
        assert_eq!(
            order.releases[1].cover.as_deref(),
            Some("media/0002-cover.jpg")
        );
    }

    #[test]
    fn refuse_broken_or_unexpected_manifests() {
        for change in [
            DOC.replace("0001-01.jpg", "../../master.jpg"),
            DOC.replace("instagram_reel", "instagram_feed"),
            DOC.replace("T16:20", "T09:20"),
            DOC.replace("#c", "#z #c"),
            DOC.replace("\"6\"", "\"5\""),
            DOC.replace("artist", "artist.."),
            DOC.replace("2035-", "2039-"),
            DOC.replacen("#e", "#x", 1),
            "[]".to_string(),
        ] {
            assert!(inspect(&mut example(&change, "")).is_err());
        }
        for missing in [
            "queue.json",
            "media/0001-01.jpg",
            "media/0002.mp4",
            "media/0002-cover.jpg",
        ] {
            assert!(inspect(&mut example(DOC, missing)).is_err());
        }
    }

    #[test]
    fn current_queue_requires_exact_dot_lines_and_accepts_video_without_jpeg() {
        let doc = DOC
            .replace("loom-instagram-1", "loom-instagram-3")
            .replace("#a ", r".\n.\n.\n.\n.\n#a ")
            .replace(
                "\"ai_label\":false",
                "\"ai_label\":false,\"share_to_feed\":true",
            )
            .replace(
                "\"ai_label\":true",
                "\"ai_label\":true,\"share_to_feed\":false",
            )
            .replace("\"media/0002-cover.jpg\"", "null");
        let omitted = "media/0002-cover.jpg";
        let q = inspect(&mut example(&doc, omitted)).unwrap();
        assert_eq!(q.releases[0].content, ".\n.\n.\n.\n.\n#a #b #c #d #e");
        assert!(q.releases[1].cover.is_none());
        assert!(!q.releases[1].share_to_feed);
        for bad in [
            doc.replace(r".\n#a", "#a"),
            doc.replace(r".\n#a", r".\n.\n#a"),
            doc.replace(r".\n#a", r".\n<br>#a"),
            doc.replace(r".\n", ""),
            doc.replace("#b", "#a"),
            doc.replacen("#c", "#z", 1),
            doc.replace("instagram-3", "instagram-2"),
        ] {
            assert!(inspect(&mut example(&bad, omitted)).is_err());
        }
        assert!(inspect(&mut example(&doc, "")).is_err());
    }

    #[test]
    fn reel_placement_must_be_explicit_in_v2_and_legacy_reels_keep_their_default() {
        let old = inspect(&mut example(DOC, "")).unwrap();
        assert!(old.releases[1].share_to_feed);
        let v2 = DOC.replace("loom-instagram-1", "loom-instagram-2");
        assert!(inspect(&mut example(&v2, "")).is_err());
        let edited = v2
            .replace(
                "\"ai_label\":false",
                "\"ai_label\":false,\"share_to_feed\":true",
            )
            .replace(
                "\"ai_label\":true",
                "\"ai_label\":true,\"share_to_feed\":false",
            );
        let queue = inspect(&mut example(&edited, "")).unwrap();
        assert!(!queue.releases[1].share_to_feed);
        assert!(queue.releases[0].share_to_feed);
        let invalid = edited.replace("\"share_to_feed\":true", "\"share_to_feed\":false");
        assert!(inspect(&mut example(&invalid, "")).is_err());
    }
}
