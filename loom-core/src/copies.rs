//! Converted pictures belong to an original. They never occupy a slot in
//! a sequence, a Reel or a website. Filenames alone don't establish a link.

use crate::{Entry, naming, photo::WebFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Jpeg,
    JpegXl,
    WebP,
    Avif,
    Png,
    Tiff,
    Heic,
    OpenExr,
}

impl Format {
    pub const ALL: [Self; 8] = [
        Self::Jpeg,
        Self::JpegXl,
        Self::WebP,
        Self::Avif,
        Self::Png,
        Self::Tiff,
        Self::Heic,
        Self::OpenExr,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Jpeg => WebFormat::Jpeg.label(),
            Self::JpegXl => WebFormat::JpegXl.label(),
            Self::WebP => WebFormat::WebP.label(),
            Self::Avif => WebFormat::Avif.label(),
            Self::Png => "PNG",
            Self::Tiff => "TIFF",
            Self::Heic => "HEIC",
            Self::OpenExr => "OpenEXR",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => WebFormat::Jpeg.extension(),
            Self::JpegXl => WebFormat::JpegXl.extension(),
            Self::WebP => WebFormat::WebP.extension(),
            Self::Avif => WebFormat::Avif.extension(),
            Self::Png => "png",
            Self::Tiff => "tif",
            Self::Heic => "heic",
            Self::OpenExr => "exr",
        }
    }

    pub fn supports_exif(self) -> bool {
        matches!(
            self,
            Self::Jpeg | Self::JpegXl | Self::WebP | Self::Png | Self::Heic | Self::Avif
        )
    }

    pub fn depth(self, high_precision: bool) -> u8 {
        match self {
            Self::OpenExr => 32,
            Self::JpegXl | Self::Png | Self::Tiff if high_precision => 16,
            Self::Heic | Self::Avif if high_precision => 10,
            _ => 8,
        }
    }
}

/// A record of a conversion. The SHA-256 is over the encoded bytes, so
/// renaming a file is harmless and editing one creates an independent photo.
/// The on-disk name is derived, never a path supplied by the library file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoCopy {
    stem: String,
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub depth: u8,
    pub bytes: u64,
    pub digest: String,
}

impl PhotoCopy {
    pub fn new(
        original: &str,
        format: Format,
        dimensions: (u32, u32),
        depth: u8,
        bytes: u64,
        digest: String,
    ) -> Self {
        let mut stem = naming::slug(naming::file_stem(original));
        if stem.is_empty() {
            stem = "image".into();
        }
        Self {
            stem,
            format,
            width: dimensions.0,
            height: dimensions.1,
            depth,
            bytes,
            digest,
        }
    }

    pub fn filename(&self) -> String {
        format!(
            "{}-{}.{}",
            self.stem,
            &self.digest[..16],
            self.format.extension()
        )
    }

    pub fn record(&self) -> String {
        format!(
            "{COPY_LINE}{} {} {} {} {} {} {}\n",
            self.stem,
            self.format.extension(),
            self.width,
            self.height,
            self.depth,
            self.bytes,
            self.digest
        )
    }

    pub fn from_record(line: &str) -> Option<Self> {
        Self::parse(line.strip_prefix(COPY_LINE)?)
    }

    fn parse(record: &str) -> Option<Self> {
        let mut fields = record.split_ascii_whitespace();
        let stem = fields.next()?;
        let ext = fields.next()?;
        let format = Format::ALL.into_iter().find(|f| f.extension() == ext)?;
        let width = fields.next()?.parse().ok()?;
        let height = fields.next()?.parse().ok()?;
        let depth = fields.next()?.parse().ok()?;
        let bytes = fields.next()?.parse().ok()?;
        let digest = fields.next()?;
        if fields.next().is_some()
            || naming::slug(stem) != stem
            || digest.len() != 64
            || !digest
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            || width == 0
            || height == 0
            || bytes == 0
            || ![format.depth(false), format.depth(true)].contains(&depth)
        {
            return None;
        }
        Some(Self {
            stem: stem.into(),
            format,
            width,
            height,
            depth,
            bytes,
            digest: digest.into(),
        })
    }
}

// Plain manifest readers ignore these annotations. A saved conversion always
// follows its owner, including after moving a picture to another sequence.
pub(crate) const COPY_LINE: &str = "#@loom-copy-v1 ";

pub(crate) fn read_copy(
    entry: Option<&mut Entry>,
    record: &str,
) -> Result<(), crate::manifest::ParseErrorKind> {
    let invalid = crate::manifest::ParseErrorKind::BadCopy;
    let entry = entry.ok_or(invalid.clone())?;
    let copy = PhotoCopy::parse(record).ok_or(invalid.clone())?;
    if !entry.register_copy(copy) {
        return Err(invalid);
    }
    Ok(())
}

impl Entry {
    /// Saving or downloading the exact same file twice adds one record.
    pub fn register_copy(&mut self, copy: PhotoCopy) -> bool {
        if self.copies.iter().any(|c| c.digest == copy.digest) {
            return false;
        }
        self.copies.push(copy);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Library, ListId, Manifest};

    #[test]
    fn one_photo_with_many_copies_follows_the_original() {
        let mut entry = Entry::new(r"#Study | autumn\Çini.tif");
        for (i, format) in Format::ALL.into_iter().enumerate() {
            let copy = PhotoCopy::new(
                &entry.filename,
                format,
                (120, 200),
                format.depth(true),
                128,
                format!("{i:064x}"),
            );
            assert!(copy.filename().starts_with("cini-"));
            assert!(entry.register_copy(copy.clone()));
            assert!(!entry.register_copy(copy));
        }
        let manifest = Manifest {
            entries: vec![entry.clone()],
        };
        assert_eq!(Manifest::parse(&manifest.to_text()).unwrap(), manifest);
        let mut lib = Library::parse(&manifest.to_text()).unwrap();
        assert_eq!(lib.image_count(), 1);
        let list = ListId::Sequence("2026".into());
        lib.add_sequence("2026").unwrap();
        assert_eq!(lib.move_to(&[entry.filename.clone()], &list, 0), 1);
        lib.insert(&ListId::Inbox, 0, Entry::new("study.jpg"));
        lib.insert(&ListId::Inbox, 1, Entry::new("study.webp"));
        assert_eq!(lib.image_count(), 3);
        assert_eq!(lib.list(&list).unwrap(), &[entry]);
        assert_eq!(Library::parse(&lib.to_text()).unwrap(), lib);
    }

    #[test]
    fn reject_orphan_duplicate_and_unsafe_annotations() {
        let line =
            PhotoCopy::new("img.jpg", Format::WebP, (10, 20), 8, 23, "a".repeat(64)).record();
        assert!(Library::parse(&line).is_err());
        let valid = format!("img.jpg | | |\n{line}");
        assert!(Library::parse(&valid).is_ok());
        for bad in [
            valid.replace("img webp", "../a webp"),
            valid.replace(" 8 ", " 12 "),
            valid.replace("aaaa", "x"),
            format!("{valid}{line}"),
            format!("{valid}[unplaced]\n{line}"),
        ] {
            assert!(Library::parse(&bad).is_err(), "{bad}");
        }
    }
}
