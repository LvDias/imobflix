use std::io::Cursor;

use image::codecs::jpeg::JpegDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageResult, Limits};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use webp::Encoder;

use crate::application::ports::{PhotoPreparer, PreparedVersion, UnreadablePhoto};
use crate::enterprise::value_objects::{PhotoFile, PhotoType, PhotoVersion};

const QUALITY: f32 = 80.0;
/// The largest side that WebP can hold.
const MAX_SIDE: u32 = 16_383;
const MAX_PIXELS: u64 = 50_000_000;
const MAX_DECODED_BYTES: u64 = 200 * 1024 * 1024;

pub struct WebpPreparer;

impl PhotoPreparer for WebpPreparer {
    fn prepare(&self, original: Vec<u8>) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
        let file = PhotoFile::parse(original).map_err(|_| UnreadablePhoto)?;
        let photo_type = file.photo_type();
        let source = Cursor::new(file.into_bytes());
        match photo_type {
            PhotoType::Jpg => prepare(JpegDecoder::new(source)),
            PhotoType::Png => prepare(PngDecoder::new(source)),
            PhotoType::Webp => prepare(WebPDecoder::new(source)),
        }
    }
}

fn prepare(
    decoder: ImageResult<impl ImageDecoder>,
) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
    let mut decoder = decoder.map_err(unreadable)?;
    let (width, height) = decoder.dimensions();
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MAX_PIXELS || decoder.total_bytes() > MAX_DECODED_BYTES {
        return Err(UnreadablePhoto);
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    decoder.set_limits(limits).map_err(unreadable)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let profile = decoder.icc_profile().ok().flatten();
    let photo = DynamicImage::from_decoder(decoder).map_err(unreadable)?;

    let is_sideways = matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    let versions = match is_sideways {
        true => PhotoVersion::of(height, width),
        false => PhotoVersion::of(width, height),
    };
    let largest = versions.last().copied().ok_or(UnreadablePhoto)?;
    let (across, down) = match is_sideways {
        true => (largest.height, largest.width),
        false => (largest.width, largest.height),
    };
    let mut photo = eight_bits(reduced(photo, across, down));
    photo.apply_orientation(orientation);
    let photo = in_srgb(photo, profile.as_deref());
    versions
        .into_iter()
        .map(|version| {
            let webp = match version == largest {
                true => encoded(&photo)?,
                false => encoded(&resized(&photo, version.width, version.height))?,
            };
            Ok(PreparedVersion { version, webp })
        })
        .collect()
}

fn unreadable(_: image::ImageError) -> UnreadablePhoto {
    UnreadablePhoto
}

fn resized(photo: &DynamicImage, width: u32, height: u32) -> DynamicImage {
    photo.resize_exact(width, height, FilterType::Lanczos3)
}

/// The good filter takes much more memory than the photo, so a large one is first reduced to twice the size.
fn reduced(photo: DynamicImage, width: u32, height: u32) -> DynamicImage {
    if (photo.width(), photo.height()) == (width, height) {
        return photo;
    }
    let halfway = match photo.width() / 2 > width && photo.height() / 2 > height {
        true => photo.thumbnail_exact(width * 2, height * 2),
        false => photo,
    };
    resized(&halfway, width, height)
}

fn eight_bits(photo: DynamicImage) -> DynamicImage {
    match photo.color().has_alpha() {
        true => photo.into_rgba8().into(),
        false => photo.into_rgb8().into(),
    }
}

fn in_srgb(photo: DynamicImage, profile: Option<&[u8]>) -> DynamicImage {
    let Some(profile) = profile
        .and_then(|bytes| ColorProfile::new_from_slice(bytes).ok())
        .filter(|profile| profile.color_space == DataColorSpace::Rgb)
    else {
        return photo;
    };
    let layout = match photo.color().has_alpha() {
        true => Layout::Rgba,
        false => Layout::Rgb,
    };
    let srgb = ColorProfile::new_srgb();
    let Ok(transform) =
        profile.create_transform_8bit(layout, &srgb, layout, TransformOptions::default())
    else {
        return photo;
    };
    let mut converted = photo.clone();
    let is_converted = match &mut converted {
        DynamicImage::ImageRgb8(pixels) => transform.transform(photo.as_bytes(), pixels).is_ok(),
        DynamicImage::ImageRgba8(pixels) => transform.transform(photo.as_bytes(), pixels).is_ok(),
        _ => false,
    };
    match is_converted {
        true => converted,
        false => photo,
    }
}

fn encoded(photo: &DynamicImage) -> Result<Vec<u8>, UnreadablePhoto> {
    let (width, height) = (photo.width(), photo.height());
    let encoder = match photo.color().has_alpha() {
        true => Encoder::from_rgba(photo.as_bytes(), width, height),
        false => Encoder::from_rgb(photo.as_bytes(), width, height),
    };
    let webp = encoder.encode_simple(false, QUALITY);
    Ok(webp.map_err(|_| UnreadablePhoto)?.to_vec())
}

#[cfg(test)]
pub mod tests {
    use image::codecs::jpeg::JpegEncoder;
    use image::{GenericImageView, ImageEncoder, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

    use super::*;

    /// Red on the left half and blue on the right.
    fn halves(width: u32, height: u32) -> RgbImage {
        RgbImage::from_fn(width, height, |x, _| match x < width / 2 {
            true => Rgb([220, 20, 20]),
            false => Rgb([20, 20, 220]),
        })
    }

    pub fn jpg(width: u32, height: u32) -> Vec<u8> {
        jpg_of(&halves(width, height), None)
    }

    fn jpg_of(photo: &RgbImage, profile: Option<Vec<u8>>) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut bytes, 95);
        if let Some(profile) = profile {
            encoder.set_icc_profile(profile).unwrap();
        }
        encoder.encode_image(photo).unwrap();
        bytes
    }

    pub const CAMERA: &[u8] = b"CameraInventada";
    /// 16 degrees, 41 minutes and 12.34 seconds, as three fractions.
    pub const LATITUDE: [u8; 24] = [
        0, 0, 0, 16, 0, 0, 0, 1, 0, 0, 0, 41, 0, 0, 0, 1, 0, 0, 0x04, 0xD2, 0, 0, 0, 100,
    ];

    /// The same photo with the camera, the place and the rotation where a phone writes them.
    pub fn with_place(jpg: &[u8], rotation: u8) -> Vec<u8> {
        let mut exif = b"Exif\0\0MM\0\x2A\0\0\0\x08".to_vec();
        exif.extend([0, 3]);
        exif.extend([0x01, 0x0F, 0, 2, 0, 0, 0, 16, 0, 0, 0, 50]);
        exif.extend([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, rotation, 0, 0]);
        exif.extend([0x88, 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 66]);
        exif.extend([0; 4]);
        exif.extend(CAMERA);
        exif.push(0);
        exif.extend([0, 2]);
        exif.extend([0, 1, 0, 2, 0, 0, 0, 2, b'S', 0, 0, 0]);
        exif.extend([0, 2, 0, 5, 0, 0, 0, 3, 0, 0, 0, 96]);
        exif.extend([0; 4]);
        exif.extend(LATITUDE);
        let mut xmp = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        xmp.extend(b"<x:xmpmeta>");
        xmp.extend(CAMERA);
        xmp.extend(b"</x:xmpmeta>");
        let mut bytes = jpg[..2].to_vec();
        for segment in [exif, xmp] {
            bytes.extend([0xFF, 0xE1]);
            bytes.extend(u16::try_from(segment.len() + 2).unwrap().to_be_bytes());
            bytes.extend(segment);
        }
        bytes.extend(&jpg[2..]);
        bytes
    }

    pub fn holds(bytes: &[u8], part: &[u8]) -> bool {
        bytes.windows(part.len()).any(|window| window == part)
    }

    fn sizes(versions: &[PreparedVersion]) -> Vec<(u32, u32)> {
        let sizes = versions.iter().map(|prepared| prepared.version);
        sizes.map(|size| (size.width, size.height)).collect()
    }

    fn opened(prepared: &PreparedVersion) -> DynamicImage {
        let photo = image::load_from_memory_with_format(&prepared.webp, ImageFormat::WebP).unwrap();
        let PhotoVersion { width, height } = prepared.version;
        assert_eq!((photo.width(), photo.height()), (width, height));
        photo
    }

    fn png(photo: &DynamicImage) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        photo.write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    fn is_close(pixel: Rgba<u8>, expected: [u8; 3]) -> bool {
        let pairs = pixel.0.iter().zip(expected);
        pairs.into_iter().all(|(a, b)| a.abs_diff(b) <= 14)
    }

    #[test]
    fn a_rotated_photo_with_its_place_is_turned_and_loses_the_place_in_every_version() {
        let sent = with_place(&jpg(400, 200), 6);
        assert!(holds(&sent, CAMERA) && holds(&sent, &LATITUDE));

        let versions = WebpPreparer.prepare(sent).unwrap();

        assert_eq!(sizes(&versions), [(200, 400)]);
        let versions = [
            versions,
            WebpPreparer.prepare(with_place(&jpg(200, 700), 6)).unwrap(),
        ];
        assert_eq!(sizes(&versions[1]), [(320, 91), (640, 183), (700, 200)]);
        for prepared in versions.iter().flatten() {
            for part in [CAMERA, &LATITUDE, b"Exif", b"EXIF", b"XMP", b"xmpmeta"] {
                assert!(!holds(&prepared.webp, part), "{part:?}");
            }
        }
        // Turned to the right, what was on the left is on top.
        let photo = opened(&versions[0][0]);
        assert!(is_close(photo.get_pixel(100, 40), [220, 20, 20]));
        assert!(is_close(photo.get_pixel(100, 360), [20, 20, 220]));
    }

    #[test]
    fn a_large_photo_has_four_versions_and_each_one_opens_with_its_size() {
        let versions = WebpPreparer.prepare(jpg(3850, 200)).unwrap();
        assert_eq!(
            sizes(&versions),
            [(320, 17), (640, 33), (1024, 53), (1920, 100)]
        );
        for prepared in &versions {
            let photo = opened(prepared);
            let (x, y) = (prepared.version.width / 4, prepared.version.height / 2);
            assert!(is_close(photo.get_pixel(x, y), [220, 20, 20]));
        }
    }

    #[test]
    fn the_colors_of_a_phone_are_converted_and_not_only_relabelled() {
        let flat = RgbImage::from_pixel(64, 64, Rgb([200, 100, 50]));
        let p3 = ColorProfile::new_display_p3().encode().unwrap();
        let center = |bytes| {
            let versions = WebpPreparer.prepare(bytes).unwrap();
            opened(&versions[0]).get_pixel(32, 32)
        };
        assert!(is_close(center(jpg_of(&flat, None)), [200, 100, 50]));
        let converted = center(jpg_of(&flat, Some(p3)));
        // The same color in sRGB is more saturated: about 214, 96 and 34.
        assert!(converted[0] >= 208 && converted[2] <= 42, "{converted:?}");
        let broken = center(jpg_of(&flat, Some(b"not a profile".to_vec())));
        assert!(is_close(broken, [200, 100, 50]));
    }

    #[test]
    fn png_and_webp_keep_what_is_transparent() {
        let clear = RgbaImage::from_pixel(50, 40, Rgba([10, 200, 10, 0]));
        let sent = png(&clear.into());
        let versions = WebpPreparer.prepare(sent).unwrap();
        assert_eq!(sizes(&versions), [(50, 40)]);
        assert_eq!(opened(&versions[0]).get_pixel(5, 5)[3], 0);
        let again = WebpPreparer.prepare(versions[0].webp.clone()).unwrap();
        assert_eq!(opened(&again[0]).get_pixel(5, 5)[3], 0);
        let gray = DynamicImage::new_luma16(30, 20);
        let versions = WebpPreparer.prepare(png(&gray)).unwrap();
        assert!(is_close(opened(&versions[0]).get_pixel(5, 5), [0, 0, 0]));
    }

    #[test]
    fn a_lie_a_broken_file_and_an_enormous_photo_are_refused_without_being_decoded() {
        let whole = jpg(300, 200);
        let mut lying = b"\x89PNG\r\n\x1a\n".to_vec();
        lying.extend(&whole);
        for bytes in [
            b"%PDF-1.7".to_vec(),
            lying,
            whole[..200].to_vec(),
            vec![0xFF, 0xD8, 0xFF],
        ] {
            assert_eq!(WebpPreparer.prepare(bytes), Err(UnreadablePhoto));
        }
        for (width, height) in [
            (60_000_u32, 60_000_u32),
            (16_384, 1),
            (1, 16_384),
            (8_000, 7_000),
        ] {
            let mut enormous = png(&DynamicImage::new_rgb8(1, 1));
            enormous[16..20].copy_from_slice(&width.to_be_bytes());
            enormous[20..24].copy_from_slice(&height.to_be_bytes());
            let checksum = crc32(&enormous[12..29]);
            enormous[29..33].copy_from_slice(&checksum.to_be_bytes());
            let started = std::time::Instant::now();
            assert_eq!(WebpPreparer.prepare(enormous), Err(UnreadablePhoto));
            assert!(started.elapsed().as_secs() < 2);
        }
    }

    fn crc32(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0, |crc: u32, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                (crc >> 1) ^ (0xEDB8_8320 * (crc & 1))
            })
        })
    }
}
