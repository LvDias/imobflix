use std::borrow::Cow;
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
use crate::enterprise::value_objects::{PhotoFile, PhotoKind, PhotoType, PhotoVersion};

/// The thin lines and the small numbers of a floor plan need more.
fn quality(kind: PhotoKind) -> f32 {
    match kind {
        PhotoKind::Property | PhotoKind::Development => 80.0,
        PhotoKind::FloorPlan => 95.0,
    }
}

/// The largest side that WebP can hold.
const MAX_SIDE: u32 = 16_383;
const MAX_PIXELS: u64 = 50_000_000;
const MAX_DECODED_BYTES: u64 = 200 * 1024 * 1024;
/// Of what comes before the pixels. The whole file has at most 20 MB.
const MAX_HEADER_BYTES: u64 = 32 * 1024 * 1024;
/// Of the copy that the good filter makes, of 16 bytes for each pixel.
const MAX_FILTER_BYTES: u64 = 200 * 1024 * 1024;

pub struct WebpPreparer;

impl PhotoPreparer for WebpPreparer {
    fn prepare(
        &self,
        original: Vec<u8>,
        kind: PhotoKind,
    ) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
        let quality = quality(kind);
        let file = PhotoFile::parse(original, kind).map_err(|_| UnreadablePhoto)?;
        let photo_type = file.photo_type();
        let source = Cursor::new(file.into_bytes());
        match photo_type {
            PhotoType::Jpg => prepare(JpegDecoder::new(source), quality),
            PhotoType::Png => prepare(open_png(source), quality),
            PhotoType::Webp => prepare(WebPDecoder::new(source), quality),
        }
    }
}

fn open_png(source: Cursor<Vec<u8>>) -> ImageResult<PngDecoder<Cursor<Vec<u8>>>> {
    PngDecoder::with_limits(source, limits(MAX_HEADER_BYTES))
}

fn limits(max_bytes: u64) -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(max_bytes);
    limits
}

fn prepare(
    decoder: ImageResult<impl ImageDecoder>,
    quality: f32,
) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
    let mut decoder = decoder.map_err(unreadable)?;
    let (width, height) = decoder.dimensions();
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MAX_PIXELS || decoder.total_bytes() > MAX_DECODED_BYTES {
        return Err(UnreadablePhoto);
    }
    decoder
        .set_limits(limits(MAX_DECODED_BYTES))
        .map_err(unreadable)?;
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
    let mut photo = eight_bits(reduced(Cow::Owned(photo), across, down));
    photo.apply_orientation(orientation);
    let photo = in_srgb(photo, profile.as_deref());
    versions
        .into_iter()
        .map(|version| {
            let webp = match version == largest {
                true => encoded(&photo, quality)?,
                false => encoded(
                    &reduced(Cow::Borrowed(&photo), version.width, version.height),
                    quality,
                )?,
            };
            Ok(PreparedVersion { version, webp })
        })
        .collect()
}

fn unreadable(_: image::ImageError) -> UnreadablePhoto {
    UnreadablePhoto
}

/// The good filter takes much more memory than the photo, so a large one is first reduced with the simple one.
fn reduced(photo: Cow<'_, DynamicImage>, width: u32, height: u32) -> DynamicImage {
    let first = first_step((photo.width(), photo.height()), (width, height));
    let smaller = first.map(|(width, height)| photo.thumbnail_exact(width, height));
    let photo = smaller.map_or(photo, Cow::Owned);
    match (photo.width(), photo.height()) == (width, height) {
        true => photo.into_owned(),
        false => photo.resize_exact(width, height, FilterType::Lanczos3),
    }
}

/// The size to reduce to before the good filter, whose copy is as wide as what it gets and as tall as what it gives.
fn first_step(from: (u32, u32), to: (u32, u32)) -> Option<(u32, u32)> {
    let widest = MAX_FILTER_BYTES / (16 * u64::from(to.1).max(1));
    let widest = u32::try_from(widest).unwrap_or(u32::MAX);
    let is_large = from.0 / 2 > to.0 && from.1 / 2 > to.1;
    if from == to || (!is_large && from.0 <= widest) {
        return None;
    }
    let step = |from: u32, to: u32| from.min(to.saturating_mul(2));
    let width = step(from.0, to.0).min(widest);
    match width > to.0 {
        true => Some((width, step(from.1, to.1))),
        false => Some(to),
    }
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

fn encoded(photo: &DynamicImage, quality: f32) -> Result<Vec<u8>, UnreadablePhoto> {
    let (width, height) = (photo.width(), photo.height());
    let encoder = match photo.color().has_alpha() {
        true => Encoder::from_rgba(photo.as_bytes(), width, height),
        false => Encoder::from_rgb(photo.as_bytes(), width, height),
    };
    let webp = encoder.encode_simple(false, quality);
    Ok(webp.map_err(|_| UnreadablePhoto)?.to_vec())
}

#[cfg(test)]
pub mod tests {
    use image::codecs::jpeg::JpegEncoder;
    use image::codecs::png::PngEncoder;
    use image::{
        ExtendedColorType, GenericImageView, ImageEncoder, ImageFormat, Rgb, RgbImage, Rgba,
        RgbaImage,
    };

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

        let versions = WebpPreparer.prepare(sent, PhotoKind::Property).unwrap();

        assert_eq!(sizes(&versions), [(200, 400)]);
        let versions = [
            versions,
            WebpPreparer
                .prepare(with_place(&jpg(200, 700), 6), PhotoKind::Property)
                .unwrap(),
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
        let versions = WebpPreparer
            .prepare(jpg(3850, 200), PhotoKind::Property)
            .unwrap();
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

    /// Of this process, in MB.
    fn memory(name: &str) -> u64 {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status.lines().find(|line| line.starts_with(name)).unwrap();
        let kilobytes: u64 = line.split_whitespace().nth(1).unwrap().parse().unwrap();
        kilobytes / 1024
    }

    /// One image for each process, or the largest one hides the memory of the others.
    #[test]
    #[ignore = "only .github/workflows/measure-plan-images.yml gives it an image"]
    fn measure_one_image() {
        let path = std::env::var("SAMPLE").unwrap();
        let kind = match std::env::var("KIND").unwrap().as_str() {
            "floor_plan" => PhotoKind::FloorPlan,
            "photo" => PhotoKind::Property,
            other => panic!("{other} is not a kind"),
        };
        let name = std::path::Path::new(&path).file_name().unwrap();
        let sent = std::fs::read(&path).unwrap();
        let (sent_bytes, before) = (sent.len(), memory("VmRSS:"));
        let started = std::time::Instant::now();
        let prepared = WebpPreparer.prepare(sent, kind);
        let seconds = started.elapsed().as_secs();
        let peak = memory("VmHWM:");
        let (total, versions) = match prepared {
            Ok(versions) => {
                let total: usize = versions.iter().map(|version| version.webp.len()).sum();
                let shown = versions.iter().map(|one| {
                    let size = one.version;
                    format!("{}x{}={}", size.width, size.height, one.webp.len())
                });
                (total.to_string(), shown.collect::<Vec<_>>().join(" "))
            }
            Err(UnreadablePhoto) => ("refused".into(), String::new()),
        };
        println!(
            "\nMEASURED | {} | {} | {sent_bytes} | {total} | {versions} | {before} | {peak} | {seconds} |",
            name.display(),
            quality(kind),
        );
    }

    #[test]
    fn a_drawing_keeps_its_thin_lines_better_than_a_photo() {
        let drawing = RgbImage::from_fn(640, 400, |x, y| match x % 7 == 0 || y % 11 == 0 {
            true => Rgb([200, 30, 30]),
            false => Rgb([255, 255, 255]),
        });
        let mut sent = Cursor::new(Vec::new());
        drawing.write_to(&mut sent, ImageFormat::Png).unwrap();
        let error = |kind| {
            let versions = WebpPreparer.prepare(sent.get_ref().clone(), kind).unwrap();
            let shown = opened(versions.last().unwrap()).to_rgb8();
            let pairs = shown.as_raw().iter().zip(drawing.as_raw());
            pairs.map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>()
        };
        assert!(error(PhotoKind::FloorPlan) < error(PhotoKind::Property));
    }

    #[test]
    fn the_colors_of_a_phone_are_converted_and_not_only_relabelled() {
        let flat = RgbImage::from_pixel(64, 64, Rgb([200, 100, 50]));
        let p3 = ColorProfile::new_display_p3().encode().unwrap();
        let center = |bytes| {
            let versions = WebpPreparer.prepare(bytes, PhotoKind::Property).unwrap();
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
        let versions = WebpPreparer.prepare(sent, PhotoKind::Property).unwrap();
        assert_eq!(sizes(&versions), [(50, 40)]);
        assert_eq!(opened(&versions[0]).get_pixel(5, 5)[3], 0);
        let again = WebpPreparer
            .prepare(versions[0].webp.clone(), PhotoKind::Property)
            .unwrap();
        assert_eq!(opened(&again[0]).get_pixel(5, 5)[3], 0);
        let gray = DynamicImage::new_luma16(30, 20);
        let versions = WebpPreparer
            .prepare(png(&gray), PhotoKind::Property)
            .unwrap();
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
            assert_eq!(
                WebpPreparer.prepare(bytes, PhotoKind::Property),
                Err(UnreadablePhoto)
            );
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
            assert_eq!(
                WebpPreparer.prepare(enormous, PhotoKind::Property),
                Err(UnreadablePhoto)
            );
            assert!(started.elapsed().as_secs() < 2);
        }
    }

    #[test]
    fn limits_are_set_before_opening() {
        let mut sent = Vec::new();
        let mut encoder = PngEncoder::new(&mut sent);
        let profile = vec![0; usize::try_from(2 * MAX_HEADER_BYTES).unwrap()];
        encoder.set_icc_profile(profile).unwrap();
        encoder
            .write_image(&[200, 100, 50], 1, 1, ExtendedColorType::Rgb8)
            .unwrap();
        assert!(sent.len() < 1024 * 1024);

        if let Ok(mut decoder) = open_png(Cursor::new(sent.clone())) {
            assert_eq!(decoder.icc_profile().unwrap(), None);
        }
        if let Ok(versions) = WebpPreparer.prepare(sent, PhotoKind::Property) {
            assert_eq!(sizes(&versions), [(1, 1)]);
        }
    }

    #[test]
    fn the_copy_of_the_good_filter_never_passes_its_limit() {
        for (from, to) in [
            ((8_000, 6_000), (1_920, 1_440)),
            ((6_000, 8_000), (1_920, 2_560)),
            ((3_050, 16_383), (1_920, 10_313)),
            ((1_920, 10_313), (1_024, 5_500)),
            ((1_920, 16_383), (1_024, 8_738)),
            ((4_032, 3_024), (1_920, 1_440)),
            ((1_920, 1_440), (320, 240)),
            ((16_383, 1), (1_920, 1)),
        ] {
            let (width, height) = first_step(from, to).unwrap_or(from);
            assert!((to.0..=from.0).contains(&width) && (to.1..=from.1).contains(&height));
            let is_filtered = (width, height) != to;
            let copy = u64::from(width) * u64::from(to.1) * 16;
            assert!(!is_filtered || copy <= MAX_FILTER_BYTES, "{from:?} {copy}");
        }
        // The usual photo of a phone goes straight to the good filter.
        assert_eq!(first_step((3_024, 4_032), (1_920, 2_560)), None);
    }

    fn crc32(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0, |crc: u32, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                (crc >> 1) ^ (0xEDB8_8320 * (crc & 1))
            })
        })
    }
}
