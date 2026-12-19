#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Generate the static fixtures used by rv-image integration tests.

This script is a development-time provenance record only. Tests read the
committed fixture files and never invoke Python or Pillow at runtime.

Requires Pillow (generated with Pillow 13.0.0 from the bandiview venv).
"""
from __future__ import annotations

import shutil
import struct
import zlib
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent
GOOD = ROOT / "good"
ORIENTATION = ROOT / "orientation"
BAD = ROOT / "bad"


def ensure_dir(path: Path) -> Path:
    path.mkdir(parents=True, exist_ok=True)
    return path


def make_image(mode: str, size: tuple[int, int], pixels: list) -> Image.Image:
    image = Image.new(mode, size)
    image.putdata(pixels)
    return image


def make_palette_image(size, palette, indices) -> Image.Image:
    image = Image.new("P", size)
    flat = [channel for color in palette for channel in color]
    image.putpalette(flat)
    image.putdata(indices)
    return image


def blocks(cols: int, rows: int, block: int, colors: list[tuple[int, ...]]):
    """Return (size, pixels) for a cols x rows grid of solid blocks."""
    width, height = cols * block, rows * block
    pixels = []
    for y in range(height):
        for x in range(width):
            pixels.append(colors[(y // block) * cols + (x // block)])
    return (width, height), pixels


def png_chunk(tag: bytes, data: bytes) -> bytes:
    return (
        struct.pack(">I", len(data))
        + tag
        + data
        + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    )


def header_only_png(width: int, height: int) -> bytes:
    """Tiny PNG whose IHDR claims width x height.

    The IDAT payload is deliberately not big enough for the claimed dimensions; the
    facade must reject the header from its dimensions before ever inflating pixels.
    """
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    idat = zlib.compress(b"\x00" * 64)
    return (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", ihdr)
        + png_chunk(b"IDAT", idat)
        + png_chunk(b"IEND", b"")
    )


def oversize_jpeg(source: Path, width: int, height: int) -> bytes:
    data = bytearray(source.read_bytes())
    for i in range(2, len(data) - 9):
        if data[i] == 0xFF and data[i + 1] in (0xC0, 0xC1, 0xC2):
            data[i + 5 : i + 7] = struct.pack(">H", height)
            data[i + 7 : i + 9] = struct.pack(">H", width)
            return bytes(data)
    raise RuntimeError("SOF marker not found")


def oversize_webp_pixels(source: Path, width: int, height: int) -> bytes:
    """Patch a simple/extended WebP header so it claims width x height pixels."""
    data = bytearray(source.read_bytes())
    vp8x = data.find(b"VP8X")
    if vp8x >= 0:
        payload = vp8x + 8
        data[payload + 4 : payload + 7] = (width - 1).to_bytes(3, "little")
        data[payload + 7 : payload + 10] = (height - 1).to_bytes(3, "little")
    vp8l = data.find(b"VP8L")
    if vp8l < 0:
        raise RuntimeError("VP8L chunk not found")
    payload = vp8l + 8
    if data[payload] != 0x2F:
        raise RuntimeError("bad VP8L signature")
    bits = int.from_bytes(data[payload + 1 : payload + 5], "little")
    bits &= ~((1 << 28) - 1)
    bits |= (width - 1) | ((height - 1) << 14)
    data[payload + 1 : payload + 5] = bits.to_bytes(4, "little")
    return bytes(data)


def main() -> None:
    for sub in ("png", "jpeg", "bmp", "webp", "gif"):
        ensure_dir(GOOD / sub)
    ensure_dir(ORIENTATION / "jpeg")
    ensure_dir(ORIENTATION / "png")
    ensure_dir(ORIENTATION / "webp")
    ensure_dir(BAD)

    # ---------- PNG ----------
    rgb6 = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0), (0, 255, 255), (255, 0, 255)]
    make_image("RGB", (3, 2), rgb6).save(GOOD / "png/rgb_3x2.png")
    rgba6 = [
        (255, 0, 0, 255),
        (0, 255, 0, 128),
        (0, 0, 255, 64),
        (255, 255, 0, 0),
        (0, 255, 255, 200),
        (255, 0, 255, 255),
    ]
    make_image("RGBA", (3, 2), rgba6).save(GOOD / "png/rgba_3x2.png")
    palette4 = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0)]
    pal_png = make_palette_image((2, 2), palette4, [0, 1, 2, 3])
    pal_png.save(GOOD / "png/palette_trns_2x2.png", transparency=2)

    # ---------- JPEG ----------
    # Solid 8x8 blocks keep JPEG chroma/DCT error away from the sampled centres.
    jpeg_colors = [
        (220, 30, 30),
        (30, 180, 60),
        (30, 60, 220),
        (230, 200, 30),
        (200, 40, 200),
        (30, 200, 210),
        (240, 240, 240),
        (40, 40, 40),
        (120, 80, 40),
        (250, 120, 20),
        (80, 220, 140),
        (160, 90, 220),
    ]
    size, pixels = blocks(4, 3, 8, jpeg_colors)
    make_image("RGB", size, pixels).save(
        GOOD / "jpeg/rgb_blocks_32x24.jpg", quality=95, subsampling=0
    )
    gray_levels = [0, 64, 128, 192, 255, 32]
    size, pixels = blocks(2, 3, 8, [(v, v, v) for v in gray_levels])
    make_image("RGB", size, pixels).convert("L").save(
        GOOD / "jpeg/gray_blocks_16x24.jpeg", quality=95, subsampling=0
    )
    size, pixels = blocks(3, 2, 8, jpeg_colors[:6])
    make_image("RGB", size, pixels).save(
        GOOD / "jpeg/progressive_rgb_24x16.jpg",
        quality=90,
        subsampling=0,
        progressive=True,
    )

    # ---------- BMP ----------
    make_image("RGB", (3, 2), rgb6).save(GOOD / "bmp/rgb_3x2.bmp")
    gray6 = [0, 64, 128, 192, 255, 32]
    make_image("L", (3, 2), gray6).save(GOOD / "bmp/gray_3x2.bmp")
    palette6 = [
        (255, 0, 0),
        (0, 255, 0),
        (0, 0, 255),
        (255, 255, 0),
        (0, 255, 255),
        (255, 0, 255),
    ]
    make_palette_image((3, 2), palette6, [0, 1, 2, 3, 4, 5]).save(GOOD / "bmp/palette_3x2.bmp")

    # ---------- WebP ----------
    size, pixels = blocks(2, 2, 8, [(230, 30, 30), (30, 180, 60), (30, 60, 230), (240, 210, 30)])
    make_image("RGB", size, pixels).save(GOOD / "webp/lossy_blocks_16x16.webp", quality=90)
    make_image("RGBA", (3, 2), rgba6).save(
        GOOD / "webp/lossless_rgba_3x2.webp", lossless=True, exact=True
    )
    make_image("RGB", (3, 2), rgb6).save(GOOD / "webp/lossless_rgb_3x2.webp", lossless=True)

    # ---------- GIF ----------
    make_palette_image((3, 2), palette6, [0, 1, 2, 3, 4, 5]).save(GOOD / "gif/palette_3x2.gif")
    transparent = make_palette_image((2, 2), [(255, 0, 0), (0, 255, 0), (0, 0, 255)], [0, 1, 2, 0])
    transparent.save(GOOD / "gif/transparent_2x2.gif", transparency=1)
    frame1 = make_palette_image((3, 2), palette6, [0, 1, 2, 3, 4, 5])
    frame2_palette = [
        (0, 0, 0),
        (255, 255, 255),
        (128, 0, 0),
        (0, 128, 0),
        (0, 0, 128),
        (128, 128, 0),
    ]
    frame2 = make_palette_image((3, 2), frame2_palette, [5, 4, 3, 2, 1, 0])
    frame1.save(
        GOOD / "gif/animated_2frames.gif",
        save_all=True,
        append_images=[frame2],
        duration=100,
        loop=0,
        disposal=2,
    )

    # ---------- EXIF Orientation (JPEG 1-8) ----------
    # Base grid: 2 columns x 3 rows of 16x16 blocks:
    #   A B
    #   C D
    #   E F
    orientation_colors = [
        (220, 30, 30),   # A red
        (30, 180, 60),   # B green
        (30, 60, 220),   # C blue
        (230, 200, 30),  # D yellow
        (200, 40, 200),  # E magenta
        (30, 200, 210),  # F cyan
    ]
    size, pixels = blocks(2, 3, 16, orientation_colors)
    orient_base = make_image("RGB", size, pixels)
    for orientation in range(1, 9):
        exif = Image.Exif()
        exif[0x0112] = orientation
        orient_base.save(
            ORIENTATION / "jpeg" / f"orient_{orientation}.jpg",
            "JPEG",
            quality=95,
            subsampling=0,
            exif=exif.tobytes(),
        )

    # Optional extra containers with EXIF orientation (only tested if supported).
    exif6 = Image.Exif()
    exif6[0x0112] = 6
    exif6_bytes = exif6.tobytes()
    orient_base.save(ORIENTATION / "webp/orient_6.webp", "WEBP", lossless=True, exif=exif6_bytes)
    orient_base.save(ORIENTATION / "png/orient_6.png", "PNG", exif=exif6_bytes)

    # ---------- Bad inputs: fake extensions / mismatches / empty / unsupported ----------
    fake_text = b"this is plain text, not an image\n"
    for ext in ("png", "jpg", "bmp", "webp", "gif"):
        (BAD / f"fake_text.{ext}").write_bytes(fake_text)
    shutil.copyfile(GOOD / "png/rgb_3x2.png", BAD / "mismatch_png_as_jpg.jpg")
    shutil.copyfile(GOOD / "jpeg/rgb_blocks_32x24.jpg", BAD / "mismatch_jpeg_as_png.png")
    (BAD / "empty.png").write_bytes(b"")
    (BAD / "unsupported.txt").write_bytes(fake_text)

    # ---------- Bad inputs: header-only oversized files (must fail before allocating pixels) ----------
    (BAD / "oversize_png_20000x20000.png").write_bytes(header_only_png(20000, 20000))
    (BAD / "oversize_png_pixels_8192x8192.png").write_bytes(header_only_png(8192, 8192))

    jpeg_oversize = oversize_jpeg(GOOD / "jpeg/rgb_blocks_32x24.jpg", 20000, 20000)
    (BAD / "oversize_jpeg_20000x20000.jpg").write_bytes(jpeg_oversize)

    bmp_header = (
        b"BM"
        + struct.pack("<IHHI", 54, 0, 0, 54)
        + struct.pack("<IiiHHIIiiII", 40, 20000, 20000, 1, 24, 0, 0, 2835, 2835, 0, 0)
    )
    (BAD / "oversize_bmp_20000x20000.bmp").write_bytes(bmp_header)

    # Patch the logical-screen size of a real GIF; the frame data stays tiny, so the
    # facade must reject the 20000x20000 logical screen before decoding any frame.
    gif_oversize = bytearray((GOOD / "gif/palette_3x2.gif").read_bytes())
    gif_oversize[6:8] = struct.pack("<H", 20000)
    gif_oversize[8:10] = struct.pack("<H", 20000)
    (BAD / "oversize_gif_20000x20000.gif").write_bytes(bytes(gif_oversize))

    webp_oversize = oversize_webp_pixels(GOOD / "webp/lossless_rgb_3x2.webp", 16384, 16384)
    (BAD / "oversize_webp_pixels_16384x16384.webp").write_bytes(webp_oversize)

    print("fixtures generated under", ROOT)


if __name__ == "__main__":
    main()
