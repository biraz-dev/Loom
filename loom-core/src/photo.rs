//! Still-photo formats shared by the app, folder scanner and website planner.

use std::path::Path;

/// Formats Loom can make for the web. PNG and TIFF remain valid originals.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WebFormat {
    #[default]
    Jpeg,
    JpegXl,
    WebP,
    Avif,
}

impl WebFormat {
    pub const ALL: [Self; 4] = [Self::Jpeg, Self::JpegXl, Self::WebP, Self::Avif];

    pub fn label(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::JpegXl => "JPEG XL",
            Self::WebP => "WebP",
            Self::Avif => "AVIF",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::JpegXl => "jxl",
            Self::WebP => "webp",
            Self::Avif => "avif",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" | "jpe" | "jfif" => Some(Self::Jpeg),
            "jxl" | "jpgxl" | "jpegxl" => Some(Self::JpegXl),
            "webp" => Some(Self::WebP),
            "avif" => Some(Self::Avif),
            _ => None,
        }
    }
}

pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            WebFormat::from_extension(ext).is_some()
                || [
                    "png", "tif", "tiff", "heic", "heif", "hif", "heics", "heifs", "avifs", "exr",
                    "hdr", "bmp", "gif", "ico", "pnm", "pbm", "pgm", "ppm", "pam", "qoi", "ff",
                    "farbfeld", "dds", "tga",
                ]
                .iter()
                .any(|other| ext.eq_ignore_ascii_case(other))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_share_one_case_insensitive_list() {
        for ext in [
            "jpg", "JpEg", "JPE", "jfif", "jxl", "JPGXL", "JpegXl", "WebP", "AVIF", "png", "tIF",
            "TiFF", "HEIC", "HEIF", "HIF", "HEICS", "HEIFS", "AVIFS", "EXR", "HDR", "BMP", "GIF",
            "ICO", "PNM", "PBM", "PGM", "PPM", "PAM", "QOI", "FF", "FARBFELD", "DDS", "TGA",
        ] {
            assert!(
                is_image(Path::new(&format!("studio/Work 7.{ext}"))),
                "{ext}"
            );
        }
        for other in ["image.jpg.bak", "clip.mp4", ".jxl", "AVIF", "document.pdf"] {
            assert!(!is_image(Path::new(other)), "{other}");
        }
        for f in WebFormat::ALL {
            assert_eq!(WebFormat::from_extension(f.extension()), Some(f));
        }
    }
}
