#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Generate the static EXIF date-taken fixtures used by rv-image tests.

This script is a development-time provenance record only and uses the Python standard
library. Tests read the committed fixture files and never invoke Python at runtime.
"""
from __future__ import annotations

import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parent
BASE_JPEG = ROOT.parent / "good" / "jpeg" / "rgb_blocks_32x24.jpg"


def tiff_exif_payload(ascii_tags: list[tuple[int, str]]) -> bytes:
    """Build a little-endian TIFF EXIF blob with DateTime tags in ExifIFD."""
    tags = sorted(ascii_tags, key=lambda item: item[0])
    ifd0_offset = 8
    exif_ifd_offset = ifd0_offset + 2 + 12 + 4
    exif_ifd_len = 2 + 12 * len(tags) + 4
    data_offset = exif_ifd_offset + exif_ifd_len
    data = bytearray()
    entries = bytearray()
    for tag_id, text in tags:
        raw = text.encode("ascii") + b"\x00"
        offset = data_offset + len(data)
        data += raw
        entries += struct.pack("<HHII", tag_id, 2, len(raw), offset)
    buf = bytearray()
    buf += b"II" + struct.pack("<HI", 42, ifd0_offset)
    buf += struct.pack("<H", 1)
    buf += struct.pack("<HHII", 0x8769, 4, 1, exif_ifd_offset)
    buf += struct.pack("<I", 0)
    assert len(buf) == exif_ifd_offset
    buf += struct.pack("<H", len(tags)) + entries + struct.pack("<I", 0)
    assert len(buf) == data_offset
    buf += data
    return bytes(buf)


def jpeg_with_exif(tiff_payload: bytes) -> bytes:
    base = BASE_JPEG.read_bytes()
    assert base[:2] == b"\xff\xd8"
    payload = b"Exif\x00\x00" + tiff_payload
    return b"\xff\xd8\xff\xe1" + struct.pack(">H", len(payload) + 2) + payload + base[2:]


def tiff_image(ascii_tags: list[tuple[int, str]]) -> bytes:
    """Build a minimal valid uncompressed 1x1 8-bit grayscale TIFF with ExifIFD."""
    tags = sorted(ascii_tags, key=lambda item: item[0])
    exif_ifd_offset = 8 + 2 + 12 * 10 + 4
    exif_ifd_len = 2 + 12 * len(tags) + 4
    data_offset = exif_ifd_offset + exif_ifd_len
    data = bytearray()
    entries = bytearray()
    for tag_id, text in tags:
        raw = text.encode("ascii") + b"\x00"
        offset = data_offset + len(data)
        data += raw
        entries += struct.pack("<HHII", tag_id, 2, len(raw), offset)
    pixel_offset = data_offset + len(data)
    buf = bytearray()
    buf += b"II" + struct.pack("<HI", 42, 8)
    buf += struct.pack("<H", 10)
    for tag_id, value in (
        (0x0100, 1),
        (0x0101, 1),
        (0x0102, 8),
        (0x0103, 1),
        (0x0106, 1),
    ):
        buf += struct.pack("<HHIHH", tag_id, 3, 1, value, 0)
    buf += struct.pack("<HHII", 0x0111, 4, 1, pixel_offset)
    buf += struct.pack("<HHIHH", 0x0115, 3, 1, 1, 0)
    buf += struct.pack("<HHIHH", 0x0116, 3, 1, 1, 0)
    buf += struct.pack("<HHII", 0x0117, 4, 1, 1)
    buf += struct.pack("<HHII", 0x8769, 4, 1, exif_ifd_offset)
    buf += struct.pack("<I", 0)
    assert len(buf) == exif_ifd_offset
    buf += struct.pack("<H", len(tags)) + entries + struct.pack("<I", 0)
    assert len(buf) == data_offset
    buf += data
    assert len(buf) == pixel_offset
    buf.append(0x7F)
    return bytes(buf)


def main() -> None:
    (ROOT / "jpeg_original.jpg").write_bytes(
        jpeg_with_exif(tiff_exif_payload([(0x9003, "2024:03:05 12:34:56")]))
    )
    (ROOT / "jpeg_both.jpg").write_bytes(
        jpeg_with_exif(
            tiff_exif_payload(
                [
                    (0x9003, "2021:06:07 08:09:10"),
                    (0x9004, "2019:01:02 03:04:05"),
                ]
            )
        )
    )
    (ROOT / "jpeg_digitized_only.jpg").write_bytes(
        jpeg_with_exif(tiff_exif_payload([(0x9004, "2019:01:02 03:04:05")]))
    )
    (ROOT / "jpeg_invalid_date.jpg").write_bytes(
        jpeg_with_exif(tiff_exif_payload([(0x9003, "2024:02:30 12:00:00")]))
    )
    (ROOT / "jpeg_invalid_original_valid_digitized.jpg").write_bytes(
        jpeg_with_exif(
            tiff_exif_payload(
                [
                    (0x9003, "2024:13:01 00:00:00"),
                    (0x9004, "2018:05:06 07:08:09"),
                ]
            )
        )
    )
    (ROOT / "tiff_original.tif").write_bytes(
        tiff_image([(0x9003, "2024:03:05 12:34:56")])
    )
    junk = b"II\x2a\x00\x08\x00\x00\x00\xff\xfftruncated-exif"
    corrupt_payload = b"Exif\x00\x00" + junk
    base = BASE_JPEG.read_bytes()
    (ROOT / "corrupt_app1.jpg").write_bytes(
        b"\xff\xd8\xff\xe1"
        + struct.pack(">H", len(corrupt_payload) + 2)
        + corrupt_payload
        + base[2:]
    )
    print("exif fixtures generated under", ROOT)


if __name__ == "__main__":
    main()
