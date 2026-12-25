# SPDX-License-Identifier: GPL-3.0-only
"""Regenerate the v0.3.0 T-2 10-bit HDR AVIF color-contract fixture.

Requires Python 3.9+ and FFmpeg with libaom-av1. The 32x24 testsrc2 frame is encoded as
10-bit 4:2:0 AV1-in-AVIF; FFmpeg 9.x leaves colr/nclx as unspecified, so the script tags
the nclx box as BT.2020 primaries + SMPTE ST 2084 (PQ) transfer + BT.2020 non-constant
luminance matrix. Only the metadata box is changed; the AV1 payload stays byte-identical.

Run from the repository root:
    python crates/rv-image/tests/fixtures/generate_v030_color_fixtures.py --ffmpeg ffmpeg
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
from pathlib import Path

FIXTURES = Path(__file__).resolve().parent
TARGET = FIXTURES / "good" / "avif" / "hdr10_bt2020_pq_32x24.avif"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--ffmpeg", default=shutil.which("ffmpeg") or "ffmpeg")
    args = parser.parse_args()
    TARGET.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [
            args.ffmpeg,
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=32x24:rate=1,format=yuv420p10le",
            "-frames:v",
            "1",
            "-c:v",
            "libaom-av1",
            "-still-picture",
            "1",
            "-crf",
            "30",
            "-cpu-used",
            "8",
            "-color_primaries",
            "bt2020",
            "-color_trc",
            "smpte2084",
            "-colorspace",
            "bt2020nc",
            "-color_range",
            "tv",
            str(TARGET),
        ],
        check=True,
    )
    data = bytearray(TARGET.read_bytes())
    colr = data.find(b"colrnclx")
    if colr < 0:
        raise RuntimeError("FFmpeg output has no colr/nclx box")
    payload = colr + len(b"colrnclx")
    if payload + 7 > len(data):
        raise RuntimeError("truncated nclx box")
    # nclx: primaries u16, transfer u16, matrix u16, full_range_flag byte (big-endian).
    data[payload : payload + 2] = (9).to_bytes(2, "big")      # BT.2020 primaries
    data[payload + 2 : payload + 4] = (16).to_bytes(2, "big") # SMPTE ST 2084 PQ
    data[payload + 4 : payload + 6] = (9).to_bytes(2, "big")  # BT.2020 NCL
    data[payload + 6] = 0                                    # limited range
    TARGET.write_bytes(bytes(data))
    print(f"wrote {TARGET} ({len(data)} bytes)")


if __name__ == "__main__":
    main()
