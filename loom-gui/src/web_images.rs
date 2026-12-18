//! The same numbered web pictures in a desktop library and a browser ZIP.
//! The full picture is resized once, then supplies the thumbnail.

use crate::thumbs::{Decoded, on_white};
use image::codecs::{avif::AvifEncoder, jpeg::JpegEncoder, webp::WebPEncoder};
use image::{DynamicImage, ImageEncoder as _, imageops::FilterType};
use loom_core::photo::WebFormat;
use loom_reel::photo::display_rgba;
use zune_core::{bit_depth::BitDepth, colorspace::ColorSpace, options::EncoderOptions};

pub const WEB_FULL: u32 = 2048;
pub const WEB_THUMB: u32 = 600;

pub type Pair = (Vec<u8>, Vec<u8>);

pub struct WebCopies {
    pub primary: Pair,
    pub fallback: Option<Pair>,
    pub size: (u32, u32),
}

#[cfg(any(test, not(target_arch = "wasm32")))]
pub fn make(decoded: Decoded, format: WebFormat) -> Result<Pair, String> {
    Ok(make_pairs(decoded, format, false)?.primary)
}

/// Encode the website's JPEG XL fallback from the same prepared pixels.
/// Images-only ZIPs and consolidation still write just the requested pair.
pub fn make_pairs(decoded: Decoded, format: WebFormat, website: bool) -> Result<WebCopies, String> {
    let Decoded {
        image,
        mut icc,
        orientation,
    } = decoded;
    if image.width() == 0 || image.height() == 0 {
        return Err("The picture has no pixels.".into());
    }
    // JPEG has no alpha. Composite before filtering so transparent pixels
    // with hidden colour do not bleed into the surrounding white.
    let image = if format == WebFormat::Jpeg {
        DynamicImage::ImageRgb8(on_white(image))
    } else {
        image
    };
    let mut big = fit(image, WEB_FULL);
    big.apply_orientation(orientation);
    let size = (big.width(), big.height());
    // JPEG and WebP carry the source profile. Our XL and AVIF writers
    // describe sRGB, so convert tagged colour before handing them pixels.
    let alpha = big.color().has_alpha();
    if matches!(format, WebFormat::JpegXl | WebFormat::Avif) && icc.is_some() {
        big = DynamicImage::ImageRgba8(display_rgba(big, icc.take().as_deref()));
    }
    let big = if alpha {
        DynamicImage::ImageRgba8(big.into_rgba8())
    } else {
        DynamicImage::ImageRgb8(big.into_rgb8())
    };
    let full = encode(&big, format, icc.clone())?;
    let fallback = (website && format == WebFormat::JpegXl)
        .then(|| encode(&big, WebFormat::WebP, None))
        .transpose()?;
    // Don't recompress an image that already fits both sizes.
    if big.width().max(big.height()) <= WEB_THUMB {
        return Ok(WebCopies {
            primary: (full.clone(), full),
            fallback: fallback.map(|f| (f.clone(), f)),
            size,
        });
    }
    let small = fit(big, WEB_THUMB);
    let thumb = encode(&small, format, icc)?;
    let extra = match fallback {
        Some(f) => Some((f, encode(&small, WebFormat::WebP, None)?)),
        None => None,
    };
    Ok(WebCopies {
        primary: (full, thumb),
        fallback: extra,
        size,
    })
}

fn fit(image: DynamicImage, limit: u32) -> DynamicImage {
    if image.width().max(image.height()) <= limit {
        image
    } else {
        loom_reel::photo::resample(image, |img| img.resize(limit, limit, FilterType::Lanczos3))
    }
}

fn encode(
    image: &DynamicImage,
    format: WebFormat,
    icc: Option<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let (w, h) = (image.width(), image.height());
    let pixels = image.as_bytes();
    let color = image.color().into();
    match format {
        WebFormat::Jpeg => {
            let mut encoder = JpegEncoder::new_with_quality(&mut out, 85);
            if let Some(profile) = icc {
                let _ = encoder.set_icc_profile(profile);
            }
            encoder.write_image(pixels, w, h, color)
        }
        WebFormat::WebP => {
            let mut encoder = WebPEncoder::new_lossless(&mut out);
            if let Some(profile) = icc {
                let _ = encoder.set_icc_profile(profile);
            }
            encoder.write_image(pixels, w, h, color)
        }
        WebFormat::JpegXl => {
            encode_jxl(image, &mut out)?;
            Ok(())
        }
        WebFormat::Avif => {
            let speed = if cfg!(target_arch = "wasm32") { 10 } else { 8 };
            AvifEncoder::new_with_speed_quality(&mut out, speed, 80)
                .write_image(pixels, w, h, color)
        }
    }
    .map_err(|e| e.to_string())?;
    Ok(out)
}

/// Both Web images and Convert write lossless modular JPEG XL.
pub(crate) fn encode_jxl(image: &DynamicImage, out: &mut Vec<u8>) -> Result<(), String> {
    let space = if image.color().has_alpha() {
        ColorSpace::RGBA
    } else {
        ColorSpace::RGB
    };
    let depth = match image.color() {
        image::ColorType::Rgb8 | image::ColorType::Rgba8 => BitDepth::Eight,
        image::ColorType::Rgb16 | image::ColorType::Rgba16 => BitDepth::Sixteen,
        _ => return Err("JPEG XL needs RGB or RGBA pixels.".into()),
    };
    let options = EncoderOptions::new(
        image.width() as usize,
        image.height() as usize,
        space,
        depth,
    );
    zune_jpegxl::JxlSimpleEncoder::new(image.as_bytes(), options)
        .encode(out)
        .map_err(|e| format!("JPEG XL encoding failed. {e:?}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thumbs::decode;
    use image::{Rgba, RgbaImage, metadata::Orientation};

    fn chart() -> Decoded {
        let image = RgbaImage::from_fn(96, 64, |x, y| {
            Rgba(match (x < 48, y < 32) {
                (true, true) => [221, 15, 10, 255],
                (false, true) => [10, 210, 15, 255],
                (true, false) => [11, 25, 222, 128],
                (false, false) => [0, 0, 0, 0],
            })
        });
        Decoded {
            image: image.into(),
            icc: None,
            orientation: Orientation::Rotate90,
        }
    }

    #[test]
    fn large_jpeg_xl_bands_join_without_skipping_or_repeating_rows() {
        // Just over four megapixels. The last band is shorter than the first.
        let (w, h) = (2048, 2051);
        let pixels =
            image::GrayImage::from_fn(w, h, |x, y| image::Luma([(x ^ y ^ (y >> 6)) as u8]));
        let options =
            EncoderOptions::new(w as usize, h as usize, ColorSpace::Luma, BitDepth::Eight);
        let mut data = Vec::new();
        zune_jpegxl::JxlSimpleEncoder::new(pixels.as_raw(), options)
            .encode(&mut data)
            .unwrap();
        let picture = decode(&data).unwrap().image;
        assert_eq!(picture.as_luma8().unwrap(), &pixels);
    }

    #[test]
    fn raw_and_boxed_jpeg_xl_keep_sixteen_bit_samples() {
        let values = [0u16, 173, 65535, 53201, 21201, 24576];
        let pixels: Vec<u8> = values.iter().flat_map(|v| v.to_ne_bytes()).collect();
        let mut raw = Vec::new();
        let options = EncoderOptions::new(3, 2, ColorSpace::Luma, BitDepth::Sixteen);
        zune_jpegxl::JxlSimpleEncoder::new(&pixels, options)
            .encode(&mut raw)
            .unwrap();
        let mut container = b"\0\0\0\x0cJXL \r\n\x87\n\0\0\0\x14ftypjxl \0\0\0\0jxl ".to_vec();
        container.extend_from_slice(&((raw.len() + 8) as u32).to_be_bytes());
        container.extend_from_slice(b"jxlc");
        container.extend_from_slice(&raw);
        for bytes in [&raw, &container] {
            let decoded = decode(bytes).unwrap().image;
            assert_eq!(decoded.as_luma16().unwrap().as_raw(), &values);
        }
    }

    #[test]
    fn feed_size_matches_the_resized_and_rotated_web_copy() {
        let source = Decoded {
            image: image::RgbImage::new(4096, 512).into(),
            icc: None,
            orientation: Orientation::Rotate90,
        };
        let copies = make_pairs(source, WebFormat::WebP, true).unwrap();
        assert_eq!(copies.size, (256, 2048));
        let image = decode(&copies.primary.0).unwrap().image;
        assert_eq!(copies.size, (image.width(), image.height()));
    }

    #[test]
    fn every_website_format_is_readable_oriented_and_handles_alpha() {
        for format in WebFormat::ALL {
            let copies = make_pairs(chart(), format, true).unwrap();
            assert_eq!(copies.size, (64, 96));
            let (full, thumb) = copies.primary;
            assert_eq!(full, thumb);
            assert!(match format {
                WebFormat::Jpeg => full.starts_with(b"\xff\xd8"),
                WebFormat::JpegXl => full.starts_with(b"\xff\x0a"),
                WebFormat::WebP => &full[8..12] == b"WEBP",
                WebFormat::Avif => loom_reel::photo::is_avif(&full),
            });
            let pic = decode(&full).unwrap_or_else(|e| panic!("{format:?}: {e}"));
            assert_eq!(pic.orientation, Orientation::NoTransforms);
            let rgba = pic.image.into_rgba8();
            assert_eq!(rgba.dimensions(), (64, 96), "{format:?}");
            let at = |x, y| rgba.get_pixel(x, y).0;
            assert!(at(48, 24)[0] > 195, "{format:?} {:?}", at(48, 24));
            assert!(at(48, 72)[1] > 180, "{format:?} {:?}", at(48, 72));
            assert!(at(16, 24)[2] > 195, "{format:?} {:?}", at(16, 24));
            if format == WebFormat::Jpeg {
                assert!(at(16, 72).iter().all(|&c| c > 245));
                assert!((120..150).contains(&at(16, 24)[0]));
            } else {
                assert!(
                    at(16, 24)[3].abs_diff(128) < 4,
                    "{format:?} {:?}",
                    at(16, 24)
                );
                assert!(at(16, 72)[3] < 4, "{format:?}");
            }
        }
    }

    #[test]
    fn lossless_outputs_preserve_opaque_pixels_and_resize_large_photos() {
        let input = image::RgbImage::from_fn(913, 29, |x, y| {
            image::Rgb([x as u8, y as u8, (x ^ y) as u8])
        });
        for format in [WebFormat::JpegXl, WebFormat::WebP] {
            let source = Decoded {
                image: input.clone().into(),
                icc: None,
                orientation: Orientation::NoTransforms,
            };
            let (full, thumb) = make(source, format).unwrap();
            assert_eq!(decode(&full).unwrap().image.into_rgb8(), input);
            let thumb = decode(&thumb).unwrap().image.into_rgb8();
            assert_eq!(thumb.dimensions(), (600, 19));
        }
    }
}
