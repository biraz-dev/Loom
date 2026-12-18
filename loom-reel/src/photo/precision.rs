//! Colour transforms needed when the destination has no profile slot.
use image::DynamicImage;
use moxcms::{ColorProfile, DataColorSpace, Layout};

/// Use the full sample range when writing a high-precision sRGB copy.
pub fn display_rgb16(image: &DynamicImage, icc: Option<&[u8]>) -> Result<DynamicImage, String> {
    let mut out = if image.color().has_alpha() {
        DynamicImage::ImageRgba16(image.to_rgba16())
    } else {
        DynamicImage::ImageRgb16(image.to_rgb16())
    };
    if let Some(icc) = icc {
        let profile = ColorProfile::new_from_slice(icc).map_err(|e| e.to_string())?;
        if profile.color_space == DataColorSpace::Rgb {
            let (layout, data): (_, &mut [u16]) = match &mut out {
                DynamicImage::ImageRgba16(b) => (Layout::Rgba, b.as_mut()),
                DynamicImage::ImageRgb16(b) => (Layout::Rgb, b.as_mut()),
                _ => unreachable!(),
            };
            profile
                .create_in_place_transform_16bit(
                    layout,
                    &ColorProfile::new_srgb(),
                    Default::default(),
                )
                .map_err(|e| e.to_string())?
                .transform(data)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(out)
}

/// Both transforms preserve alpha and retain values beyond SDR white.
fn transfer(image: &mut DynamicImage, transform: fn(f32) -> f32) {
    let (stride, data): (_, &mut [f32]) = match image {
        DynamicImage::ImageRgb32F(b) => (3, b.as_mut()),
        DynamicImage::ImageRgba32F(b) => (4, b.as_mut()),
        _ => return,
    };
    for pixel in data.chunks_exact_mut(stride) {
        for v in &mut pixel[..3] {
            *v = transform(*v);
        }
    }
}

pub fn srgb_to_linear(image: &mut DynamicImage) {
    transfer(image, |v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
}

pub fn linear_to_srgb(image: &mut DynamicImage) {
    transfer(image, |v| {
        if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_values_and_alpha_survive_a_display_round_trip() {
        let values = [-0.1, 0.18, 2., 0.3];
        let mut image: DynamicImage =
            image::Rgba32FImage::from_pixel(1, 1, image::Rgba(values)).into();
        linear_to_srgb(&mut image);
        let p = image.as_rgba32f().unwrap().get_pixel(0, 0);
        assert!((p[1] - 0.46136).abs() < 0.0001 && p[2] > 1.0);
        assert_eq!(p[3], values[3]);
        srgb_to_linear(&mut image);
        let p = image.as_rgba32f().unwrap().get_pixel(0, 0);
        for (actual, expected) in p.0.into_iter().zip(values) {
            assert!((actual - expected).abs() < 0.00001);
        }
    }

    #[test]
    fn tagged_scans_keep_sixteen_bit_colour_and_alpha() {
        let pixels =
            image::ImageBuffer::from_pixel(1, 1, image::Rgba([36001u16, 19012, 4500, 32769]));
        let p3 = ColorProfile::new_display_p3().encode().unwrap();
        let rgb = display_rgb16(&pixels.into(), Some(&p3)).unwrap();
        let p = rgb.as_rgba16().unwrap().get_pixel(0, 0);
        assert!(p[0] > 36001 && p[1] < 19012);
        assert_eq!(p[3], 32769);
    }
}
