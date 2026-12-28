use std::borrow::Cow;
use std::io::{BufRead, Cursor, Seek};

use image::codecs::jpeg::JpegDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::error::LimitErrorKind;
use image::imageops::{self, FilterType};
use image::metadata::Orientation;
use image::{
    DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageResult, Limits, RgbImage, RgbaImage,
};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use webp::Encoder;

use crate::application::ports::{
    LogoPreparer, PhotoLimits, PhotoPreparer, PreparedVersion, UnreadablePhoto, UnusableLogo,
};
use crate::enterprise::value_objects::{
    MAX_VERSIONS_BYTES, PhotoFile, PhotoKind, PhotoType, PhotoVersion,
};

/// The thin lines and the small numbers of a floor plan need more. The next one is only for what does
/// not fit with the first.
fn qualities(kind: PhotoKind) -> &'static [f32] {
    match kind {
        PhotoKind::Property | PhotoKind::Development => &[80.0],
        PhotoKind::FloorPlan => &[95.0, 80.0],
    }
}

/// The largest side that WebP can hold.
const MAX_SIDE: u32 = 16_383;
const MAX_PIXELS: u64 = 50_000_000;
const MAX_DECODED_BYTES: u64 = 200 * 1024 * 1024;
/// Of what comes before the pixels. The whole file has at most 20 MB.
const MAX_HEADER_BYTES: u64 = 32 * 1024 * 1024;
/// Many may be sent at once. One that says its size after this is only refused when it is prepared.
const FIRST_LOOK_BYTES: usize = 1024 * 1024;
/// Of the copy that the good filter makes, of 16 bytes for each pixel.
const MAX_FILTER_BYTES: u64 = 200 * 1024 * 1024;
/// 4096 by 4096, with transparency.
const MAX_LOGO_BYTES: u64 = 64 * 1024 * 1024;
/// More than any photo shows of it.
const LOGO_SIDE: u32 = 512;
/// Of the width and of the height of the photo, where the logo has to fit.
const LOGO_BOX: (u32, u32) = (22, 14);
/// Of the width, to the right and below.
const LOGO_MARGIN: u32 = 3;
const LOGO_OPACITY: u32 = 85;

pub struct WebpPreparer;

impl PhotoLimits for WebpPreparer {
    fn is_too_large(&self, file: &PhotoFile) -> bool {
        let bytes = file.bytes();
        match file.photo_type() {
            // Its decoder copies everything it gets.
            PhotoType::Jpg => {
                let beginning = bytes.get(..FIRST_LOOK_BYTES).unwrap_or(bytes);
                says_too_large(JpegDecoder::new(Cursor::new(beginning)))
            }
            PhotoType::Png => says_too_large(open_png(Cursor::new(bytes), FIRST_LOOK_BYTES as u64)),
            PhotoType::Webp => says_too_large(WebPDecoder::new(Cursor::new(bytes))),
        }
    }
}

fn says_too_large(opened: ImageResult<impl ImageDecoder>) -> bool {
    match opened {
        Ok(decoder) => is_too_large(&decoder),
        Err(ImageError::Limits(error)) => error.kind() == LimitErrorKind::DimensionError,
        Err(_) => false,
    }
}

fn is_too_large(decoder: &impl ImageDecoder) -> bool {
    let (width, height) = decoder.dimensions();
    width.max(height) > MAX_SIDE
        || u64::from(width) * u64::from(height) > MAX_PIXELS
        || decoder.total_bytes() > MAX_DECODED_BYTES
}

impl PhotoPreparer for WebpPreparer {
    fn prepare(
        &self,
        original: Vec<u8>,
        kind: PhotoKind,
        logo: Option<Vec<u8>>,
    ) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
        let logo = logo.as_deref().map(kept_logo).transpose();
        let logo = logo.map_err(unreadable)?;
        prepare_file(original, kind, logo, PhotoVersion::of)
    }

    fn opens(&self, logo: &[u8]) -> bool {
        kept_logo(logo)
            .inspect_err(|error| tracing::error!(%error, "a kept logo does not open"))
            .is_ok()
    }
}

impl LogoPreparer for WebpPreparer {
    fn prepare_logo(&self, sent: PhotoFile) -> Result<Vec<u8>, UnusableLogo> {
        let photo_type = sent.photo_type();
        let source = Cursor::new(sent.into_bytes());
        let logo = match photo_type {
            PhotoType::Jpg => small_logo(JpegDecoder::new(source)),
            PhotoType::Png => small_logo(open_png(source, MAX_HEADER_BYTES)),
            PhotoType::Webp => small_logo(WebPDecoder::new(source)),
        }?;
        let mut png = Cursor::new(Vec::new());
        logo.write_to(&mut png, ImageFormat::Png)
            .map_err(unusable)?;
        Ok(png.into_inner())
    }
}

fn kept_logo(png: &[u8]) -> ImageResult<RgbaImage> {
    image::load_from_memory_with_format(png, ImageFormat::Png).map(DynamicImage::into_rgba8)
}

fn unusable(error: ImageError) -> UnusableLogo {
    match error {
        ImageError::Limits(_) => UnusableLogo::TooLarge,
        _ => UnusableLogo::Unreadable,
    }
}

fn small_logo(decoder: ImageResult<impl ImageDecoder>) -> Result<DynamicImage, UnusableLogo> {
    let mut decoder = decoder.map_err(unusable)?;
    if is_too_large(&decoder) || decoder.total_bytes() > MAX_LOGO_BYTES {
        return Err(UnusableLogo::TooLarge);
    }
    decoder
        .set_limits(limits(MAX_DECODED_BYTES))
        .map_err(unusable)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let profile = decoder.icc_profile().ok().flatten();
    let logo = DynamicImage::from_decoder(decoder)
        .map_err(unusable)?
        .into_rgba8();
    let (width, height) = logo.dimensions();
    if width == 0 || height == 0 {
        return Err(UnusableLogo::Unreadable);
    }
    let size = match width.max(height) > LOGO_SIDE {
        true => fitted((width, height), (LOGO_SIDE, LOGO_SIDE)),
        false => (width, height),
    };
    let mut logo = DynamicImage::from(resized_logo(logo, size));
    logo.apply_orientation(orientation);
    Ok(in_srgb(logo, profile.as_deref()))
}

/// The largest size with the proportion of `size` that fits in `room`, and at least one pixel.
fn fitted(size: (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let [width, height, across, down] = [size.0, size.1, room.0, room.1].map(u64::from);
    let pixels = |side: u64| u32::try_from(side).unwrap_or(u32::MAX).max(1);
    match width * down >= height * across {
        true => (room.0, pixels(height * across / width.max(1))),
        false => (pixels(width * down / height.max(1)), room.1),
    }
}

/// `color` times `by`, over `of`.
fn times(color: u8, by: u8, of: u8) -> u8 {
    let [color, by, of] = [color, by, of.max(1)].map(u32::from);
    u8::try_from((color * by + of / 2) / of).unwrap_or(u8::MAX)
}

/// What is hidden under the transparency has some color, which must not reach the edge of what is seen.
fn resized_logo(mut logo: RgbaImage, (width, height): (u32, u32)) -> RgbaImage {
    if logo.dimensions() == (width, height) {
        return logo;
    }
    for pixel in logo.pixels_mut() {
        let [red, green, blue, alpha] = pixel.0;
        let [red, green, blue] = [red, green, blue].map(|color| times(color, alpha, u8::MAX));
        pixel.0 = [red, green, blue, alpha];
    }
    let mut logo = imageops::resize(&logo, width, height, FilterType::Triangle);
    for pixel in logo.pixels_mut() {
        let [red, green, blue, alpha] = pixel.0;
        let [red, green, blue] = [red, green, blue].map(|color| times(color, u8::MAX, alpha));
        pixel.0 = [red, green, blue, alpha];
    }
    logo
}

/// In the bottom right corner, never larger than it is. The margin gives way in a photo with no room for it.
fn draw(photo: &mut RgbImage, logo: RgbaImage) {
    let (width, height) = photo.dimensions();
    let room = (
        (width * LOGO_BOX.0 / 100).max(1),
        (height * LOGO_BOX.1 / 100).max(1),
    );
    let fits = fitted(logo.dimensions(), room);
    let size = match fits.0 > logo.width() {
        true => logo.dimensions(),
        false => fits,
    };
    let margin = width * LOGO_MARGIN / 100;
    let left = width.saturating_sub(size.0 + margin);
    let top = height.saturating_sub(size.1 + margin);
    let full = 100 * u32::from(u8::MAX);
    for (x, y, drawn) in resized_logo(logo, size).enumerate_pixels() {
        let Some(shown) = photo.get_pixel_mut_checked(left + x, top + y) else {
            continue;
        };
        let [red, green, blue, alpha] = drawn.0;
        let seen = u32::from(alpha) * LOGO_OPACITY;
        for (under, over) in shown.0.iter_mut().zip([red, green, blue]) {
            let mixed = u32::from(over) * seen + u32::from(*under) * (full - seen);
            *under = u8::try_from((mixed + full / 2) / full).unwrap_or(u8::MAX);
        }
    }
}

/// One for each width, never larger than the photo, with the same care of the photos of a property.
pub fn prepare_portrait(
    original: Vec<u8>,
    widths: &[u32],
) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
    prepare_file(original, PhotoKind::Property, None, |width, height| {
        PhotoVersion::at_widths(widths, (width, height))
    })
}

fn prepare_file(
    original: Vec<u8>,
    kind: PhotoKind,
    logo: Option<RgbaImage>,
    sizes: impl Fn(u32, u32) -> Vec<PhotoVersion>,
) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
    let qualities = qualities(kind);
    let file = PhotoFile::parse(original, kind).map_err(|_| UnreadablePhoto)?;
    let photo_type = file.photo_type();
    let source = Cursor::new(file.into_bytes());
    match photo_type {
        PhotoType::Jpg => prepare(JpegDecoder::new(source), qualities, logo, sizes),
        PhotoType::Png => prepare(open_png(source, MAX_HEADER_BYTES), qualities, logo, sizes),
        PhotoType::Webp => prepare(WebPDecoder::new(source), qualities, logo, sizes),
    }
}

fn open_png<R: BufRead + Seek>(source: R, max_header_bytes: u64) -> ImageResult<PngDecoder<R>> {
    PngDecoder::with_limits(source, limits(max_header_bytes))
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
    qualities: &[f32],
    logo: Option<RgbaImage>,
    sizes: impl Fn(u32, u32) -> Vec<PhotoVersion>,
) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
    let mut decoder = decoder.map_err(unreadable)?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || is_too_large(&decoder) {
        return Err(UnreadablePhoto);
    }
    decoder
        .set_limits(limits(MAX_DECODED_BYTES))
        .map_err(unreadable)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let profile = decoder.icc_profile().ok().flatten();
    let photo = on_white(DynamicImage::from_decoder(decoder).map_err(unreadable)?);

    let is_sideways = matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    let versions = match is_sideways {
        true => sizes(height, width),
        false => sizes(width, height),
    };
    let largest = versions.iter().max_by_key(|version| version.width);
    let largest = largest.copied().ok_or(UnreadablePhoto)?;
    let (across, down) = match is_sideways {
        true => (largest.height, largest.width),
        false => (largest.width, largest.height),
    };
    let mut photo = eight_bits(reduced(Cow::Owned(photo), across, down));
    photo.apply_orientation(orientation);
    let mut photo = in_srgb(photo, profile.as_deref());
    if let (Some(logo), DynamicImage::ImageRgb8(pixels)) = (logo, &mut photo) {
        draw(pixels, logo);
    }
    within(&photo, &versions, qualities, MAX_VERSIONS_BYTES)
}

/// With the first quality whose versions fit together.
fn within(
    photo: &DynamicImage,
    versions: &[PhotoVersion],
    qualities: &[f32],
    max_bytes: i64,
) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
    for quality in qualities {
        let prepared = encoded_versions(photo, versions, *quality)?;
        let bytes: usize = prepared.iter().map(|version| version.webp.len()).sum();
        if i64::try_from(bytes).is_ok_and(|bytes| bytes <= max_bytes) {
            return Ok(prepared);
        }
    }
    Err(UnreadablePhoto)
}

fn encoded_versions(
    photo: &DynamicImage,
    versions: &[PhotoVersion],
    quality: f32,
) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
    versions
        .iter()
        .map(|&version| {
            let is_whole = (version.width, version.height) == (photo.width(), photo.height());
            let webp = match is_whole {
                true => encoded(photo, quality)?,
                false => encoded(
                    &reduced(Cow::Borrowed(photo), version.width, version.height),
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
    photo.into_rgb8().into()
}

/// What is transparent doubles the size of a version. In the same memory, because this is the whole photo.
fn on_white(mut photo: DynamicImage) -> DynamicImage {
    match &mut photo {
        DynamicImage::ImageLumaA8(pixels) => cover(pixels, 2, u8::MAX),
        DynamicImage::ImageRgba8(pixels) => cover(pixels, 4, u8::MAX),
        DynamicImage::ImageLumaA16(pixels) => cover(pixels, 2, u16::MAX),
        DynamicImage::ImageRgba16(pixels) => cover(pixels, 4, u16::MAX),
        _ => {}
    }
    photo
}

/// The last channel of each pixel says how much of it is seen.
fn cover<T: Copy + Into<u32> + TryFrom<u32>>(samples: &mut [T], channels: usize, white: T) {
    let full: u32 = white.into();
    for pixel in samples.chunks_exact_mut(channels) {
        let Some((alpha, colors)) = pixel.split_last_mut() else {
            continue;
        };
        let seen: u32 = (*alpha).into();
        for color in colors {
            let sent: u32 = (*color).into();
            let shown = (sent * seen + full * (full - seen) + full / 2) / full;
            *color = T::try_from(shown).unwrap_or(white);
        }
        *alpha = white;
    }
}

fn in_srgb(photo: DynamicImage, profile: Option<&[u8]>) -> DynamicImage {
    let Some(profile) = profile
        .and_then(|bytes| ColorProfile::new_from_slice(bytes).ok())
        .filter(|profile| profile.color_space == DataColorSpace::Rgb)
    else {
        return photo;
    };
    let layout = match &photo {
        DynamicImage::ImageRgba8(_) => Layout::Rgba,
        _ => Layout::Rgb,
    };
    let srgb = ColorProfile::new_srgb();
    let options = TransformOptions::default();
    let Ok(transform) = profile.create_transform_8bit(layout, &srgb, layout, options) else {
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
    let webp = Encoder::from_rgb(photo.as_bytes(), width, height).encode_simple(false, quality);
    Ok(webp.map_err(|_| UnreadablePhoto)?.to_vec())
}

#[cfg(test)]
pub mod tests {
    use image::codecs::jpeg::JpegEncoder;
    use image::codecs::png::PngEncoder;
    use image::{ExtendedColorType, GenericImageView, ImageEncoder, Rgb, Rgba};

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

    pub fn png(photo: &DynamicImage) -> Vec<u8> {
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

        let versions = WebpPreparer
            .prepare(sent, PhotoKind::Property, None)
            .unwrap();

        assert_eq!(sizes(&versions), [(200, 400)]);
        let versions = [
            versions,
            WebpPreparer
                .prepare(with_place(&jpg(200, 700), 6), PhotoKind::Property, None)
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
            .prepare(jpg(3850, 200), PhotoKind::Property, None)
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

    fn small(sent: Vec<u8>) -> Result<Vec<u8>, UnusableLogo> {
        WebpPreparer.prepare_logo(PhotoFile::parse(sent, PhotoKind::Property).unwrap())
    }

    /// Green, kept as the logo of an account.
    pub fn logo(width: u32, height: u32) -> Vec<u8> {
        let green = RgbaImage::from_pixel(width, height, Rgba([20, 220, 20, 255]));
        small(png(&green.into())).unwrap()
    }

    pub const DRAWN: [u8; 3] = [55, 225, 55];

    /// 85% of the green over a white photo.
    fn is_drawn(pixel: Rgba<u8>) -> bool {
        is_close(pixel, DRAWN)
    }

    fn white(width: u32, height: u32) -> Vec<u8> {
        let white = RgbImage::from_pixel(width, height, Rgb([255, 255, 255]));
        jpg_of(&white, None)
    }

    #[test]
    fn the_logo_is_in_the_corner_of_every_version_inside_its_box() {
        for (size, left, top) in [
            // As wide as the box: 220 by 55.
            ((400, 100), 750, 515),
            // As tall as the box: 84 by 84.
            ((100, 100), 886, 486),
        ] {
            let logo = Some(logo(size.0, size.1));
            let versions = WebpPreparer.prepare(white(1000, 600), PhotoKind::Property, logo);
            let versions = versions.unwrap();
            let whole = opened(versions.last().unwrap());
            // The last pixel of the logo is 30 pixels from the right and from below.
            for (x, y) in [(left + 6, top + 6), (963, 563)] {
                assert!(is_drawn(whole.get_pixel(x, y)), "{size:?} {x} {y}");
            }
            for (x, y) in [
                (left - 8, 540),
                (900, top - 8),
                (978, 540),
                (900, 578),
                (30, 30),
            ] {
                assert!(
                    is_close(whole.get_pixel(x, y), [255; 3]),
                    "{size:?} {x} {y}"
                );
            }
            let small = opened(&versions[0]);
            assert_eq!(small.width(), 320);
            assert!(is_drawn(small.get_pixel(300, 172)));
        }
        let plain = WebpPreparer.prepare(white(1000, 600), PhotoKind::Property, None);
        assert!(plain.is_ok());
        assert!(!WebpPreparer.opens(b"not a png"));
        assert!(WebpPreparer.opens(&logo(4, 4)));
    }

    #[test]
    fn a_small_logo_is_drawn_with_its_own_pixels() {
        // The box is 220 by 84: 40 by 20 ends 30 pixels from the right and from below.
        let versions =
            WebpPreparer.prepare(white(1000, 600), PhotoKind::Property, Some(logo(40, 20)));
        let versions = versions.unwrap();
        let whole = opened(versions.last().unwrap());
        assert!(is_drawn(whole.get_pixel(950, 560)));
        for (x, y) in [(922, 560), (950, 542)] {
            assert!(is_close(whole.get_pixel(x, y), [255; 3]), "{x} {y}");
        }
    }

    #[test]
    fn a_tiny_and_a_very_wide_photo_take_the_logo_without_falling() {
        for (width, height) in [(1, 1), (3, 2), (3_000, 4), (4, 3_000), (320, 20)] {
            for logo in [logo(400, 20), logo(20, 400)] {
                let sent = white(width, height);
                let versions = WebpPreparer.prepare(sent, PhotoKind::Property, Some(logo));
                assert!(!versions.unwrap().is_empty(), "{width} {height}");
            }
        }
    }

    #[test]
    fn what_is_transparent_in_the_logo_shows_the_photo() {
        // Black is hidden on the left half, and must not reach the edge.
        let half = RgbaImage::from_fn(800, 800, |x, _| match x < 400 {
            true => Rgba([0, 0, 0, 0]),
            false => Rgba([255, 255, 255, 255]),
        });
        let kept = small(png(&half.into())).unwrap();
        let shown = image::load_from_memory(&kept).unwrap().into_rgba8();
        assert_eq!(shown.dimensions(), (512, 512));
        assert_eq!(shown.get_pixel(100, 100)[3], 0);
        for pixel in shown.pixels().filter(|pixel| pixel[3] > 20) {
            assert!(pixel[0] > 230, "a dark edge: {pixel:?}");
        }
        let versions = WebpPreparer.prepare(white(600, 600), PhotoKind::Property, Some(kept));
        let versions = versions.unwrap();
        for (_, _, pixel) in opened(versions.last().unwrap()).pixels() {
            assert!(is_close(pixel, [255; 3]), "{pixel:?}");
        }
    }

    #[test]
    fn a_logo_is_kept_small_turned_and_without_its_metadata() {
        let kept = small(with_place(&jpg(900, 300), 6)).unwrap();
        for part in [CAMERA, &LATITUDE, b"eXIf", b"Exif", b"iCCP", b"tEXt"] {
            assert!(!holds(&kept, part), "{part:?}");
        }
        let shown = image::load_from_memory(&kept).unwrap();
        assert_eq!((shown.width(), shown.height()), (170, 512));
        assert!(is_close(shown.get_pixel(80, 40), [220, 20, 20]));
        let small_one = image::load_from_memory(&small(jpg(30, 20)).unwrap()).unwrap();
        assert_eq!((small_one.width(), small_one.height()), (30, 20));
    }

    #[test]
    fn a_logo_too_large_or_broken_is_refused_before_it_is_opened() {
        for (width, height) in [(60_000, 60_000), (16_384, 1), (5_000, 5_000)] {
            let refused = small(png_that_says(width, height));
            assert_eq!(refused, Err(UnusableLogo::TooLarge), "{width} {height}");
        }
        let broken = jpg(300, 200)[..200].to_vec();
        assert_eq!(small(broken), Err(UnusableLogo::Unreadable));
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
            let versions = WebpPreparer
                .prepare(sent.get_ref().clone(), kind, None)
                .unwrap();
            let shown = opened(versions.last().unwrap()).to_rgb8();
            let pairs = shown.as_raw().iter().zip(drawing.as_raw());
            pairs.map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>()
        };
        assert!(error(PhotoKind::FloorPlan) < error(PhotoKind::Property));
    }

    #[test]
    fn a_drawing_that_does_not_fit_is_made_again_with_less_quality_and_then_refused() {
        let noise = RgbImage::from_fn(400, 300, |x, y| {
            let mixed = (x * 7_919 + y * 104_729).wrapping_mul(2_654_435_761);
            Rgb([(mixed >> 24) as u8, (mixed >> 16) as u8, (mixed >> 8) as u8])
        });
        let noise = DynamicImage::from(noise);
        let versions = PhotoVersion::of(400, 300);
        let bytes = |prepared: &[PreparedVersion]| -> i64 {
            let bytes: usize = prepared.iter().map(|version| version.webp.len()).sum();
            i64::try_from(bytes).unwrap()
        };
        let [good, less] = [95.0, 80.0]
            .map(|quality| bytes(&encoded_versions(&noise, &versions, quality).unwrap()));
        assert!(less < good);
        let drawing = qualities(PhotoKind::FloorPlan);
        for (max, expected) in [(good, Some(good)), (good - 1, Some(less)), (less - 1, None)] {
            let prepared = within(&noise, &versions, drawing, max).ok();
            assert_eq!(prepared.map(|prepared| bytes(&prepared)), expected);
        }
        let photo = qualities(PhotoKind::Property);
        assert!(within(&noise, &versions, photo, less).is_ok());
        assert!(within(&noise, &versions, photo, less - 1).is_err());
    }

    #[test]
    fn the_colors_of_a_phone_are_converted_and_not_only_relabelled() {
        let flat = RgbImage::from_pixel(64, 64, Rgb([200, 100, 50]));
        let p3 = ColorProfile::new_display_p3().encode().unwrap();
        let center = |bytes| {
            let versions = WebpPreparer
                .prepare(bytes, PhotoKind::Property, None)
                .unwrap();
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
    fn what_is_transparent_becomes_white() {
        let shown = |photo: DynamicImage, format| {
            let mut sent = Cursor::new(Vec::new());
            photo.write_to(&mut sent, format).unwrap();
            let sent = sent.into_inner();
            let versions = WebpPreparer
                .prepare(sent, PhotoKind::FloorPlan, None)
                .unwrap();
            assert_eq!(sizes(&versions), [(50, 40)]);
            let photo = opened(&versions[0]);
            assert!(!photo.color().has_alpha());
            photo.get_pixel(5, 5)
        };
        for (alpha, expected) in [
            (0, [255, 255, 255]),
            (128, [132, 227, 132]),
            (255, [10, 200, 10]),
        ] {
            let sent = RgbaImage::from_pixel(50, 40, Rgba([10, 200, 10, alpha]));
            let sent = DynamicImage::from(sent);
            let deep = DynamicImage::from(sent.to_rgba16());
            for (sent, format) in [
                (sent.clone(), ImageFormat::Png),
                (sent, ImageFormat::WebP),
                (deep, ImageFormat::Png),
            ] {
                let pixel = shown(sent, format);
                assert!(is_close(pixel, expected), "{alpha} {format:?} {pixel:?}");
            }
        }
        let clear = DynamicImage::from(RgbaImage::new(50, 40));
        for clear in [
            clear.to_luma_alpha8().into(),
            clear.to_luma_alpha16().into(),
        ] {
            assert!(is_close(shown(clear, ImageFormat::Png), [255, 255, 255]));
        }
        let gray = DynamicImage::new_luma16(30, 20);
        let versions = WebpPreparer
            .prepare(png(&gray), PhotoKind::Property, None)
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
                WebpPreparer.prepare(bytes, PhotoKind::Property, None),
                Err(UnreadablePhoto)
            );
        }
        for (width, height) in [
            (60_000_u32, 60_000_u32),
            (16_384, 1),
            (1, 16_384),
            (8_000, 7_000),
        ] {
            let enormous = png_that_says(width, height);
            assert!(is_refused_when_sent(enormous.clone()), "{width} {height}");
            let started = std::time::Instant::now();
            assert_eq!(
                WebpPreparer.prepare(enormous, PhotoKind::Property, None),
                Err(UnreadablePhoto)
            );
            assert!(started.elapsed().as_secs() < 2);
        }
    }

    fn is_refused_when_sent(bytes: Vec<u8>) -> bool {
        WebpPreparer.is_too_large(&PhotoFile::parse(bytes, PhotoKind::Property).unwrap())
    }

    /// One pixel, whose header says another size.
    pub fn png_that_says(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = png(&DynamicImage::new_rgb8(1, 1));
        bytes[16..20].copy_from_slice(&width.to_be_bytes());
        bytes[20..24].copy_from_slice(&height.to_be_bytes());
        let checksum = crc32(&bytes[12..29]);
        bytes[29..33].copy_from_slice(&checksum.to_be_bytes());
        bytes
    }

    pub fn jpg_that_says(width: u16, height: u16) -> Vec<u8> {
        let mut bytes = jpg(1, 1);
        let frame = bytes.windows(2).position(|pair| pair == [0xFF, 0xC0]);
        let size = frame.unwrap() + 5;
        bytes[size..size + 2].copy_from_slice(&height.to_be_bytes());
        bytes[size + 2..size + 4].copy_from_slice(&width.to_be_bytes());
        bytes
    }

    #[test]
    fn a_photo_is_refused_when_sent_by_the_size_its_header_says() {
        // A panorama, and a phone of 108 megapixels.
        for (width, height) in [(16_000, 3_900), (12_000, 9_000), (16_384, 1)] {
            assert!(is_refused_when_sent(jpg_that_says(width, height)));
        }
        // 48 megapixels of an iPhone.
        assert!(!is_refused_when_sent(jpg_that_says(8_064, 6_048)));
        assert!(!is_refused_when_sent(png_that_says(8_064, 6_048)));
        let mut webp = Cursor::new(Vec::new());
        let small = DynamicImage::new_rgb8(30, 20);
        small.write_to(&mut webp, ImageFormat::WebP).unwrap();
        assert!(!is_refused_when_sent(webp.into_inner()));
        // What does not say its size goes on, and fails when it is prepared.
        assert!(!is_refused_when_sent(vec![0xFF, 0xD8, 0xFF]));
    }

    /// Of a phone: a large thumbnail and a colour profile in pieces come before the size.
    #[test]
    fn a_good_jpg_that_says_its_size_after_the_first_look_is_not_refused() {
        let whole = jpg(300, 200);
        let mut segment = vec![0xFF, 0xE2, 0xFF, 0xFF];
        segment.resize(2 + usize::from(u16::MAX), 0);
        let sent = [&whole[..2], &segment.repeat(17), &whole[2..]].concat();
        let size = sent.windows(2).position(|pair| pair == [0xFF, 0xC0]);
        assert!(size.unwrap() > FIRST_LOOK_BYTES);

        assert!(!is_refused_when_sent(sent.clone()));
        let versions = WebpPreparer
            .prepare(sent, PhotoKind::Property, None)
            .unwrap();
        let expected = WebpPreparer
            .prepare(whole, PhotoKind::Property, None)
            .unwrap();
        assert_eq!(sizes(&versions), sizes(&expected));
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

        if let Ok(mut decoder) = open_png(Cursor::new(sent.clone()), MAX_HEADER_BYTES) {
            assert_eq!(decoder.icc_profile().unwrap(), None);
        }
        if let Ok(versions) = WebpPreparer.prepare(sent, PhotoKind::Property, None) {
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

    fn png_chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let named = [&name[..], data].concat();
        let size = u32::try_from(data.len()).unwrap().to_be_bytes();
        [&size[..], &named, &crc32(&named).to_be_bytes()].concat()
    }

    fn webp_chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let size = u32::try_from(data.len()).unwrap().to_le_bytes();
        let mut chunk = [&name[..], &size, data].concat();
        chunk.resize(chunk.len().next_multiple_of(2), 0);
        chunk
    }

    #[test]
    fn a_portrait_of_a_png_or_a_webp_has_none_of_its_metadata_either() {
        let photo = DynamicImage::from(halves(40, 30));
        let place = [&b"MM\0\x2A\0\0\0\x08\0\0\0\0\0\0"[..], CAMERA, &LATITUDE].concat();
        let comment = [&b"Comment\0"[..], CAMERA].concat();

        let whole = png(&photo);
        // After the signature and the header.
        let (start, rest) = whole.split_at(33);
        let texts = [png_chunk(b"tEXt", &comment), png_chunk(b"eXIf", &place)].concat();
        let as_png = [start, &texts, rest].concat();

        let mut whole = Cursor::new(Vec::new());
        photo.write_to(&mut whole, ImageFormat::WebP).unwrap();
        let whole = whole.into_inner();
        // It says that there is EXIF and XMP, and the size less one.
        let header = webp_chunk(b"VP8X", &[0b1100, 0, 0, 0, 39, 0, 0, 29, 0, 0]);
        let chunks = [
            b"WEBP".to_vec(),
            header,
            whole[12..].to_vec(),
            webp_chunk(b"EXIF", &place),
            webp_chunk(b"XMP ", CAMERA),
        ];
        let as_webp = webp_chunk(b"RIFF", &chunks.concat());

        for sent in [as_png, as_webp] {
            assert!(holds(&sent, CAMERA) && holds(&sent, &LATITUDE));
            let versions = prepare_portrait(sent, &[160]).unwrap();
            assert_eq!(sizes(&versions), [(40, 30)]);
            for part in [CAMERA, &LATITUDE, b"Exif", b"EXIF", b"XMP"] {
                assert!(!holds(&versions[0].webp, part), "{part:?}");
            }
        }
    }

    #[test]
    fn a_portrait_has_one_version_for_each_width_and_none_of_its_metadata() {
        let versions = prepare_portrait(with_place(&jpg(400, 600), 1), &[160, 480]).unwrap();
        let sizes = versions
            .iter()
            .map(|one| (one.version.width, one.version.height));
        assert_eq!(sizes.collect::<Vec<_>>(), [(160, 240), (400, 600)]);
        for one in &versions {
            let opened = image::load_from_memory(&one.webp).unwrap();
            assert_eq!(
                (opened.width(), opened.height()),
                (one.version.width, one.version.height)
            );
            assert!(!holds(&one.webp, b"EXIF") && !holds(&one.webp, b"Exif"));
        }
        assert!(prepare_portrait(b"not a photo".to_vec(), &[160]).is_err());
    }
}
