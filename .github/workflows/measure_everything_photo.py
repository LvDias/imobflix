"""The invented photo that took 551 MB: very tall, progressive and in CMYK. Usage: measure_everything_photo.py <file>"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageCms, ImageDraw, ImageFile

WIDTH, HEIGHT, SIDE = 2929, 16_383, 960
# A progressive image is written in one block.
ImageFile.MAXBLOCK = 256 * 1024 * 1024

tile = Image.new("RGB", (SIDE, SIDE), "white")
draw = ImageDraw.Draw(tile)
for x in range(0, SIDE, 6):
    draw.line((x, 0, x, SIDE), fill=(40, 40, 40))
for y in range(0, SIDE, 8):
    draw.line((0, y, SIDE, y), fill=(200, 30, 30))
for y in range(0, SIDE, 40):
    for x in range(0, SIDE, 60):
        draw.rectangle((x, y, x + 36, y + 12), fill="white")
        draw.text((x + 2, y), f"{(x * 7 + y * 3) % 1000 / 100:.2f}", fill=(0, 0, 120))
pixels = np.tile(np.asarray(tile), (HEIGHT // SIDE + 1, WIDTH // SIDE + 1, 1))[:HEIGHT, :WIDTH]
image = Image.fromarray(pixels).convert("CMYK")
srgb = ImageCms.ImageCmsProfile(ImageCms.createProfile("sRGB")).tobytes()
path = Path(sys.argv[1])
for quality in (95, 85, 75, 60, 45, 30, 20, 10):
    image.save(path, quality=quality, progressive=True, icc_profile=srgb)
    # Room for the comment that makes each copy another photo.
    if path.stat().st_size <= 20 * 1024 * 1024 - 1024:
        print(f"quality {quality}, {path.stat().st_size} bytes")
        break
else:
    sys.exit("the photo is larger than an upload may be")
