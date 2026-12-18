//! Still-picture decoding shared by the desktop renderer and both GUIs.
//! Read by signature. A saved library can have paths without an extension.

use image::{DynamicImage, ImageDecoder, ImageDecoderRect, ImageResult, metadata::Orientation};
use std::io::Cursor;

mod precision;
pub use precision::{display_rgb16, linear_to_srgb, srgb_to_linear};

pub struct Decoded {
    pub image: DynamicImage,
    pub icc: Option<Vec<u8>>,
    /// Apply once, preferably after scaling the picture down.
    pub orientation: Orientation,
}

/// Match the major or compatible brand in the first ISO media file-type box.
/// In particular, don't treat every MP4 or HEIC as an AVIF.
pub fn is_avif(bytes: &[u8]) -> bool {
    if bytes.len() < 16 || &bytes[4..8] != b"ftyp" {
        return false;
    }
    let size = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
    let brand = |b: &[u8]| b == b"avif" || b == b"avis";
    size >= 16
        && size <= bytes.len()
        && (brand(&bytes[8..12]) || bytes[16..size].as_chunks::<4>().0.iter().any(|b| brand(b)))
}

fn is_jxl(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\xff\x0a") || bytes.starts_with(b"\0\0\0\x0cJXL \r\n\x87\n")
}

fn is_heif(bytes: &[u8]) -> bool {
    bytes.len() >= 16
        && matches!(
            heifer::check_file_type(bytes),
            heifer::FileTypeResult::Supported | heifer::FileTypeResult::MayBe
        )
}

pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    let (mut decoded, linear) = decode_original(bytes)?;
    if linear {
        linear_to_srgb(&mut decoded.image);
    }
    Ok(decoded)
}

/// Keep light values outside the display range in EXR and Radiance files
/// until the caller actually needs display pixels. The boolean is true for
/// linear data and false for display-referred pictures.
pub fn decode_original(bytes: &[u8]) -> Result<(Decoded, bool), String> {
    if is_jxl(bytes) {
        return jpeg_xl(bytes)
            .map(|d| (d, false))
            .map_err(|e| format!("JPEG XL: {e}"));
    }
    if is_avif(bytes) {
        #[cfg(not(target_arch = "wasm32"))]
        let decoded = avif(bytes).or_else(|_| heif(bytes));
        #[cfg(target_arch = "wasm32")]
        let decoded = heif(bytes);
        return decoded
            .map(|d| (d, false))
            .map_err(|e| format!("AVIF: {e}"));
    }
    if is_heif(bytes) {
        return heif(bytes)
            .map(|d| (d, false))
            .map_err(|e| format!("HEIF: {e}"));
    }
    // ICO's decoder requires RGBA even for an embedded, opaque PNG.
    // Read that PNG directly, retaining its profile and original channels.
    let bytes = icon_png(bytes).unwrap_or(bytes);
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    // Old TGA files don't have a magic number. Check the colour map,
    // image type, dimensions and depth before trying this fallback.
    if reader.format().is_none()
        && bytes.len() >= 18
        && bytes[1] <= 1
        && matches!(bytes[2], 1..=3 | 9..=11)
        && bytes[12..14] != [0, 0]
        && bytes[14..16] != [0, 0]
        && matches!(bytes[16], 8 | 15 | 16 | 24 | 32)
    {
        reader.set_format(image::ImageFormat::Tga);
    }
    let linear = matches!(
        reader.format(),
        Some(image::ImageFormat::OpenExr | image::ImageFormat::Hdr)
    );
    if reader.format() == Some(image::ImageFormat::Tiff) {
        // The TIFF image limit also caps the space for expanded metadata.
        // Read the tags under the TIFF reader's own metadata limits first,
        // so a small picture can still carry a full-size ICC profile.
        let mut decoder =
            image::codecs::tiff::TiffDecoder::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        let icc = decoder.icc_profile().ok().flatten();
        decoder
            .set_limits(image::Limits::default())
            .map_err(|e| e.to_string())?;
        return Ok((load_pixels(decoder, orientation, icc)?, false));
    }
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    Ok((finish(decoder, orientation)?, linear))
}

fn icon_png(bytes: &[u8]) -> Option<&[u8]> {
    let header = bytes.strip_prefix(b"\0\0\x01\0")?;
    let count = usize::from(u16::from_le_bytes(header.get(..2)?.try_into().ok()?));
    let entries = header.get(2..2 + count * 16)?;
    let side = |v: u8| if v == 0 { 256 } else { u32::from(v) };
    let e = entries
        .as_chunks::<16>()
        .0
        .iter()
        .max_by_key(|e| side(e[0]) * side(e[1]))?;
    let len = u32::from_le_bytes(e[8..12].try_into().ok()?) as usize;
    let at = u32::from_le_bytes(e[12..16].try_into().ok()?) as usize;
    let data = bytes.get(at..at.checked_add(len)?)?;
    if data.starts_with(b"\x89PNG\r\n\x1a\n")
        && data.get(16..20)? == side(e[0]).to_be_bytes()
        && data.get(20..24)? == side(e[1]).to_be_bytes()
    {
        Some(data)
    } else {
        None
    }
}

/// Read camera metadata only for an explicit export. Decoded pixels will
/// already have been oriented by the time they are written.
pub fn upright_exif(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut exif = if is_avif(bytes) || is_heif(bytes) {
        heifer::read_metadata(bytes).ok()?.exif?
    } else if is_jxl(bytes) {
        jxl_oxide::integration::JxlDecoder::new(Cursor::new(bytes))
            .ok()?
            .exif_metadata()
            .ok()??
    } else {
        image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?
            .into_decoder()
            .ok()?
            .exif_metadata()
            .ok()??
    };
    if exif.starts_with(b"Exif\0\0") {
        exif.drain(..6);
    }
    if !(exif.starts_with(b"II*\0") || exif.starts_with(b"MM\0*")) {
        return None;
    }
    let _ = Orientation::remove_from_exif_chunk(&mut exif);
    Some(exif)
}

fn heif(bytes: &[u8]) -> Result<Decoded, String> {
    let info = heifer::read_info(bytes).map_err(|e| e.to_string())?;
    let options = heifer::Options::new()
        .with_max_threads(1)
        .with_max_pixels(64 * 1024 * 1024)
        .with_max_memory_bytes(512 * 1024 * 1024);
    let icc = heifer::read_metadata(bytes)
        .ok()
        .and_then(|m| m.icc_profile);
    // Keep an embedded profile with its original samples. Otherwise apply
    // the container's nclx colour description before discarding the box.
    let sequence_only = info.has_sequence && !info.has_primary_image;
    let image = if info.bit_depth <= 8 && !sequence_only {
        let raw = if icc.is_some() {
            heifer::decode_rgba8(bytes, &options)
        } else {
            heifer::decode_srgb_rgba8(bytes, &options)
        }
        .map_err(|e| e.to_string())?;
        let rgba = image::RgbaImage::from_raw(raw.width, raw.height, raw.data)
            .ok_or("Incomplete HEIF pixels.")?;
        let rgba = DynamicImage::ImageRgba8(rgba);
        if raw.has_alpha {
            rgba
        } else {
            rgba.into_rgb8().into()
        }
    } else {
        let mut raw = if sequence_only {
            heifer::decode_sequence_frame_with_options(bytes, 0, &options)
        } else if icc.is_some() {
            heifer::decode_with_options(bytes, &options)
        } else {
            heifer::decode_srgb_with_options(bytes, &options)
        }
        .map_err(|e| e.to_string())?;
        let max = u32::from(raw.max_value());
        for v in &mut raw.data {
            *v = ((u32::from(*v) * 65535 + max / 2) / max) as u16;
        }
        let rgba = image::ImageBuffer::from_raw(raw.width, raw.height, raw.data)
            .ok_or("Incomplete HEIF pixels.")?;
        let rgba = DynamicImage::ImageRgba16(rgba);
        match (raw.has_alpha, raw.bit_depth > 8) {
            (true, true) => rgba,
            (false, true) => rgba.into_rgb16().into(),
            (true, false) => rgba.into_rgba8().into(),
            (false, false) => rgba.into_rgb8().into(),
        }
    };
    // The HEIF decoder applies crop, rotation and mirroring itself.
    Ok(Decoded {
        image,
        icc,
        orientation: Orientation::NoTransforms,
    })
}

fn jpeg_xl(bytes: &[u8]) -> Result<Decoded, String> {
    let mut decoder =
        jxl_oxide::integration::JxlDecoder::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    decoder
        .set_limits(image::Limits::default())
        .map_err(|e| e.to_string())?;
    // The XL decoder already applies the codestream orientation. A JPEG
    // recompressed into a JXL box may still have its old EXIF tag.
    finish(Bands(decoder), Orientation::NoTransforms)
}

/// A camera-size JPEG XL needs several floating-point work planes. Decode
/// horizontal bands straight into the final buffer so only a small region
/// needs those planes at once. Keep the same allocation limits on both
/// the output image and the decoder, even for multiple concurrent imports.
struct Bands<D>(D);

impl<D: ImageDecoderRect> ImageDecoder for Bands<D> {
    fn dimensions(&self) -> (u32, u32) {
        self.0.dimensions()
    }

    fn color_type(&self) -> image::ColorType {
        self.0.color_type()
    }

    fn icc_profile(&mut self) -> ImageResult<Option<Vec<u8>>> {
        self.0.icc_profile()
    }

    fn read_image(mut self, buf: &mut [u8]) -> ImageResult<()> {
        let (width, height) = self.dimensions();
        // Align to JPEG XL's 256-pixel groups. Keep small images on the
        // single-pass path and aim for about four megapixels per band.
        let rows = ((4 * 1024 * 1024 / width.max(1)) / 256).max(1) * 256;
        if height <= rows || width == 0 {
            return self.0.read_image(buf);
        }
        let stride = width as usize * usize::from(self.color_type().bytes_per_pixel());
        let mut top = 0;
        for band in buf.chunks_mut(stride * rows as usize) {
            let lines = (band.len() / stride) as u32;
            self.0.read_rect(0, top, width, lines, band, stride)?;
            top += lines;
        }
        Ok(())
    }

    fn read_image_boxed(self: Box<Self>, buf: &mut [u8]) -> ImageResult<()> {
        self.read_image(buf)
    }
}

fn finish(mut decoder: impl ImageDecoder, orientation: Orientation) -> Result<Decoded, String> {
    let icc = decoder.icc_profile().ok().flatten();
    load_pixels(decoder, orientation, icc)
}

fn load_pixels(
    decoder: impl ImageDecoder,
    orientation: Orientation,
    icc: Option<Vec<u8>>,
) -> Result<Decoded, String> {
    let mut limits = image::Limits::default();
    limits
        .reserve(decoder.total_bytes())
        .map_err(|e| e.to_string())?;
    let image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    Ok(Decoded {
        image,
        icc,
        orientation,
    })
}

/// Image filters average each channel separately. Premultiply colour by
/// coverage first so hidden colours in fully transparent pixels never tint
/// the visible edges. Extra precision matters for nearly transparent pixels.
pub fn resample(
    image: DynamicImage,
    resize: impl FnOnce(&DynamicImage) -> DynamicImage,
) -> DynamicImage {
    if !image.color().has_alpha()
        || image
            .as_rgba8()
            .is_some_and(|im| im.pixels().all(|p| p[3] == 255))
    {
        return resize(&image);
    }
    let eight_bit = matches!(
        image.color(),
        image::ColorType::Rgba8 | image::ColorType::La8
    );
    let mut pixels = image.into_rgba16();
    for p in pixels.pixels_mut() {
        let alpha = u32::from(p[3]);
        for c in &mut p.0[..3] {
            *c = ((u32::from(*c) * alpha + 32767) / 65535) as u16;
        }
    }
    let mut small = resize(&DynamicImage::ImageRgba16(pixels)).into_rgba16();
    for p in small.pixels_mut() {
        let alpha = u32::from(p[3]);
        for c in &mut p.0[..3] {
            *c = (u32::from(*c) * 65535 + alpha / 2)
                .checked_div(alpha)
                .unwrap_or(0)
                .min(65535) as u16;
        }
    }
    let small = DynamicImage::ImageRgba16(small);
    if eight_bit {
        small.into_rgba8().into()
    } else {
        small
    }
}

/// Prepare display pixels for canvases and video frames which assume sRGB.
/// Ignore malformed or unrelated (e.g. a CMYK JPEG's) profiles just as the
/// original decoder did. No change is made to the source bytes.
pub fn display_rgba(image: DynamicImage, icc: Option<&[u8]>) -> image::RgbaImage {
    use moxcms::{ColorProfile, DataColorSpace, Layout};
    let mut rgba = image.into_rgba8();
    if let Some(icc) = icc
        && let Ok(profile) = ColorProfile::new_from_slice(icc)
        && profile.color_space == DataColorSpace::Rgb
        && let Ok(transform) = profile.create_in_place_transform_8bit(
            Layout::Rgba,
            &ColorProfile::new_srgb(),
            Default::default(),
        )
    {
        let _ = transform.transform(rgba.as_mut());
    }
    rgba
}

#[cfg(not(target_arch = "wasm32"))]
fn avif(bytes: &[u8]) -> Result<Decoded, String> {
    use avif_decode::Image;
    use zenavif_parse::{AvifParser, ColorInformation};
    let parser = AvifParser::from_bytes(bytes).map_err(|e| e.to_string())?;
    // Bound the output before allocating decoded planes, including 10/12-bit
    // sources, for which the AV1 decoder returns 16-bit channels.
    let meta = parser.primary_metadata().map_err(|e| e.to_string())?;
    let pixels = u64::from(meta.max_frame_width.get()) * u64::from(meta.max_frame_height.get());
    let channels = if parser.alpha_metadata().is_some() {
        4
    } else {
        3
    };
    let depth = if meta.bit_depth > 8 { 2 } else { 1 };
    image::Limits::default()
        .reserve(pixels.saturating_mul(channels * depth))
        .map_err(|e| e.to_string())?;
    let orientation = avif_orientation(
        parser.rotation().map_or(0, |r| r.angle),
        parser.mirror().map(|m| m.axis),
    );
    let icc = match parser.color_info() {
        Some(ColorInformation::IccProfile(data)) => Some(data.clone()),
        Some(ColorInformation::Nclx {
            color_primaries,
            transfer_characteristics,
            ..
        }) => avif_colour_profile(*color_primaries, *transfer_characteristics),
        _ => None,
    };
    // Each rav1d decoder uses all available cores (up to 32). Let it do
    // the parallel work once, even when several thumbnail jobs are ready.
    static AV1: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let pixels = {
        let _guard = AV1.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        avif_decode::Decoder::from_avif(bytes)
            .and_then(|d| d.to_image())
            .map_err(|e| e.to_string())?
    };
    // The output may have padding at the end of each row. Remove it before
    // reusing the decoder's pixel allocation as an image buffer.
    macro_rules! unpack {
        ($buf:expr, $variant:ident) => {{
            let (pixels, w, h) = $buf.into_contiguous_buf();
            let samples = bytemuck::allocation::try_cast_vec(pixels)
                .map_err(|_| "Unexpected AVIF sample layout.")?;
            DynamicImage::$variant(
                image::ImageBuffer::from_raw(w as u32, h as u32, samples)
                    .ok_or("Incomplete AVIF pixels.")?,
            )
        }};
    }
    let image = match pixels {
        Image::Rgb8(buf) => unpack!(buf, ImageRgb8),
        Image::Rgba8(buf) => unpack!(buf, ImageRgba8),
        Image::Gray8(buf) => unpack!(buf, ImageLuma8),
        Image::Rgb16(buf) => unpack!(buf, ImageRgb16),
        Image::Rgba16(buf) => unpack!(buf, ImageRgba16),
        Image::Gray16(buf) => unpack!(buf, ImageLuma16),
    };
    Ok(Decoded {
        image,
        icc,
        orientation,
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn avif_colour_profile(primaries: u16, transfer: u16) -> Option<Vec<u8>> {
    use moxcms::{CicpProfile, ColorProfile, MatrixCoefficients};
    // The decoder has already expanded video range and converted YUV to
    // RGB. Only the primaries and transfer curve still describe our pixels.
    match (primaries, transfer) {
        (1, 13) | (2, _) | (_, 2) => return None, // sRGB or unspecified
        (12, 13) => return ColorProfile::new_display_p3().encode().ok(),
        _ => {}
    }
    let profile = ColorProfile::new_from_cicp(CicpProfile {
        color_primaries: u8::try_from(primaries).ok()?.try_into().ok()?,
        transfer_characteristics: u8::try_from(transfer).ok()?.try_into().ok()?,
        matrix_coefficients: MatrixCoefficients::Identity,
        full_range: true,
    });
    // An unknown or reserved code may leave the profile incomplete.
    profile.red_trc.as_ref()?;
    profile.encode().ok()
}

#[cfg(not(target_arch = "wasm32"))]
fn avif_orientation(counterclockwise: u16, mirror: Option<u8>) -> Orientation {
    use Orientation::*;
    // AVIF specifies a counter-clockwise rotation followed by a mirror.
    match (counterclockwise, mirror) {
        (90, None) => Rotate270,
        (180, None) => Rotate180,
        (270, None) => Rotate90,
        (0, Some(0)) | (180, Some(1)) => FlipVertical,
        (0, Some(1)) | (180, Some(0)) => FlipHorizontal,
        (90, Some(0)) | (270, Some(1)) => Rotate90FlipH,
        (90, Some(1)) | (270, Some(0)) => Rotate270FlipH,
        _ => NoTransforms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avif_signature_checks_the_box_not_an_mp4_filename_or_payload() {
        assert!(is_avif(b"\0\0\0\x10ftypavif\0\0\0\0"));
        assert!(is_avif(b"\0\0\0\x18ftypmif1\0\0\0\0miafavif"));
        for bytes in [
            b"avif".as_slice(),
            b"\0\0\0\x10ftypheic\0\0\0\0avif",
            b"\0\0\0\x10ftypisomavif",
            b"\0\0\0\x18ftypavif\0\0\0\0",
            b"\0\0\0\x08ftypavif\0\0\0\0",
        ] {
            assert!(!is_avif(bytes));
        }
    }

    #[test]
    fn truncated_photos_fail_cleanly() {
        for bytes in [
            b"\xff\xd8\xff\xe0".as_slice(),
            b"\xff\x0a",
            b"\0\0\0\x0cJXL \r\n\x87\n",
            b"RIFF\x08\0\0\0WEBP",
            b"\0\0\0\x10ftypavif\0\0\0\0",
        ] {
            assert!(decode(bytes).is_err());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn avif_turns_counterclockwise_before_mirroring() {
        use Orientation::*;
        let source = image::GrayImage::from_raw(3, 2, vec![1, 2, 3, 4, 5, 6]).unwrap();
        for (degrees, rotate) in [
            (0, NoTransforms),
            (90, Rotate270),
            (180, Rotate180),
            (270, Rotate90),
        ] {
            for (axis, flip) in [
                (None, NoTransforms),
                (Some(0), FlipVertical),
                (Some(1), FlipHorizontal),
            ] {
                let mut expected = DynamicImage::ImageLuma8(source.clone());
                let mut actual = expected.clone();
                expected.apply_orientation(rotate);
                expected.apply_orientation(flip);
                actual.apply_orientation(avif_orientation(degrees, axis));
                assert_eq!(actual, expected);
            }
        }
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn avif_keeps_supported_colour_spaces_without_guessing_unknown_codes() {
        for (primaries, transfer) in [(12, 13), (9, 14), (1, 1)] {
            let icc = avif_colour_profile(primaries, transfer).unwrap();
            let profile = moxcms::ColorProfile::new_from_slice(&icc).unwrap();
            assert!(profile.red_trc.is_some());
        }
        for (primaries, transfer) in [(1, 13), (2, 2), (12, 2), (255, 1), (1, 1000)] {
            assert!(avif_colour_profile(primaries, transfer).is_none());
        }
    }

    #[test]
    fn hidden_colour_does_not_bleed_into_small_pictures() {
        let picture =
            image::RgbaImage::from_raw(2, 1, vec![244, 10, 3, 255, 0, 0, 255, 0]).unwrap();
        let tiny = resample(picture.into(), |img| img.thumbnail(1, 1));
        let pixel = tiny.as_rgba8().unwrap().get_pixel(0, 0);
        assert_eq!(&pixel.0[..3], &[244, 10, 3]);
        assert!(pixel[3].abs_diff(128) <= 1);
    }

    #[test]
    fn display_converts_tagged_rgb_and_keeps_opacity() {
        let pixels = image::RgbaImage::from_pixel(1, 1, image::Rgba([180, 75, 45, 120]));
        let p3 = moxcms::ColorProfile::new_display_p3().encode().unwrap();
        let converted = display_rgba(pixels.clone().into(), Some(&p3));
        let pixel = converted.get_pixel(0, 0);
        assert!(pixel[0] > 180 && pixel[1] < 75 && pixel[2] < 45);
        assert_eq!(pixel[3], 120);
        assert_eq!(display_rgba(pixels.clone().into(), Some(b"broken")), pixels);
        assert_eq!(display_rgba(pixels.clone().into(), None), pixels);
    }
}
