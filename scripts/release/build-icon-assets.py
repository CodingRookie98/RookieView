#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Generate RookieView icon assets from the user-supplied Gemini artwork.

The source is a 2048x2048 JPEG: a dark navy rounded-square tile with a gradient
RV monogram and an eye inside the R bowl.  This script crops the tile, masks the
rounded corners to transparency (removing the outer background), and exports:
  assets/icons/rookieview-1024.png (master)
  assets/icons/hicolor/<size>x<size>/apps/io.rookieview.RookieView.png
  assets/icons/rookieview.ico (16,24,32,48,64,128,256)

Requires Pillow (PIL). Example (WSL):
  python3 scripts/release/build-icon-assets.py \
    --source <icon-source-image>.jpg
"""
from __future__ import annotations
import argparse
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

# The rounded tile in the 2048 source spans pixels 273..1774 on both axes
# (a 1502 px square); its outer corner radius is approximately 368 px.
SOURCE_CROP = (273, 273, 1775, 1775)
SOURCE_CROP_SIZE = 1502.0
SOURCE_CORNER_RADIUS = 368.0
MASTER_SIZE = 1024
TILE_RATIO = 0.92  # a small transparent margin keeps the tile from touching the square edge
PNG_SIZES = (16, 24, 32, 48, 64, 128, 256, 512)
ICO_SIZES = (16, 24, 32, 48, 64, 128, 256)


def rounded_mask(size: int, radius: float) -> Image.Image:
    """Antialiased rounded-square alpha mask (drawn at 4x and downsampled)."""
    scale = 4
    big = Image.new('L', (size * scale, size * scale), 0)
    ImageDraw.Draw(big).rounded_rectangle(
        (0, 0, size * scale - 1, size * scale - 1),
        radius=max(1.0, radius * scale),
        fill=255,
    )
    return big.resize((size, size), Image.Resampling.LANCZOS)


def render_icon(source: Image.Image, canvas_size: int) -> Image.Image:
    """Crop the tile, resize it for `canvas_size`, mask corners, center on transparency."""
    tile_source = source.crop(SOURCE_CROP).convert('RGB')
    # Keep the tile dimensions even so the transparent margin is symmetric.
    tile_size = int(round(canvas_size * TILE_RATIO / 2.0)) * 2
    tile = tile_source.resize((tile_size, tile_size), Image.Resampling.LANCZOS)
    if canvas_size <= 48:
        tile = tile.filter(ImageFilter.UnsharpMask(radius=0.6, percent=55, threshold=1))
    radius = SOURCE_CORNER_RADIUS * tile_size / SOURCE_CROP_SIZE
    tile_rgba = tile.convert('RGBA')
    tile_rgba.putalpha(rounded_mask(tile_size, radius))
    canvas = Image.new('RGBA', (canvas_size, canvas_size), (0, 0, 0, 0))
    offset = ((canvas_size - tile_size) // 2, (canvas_size - tile_size) // 2)
    canvas.alpha_composite(tile_rgba, dest=offset)
    return canvas


def encode_ico_frame(size: int, image: Image.Image) -> bytes:
    """Encode one ICO frame: 256 px uses PNG (Vista+), smaller sizes use a 32-bit DIB.

    Windows shells and installer tooling still read sub-256 px frames through the
    legacy icon loader, which expects a BITMAPINFOHEADER + color bitmap + AND mask.
    Only the 256 px frame is specified to be PNG-compressed.
    """
    import io
    import struct
    if size >= 256:
        buf = io.BytesIO()
        image.save(buf, format='PNG', optimize=True)
        return buf.getvalue()
    rgba = image.convert('RGBA')
    pixels = rgba.tobytes('raw', 'BGRA')
    row_bytes = size * 4
    # DIB color rows are stored bottom-up.
    xor_mask = b''.join(pixels[row * row_bytes:(row + 1) * row_bytes] for row in range(size - 1, -1, -1))
    and_stride = ((size + 31) // 32) * 4
    and_mask = b'\x00' * (and_stride * size)
    header = struct.pack('<IiiHHIIiiII', 40, size, size * 2, 1, 32, 0, len(xor_mask), 0, 0, 0, 0)
    return header + xor_mask + and_mask


def write_ico(icons: dict[int, Image.Image], path: Path) -> None:
    """Write a multi-frame Windows ICO (PNG at 256 px, 32-bit DIB below 256 px)."""
    import struct
    frames = [(s, icons[s]) for s in ICO_SIZES]
    header = struct.pack('<HHH', 0, 1, len(frames))
    directory = bytearray()
    blobs = bytearray()
    offset = 6 + 16 * len(frames)
    for size, image in frames:
        blob = encode_ico_frame(size, image)
        directory += struct.pack('<BBBBHHII', size % 256, size % 256, 0, 0, 1, 32, len(blob), offset)
        blobs += blob
        offset += len(blob)
    path.write_bytes(header + directory + blobs)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True, help='Path to the 2048x2048 Gemini JPEG artwork')
    parser.add_argument('--assets-dir', default=str(Path(__file__).resolve().parents[2] / 'assets' / 'icons'))
    args = parser.parse_args()
    source_path = Path(args.source)
    assets = Path(args.assets_dir)
    source = Image.open(source_path)
    if source.size != (2048, 2048):
        raise SystemExit(f'expected a 2048x2048 source image, got {source.size}')
    assets.mkdir(parents=True, exist_ok=True)
    icons: dict[int, Image.Image] = {}
    for size in PNG_SIZES:
        icon = render_icon(source, size)
        icons[size] = icon
        target = assets / 'hicolor' / f'{size}x{size}' / 'apps' / 'io.rookieview.RookieView.png'
        target.parent.mkdir(parents=True, exist_ok=True)
        icon.save(target, format='PNG', optimize=True)
    master = render_icon(source, MASTER_SIZE)
    master.save(assets / 'rookieview-1024.png', format='PNG', optimize=True)
    for size in ICO_SIZES:
        if size not in icons:
            icons[size] = render_icon(source, size)
    write_ico(icons, assets / 'rookieview.ico')
    print(f'wrote {len(PNG_SIZES)} PNG sizes + 1024 master + {len(ICO_SIZES)}-frame ICO to {assets}')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
