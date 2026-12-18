use super::{Encoded, Format, Options, PhotoCopy, digest};
use crate::{thumbs, web_images};
use image::{
    ColorType, DynamicImage, ImageEncoder,
    codecs::{
        jpeg::JpegEncoder, openexr::OpenExrEncoder, png::PngEncoder, tiff::TiffEncoder,
        webp::WebPEncoder,
    },
    imageops::FilterType,
};
use loom_reel::photo;
use std::{borrow::Cow, io::Cursor};

/// Decode and orient only once, even when all eight outputs are requested.
pub(super) struct Picture {
    pixels: DynamicImage,
    linear: bool,
    icc: Option<Vec<u8>>,
    pub exif: Option<Vec<u8>>,
}

impl Picture {
    pub fn open(bytes: &[u8], options: &Options) -> Result<Self, String> {
        let (
            photo::Decoded {
                mut image,
                icc,
                orientation,
            },
            linear,
        ) = photo::decode_original(bytes)?;
        if image.width() == 0 || image.height() == 0 {
            return Err("The picture has no pixels.".into());
        }
        if let Some(limit) = options.max_edge
            && limit > 0
            && image.width().max(image.height()) > limit
        {
            image = if linear {
                resize_linear(image, limit)
            } else {
                photo::resample(image, |img| img.resize(limit, limit, FilterType::Lanczos3))
            };
        }
        image.apply_orientation(orientation);
        let exif = if options.keep_exif && options.formats.iter().any(|f| f.supports_exif()) {
            photo::upright_exif(bytes)
        } else {
            None
        };
        Ok(Self {
            pixels: image,
            linear,
            icc,
            exif,
        })
    }

    pub fn encode(&self, name: &str, format: Format, options: &Options) -> Result<Encoded, String> {
        let color = self.pixels.color();
        let high = color.bits_per_pixel() > 8 * u16::from(color.channel_count());
        let depth = format.depth(high);
        let exif = self.exif.as_deref().filter(|_| format.supports_exif());
        let icc = self.icc.as_deref();
        let mut out = Vec::new();
        let mut pixels = Cow::Borrowed(&self.pixels);
        if self.linear && format != Format::OpenExr {
            photo::linear_to_srgb(pixels.to_mut());
        }
        match format {
            Format::Jpeg => {
                if color.has_alpha() {
                    pixels = Cow::Owned(thumbs::flatten(&pixels).into());
                } else if !matches!(color, ColorType::L8 | ColorType::Rgb8) {
                    pixels = Cow::Owned(pixels.to_rgb8().into());
                }
                write(
                    JpegEncoder::new_with_quality(&mut out, options.quality),
                    &pixels,
                    icc,
                    exif,
                )?;
            }
            Format::WebP => {
                let pixels = rgb(&pixels, false);
                write(WebPEncoder::new_lossless(&mut out), &pixels, icc, exif)?;
            }
            Format::Png | Format::Tiff => {
                if matches!(color, ColorType::Rgb32F | ColorType::Rgba32F)
                    || (format == Format::Tiff && matches!(color, ColorType::La8 | ColorType::La16))
                {
                    // Expand grey + alpha to RGBA for TIFF. Both precisions
                    // keep their original sample values and opacity.
                    pixels = Cow::Owned(rgb(&pixels, high).into_owned());
                }
                if format == Format::Png {
                    write(PngEncoder::new(&mut out), &pixels, icc, exif)?;
                } else {
                    write(TiffEncoder::new(Cursor::new(&mut out)), &pixels, icc, None)?;
                }
            }
            Format::JpegXl => {
                let pixels = if icc.is_some() {
                    if high {
                        Cow::Owned(photo::display_rgb16(&pixels, icc)?)
                    } else {
                        let srgb: DynamicImage =
                            photo::display_rgba(pixels.into_owned(), icc).into();
                        Cow::Owned(if color.has_alpha() {
                            srgb
                        } else {
                            srgb.into_rgb8().into()
                        })
                    }
                } else {
                    rgb(&pixels, high)
                };
                web_images::encode_jxl(&pixels, &mut out)?;
                if let Some(exif) = exif {
                    out = jxl_with_exif(&out, exif)?;
                }
            }
            Format::Avif | Format::Heic => {
                out = heif(&pixels, format, options, high, icc, exif)?;
            }
            Format::OpenExr => {
                if !self.linear {
                    if icc.is_some() {
                        pixels = Cow::Owned(photo::display_rgb16(&pixels, icc)?);
                    }
                    let mut linear = if color.has_alpha() {
                        DynamicImage::ImageRgba32F(pixels.to_rgba32f())
                    } else {
                        DynamicImage::ImageRgb32F(pixels.to_rgb32f())
                    };
                    photo::srgb_to_linear(&mut linear);
                    pixels = Cow::Owned(linear);
                }
                write(
                    OpenExrEncoder::new(Cursor::new(&mut out)),
                    &pixels,
                    None,
                    None,
                )?;
            }
        }
        let dims = (self.pixels.width(), self.pixels.height());
        let copy = PhotoCopy::new(name, format, dims, depth, out.len() as u64, digest(&out));
        Ok(Encoded { copy, bytes: out })
    }
}

fn rgb(image: &DynamicImage, high: bool) -> Cow<'_, DynamicImage> {
    match (image.color(), high) {
        (ColorType::Rgb8 | ColorType::Rgba8, false)
        | (ColorType::Rgb16 | ColorType::Rgba16, true) => Cow::Borrowed(image),
        (c, true) if c.has_alpha() => Cow::Owned(image.to_rgba16().into()),
        (_, true) => Cow::Owned(image.to_rgb16().into()),
        (c, false) if c.has_alpha() => Cow::Owned(image.to_rgba8().into()),
        (_, false) => Cow::Owned(image.to_rgb8().into()),
    }
}

fn write(
    mut encoder: impl ImageEncoder,
    image: &DynamicImage,
    icc: Option<&[u8]>,
    exif: Option<&[u8]>,
) -> Result<(), String> {
    if let Some(profile) = icc {
        encoder
            .set_icc_profile(profile.to_vec())
            .map_err(|e| e.to_string())?;
    }
    if let Some(exif) = exif {
        encoder
            .set_exif_metadata(exif.to_vec())
            .map_err(|e| e.to_string())?;
    }
    encoder
        .write_image(
            image.as_bytes(),
            image.width(),
            image.height(),
            image.color().into(),
        )
        .map_err(|e| e.to_string())
}

// The JPEG XL writer supplies a bare codestream. EXIF lives in its own
// container box, with a zero offset to the start of the TIFF header.
fn jxl_with_exif(stream: &[u8], exif: &[u8]) -> Result<Vec<u8>, String> {
    let mut file = b"\0\0\0\x0cJXL \r\n\x87\n\0\0\0\x14ftypjxl \0\0\0\0jxl ".to_vec();
    let len = u32::try_from(exif.len())
        .ok()
        .and_then(|n| n.checked_add(12))
        .ok_or("Camera metadata is too large.")?;
    file.extend_from_slice(&len.to_be_bytes());
    file.extend_from_slice(b"Exif\0\0\0\0");
    file.extend_from_slice(exif);
    file.extend_from_slice(b"\0\0\0\0jxlc");
    file.extend_from_slice(stream);
    Ok(file)
}

fn heif(
    pixels: &DynamicImage,
    format: Format,
    options: &Options,
    high: bool,
    icc: Option<&[u8]>,
    exif: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    use heifer::{EncodeCodec, EncodeFormat, EncodeOptions, EncodeSpeed};
    let settings = EncodeOptions::new()
        .with_codec(if format == Format::Avif {
            EncodeCodec::Av1
        } else {
            EncodeCodec::Hevc
        })
        .with_format(if options.lossless {
            EncodeFormat::Lossless
        } else {
            EncodeFormat::Ycbcr420
        })
        .with_quality(options.quality)
        .with_bit_depth(format.depth(high))
        .with_max_threads(1)
        .with_speed(EncodeSpeed::Fast);
    let mut metadata = heifer::Metadata::new();
    metadata.icc_profile = icc.map(<[u8]>::to_vec);
    metadata.exif = exif.map(<[u8]>::to_vec);
    let data = if high {
        pixels.to_rgba16().into_raw()
    } else {
        let rgba = pixels.as_rgba8();
        if let Some(p) = rgba {
            p.iter().copied().map(u16::from).collect()
        } else {
            pixels
                .to_rgba8()
                .into_raw()
                .into_iter()
                .map(u16::from)
                .collect()
        }
    };
    let raw = heifer::Image::new(
        pixels.width(),
        pixels.height(),
        if high { 16 } else { 8 },
        pixels.color().has_alpha(),
        data,
    );
    heifer::encode_with_metadata(&raw, &metadata, &settings).map_err(|e| e.to_string())
}

/// Area average in linear light. The generic integer resize path clips HDR
/// highlights to white. Weight by coverage so clear pixels don't leak colour.
fn resize_linear(image: DynamicImage, limit: u32) -> DynamicImage {
    let alpha = image.color().has_alpha();
    let src = image.into_rgba32f();
    let (w, h) = (src.width(), src.height());
    let scale = f64::from(limit) / f64::from(w.max(h));
    let target = |n: u32| (f64::from(n) * scale).round().max(1.) as u32;
    let (tw, th) = (target(w), target(h));
    let (dx, dy) = (f64::from(w) / f64::from(tw), f64::from(h) / f64::from(th));
    let result = image::Rgba32FImage::from_fn(tw, th, |x, y| {
        let (l, t) = (f64::from(x) * dx, f64::from(y) * dy);
        let (r, b) = (l + dx, t + dy);
        let mut sum = [0_f64; 4];
        for v in t as u32..(b.ceil() as u32).min(h) {
            for u in l as u32..(r.ceil() as u32).min(w) {
                let p = src.get_pixel(u, v);
                let (x, y) = (f64::from(u), f64::from(v));
                let area = ((x + 1.).min(r) - x.max(l)) * ((y + 1.).min(b) - y.max(t));
                let coverage = area * f64::from(p[3]);
                for i in 0..3 {
                    sum[i] += f64::from(p[i]) * coverage;
                }
                sum[3] += coverage;
            }
        }
        if sum[3] != 0. {
            for i in 0..3 {
                sum[i] /= sum[3];
            }
        }
        sum[3] /= dx * dy;
        image::Rgba(sum.map(|v| v as f32))
    });
    let result = DynamicImage::ImageRgba32F(result);
    if alpha {
        result
    } else {
        result.into_rgb32f().into()
    }
}
