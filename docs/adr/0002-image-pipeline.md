# ADR 0002: Image pipeline

- **Status:** Decisions 1 and 2 accepted on 2026-12-23 (assumed by Maestro, Luan may revisit). Decisions 3 and 4 still proposed: HEIC, with its patent question, waits for Luan
- **Date:** 2026-12-21
- **Phase:** 4 (properties). Profile photos in Phase 1 may use the JPG, PNG and WebP part
- **Decider:** Luan

All sources were read on 2026-12-21. "Tested" means it ran in a throwaway spike on that date, on `linux/arm64`, inside our distroless base image. **UNCONFIRMED** marks what could not be verified.

## Context

The brief (section on image optimization) asks a background job to:

- keep the private original and generate WebP at 320, 640, 1024 and 1920 px wide, quality 80, never enlarging;
- fix rotation and remove metadata, including location;
- generate JPG for the portals from the original, within each portal's size and weight;
- accept JPG, PNG, WebP and HEIC.

It also asks us to confirm whether the chosen library encodes **lossy** WebP. Our workspace forbids `unsafe` code, and the runtime image is distroless Debian 13.

## Decision

1. Decode, resize and write JPG with the **`image`** crate.
2. Encode WebP with the **`webp`** crate, which compiles libwebp into our binary.
3. Decode HEIC with **`libheif-rs`** and Debian's `libheif1` and `libde265` packages, in a **child process of our own binary**.
4. Keep HEIC behind a configuration switch until Luan decides on the patent question below.

## 1. Lossy WebP

**The `image` crate still encodes only lossless WebP.** Version 0.25.10 says so in its [encoder documentation](https://docs.rs/image/0.25.10/image/codecs/webp/struct.WebPEncoder.html).

The crate beneath it, [`image-webp` 0.2.5](https://github.com/image-rs/image-webp/blob/main/CHANGES.md) (2026-12-02), added "initial support for lossy encoding". It is pure Rust, so it was worth measuring.

Tested, quality 80 in both. The score is structural similarity from `image-compare` (1.0 is identical):

| Image | `image-webp` | libwebp | libwebp at the same score as `image-webp` |
|---|---|---|---|
| HEIC sample, 1652×1791 | 140 KB, 0.798 | 111 KB, 0.868 | 50 KB |
| kodim04, 512×768 | 35 KB, 0.645 | 47 KB, 0.823 | 16 KB |
| kodim08, 768×512 | 105 KB, 0.830 | 99 KB, 0.944 | 43 KB |
| kodim19, 512×768 | 49 KB, 0.674 | 57 KB, 0.841 | 22 KB |
| kodim23, 768×512 | 27 KB, 0.652 | 29 KB, 0.758 | 11 KB |

**At the same measured quality, libwebp files are less than half the size.** It is slower (0.58 s against 0.14 s for the largest image), which is acceptable in a background job.

| libwebp binding | Bundled libwebp | Verdict |
|---|---|---|
| [`webp`](https://crates.io/crates/webp) 0.3.1 | 1.3.1, through `libwebp-sys` 0.9.6 | **Chosen.** Safe API, needs only a C compiler |
| [`libwebp-sys`](https://crates.io/crates/libwebp-sys) 0.14.5 | 1.6.0 | Newer, but raw FFI: our code would need `unsafe` |

The bundled 1.3.1 predates the release that fixed CVE-2023-4863, but [RustSec](https://github.com/rustsec/advisory-db/blob/main/crates/libwebp-sys/RUSTSEC-2023-0061.md) lists `libwebp-sys` 0.9.3 and later as patched. That bug is in the decoder, which we do not use: WebP uploads are decoded by `image`, in Rust.

Call `encode_simple` or `encode_advanced`, which return an error. `encode` panics on failure.

## 2. HEIC

[`libheif-rs`](https://crates.io/crates/libheif-rs) 3.1.0 (MIT) wraps libheif, which uses libde265 to decode HEVC. Tested: it decoded a HEVC sample inside distroless in 0.28 s.

**Use Debian's packages, not the `embedded-libheif` feature.** Embedding libheif still leaves libde265 as a separate dependency, and Debian ships security updates: trixie has [libheif 1.23.7](https://security-tracker.debian.org/tracker/source-package/libheif) and [libde265 1.1.3](https://security-tracker.debian.org/tracker/source-package/libde265).

### Security

libde265 is C++ code with a [long list of memory-corruption CVEs](https://security-tracker.debian.org/tracker/source-package/libde265), several from 2026, and it would parse files from strangers. So:

- run it as a subcommand of our binary (for example `app decode-heic`), the same pattern as `app healthcheck`. A crash then fails one photo instead of the API;
- kill it after a timeout, pass it no secrets, and set libheif's security limits;
- rebuild the image regularly to receive Debian fixes. Our base images are pinned by digest, so this does not happen on its own.

A child process contains crashes and hangs. It is not a full sandbox.

### Licence

[libheif](https://github.com/strukturag/libheif) and [libde265](https://github.com/strukturag/libde265) are LGPL. Dynamic linking to unmodified Debian packages is the simple way to comply. Our obligations only become relevant if we distribute the image. `cargo deny` does not see these system libraries.

### Patents: needs Luan's decision

HEVC is covered by patent pools. [Access Advance](https://accessadvance.com/topic-what-do-we-license/) states that its licence also covers cloud services that process content at a user's request, with a yearly royalty per authorized user. **Converting a broker's HEIC on our server may fall under that.** UNCONFIRMED: whether it applies to us, whether the patents are in force in Brazil, and the price. This is a question for a lawyer.

A cheaper path covers most cases: when the file input asks only for JPG, PNG and WebP, **iPhones reportedly convert to JPG when the photo is picked**. This is UNCONFIRMED: only [secondary sources](https://github.com/bhh1893/health-tracker/issues/294), which partly disagree, and no Apple documentation. Test on a real iPhone before relying on it. It would not cover HEIC files uploaded from a computer.

**Recommendation:** test the iPhone conversion first. If it works, launch with HEIC switched off and a clear message, and turn it on after the legal answer. The brief requires HEIC, so this needs Luan's agreement.

## 3. Rotation, metadata and colour

- **Rotation (JPG, PNG, WebP):** read `orientation()` from the decoder, then `apply_orientation()`. Tested with a JPG marked as rotated 90°.
- **Rotation (HEIC):** libheif applies the file's own rotation when decoding. Do not apply EXIF orientation again. Not tested with a rotated iPhone photo.
- **Metadata:** encoders write only pixels unless told otherwise, so EXIF, GPS and XMP disappear. Tested: EXIF was in the source and absent from both outputs. Keep an automated test that searches the output bytes.
- **Colour, easy to miss:** iPhone photos usually use the Display P3 colour profile. Dropping the profile without converting makes colours look dull. Convert to sRGB with `moxcms`, already a dependency of `image`. The ready-made `image` integration in `libheif-rs` does not pass the profile on, so call `color_profile_raw()` directly. Not tested.
- **The private original keeps its GPS data.** Never serve it to other users or to portals.

## 4. JPG for portals

Resize to the portal's maximum width, encode at quality 85, and if the file is over the limit, lower the quality in steps down to a floor, then reduce the width. Limits live in each portal's adapter.

For ZAP, Viva Real and OLX, the brief records JPG only, up to 7 MB, at least 5 photos ([VRSync](https://developers.grupozap.com/feeds/vrsync/elements/listing.html)). The page did not open from this machine; a search excerpt of it agreed. Maximum pixel dimensions are UNCONFIRMED.

At 1920 px and quality 85 a photo should be far below 7 MB: the 1652×1791 sample gave 312 KB. The brief's rule that the result be "smaller than the original" can fail here, since that sample's HEIC original was 262 KB. Apply the rule to WebP, not to portal JPG.

## 5. Limits for every upload

- Detect the type by content, not by extension.
- Set `image::Limits`: width and height have **no limit by default**, and memory defaults to 512 MiB.
- Run on `spawn_blocking`, with few jobs at a time. A 48-megapixel photo takes about 144 MB as raw RGB.
- Use deterministic object keys (photo, version, width), so reprocessing overwrites instead of duplicating.
- The `image` project warns that [many decoders panic on malicious input](https://github.com/image-rs/image/blob/main/CHANGES.md). Treat a panic in the job as a failed photo.

## Docker impact

| Item | Impact |
|---|---|
| Build stage | `pkg-config`, `libheif-dev`, `libheif-plugin-libde265`. The C compiler was already sufficient for `webp` |
| Runtime libraries | 4.2 MB: libheif, libde265, its plugin, sharpyuv, brotli, zlib |
| Image size | 53.9 MB base to 63.2 MB, as reported by Docker, including the 2.2 MB spike binary |
| Licences and advisories | Both passed with our `deny.toml` |

Two traps in distroless, one of them hit during the spike:

- **Copy libraries to `/usr/lib/<arch>`, never to `/lib`.** `/lib` is a link there. Copying a directory over it broke the binary with "no such file or directory".
- libheif loads the HEVC decoder as a plugin at run time. `ldd` does not list it, so copy `libheif/plugins/libheif-libde265.so` explicitly.

Add a HEIC decoding smoke test that runs in the final image.

## Alternatives considered

| Option | Why not |
|---|---|
| `image-webp` lossy | No C code, but files over twice the size at equal quality. Revisit as it matures |
| [libvips](https://crates.io/crates/libvips) | Fast and complete, but the Debian package brings 123 packages and 139 MB, and still uses libheif for HEIC |
| External program (ImageMagick, `heif-dec`) | Same libraries underneath, plus another binary to ship |
| [`heic`](https://crates.io/crates/heic) and [`zenwebp`](https://crates.io/crates/zenwebp), pure Rust | AGPL-3.0 or commercial licence. Our `deny.toml` rejects AGPL. Pure Rust does not remove the patent question |
| Hosted image service | Monthly cost, and sends private photos to a third party |

## Risks

| Risk | Mitigation |
|---|---|
| HEVC patents | Configuration switch, legal advice, iPhone conversion to JPG |
| New flaws in libde265 or libheif | Child process, limits, regular rebuilds |
| `webp` is stuck on an old libwebp | Used only to encode. Moving to `libwebp-sys` needs a small crate where `unsafe` is allowed |
| Quality 80 blurs floor plans | Use a higher quality or lossless for plans, as the brief asks |

## Not verified

- No real iPhone photo, 12 or 48 megapixel file, or `linux/amd64` build was tested.
- Peak memory was not measured. The 1920 px resize was not exercised, because every sample was narrower.
