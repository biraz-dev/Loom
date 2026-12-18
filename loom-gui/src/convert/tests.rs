use super::{encode::Picture, *};
use image::{DynamicImage, ImageEncoder, ImageFormat, Rgba, RgbaImage, metadata::Orientation};
use loom_reel::photo;
use std::io::Cursor;

fn pack(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    image.write_to(&mut file, format).unwrap();
    file.into_inner()
}

fn chart() -> DynamicImage {
    RgbaImage::from_fn(45, 31, |x, y| {
        let c = if x < 22 { [229, 37, 100] } else { [6, 220, 30] };
        Rgba([c[0], c[1], c[2], if y < 15 { 255 } else { 127 }])
    })
    .into()
}

fn convert(input: &[u8], options: &Options, format: Format) -> Encoded {
    let picture = Picture::open(input, options).unwrap();
    let encoded = picture
        .encode("Çini 07.png", format, options)
        .unwrap_or_else(|e| panic!("{format:?} {e}"));
    assert_eq!(encoded.copy.digest, digest(&encoded.bytes));
    assert_eq!(encoded.copy.bytes as usize, encoded.bytes.len());
    assert!(encoded.copy.filename().starts_with("cini-07-"));
    encoded
}

#[test]
fn every_pair_of_formats_reopens_at_original_size() {
    let input = pack(&chart(), ImageFormat::Png);
    let options = Options {
        formats: Format::ALL.to_vec(),
        ..Default::default()
    };
    for from in Format::ALL {
        let file = convert(&input, &options, from);
        let picture =
            Picture::open(&file.bytes, &options).unwrap_or_else(|e| panic!("{from:?} {e}"));
        for to in Format::ALL {
            let output = picture
                .encode("frame", to, &options)
                .unwrap_or_else(|e| panic!("{from:?} -> {to:?} {e}"));
            let label = format!("{from:?} -> {to:?}");
            assert_eq!((output.copy.width, output.copy.height), (45, 31), "{label}");
            let opened = photo::decode(&output.bytes).unwrap_or_else(|e| panic!("{label} {e}"));
            let rgba = opened.image.to_rgba8();
            assert_eq!(rgba.dimensions(), (45, 31), "{label}");
            let red = rgba.get_pixel(5, 5);
            let green = rgba.get_pixel(36, 10);
            let clear = rgba.get_pixel(7, 24);
            assert!(
                red[0] > 160 && red[1] < 90 && green[1] > 145,
                "{label} {red:?} {green:?}"
            );
            if [from, to].contains(&Format::Jpeg) {
                assert_eq!(clear[3], 255, "{label}");
                assert!(clear[1] > 95, "{label} {clear:?}");
            } else {
                assert!(clear[3].abs_diff(127) <= 8, "{label} {clear:?}");
            }
        }
    }
}

#[test]
fn sixteen_bit_samples_and_lossless_modes() {
    let pixels: DynamicImage = image::ImageBuffer::from_fn(35, 33, |x, y| {
        Rgba([u16::MAX, (x * 1401) as u16, (y * 1793) as u16, 31231])
    })
    .into();
    let bytes = pack(&pixels, ImageFormat::Png);
    let options = Options {
        formats: Format::ALL.to_vec(),
        lossless: true,
        ..Default::default()
    };
    for format in [
        Format::Png,
        Format::Tiff,
        Format::JpegXl,
        Format::Heic,
        Format::Avif,
    ] {
        let out = convert(&bytes, &options, format);
        let copy = photo::decode(&out.bytes).unwrap_or_else(|e| panic!("{format:?} {e}"));
        let samples = copy
            .image
            .as_rgba16()
            .unwrap_or_else(|| panic!("{format:?} {:?}", copy.image.color()));
        let tol = if matches!(format, Format::Heic | Format::Avif) {
            assert_eq!(heifer::read_info(&out.bytes).unwrap().bit_depth, 10);
            70
        } else {
            0
        };
        for (i, (v, s)) in samples
            .iter()
            .zip(pixels.as_rgba16().unwrap().iter())
            .enumerate()
        {
            assert!(v.abs_diff(*s) <= tol, "{format:?} {i} ({v} vs {s})");
        }
    }
    let source = chart();
    for format in [Format::Avif, Format::Heic, Format::JpegXl, Format::WebP] {
        let out = convert(&pack(&source, ImageFormat::Png), &options, format);
        let copy = photo::decode(&out.bytes).unwrap_or_else(|e| panic!("{format:?} {e}"));
        assert!(copy.image.to_rgba8() == source.to_rgba8(), "{format:?}");
    }
}

#[test]
fn opt_in_metadata_does_not_rotate_an_image_twice() {
    let pixels = chart().into_rgb8();
    let mut source = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut source);
    let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0camera".to_vec();
    encoder.set_exif_metadata(exif).unwrap();
    encoder
        .write_image(&pixels, 45, 31, image::ExtendedColorType::Rgb8)
        .unwrap();
    assert_eq!(
        photo::decode(&source).unwrap().orientation,
        Orientation::Rotate90
    );
    for format in Format::ALL {
        for keep_exif in [true, false] {
            let options = Options {
                keep_exif,
                formats: vec![format],
                max_edge: Some(90),
                ..Default::default()
            };
            let out = convert(&source, &options, format);
            let read = photo::decode(&out.bytes).unwrap();
            assert_eq!(
                (read.image.width(), read.image.height()),
                (31, 45),
                "{format:?}"
            );
            assert_eq!(read.orientation, Orientation::NoTransforms, "{format:?}");
            let kept = photo::upright_exif(&out.bytes).is_some_and(|b| b.ends_with(b"camera"));
            assert_eq!(kept, keep_exif && format.supports_exif(), "{format:?}");
        }
    }
}

#[test]
fn resize_never_enlarges_and_keeps_linear_hdr_samples() {
    let floats = DynamicImage::ImageRgba32F(image::Rgba32FImage::from_pixel(
        40,
        28,
        Rgba([3.125, 0.18, -0.23, 0.25]),
    ));
    let source = pack(&floats, ImageFormat::OpenExr);
    for limit in [None, Some(100), Some(10)] {
        let options = Options {
            max_edge: limit,
            ..Default::default()
        };
        let out = convert(&source, &options, Format::OpenExr);
        assert_eq!(out.copy.depth, 32);
        let (read, linear) = photo::decode_original(&out.bytes).unwrap();
        assert!(linear);
        let expected = if limit == Some(10) { (10, 7) } else { (40, 28) };
        let pixels = read.image.as_rgba32f().unwrap();
        assert_eq!(pixels.dimensions(), expected);
        assert_eq!(pixels.get_pixel(0, 0).0, [3.125, 0.18, -0.23, 0.25]);
    }
}

#[test]
fn imports_still_images_from_the_other_readers() {
    let image: DynamicImage = image::RgbImage::from_pixel(16, 12, image::Rgb([208, 15, 11])).into();
    for format in [
        ImageFormat::Ico,
        ImageFormat::Gif,
        ImageFormat::Bmp,
        ImageFormat::Tga,
        ImageFormat::Pnm,
        ImageFormat::Qoi,
        ImageFormat::Hdr,
        ImageFormat::Farbfeld,
    ] {
        let bytes = match format {
            ImageFormat::Hdr => pack(&image.to_rgb32f().into(), format),
            ImageFormat::Farbfeld => pack(&image.to_rgba16().into(), format),
            _ => pack(&image, format),
        };
        let opened = photo::decode(&bytes).unwrap_or_else(|e| panic!("{format:?}: {e}"));
        assert_eq!((opened.image.width(), opened.image.height()), (16, 12));
        let p = opened.image.to_rgb8();
        assert!(p[(0, 0)][0] > 150, "{format:?}");
        let output = convert(&bytes, &Options::default(), Format::WebP);
        assert_eq!(output.copy.height, 12);
    }
    for pnm in [
        b"P1\n2 1\n1 0\n".as_slice(),
        b"P2\n2 1\n255\n20 80\n",
        b"P3\n2 1\n255\n20 80 12 0 0 0\n",
        b"P4\n2 1\n\x80",
        b"P5\n2 1\n255\n\x80\x10",
        b"P6\n2 1\n255\n\x80\x10\x01\x02\x03\x04",
    ] {
        assert_eq!(photo::decode(pnm).unwrap().image.width(), 2);
    }
    // One red 4×4 block in a DXT1 texture.
    let mut dds = vec![0u8; 136];
    for (at, v) in [
        (0, u32::from_le_bytes(*b"DDS ")),
        (4, 124),
        (8, 0x81007),
        (12, 4),
        (16, 4),
        (20, 8),
        (76, 32),
        (80, 4),
        (84, u32::from_le_bytes(*b"DXT1")),
        (108, 0x1000),
        (128, 0xf800),
    ] {
        dds[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    let red = photo::decode(&dds).unwrap().image.to_rgb8();
    assert_eq!(red.dimensions(), (4, 4));
    assert_eq!(red[(0, 0)].0, [255, 0, 0]);
}

#[test]
fn a_heif_sequence_is_one_still_in_the_library() {
    let frame = |color: [u16; 4]| heifer::Image::new(20, 16, 8, false, color.repeat(20 * 16));
    let frames = [frame([205, 10, 10, 255]), frame([10, 205, 10, 255])];
    for codec in [heifer::EncodeCodec::Hevc, heifer::EncodeCodec::Av1] {
        let options = heifer::EncodeOptions::new()
            .with_max_threads(1)
            .with_codec(codec);
        let file = heifer::encode_sequence(&frames, &[0.5, 0.25], &options).unwrap();
        let image = photo::decode(&file).unwrap().image.to_rgb8();
        assert_eq!(image.dimensions(), (20, 16));
        assert!(image[(4, 4)][0] > 160);
    }
}

#[test]
fn image_picker_imports_each_of_the_documented_suffixes() {
    let picker = include_str!("../../index.html")
        .lines()
        .find(|line| line.contains("id=\"loom-photos\""))
        .unwrap();
    let accepted = picker
        .split_once("accept=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    for suffix in accepted.split(',') {
        let name = format!("image{suffix}");
        assert!(
            loom_core::photo::is_image(std::path::Path::new(&name)),
            "{suffix}"
        );
    }
    for format in Format::ALL {
        let suffix = format!(".{}", format.extension());
        assert!(accepted.split(',').any(|s| s == suffix));
    }
}

#[test]
fn grayscale_and_opacity_survive_tiff_at_both_sample_sizes() {
    let sources: Vec<DynamicImage> = vec![
        image::GrayAlphaImage::from_pixel(13, 7, image::LumaA([71u8, 97])).into(),
        image::ImageBuffer::from_pixel(13, 7, image::LumaA([9139u16, 32117])).into(),
    ];
    for source in sources {
        let bytes = pack(&source, ImageFormat::Png);
        let tiff = convert(&bytes, &Options::default(), Format::Tiff);
        let read = photo::decode(&tiff.bytes).unwrap().image;
        assert_eq!(read.to_rgba16(), source.to_rgba16());
    }
}

#[test]
fn rgb_profiles_travel_with_compatible_copies() {
    let image = chart();
    let mut stream = Vec::new();
    crate::web_images::encode_jxl(&image, &mut stream).unwrap();
    let profile = photo::decode(&stream)
        .unwrap()
        .icc
        .expect("JPEG XL colour description");
    let mut tagged = Vec::new();
    let mut png = image::codecs::png::PngEncoder::new(&mut tagged);
    png.set_icc_profile(profile.clone()).unwrap();
    png.write_image(image.as_bytes(), 45, 31, image.color().into())
        .unwrap();
    for f in [
        Format::Jpeg,
        Format::Png,
        Format::Tiff,
        Format::WebP,
        Format::Heic,
        Format::Avif,
    ] {
        let file = convert(&tagged, &Options::default(), f);
        let read = photo::decode(&file.bytes).unwrap();
        assert!(
            read.icc.as_ref() == Some(&profile),
            "{f:?} lost the original colour profile"
        );
    }
}
