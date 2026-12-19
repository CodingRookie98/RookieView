#!/usr/bin/env python3
"""Generate and validate RookieView release manifests (schema_version 1 & 2).

Uses Python standard library only.
"""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import re
import sys
from typing import Any

SUPPORTED_SCHEMA_VERSION = 1
SUPPORTED_SCHEMA_VERSIONS = (1, 2)
ALLOWED_CHANNELS = ("stable", "preview")

SEMVER_RE = re.compile(
    r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)"
    r"(?:-(?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*)"
    r"(?:\.(?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*))*)?"
    r"(?:\+[0-9a-zA-Z-]+(?:\.[0-9a-zA-Z-]+)*)?$"
)

SHA256_HEX_LOWER_RE = re.compile(r"^[0-9a-f]{64}$")
SHA256_HEX_ANY_RE = re.compile(r"^[0-9a-fA-F]{64}$")

ALLOWED_ASSET_KEYS = (
    "windows-x64-installer",
    "windows-x64-portable",
    "linux-x64-tarball",
)


def normalize_version(raw: str) -> str:
    """Strip an optional leading 'v' and validate SemVer 2.0.0."""
    ver = raw.strip()
    if ver.startswith("v"):
        ver = ver[1:]
    if not ver or not SEMVER_RE.match(ver):
        raise ValueError(f"Invalid SemVer version: {raw!r}")
    return ver


def expected_asset_filenames(version: str) -> dict[str, str]:
    """Return the canonical asset key -> filename mapping for a version."""
    return {
        "windows-x64-installer": f"RookieView-v{version}-win-x64-setup.exe",
        "windows-x64-portable": f"RookieView-v{version}-win-x64.zip",
        "linux-x64-tarball": f"RookieView-v{version}-linux-x64.tar.gz",
    }


def parse_sha256sums(text: str) -> dict[str, str]:
    """Parse SHA256SUMS.txt content into a mapping of basename -> lowercase sha256."""
    checksums: dict[str, str] = {}
    for line_no, raw_line in enumerate(text.splitlines(), start=1):
        line = raw_line.strip()
        if not line:
            continue
        parts = line.split(None, 1)
        if len(parts) != 2:
            raise ValueError(f"Malformed SHA256SUMS line {line_no}: {raw_line!r}")
        digest, raw_name = parts
        if not SHA256_HEX_ANY_RE.match(digest):
            raise ValueError(f"Invalid SHA-256 digest on line {line_no}: {digest!r}")
        name = raw_name.strip()
        if name.startswith("*"):
            name = name[1:]
        basename = Path(name).name
        if not basename:
            raise ValueError(f"Missing filename on SHA256SUMS line {line_no}")
        normalized_digest = digest.lower()
        existing = checksums.get(basename)
        if existing is not None and existing != normalized_digest:
            raise ValueError(f"Conflicting SHA-256 entries for {basename}")
        checksums[basename] = normalized_digest
    return checksums


def sha256_file(path: Path) -> str:
    """Compute the lowercase SHA-256 hex digest of a file."""
    hasher = hashlib.sha256()
    with path.open("rb") as handle:
        while True:
            chunk = handle.read(65536)
            if not chunk:
                break
            hasher.update(chunk)
    return hasher.hexdigest()


def _validate_iso8601(value: Any, *, field_name: str) -> None:
    if not isinstance(value, str) or not value.strip():
        raise ValueError(f"{field_name} must be a non-empty ISO-8601 string")
    try:
        datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError as exc:
        raise ValueError(f"{field_name} is not valid ISO-8601: {value!r}") from exc


def _validate_release_entry(entry: dict[str, Any], *, context: str) -> None:
    if not isinstance(entry, dict):
        raise ValueError(f"{context} must be a JSON object")

    version = entry.get("version")
    if not isinstance(version, str) or not version.strip() or not SEMVER_RE.match(version):
        raise ValueError(f"{context} version must be a valid SemVer string, got {version!r}")

    _validate_iso8601(entry.get("published_at"), field_name=f"{context}.published_at")

    release_notes_url = entry.get("release_notes_url")
    if not isinstance(release_notes_url, str) or not release_notes_url.startswith("https://"):
        raise ValueError(
            f"{context}.release_notes_url must use https://, got {release_notes_url!r}"
        )

    min_supported = entry.get("min_supported_version")
    if min_supported is not None:
        if not isinstance(min_supported, str) or not SEMVER_RE.match(min_supported):
            raise ValueError(
                f"{context}.min_supported_version must be valid SemVer, got {min_supported!r}"
            )

    assets = entry.get("assets")
    if not isinstance(assets, dict) or not assets:
        raise ValueError(f"{context}.assets must be a non-empty mapping")

    for key, asset in assets.items():
        if key not in ALLOWED_ASSET_KEYS:
            raise ValueError(f"Unknown asset key in {context}: {key!r}")
        if not isinstance(asset, dict):
            raise ValueError(f"Asset {key!r} in {context} must be an object")

        url = asset.get("url")
        if not isinstance(url, str) or not url.startswith("https://"):
            raise ValueError(f"Asset {key!r} url must use https://, got {url!r}")

        sha256 = asset.get("sha256")
        if not isinstance(sha256, str) or not SHA256_HEX_LOWER_RE.match(sha256):
            raise ValueError(
                f"Asset {key!r} sha256 must be 64 lowercase hex characters, got {sha256!r}"
            )

        size = asset.get("size")
        if type(size) is not int or size <= 0:
            raise ValueError(
                f"Asset {key!r} size must be a positive integer, got {size!r}"
            )


def validate_manifest(manifest: dict[str, Any]) -> None:
    """Validate a schema v1 (latest.json) or v2 (channels.json) manifest dictionary."""
    if not isinstance(manifest, dict):
        raise ValueError("Manifest root must be a JSON object")

    schema_version = manifest.get("schema_version")
    if type(schema_version) is not int or schema_version not in SUPPORTED_SCHEMA_VERSIONS:
        raise ValueError(
            f"schema_version must be one of {SUPPORTED_SCHEMA_VERSIONS}, got {schema_version!r}"
        )

    if schema_version == 1:
        _validate_release_entry(manifest, context="manifest")
        return

    _validate_iso8601(manifest.get("generated_at"), field_name="generated_at")

    channels = manifest.get("channels")
    if not isinstance(channels, dict):
        raise ValueError("channels must be a JSON object")

    for key in channels:
        if key not in ALLOWED_CHANNELS:
            raise ValueError(f"Unknown channel key: {key!r}")

    populated = 0
    for channel_name in ALLOWED_CHANNELS:
        entry = channels.get(channel_name)
        if entry is not None:
            _validate_release_entry(entry, context=f"channels.{channel_name}")
            populated += 1

    if populated == 0:
        raise ValueError("channels must contain at least one non-null channel entry")


def derive_release_notes_url(base_url: str, version: str) -> str:
    """Derive a GitHub release tag URL from a release download base URL."""
    stripped = base_url.rstrip("/")
    marker = "/releases/download/"
    if marker in stripped:
        prefix = stripped.split(marker, 1)[0]
        return f"{prefix}/releases/tag/v{version}"
    raise ValueError(
        "Cannot derive release_notes_url from base_url; pass --release-notes-url explicitly"
    )


def build_manifest(
    *,
    version: str,
    base_url: str,
    artifacts_dir: Path,
    checksums_path: Path | None = None,
    release_notes_url: str | None = None,
    min_supported_version: str | None = "0.0.1",
    published_at: str | None = None,
    schema_version: int = 1,
    channel: str = "stable",
    existing_channels_path: Path | None = None,
) -> dict[str, Any]:
    """Build and self-validate a v1 (latest.json) or v2 (channels.json) manifest."""
    if schema_version not in SUPPORTED_SCHEMA_VERSIONS:
        raise ValueError(
            f"Unsupported schema_version {schema_version!r}; expected one of {SUPPORTED_SCHEMA_VERSIONS}"
        )
    if channel not in ALLOWED_CHANNELS:
        raise ValueError(f"Unsupported channel {channel!r}; expected one of {ALLOWED_CHANNELS}")
    if schema_version == 1:
        if channel != "stable":
            raise ValueError("--channel other than 'stable' requires --schema-version 2")
        if existing_channels_path is not None:
            raise ValueError("--existing-channels requires --schema-version 2")

    clean_version = normalize_version(version)

    clean_base_url = base_url.strip().rstrip("/")
    if not clean_base_url.startswith("https://"):
        raise ValueError(f"base_url must use https://, got {base_url!r}")

    if not artifacts_dir.is_dir():
        raise ValueError(f"Artifacts directory does not exist: {artifacts_dir}")

    notes_url = (
        release_notes_url.strip()
        if release_notes_url
        else derive_release_notes_url(clean_base_url, clean_version)
    )

    if min_supported_version is not None:
        min_supported_version = normalize_version(min_supported_version)

    timestamp = (
        published_at.strip()
        if published_at
        else datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    )

    checksums: dict[str, str] = {}
    if checksums_path is not None:
        if not checksums_path.is_file():
            raise ValueError(f"Checksums file does not exist: {checksums_path}")
        checksums = parse_sha256sums(checksums_path.read_text(encoding="utf-8"))

    assets: dict[str, dict[str, Any]] = {}
    for asset_key, filename in expected_asset_filenames(clean_version).items():
        artifact_path = artifacts_dir / filename
        if artifact_path.is_file():
            actual_sha = sha256_file(artifact_path)
            if checksums_path is not None:
                expected_sha = checksums.get(filename)
                if expected_sha is None:
                    raise ValueError(
                        f"Artifact {filename} missing from checksums file {checksums_path}"
                    )
                if expected_sha != actual_sha:
                    raise ValueError(
                        f"SHA-256 mismatch for {filename}: "
                        f"expected {expected_sha}, computed {actual_sha}"
                    )
            assets[asset_key] = {
                "url": f"{clean_base_url}/{filename}",
                "sha256": actual_sha,
                "size": artifact_path.stat().st_size,
            }
        elif filename in checksums:
            raise ValueError(
                f"Checksum entry exists for {filename}, but file is missing in {artifacts_dir}"
            )

    if not assets:
        raise ValueError(
            f"No release artifacts found for version {clean_version} in {artifacts_dir}"
        )

    release_entry: dict[str, Any] = {
        "version": clean_version,
        "published_at": timestamp,
        "release_notes_url": notes_url,
        "min_supported_version": min_supported_version,
        "assets": assets,
    }

    if schema_version == 1:
        manifest: dict[str, Any] = {
            "schema_version": 1,
            **release_entry,
        }
        validate_manifest(manifest)
        return manifest

    channels: dict[str, Any] = {}
    if existing_channels_path is not None:
        if not existing_channels_path.is_file():
            raise ValueError(f"Existing channels manifest does not exist: {existing_channels_path}")
        try:
            existing = json.loads(existing_channels_path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as exc:
            raise ValueError(
                f"Invalid JSON in existing channels manifest {existing_channels_path}: {exc}"
            ) from exc
        if not isinstance(existing, dict) or existing.get("schema_version") != 2:
            raise ValueError(
                f"Existing channels manifest {existing_channels_path} must have schema_version 2"
            )
        validate_manifest(existing)
        for ch_name in ALLOWED_CHANNELS:
            if ch_name in existing["channels"] and existing["channels"][ch_name] is not None:
                channels[ch_name] = existing["channels"][ch_name]

    channels[channel] = release_entry
    manifest = {
        "schema_version": 2,
        "generated_at": timestamp,
        "channels": channels,
    }
    validate_manifest(manifest)
    return manifest


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Generate and validate RookieView latest.json (v1) or channels.json (v2) manifest."
    )
    parser.add_argument(
        "--schema-version",
        type=int,
        choices=SUPPORTED_SCHEMA_VERSIONS,
        default=1,
        help="Manifest schema version to generate (1 for latest.json, 2 for channels.json; default: 1).",
    )
    parser.add_argument(
        "--channel",
        choices=ALLOWED_CHANNELS,
        default="stable",
        help="Release channel to populate when --schema-version=2 (default: stable).",
    )
    parser.add_argument(
        "--existing-channels",
        type=Path,
        default=None,
        help="Existing v2 channels.json to incrementally update without erasing the other channel.",
    )
    parser.add_argument(
        "--version",
        required=True,
        help="Release SemVer version (e.g. 0.1.0 or v0.1.0).",
    )
    parser.add_argument(
        "--base-url",
        required=True,
        help="HTTPS base URL where release assets are hosted (e.g. https://github.com/<owner>/RookieView/releases/download/v0.1.0).",
    )
    parser.add_argument(
        "--release-notes-url",
        "--tag-url",
        dest="release_notes_url",
        default=None,
        help="HTTPS release tag / release notes URL (derived from --base-url if omitted).",
    )
    parser.add_argument(
        "--min-supported-version",
        default="0.0.1",
        help="Minimum supported version for upgrade notice (default: 0.0.1).",
    )
    parser.add_argument(
        "--published-at",
        default=None,
        help="UTC ISO-8601 publish timestamp (default: current UTC time).",
    )
    parser.add_argument(
        "--checksums",
        type=Path,
        default=None,
        help="Path to SHA256SUMS.txt (defaults to <artifacts-dir>/SHA256SUMS.txt if present).",
    )
    parser.add_argument(
        "--artifacts-dir",
        type=Path,
        required=True,
        help="Directory containing release artifact files.",
    )
    parser.add_argument(
        "--output",
        default="-",
        help="Output path for generated JSON, or '-' for stdout (default: '-').",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    checksums_path = args.checksums
    if checksums_path is None:
        candidate = args.artifacts_dir / "SHA256SUMS.txt"
        if candidate.is_file():
            checksums_path = candidate

    manifest = build_manifest(
        version=args.version,
        base_url=args.base_url,
        artifacts_dir=args.artifacts_dir,
        checksums_path=checksums_path,
        release_notes_url=args.release_notes_url,
        min_supported_version=args.min_supported_version,
        published_at=args.published_at,
        schema_version=args.schema_version,
        channel=args.channel,
        existing_channels_path=args.existing_channels,
    )

    payload = json.dumps(manifest, indent=2) + "\n"
    if args.output == "-":
        sys.stdout.write(payload)
    else:
        out_path = Path(args.output)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(payload, encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
