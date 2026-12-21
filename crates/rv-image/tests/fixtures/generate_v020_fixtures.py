# SPDX-License-Identifier: GPL-3.0-only
"""Generate the v0.2.0 E-2A codec contract fixtures.

Requires Python 3.9+ (stdlib only) and FFmpeg with the `hdr`, `exr`, `libjxl`,
`jpeg2000`, `pcx`, and `libaom-av1`/`avif` support. Pass the FFmpeg binary via
`--ffmpeg` or the `FFMPEG` environment variable. DDS, PSD, SVG, and malformed
fixtures are generated directly from the format specifications.
"""

from __future__ import annotations

import argparse
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

FIXTURES = Path(__file__).resolve().parent

RGB6 = [
    (255, 0, 0, 255),
    (0, 255, 0, 255),
    (0, 0, 255, 255),
    (255, 255, 0, 255),
    (0, 255, 255, 255),
    (255, 0, 255, 255),
]


def quad16(x: int, y: int) -> tuple[int, int, int, int]:
    if x < 8 and y < 8:
        return (220, 40, 40, 255)
    if x >= 8 and y < 8:
        return (40, 200, 60, 255)
    if x < 8 and y >= 8:
        return (40, 80, 220, 255)
    return (240, 210, 30, 180)


def pat32(x: int, y: int) -> tuple[int, int, int, int]:
    return ((x * 8) % 256, (y * 10) % 256, ((x + y) * 7) % 256, 255)


def gray8(x: int, y: int) -> tuple[int, int, int, int]:
    value = ((x * 30) + (y * 20)) % 256
    return (value, value, value, 255)


def write_png(path: Path, width: int, height: int, pixel) -> None:
    rows = []
    for y in range(height):
        row = bytearray(b"\x00")
        for x in range(width):
            row.extend(pixel(x, y))
        rows.append(bytes(row))
    raw = b"".join(rows)

    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw))
    png += chunk(b"IEND", b"")
    path.write_bytes(png)


def run_ffmpeg(ffmpeg: str, args: list[str]) -> None:
    result = subprocess.run(
        [ffmpeg, "-y", "-hide_banner", "-loglevel", "error", *args],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise RuntimeError(f"ffmpeg failed ({result.returncode}): {result.stderr.strip()}")


def ensure_dir(path: Path) -> None:
    path.mkdir(parents=True, exist_ok=True)


# ---------------------------------------------------------------------------
# DDS
# ---------------------------------------------------------------------------


def rgb565(r: int, g: int, b: int) -> int:
    return ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)


def dxt1_block(r: int, g: int, b: int) -> bytes:
    color = rgb565(r, g, b)
    return struct.pack("<HHI", color, 0, 0)


def dxt3_block(r: int, g: int, b: int) -> bytes:
    # Explicit 4-bit alpha for all 16 pixels set to opaque (0xF).
    return b"\xff" * 8 + dxt1_block(r, g, b)


def dxt5_block(r: int, g: int, b: int) -> bytes:
    # alpha0=255, alpha1=0, all indices 0 -> every texel uses alpha0 (opaque).
    return bytes([255, 0]) + b"\x00" * 6 + dxt1_block(r, g, b)


def dds_header(
    width: int,
    height: int,
    fourcc: bytes | None,
    *,
    dx10: tuple[int, int, int, int, int] | None = None,
    caps2: int = 0,
) -> bytes:
    header = bytearray(128)
    header[0:4] = b"DDS "
    struct.pack_into("<I", header, 4, 124)  # dwSize
    # DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH | DDSD_PIXELFORMAT
    struct.pack_into("<I", header, 8, 0x1 | 0x2 | 0x4 | 0x1000)
    struct.pack_into("<I", header, 12, height)
    struct.pack_into("<I", header, 16, width)
    # pitch, depth, mipmap count, reserved1 all zero
    struct.pack_into("<I", header, 76, 32)  # DDS_PIXELFORMAT.dwSize
    if fourcc is not None:
        struct.pack_into("<I", header, 80, 0x4)  # DDPF_FOURCC
        header[84:88] = fourcc
    else:
        struct.pack_into("<I", header, 80, 0x40)  # DDPF_RGB
        struct.pack_into("<I", header, 88, 32)  # bit count
        struct.pack_into("<I", header, 92, 0x00FF0000)
        struct.pack_into("<I", header, 96, 0x0000FF00)
        struct.pack_into("<I", header, 100, 0x000000FF)
        struct.pack_into("<I", header, 104, 0xFF000000)
    struct.pack_into("<I", header, 108, 0x1000)  # caps: DDSCAPS_TEXTURE
    struct.pack_into("<I", header, 112, caps2)
    if dx10 is not None:
        header.extend(struct.pack("<5I", *dx10))
    return bytes(header)


def dds_blocks(variant: str, width: int, height: int, colors: list[tuple[int, int, int]]) -> bytes:
    maker = {"dxt1": dxt1_block, "dxt3": dxt3_block, "dxt5": dxt5_block}[variant]
    out = bytearray()
    blocks_per_row = width // 4
    for y in range(0, height, 4):
        for x in range(0, width, 4):
            index = ((y // 4) * blocks_per_row + (x // 4)) % len(colors)
            out.extend(maker(*colors[index]))
    return bytes(out)


def write_dds(path: Path, variant: str, width: int, height: int, colors) -> None:
    if variant == "dx10_bc1":
        header = dds_header(width, height, b"DX10", dx10=(71, 3, 0, 1, 0))
        blocks = dds_blocks("dxt1", width, height, colors)
    elif variant == "dx10_bc2":
        header = dds_header(width, height, b"DX10", dx10=(74, 3, 0, 1, 0))
        blocks = dds_blocks("dxt3", width, height, colors)
    elif variant == "dx10_bc3":
        header = dds_header(width, height, b"DX10", dx10=(77, 3, 0, 1, 0))
        blocks = dds_blocks("dxt5", width, height, colors)
    elif variant == "dx10_bc1_cube":
        # Cubemap: DDSCAPS2_CUBEMAP; image decoders only read the first face.
        header = dds_header(width, height, b"DX10", dx10=(71, 3, 4, 1, 0), caps2=0xFE00)
        blocks = dds_blocks("dxt1", width, height, colors)
    else:
        fourcc = {"dxt1": b"DXT1", "dxt3": b"DXT3", "dxt5": b"DXT5"}[variant]
        header = dds_header(width, height, fourcc)
        blocks = dds_blocks(variant, width, height, colors)
    path.write_bytes(header + blocks)


def write_dds_fixtures() -> None:
    good = FIXTURES / "good" / "dds"
    bad = FIXTURES / "bad"
    ensure_dir(good)
    ensure_dir(bad)
    quad = [(220, 40, 40), (40, 200, 60), (40, 80, 220), (240, 210, 30)]
    write_dds(good / "dxt1_4x4.dds", "dxt1", 4, 4, [(255, 0, 0)])
    write_dds(good / "dxt3_8x8.dds", "dxt3", 8, 8, quad)
    write_dds(good / "dxt5_8x8.dds", "dxt5", 8, 8, quad)
    write_dds(good / "dx10_bc1_4x4.dds", "dx10_bc1", 4, 4, [(0, 255, 0)])
    write_dds(good / "dx10_bc2_4x4.dds", "dx10_bc2", 4, 4, [(0, 0, 255)])
    write_dds(good / "dx10_bc3_4x4.dds", "dx10_bc3", 4, 4, [(255, 255, 0)])
    write_dds(good / "dx10_bc1_cube_4x4.dds", "dx10_bc1_cube", 4, 4, [(255, 0, 0)])

    # DXGI_FORMAT_BC4_UNORM (80) is outside the supported BC1-BC3 subset.
    bad.joinpath("dds_bc4_unsupported.dds").write_bytes(
        dds_header(4, 4, b"DX10", dx10=(80, 3, 0, 1, 0)) + b"\x00" * 8
    )
    # Uncompressed RGB DDS (DDPF_RGB) is not in the supported DXT/BC subset.
    bad.joinpath("dds_uncompressed_unsupported.dds").write_bytes(
        dds_header(4, 4, None) + b"\x00" * (4 * 4 * 4)
    )
    # Header dimensions above MAX_DIMENSION must be rejected before allocation.
    bad.joinpath("dds_oversize_20000x2.dds").write_bytes(
        dds_header(20000, 2, b"DXT1") + b"\x00" * 8
    )


# ---------------------------------------------------------------------------
# PSD
# ---------------------------------------------------------------------------


def packbits_literal(row: bytes) -> bytes:
    assert 0 < len(row) <= 128
    return bytes([len(row) - 1]) + row


def write_psd(
    path: Path,
    width: int,
    height: int,
    pixel,
    *,
    channels: int = 3,
    compression: int = 0,
    depth: int = 8,
    version: int = 1,
    truncate_image_data: int | None = None,
) -> None:
    planes: list[bytearray] = [bytearray() for _ in range(channels)]
    for y in range(height):
        for x in range(width):
            rgba = pixel(x, y)
            for c in range(channels):
                planes[c].append(rgba[c])

    header = bytearray()
    header.extend(b"8BPS")
    header.extend(struct.pack(">H", version))
    header.extend(b"\x00" * 6)
    header.extend(struct.pack(">H", channels))
    header.extend(struct.pack(">II", height, width))
    header.extend(struct.pack(">HH", depth, 3))  # 3 = RGB color mode

    body = bytearray()
    body.extend(struct.pack(">III", 0, 0, 0))  # color mode, resources, layer/mask lengths
    if compression == 0:
        image_data = bytearray(struct.pack(">H", 0))
        for plane in planes:
            image_data.extend(plane)
    elif compression == 1:
        image_data = bytearray(struct.pack(">H", 1))
        counts = bytearray()
        payload = bytearray()
        for plane in planes:
            for y in range(height):
                row = bytes(plane[y * width : (y + 1) * width])
                packed = packbits_literal(row)
                counts.extend(struct.pack(">H", len(packed)))
                payload.extend(packed)
        image_data.extend(counts)
        image_data.extend(payload)
    else:
        image_data = bytearray(struct.pack(">H", compression)) + b"\x00" * 8
    if truncate_image_data is not None:
        image_data = image_data[:truncate_image_data]
    path.write_bytes(bytes(header) + bytes(body) + bytes(image_data))


def write_psd_fixtures() -> None:
    good = FIXTURES / "good" / "psd"
    bad = FIXTURES / "bad"
    ensure_dir(good)
    ensure_dir(bad)

    write_psd(good / "rgb6_3x2.psd", 3, 2, lambda x, y: RGB6[y * 3 + x])
    write_psd(good / "rle_16x16.psd", 16, 16, quad16, compression=1)
    write_psd(
        good / "rgba_8x8.psd",
        8,
        8,
        lambda x, y: (
            (x * 32) % 256,
            (y * 32) % 256,
            ((x + y) * 16) % 256,
            128 + (x % 4) * 32,
        ),
        channels=4,
    )

    write_psd(bad / "psd_16bit.psd", 4, 4, quad16, depth=16)
    write_psd(bad / "psb_version2.psd", 4, 4, quad16, version=2)
    write_psd(bad / "psd_truncated.psd", 3, 2, lambda x, y: RGB6[y * 3 + x], truncate_image_data=7)
    write_psd(bad / "psd_missing_image_data.psd", 3, 2, lambda x, y: RGB6[y * 3 + x], truncate_image_data=0)
    write_psd(bad / "psd_zip_unsupported.psd", 4, 4, quad16, compression=2)
    # Oversize dimensions (PSD allows up to 30000 per edge; MAX_DIMENSION is 16384).
    header = bytearray(b"8BPS")
    header.extend(struct.pack(">H", 1) + b"\x00" * 6)
    header.extend(struct.pack(">H", 3))  # channels
    header.extend(struct.pack(">II", 2, 20000))  # height, width
    header.extend(struct.pack(">HH", 8, 3))  # depth 8, RGB
    header.extend(struct.pack(">III", 0, 0, 0))
    header.extend(struct.pack(">H", 0))
    (bad / "psd_oversize_20000x2.psd").write_bytes(bytes(header))


# ---------------------------------------------------------------------------
# SVG
# ---------------------------------------------------------------------------


def write_svg_fixtures() -> None:
    good = FIXTURES / "good" / "svg"
    bad = FIXTURES / "bad"
    ensure_dir(good)
    ensure_dir(bad)
    (good / "rect_16x12.svg").write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="12" viewBox="0 0 16 12">'
        '<rect width="16" height="12" fill="#ff0000"/></svg>',
        encoding="utf-8",
    )
    (good / "viewbox_24x16.svg").write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 16">'
        '<rect width="24" height="16" fill="#00ff00"/></svg>',
        encoding="utf-8",
    )
    (good / "circle_20x20.svg").write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20">'
        '<rect width="20" height="20" fill="#0000ff"/>'
        '<circle cx="10" cy="10" r="6" fill="#ffff00"/></svg>',
        encoding="utf-8",
    )
    (bad / "svg_huge_viewbox.svg").write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="100000" '
        'viewBox="0 0 100000 100000"><rect width="100000" height="100000" fill="#ff0000"/></svg>',
        encoding="utf-8",
    )
    nested = '<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4" viewBox="0 0 4 4">'
    nested += "<g>" * 80
    nested += '<rect width="4" height="4" fill="#ff0000"/>'
    nested += "</g>" * 80
    nested += "</svg>"
    (bad / "svg_deep_nested.svg").write_text(nested, encoding="utf-8")


# ---------------------------------------------------------------------------
# EXR
# ---------------------------------------------------------------------------


def exr_cstr(value: str) -> bytes:
    return value.encode("ascii") + b"\x00"


def exr_attr(name: str, kind: str, data: bytes) -> bytes:
    return exr_cstr(name) + exr_cstr(kind) + struct.pack("<I", len(data)) + data


def mutate_exr_oversize(src: bytes) -> bytes:
    out = bytearray(src)
    for attr_name in (b"dataWindow\x00box2i\x00", b"displayWindow\x00box2i\x00"):
        pos = out.find(attr_name)
        if pos < 0:
            raise RuntimeError(f"EXR attribute {attr_name!r} not found")
        value_pos = pos + len(attr_name) + 4  # skip size u32
        x_min, y_min, _x_max, _y_max = struct.unpack_from("<4i", out, value_pos)
        struct.pack_into("<4i", out, value_pos, x_min, y_min, x_min + 19999, y_min + 1)
    return bytes(out)


def build_exr_non_rgb() -> bytes:
    # Valid 2x2 uncompressed EXR whose only channel is "Y" (not RGB).
    attrs = bytearray()
    channel = exr_cstr("Y") + struct.pack("<iBBBBii", 2, 0, 0, 0, 0, 1, 1)
    attrs.extend(exr_attr("channels", "chlist", channel + b"\x00"))
    attrs.extend(exr_attr("compression", "compression", b"\x00"))
    window = struct.pack("<4i", 0, 0, 1, 1)
    attrs.extend(exr_attr("dataWindow", "box2i", window))
    attrs.extend(exr_attr("displayWindow", "box2i", window))
    attrs.extend(exr_attr("lineOrder", "lineOrder", b"\x00"))
    attrs.extend(exr_attr("pixelAspectRatio", "float", struct.pack("<f", 1.0)))
    attrs.extend(exr_attr("screenWindowCenter", "v2f", struct.pack("<2f", 0.0, 0.0)))
    attrs.extend(exr_attr("screenWindowWidth", "float", struct.pack("<f", 1.0)))
    header = b"\x76\x2f\x31\x01" + struct.pack("<I", 2) + bytes(attrs) + b"\x00"
    offset_table_len = 2 * 8  # 2 scanlines, one chunk each
    chunk_size = 8 + 2 * 4  # y, data_size, 2 float samples
    first = len(header) + offset_table_len
    offsets = struct.pack("<2Q", first, first + chunk_size)
    chunk0 = struct.pack("<ii", 0, 2 * 4) + struct.pack("<2f", 0.5, 1.0)
    chunk1 = struct.pack("<ii", 1, 2 * 4) + struct.pack("<2f", 0.5, 1.0)
    return header + offsets + chunk0 + chunk1


# ---------------------------------------------------------------------------
# JP2 codestream helpers
# ---------------------------------------------------------------------------


def extract_jp2_codestream(data: bytes) -> bytes:
    pos = 0
    while pos + 8 <= len(data):
        size = struct.unpack_from(">I", data, pos)[0]
        kind = data[pos + 4 : pos + 8]
        header_len = 8
        if size == 1:
            size = struct.unpack_from(">Q", data, pos + 8)[0]
            header_len = 16
        elif size == 0:
            size = len(data) - pos
        if kind == b"jp2c":
            return data[pos + header_len : pos + size]
        pos += size
    raise RuntimeError("jp2c box not found")


def mutate_j2k_oversize(codestream: bytes) -> bytes:
    out = bytearray(codestream)
    marker = out.find(b"\xff\x51")
    if marker < 0:
        raise RuntimeError("SIZ marker not found")
    # Marker (2) + Lsiz (2) + Rsiz (2) + Xsiz (4) + Ysiz (4)
    struct.pack_into(">I", out, marker + 6, 20000)
    struct.pack_into(">I", out, marker + 10, 2)
    return bytes(out)


# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--ffmpeg", default=os.environ.get("FFMPEG", "ffmpeg"))
    args = parser.parse_args()
    ffmpeg = args.ffmpeg
    if shutil.which(ffmpeg) is None and not Path(ffmpeg).exists():
        print(f"ffmpeg not found: {ffmpeg}", file=sys.stderr)
        return 2

    with tempfile.TemporaryDirectory(prefix="rv_v020_fixtures_") as tmp_name:
        tmp = Path(tmp_name)
        write_png(tmp / "rgb6.png", 3, 2, lambda x, y: RGB6[y * 3 + x])
        write_png(tmp / "quad16.png", 16, 16, quad16)
        write_png(tmp / "pat32.png", 32, 24, pat32)
        write_png(tmp / "gray8.png", 8, 8, gray8)

        sources = {
            "rgb6": (tmp / "rgb6.png", "3x2"),
            "quad16": (tmp / "quad16.png", "16x16"),
            "pat32": (tmp / "pat32.png", "32x24"),
        }

        for folder, ext, codec_args, pix_fmt in [
            ("hdr", "hdr", [], ["-pix_fmt", "rgb24"]),
            ("jxl", "jxl", ["-c:v", "libjxl", "-distance", "0"], []),
            ("jp2", "jp2", ["-c:v", "jpeg2000"], ["-pix_fmt", "rgb24"]),
            ("pcx", "pcx", ["-pix_fmt", "rgb24", "-c:v", "pcx"], []),
            ("avif", "avif", ["-c:v", "libaom-av1", "-still-picture", "1", "-crf", "30"], []),
        ]:
            out_dir = FIXTURES / "good" / folder
            ensure_dir(out_dir)
            for stem, (src, dims) in sources.items():
                target = out_dir / f"{stem}_{dims}.{ext}"
                run_ffmpeg(ffmpeg, ["-i", str(src), *codec_args, *pix_fmt, str(target)])

        # EXR: ffmpeg requires explicit float pixel formats.
        exr_dir = FIXTURES / "good" / "exr"
        ensure_dir(exr_dir)
        for stem, (src, dims), pix_fmt in [
            ("rgb6", sources["rgb6"], "gbrpf32le"),
            ("quad16", sources["quad16"], "gbrapf32le"),
            ("pat32", sources["pat32"], "gbrpf32le"),
        ]:
            run_ffmpeg(
                ffmpeg,
                ["-i", str(src), "-pix_fmt", pix_fmt, str(exr_dir / f"{stem}_{dims}.exr")],
            )

        # Gray JPEG 2000 positive sample.
        run_ffmpeg(
            ffmpeg,
            [
                "-i",
                str(tmp / "gray8.png"),
                "-pix_fmt",
                "gray",
                "-c:v",
                "jpeg2000",
                str(FIXTURES / "good" / "jp2" / "gray8_8x8.jp2"),
            ],
        )

        # Raw JPEG 2000 codestream extracted from the pat32 JP2 container.
        pat32_jp2 = (FIXTURES / "good" / "jp2" / "pat32_32x24.jp2").read_bytes()
        raw_j2k = extract_jp2_codestream(pat32_jp2)
        (FIXTURES / "good" / "jp2" / "codestream_32x24.j2k").write_bytes(raw_j2k)

        bad = FIXTURES / "bad"
        ensure_dir(bad)

        # Oversize JXL (17000 px wide > MAX_DIMENSION).
        run_ffmpeg(
            ffmpeg,
            [
                "-f",
                "lavfi",
                "-i",
                "color=red:s=17000x2",
                "-frames:v",
                "1",
                "-c:v",
                "libjxl",
                "-distance",
                "10",
                str(bad / "jxl_oversize_17000x2.jxl"),
            ],
        )
        # Paletted PCX (1 plane; only 8-bit 3-plane RGB is supported).
        run_ffmpeg(
            ffmpeg,
            [
                "-i",
                str(tmp / "rgb6.png"),
                "-pix_fmt",
                "pal8",
                "-c:v",
                "pcx",
                str(bad / "pcx_paletted_unsupported.pcx"),
            ],
        )

    # HDR oversize: patch the dimensions line while preserving the header layout.
    hdr = (FIXTURES / "good" / "hdr" / "rgb6_3x2.hdr").read_bytes()
    (FIXTURES / "bad" / "hdr_oversize_2x20000.hdr").write_bytes(
        hdr.replace(b"-Y 2 +X 3\n", b"-Y 2 +X 20000\n", 1)
    )

    # DDS / PSD / SVG / EXR / JP2 bad cases.
    write_dds_fixtures()
    write_psd_fixtures()
    write_svg_fixtures()
    exr_pat = (FIXTURES / "good" / "exr" / "pat32_32x24.exr").read_bytes()
    (FIXTURES / "bad" / "exr_oversize_20000x2.exr").write_bytes(mutate_exr_oversize(exr_pat))
    (FIXTURES / "bad" / "exr_non_rgb.exr").write_bytes(build_exr_non_rgb())
    exr_deep = bytearray(exr_pat)
    struct.pack_into("<I", exr_deep, 4, 2 | 0x800)  # version 2 + non-image/deep flag
    (FIXTURES / "bad" / "exr_deep_flag.exr").write_bytes(bytes(exr_deep))

    (FIXTURES / "bad" / "jp2_oversize_20000x2.j2k").write_bytes(mutate_j2k_oversize(raw_j2k))

    # PCX oversize: patch xmax in the 3x2 RGB sample (width becomes 20000).
    pcx = bytearray((FIXTURES / "good" / "pcx" / "rgb6_3x2.pcx").read_bytes())
    struct.pack_into("<H", pcx, 8, 19999)  # xmax; xmin = 0
    (FIXTURES / "bad" / "pcx_oversize_20000x2.pcx").write_bytes(bytes(pcx))

    # Minimal 1-bit PCX header (unsupported depth/plane combination).
    pcx1 = bytearray(128)
    pcx1[0] = 0x0A
    pcx1[1] = 5
    pcx1[2] = 0
    pcx1[3] = 1
    struct.pack_into("<HHHH", pcx1, 8, 3, 3, 72, 72)  # xmax, ymax, hres, vres
    pcx1[65] = 1
    struct.pack_into("<H", pcx1, 66, 1)
    struct.pack_into("<H", pcx1, 68, 1)
    (FIXTURES / "bad" / "pcx_1bit_unsupported.pcx").write_bytes(bytes(pcx1) + b"\x00" * 8)

    # AVIF oversize: patch the `ispe` box width/height.
    avif = bytearray((FIXTURES / "good" / "avif" / "pat32_32x24.avif").read_bytes())
    ispe = avif.find(b"ispe")
    if ispe < 0:
        raise RuntimeError("ispe box not found")
    struct.pack_into(">II", avif, ispe + 8, 20000, 2)
    (FIXTURES / "bad" / "avif_oversize_20000x2.avif").write_bytes(bytes(avif))

    # HEIF/HEIC sample: valid ftyp brand that must surface a clear Unsupported error.
    ftyp = b"\x00\x00\x00\x18ftypheic" + b"\x00\x00\x00\x00" + b"heicmif1"
    (FIXTURES / "bad" / "heic_sample.heic").write_bytes(ftyp + b"\x00" * 32)
    (FIXTURES / "bad" / "heif_sample.heif").write_bytes(
        b"\x00\x00\x00\x18ftypmif1" + b"\x00\x00\x00\x00" + b"mif1heic" + b"\x00" * 32
    )

    print("v0.2.0 E-2A fixtures generated.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
