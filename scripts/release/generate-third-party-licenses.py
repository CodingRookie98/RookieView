#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Generate THIRD_PARTY_LICENSES.txt from Cargo.lock and local crate sources.

Covers all normal + build third-party dependencies for Windows x64 and Linux x64,
plus bundled non-crate assets (Inno Setup ChineseSimplified.isl and Lucide UI icons).
Byte-identical license/notice files are deduplicated by SHA-256 while preserving
every unique copyright line, NOTICE file, and license text verbatim.
"""

from __future__ import annotations

import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
TARGETS = (
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
)
LICENSE_FILE_RE = re.compile(
    r"^(license|licence|copying|notice|copyright|unlicense)([._-].*)?$",
    re.IGNORECASE,
)
SKIP_EXTS = {".rs", ".c", ".h", ".py", ".sh", ".json", ".toml", ".html", ".pdf"}
OUTPUT_PATH = REPO_ROOT / "THIRD_PARTY_LICENSES.txt"


def cargo_executable() -> str:
    env_cargo = os.environ.get("CARGO")
    if env_cargo:
        return env_cargo
    if os.name == "nt":
        candidate = pathlib.Path(os.environ.get("USERPROFILE", "")) / ".cargo" / "bin" / "cargo.exe"
        if candidate.is_file():
            return str(candidate)
    return "cargo"


def run_cargo(args: list[str]) -> str:
    cmd = [cargo_executable(), *args]
    res = subprocess.run(
        cmd,
        cwd=REPO_ROOT,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    return res.stdout


def built_crates_for_target(target: str) -> set[tuple[str, str]]:
    out = run_cargo(
        [
            "tree",
            "--locked",
            "--target",
            target,
            "-e",
            "normal,build",
            "--prefix",
            "none",
            "-f",
            "{p}",
        ]
    )
    crates: set[tuple[str, str]] = set()
    for line in out.splitlines():
        parts = line.strip().split()
        if len(parts) >= 2:
            crates.add((parts[0], parts[1].lstrip("v")))
    return crates


def find_license_files(pkg: dict, manifest_dir: pathlib.Path) -> list[pathlib.Path]:
    found: list[pathlib.Path] = []
    seen: set[pathlib.Path] = set()

    declared = pkg.get("license_file")
    if declared:
        dp = (manifest_dir / declared).resolve()
        if dp.is_file():
            found.append(dp)
            seen.add(dp)

    if manifest_dir.is_dir():
        for entry in sorted(manifest_dir.iterdir(), key=lambda p: p.name.lower()):
            if not entry.is_file():
                continue
            if entry.suffix.lower() in SKIP_EXTS:
                continue
            if LICENSE_FILE_RE.match(entry.name):
                rp = entry.resolve()
                if rp not in seen:
                    found.append(rp)
                    seen.add(rp)
    return found


def normalize_text(path: pathlib.Path) -> str:
    raw = path.read_bytes()
    for enc in ("utf-8-sig", "utf-8", "cp1252", "latin-1"):
        try:
            text = raw.decode(enc)
            break
        except UnicodeDecodeError:
            continue
    else:
        text = raw.decode("utf-8", errors="replace")
    return text.replace("\r\n", "\n").replace("\r", "\n").strip()


def main() -> int:
    meta = json.loads(run_cargo(["metadata", "--format-version", "1", "--locked"]))
    ws_members = set(meta["workspace_members"])

    win_crates = built_crates_for_target(TARGETS[0])
    lin_crates = built_crates_for_target(TARGETS[1])
    union_crates = win_crates | lin_crates

    packages = [
        p
        for p in meta["packages"]
        if p["id"] not in ws_members and (p["name"], p["version"]) in union_crates
    ]
    packages.sort(key=lambda p: (p["name"].lower(), p["version"]))

    text_blocks: dict[str, dict] = {}
    ordered_hashes: list[str] = []
    crate_entries: list[tuple[str, str, str, str, list[str]]] = []
    missing_crates: list[str] = []

    def register_text(label: str, source_name: str, text: str) -> str:
        digest = hashlib.sha256(text.encode("utf-8")).hexdigest()
        if digest not in text_blocks:
            text_blocks[digest] = {
                "id": len(ordered_hashes) + 1,
                "text": text,
                "refs": [],
            }
            ordered_hashes.append(digest)
        text_blocks[digest]["refs"].append(f"{label} ({source_name})")
        return f"T{text_blocks[digest]['id']}"

    isl_license_path = REPO_ROOT / "installer" / "windows" / "languages" / "ChineseSimplified.LICENSE.txt"
    if not isl_license_path.is_file():
        print(f"Missing bundled asset license: {isl_license_path}", file=sys.stderr)
        return 1
    isl_ref = register_text(
        "ChineseSimplified.isl (Inno Setup translation)",
        "MIT",
        normalize_text(isl_license_path),
    )

    for pkg in packages:
        name = pkg["name"]
        version = pkg["version"]
        spdx = pkg.get("license") or "UNSPECIFIED"
        targets_used = []
        if (name, version) in win_crates:
            targets_used.append("win")
        if (name, version) in lin_crates:
            targets_used.append("linux")
        manifest_dir = pathlib.Path(pkg["manifest_path"]).parent
        lic_files = find_license_files(pkg, manifest_dir)
        refs: list[str] = []
        if not lic_files:
            missing_crates.append(f"{name} {version} ({spdx})")
        else:
            for lf in lic_files:
                refs.append(register_text(f"{name} {version}", lf.name, normalize_text(lf)))
        crate_entries.append((name, version, spdx, ",".join(targets_used), refs))

    # Registered after the crate loop so existing crate text IDs stay stable.
    lucide_license_path = REPO_ROOT / "assets" / "icons" / "ui" / "LICENSE-lucide.txt"
    if not lucide_license_path.is_file():
        print(f"Missing bundled asset license: {lucide_license_path}", file=sys.stderr)
        return 1
    lucide_ref = register_text(
        "Lucide UI icons (assets/icons/ui/*.svg)",
        "ISC (MIT for Feather-derived icons)",
        normalize_text(lucide_license_path),
    )

    native_manifest_path = REPO_ROOT / "native" / "THIRD_PARTY_NATIVE.json"
    if not native_manifest_path.is_file():
        print(f"Missing native dependency manifest: {native_manifest_path}", file=sys.stderr)
        return 1
    native_manifest = json.loads(native_manifest_path.read_text(encoding="utf-8"))
    native_entries: list[tuple[str, str, str, str, str, str, list[str]]] = []
    for comp in native_manifest.get("components", []):
        cname = comp["name"]
        cver = comp["version"]
        celected = comp.get("elected_license") or comp.get("spdx") or "UNSPECIFIED"
        cupstream = comp.get("upstream_license") or celected
        clinkage = comp.get("linkage") or "dynamic-runtime-dlopen"
        artifacts = []
        if comp.get("windows_artifact"):
            artifacts.append(f"win:{comp['windows_artifact']}")
        if comp.get("linux_artifact"):
            artifacts.append(f"linux:{comp['linux_artifact']}")
        crefs: list[str] = []
        for rel_lic in comp.get("license_files", []):
            lic_path = REPO_ROOT / rel_lic
            if not lic_path.is_file():
                print(f"Missing native component license file: {lic_path}", file=sys.stderr)
                return 1
            crefs.append(
                register_text(
                    f"{cname} {cver} (bundled native library)",
                    lic_path.name,
                    normalize_text(lic_path),
                )
            )
        native_entries.append(
            (cname, cver, ",".join(artifacts), celected, cupstream, clinkage, crefs)
        )

    lines: list[str] = []
    lines.append("RookieView Third-Party License Texts")
    lines.append("=" * 80)
    lines.append("")
    lines.append("This file contains the verbatim copyright, NOTICE, and license texts for:")
    lines.append(
        "  1. Bundled non-crate third-party assets "
        "(Inno Setup ChineseSimplified.isl and Lucide UI icons)."
    )
    lines.append(
        f"  2. Bundled native dynamic libraries ({len(native_entries)} component: LibRaw 0.22.3)."
    )
    lines.append(
        f"  3. Built third-party Rust crates for {TARGETS[0]} ({len(win_crates)} crates)"
    )
    lines.append(
        f"     and {TARGETS[1]} ({len(lin_crates)} crates) — {len(crate_entries)} unique crate versions."
    )
    lines.append("")
    lines.append("Byte-identical license/notice texts are stored once in Section 3 and")
    lines.append("referenced by ID (T1, T2, ...) below.")
    lines.append("")
    lines.append("Regenerate from the repository root with:")
    lines.append("  python3 scripts/release/generate-third-party-licenses.py")
    lines.append("")
    lines.append("Note on dual-licensed crates: where a crate offers an OR expression (for example,")
    lines.append("self_cell: 'Apache-2.0 OR GPL-2.0-only'), RookieView elects the permissive")
    lines.append("Apache-2.0 (or compatible) option.")
    lines.append("")
    lines.append("Section 1: Bundled Non-Crate Third-Party Assets")
    lines.append("-" * 80)
    lines.append(
        f"- installer/windows/languages/ChineseSimplified.isl | MIT | "
        f"Copyright (c) 2019 - 2020 kirakira | refs: {isl_ref}"
    )
    lines.append(
        f"- assets/icons/ui/*.svg | ISC | "
        f"Copyright (c) 2026 Lucide Icons and Contributors | refs: {lucide_ref}"
    )
    lines.append("")
    lines.append("Bundled Native Dynamic Libraries")
    lines.append("-" * 80)
    for cname, cver, cartifacts, celected, cupstream, clinkage, crefs in native_entries:
        ref_str = ", ".join(crefs) if crefs else "NO-LOCAL-FILE-FOUND"
        lines.append(
            f"- {cname} {cver} [{cartifacts}] | {celected} (upstream: {cupstream}) | "
            f"{clinkage}, replaceable | refs: {ref_str}"
        )
    lines.append("")
    lines.append("Section 2: Third-Party Rust Crate Index")
    lines.append("-" * 80)
    for name, version, spdx, tused, refs in crate_entries:
        ref_str = ", ".join(refs) if refs else "NO-LOCAL-FILE-FOUND"
        lines.append(f"- {name} {version} [{tused}] | {spdx} | refs: {ref_str}")
    if missing_crates:
        lines.append("")
        lines.append("Crates without local license files in cache:")
        for mc in missing_crates:
            lines.append(f"  ! {mc}")
    lines.append("")
    lines.append("Section 3: Verbatim License, Copyright, and NOTICE Texts")
    lines.append("=" * 80)
    for digest in ordered_hashes:
        block = text_blocks[digest]
        tid = f"T{block['id']}"
        lines.append("")
        lines.append(f"### [{tid}]")
        lines.append("Applies to:")
        for ref in block["refs"]:
            lines.append(f"  - {ref}")
        lines.append("-" * 80)
        lines.append(block["text"])
        lines.append("")

    OUTPUT_PATH.write_bytes(("\n".join(lines).rstrip() + "\n").encode("utf-8"))
    print(
        f"Wrote {OUTPUT_PATH} ({OUTPUT_PATH.stat().st_size} bytes): "
        f"{len(crate_entries)} crates, {len(ordered_hashes)} unique texts, "
        f"{len(missing_crates)} missing local license files."
    )
    if missing_crates:
        print("Missing:", missing_crates)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
