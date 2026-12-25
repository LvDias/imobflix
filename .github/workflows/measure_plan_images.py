"""Invented images for the worst cases that the preparation accepts. Usage: measure_plan_images.py <folder>"""

import struct
import sys
import zlib
from pathlib import Path

import numpy as np
from PIL import Image, ImageCms, ImageDraw, ImageFile

FOLDER = Path(sys.argv[1])
FOLDER.mkdir(parents=True)
MAX_BYTES = 20 * 1024 * 1024
TALLEST = 16_383
RANDOM = np.random.default_rng(1)
SRGB = ImageCms.ImageCmsProfile(ImageCms.createProfile("sRGB")).tobytes()
# A progressive image is written in one block.
ImageFile.MAXBLOCK = 256 * 1024 * 1024


def drawing(width, height):
    """Thin lines and small numbers everywhere."""
    side = 960
    tile = Image.new("RGB", (side, side), "white")
    draw = ImageDraw.Draw(tile)
    for x in range(0, side, 6):
        draw.line((x, 0, x, side), fill=(40, 40, 40))
    for y in range(0, side, 8):
        draw.line((0, y, side, y), fill=(200, 30, 30))
    for y in range(0, side, 40):
        for x in range(0, side, 60):
            draw.rectangle((x, y, x + 36, y + 12), fill="white")
            draw.text((x + 2, y), f"{(x * 7 + y * 3) % 1000 / 100:.2f}", fill=(0, 0, 120))
    times = (height // side + 1, width // side + 1, 1)
    return np.tile(np.asarray(tile), times)[:height, :width]


def noise_of_16_colors(width, height, **options):
    image = Image.fromarray(RANDOM.integers(0, 16, (height, width), dtype=np.uint8), "P")
    image.putpalette(RANDOM.integers(0, 256, 48, dtype=np.uint8).tobytes())
    return image, {"bits": 4, **options}


def save_jpg(name, image, **options):
    """With the best quality that still fits."""
    for quality in (95, 85, 75, 60, 45, 30, 20, 10, 5, 1):
        image.save(FOLDER / name, quality=quality, **options)
        if (FOLDER / name).stat().st_size <= MAX_BYTES:
            return


def save_png_of_16_bits(name, pixels):
    height, width, _ = pixels.shape
    packer = zlib.compressobj(6)
    packed = [packer.compress(b"\0" + (row.astype(">u2") * 257).astype(">u2").tobytes()) for row in pixels]
    packed.append(packer.flush())

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", width, height, 16, 2, 0, 0, 0)
    content = chunk(b"IHDR", header) + chunk(b"IDAT", b"".join(packed)) + chunk(b"IEND", b"")
    (FOLDER / name).write_bytes(b"\x89PNG\r\n\x1a\n" + content)


for name, width, height in [
    ("01-drawing-a2.png", 4961, 7016),
    ("02-drawing-square.png", 7000, 7000),
    ("03-drawing-tallest.png", 1920, TALLEST),
    ("04-drawing-tall-reduced.png", 3000, TALLEST),
]:
    Image.fromarray(drawing(width, height)).save(FOLDER / name)

for name, height in [
    ("05-noise-colors-2715.png", 2715),
    ("06-noise-colors-3840.png", 3840),
    ("07-noise-colors-tallest.png", TALLEST),
]:
    image, options = noise_of_16_colors(1920, height)
    image.save(FOLDER / name, **options)

black_or_white = RANDOM.integers(0, 2, (TALLEST, 1920), dtype=np.uint8) * 255
Image.fromarray(black_or_white).convert("1", dither=Image.Dither.NONE).save(FOLDER / "08-noise-black-white-tallest.png")

# Reduced a little, so that what is transparent takes every value.
for name, height in [("09-transparent-4000.png", 4000), ("10-transparent-tallest.png", TALLEST)]:
    alpha = RANDOM.integers(0, 256, 16, dtype=np.uint8).tobytes()
    image, options = noise_of_16_colors(2000, height, transparency=alpha)
    image.save(FOLDER / name, **options)

noise = Image.fromarray(RANDOM.integers(0, 256, (TALLEST, 1920, 3), dtype=np.uint8))
save_jpg("11-noise-tallest.jpg", noise, icc_profile=SRGB)

save_png_of_16_bits("12-drawing-16-bits-tall.png", drawing(2100, TALLEST))

cmyk = Image.fromarray(drawing(2929, TALLEST)).convert("CMYK")
save_jpg("13-drawing-cmyk-progressive-tall.jpg", cmyk, progressive=True, icc_profile=SRGB)

# The most pixels that a version may have.
Image.fromarray(drawing(1920, 2880)).save(FOLDER / "14-drawing-2880.png")
image, options = noise_of_16_colors(1920, 2880)
image.save(FOLDER / "15-noise-colors-2880.png", **options)
alpha = RANDOM.integers(0, 256, 16, dtype=np.uint8).tobytes()
image, options = noise_of_16_colors(1920, 2880, transparency=alpha)
image.save(FOLDER / "16-transparent-2880.png", **options)

for path in sorted(FOLDER.iterdir()):
    size = path.stat().st_size
    print(path.name, size)
    if size > MAX_BYTES:
        sys.exit(f"{path.name} is larger than an upload may be")
