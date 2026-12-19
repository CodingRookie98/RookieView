#!/usr/bin/env python3
"""Generate and validate RookieView release manifests (schema_version 1 & 2).

Uses Python standard library only.
"""

from __future__ import annotations

import argparse
import base64
import binascii
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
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
RELEASE_NOTES_LOCALES = ("en", "zh-CN")
RELEASE_NOTES_CATEGORIES = ("added", "changed", "fixed")
RELEASE_NOTES_CATEGORY_LABELS = {
    "en": {"added": "Added", "changed": "Changed", "fixed": "Fixed"},
    "zh-CN": {"added": "新增", "changed": "变更", "fixed": "修复"},
}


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


def validate_release_notes(notes: Any, *, expected_version: str | None = None) -> None:
    """Validate bilingual release-notes JSON (version, published_at, en, zh-CN)."""
    if not isinstance(notes, dict):
        raise ValueError("Release notes root must be a JSON object")

    allowed_keys = {"version", "published_at", *RELEASE_NOTES_LOCALES}
    unknown_keys = sorted(set(notes) - allowed_keys)
    if unknown_keys:
        raise ValueError(f"Unknown release notes key(s): {', '.join(unknown_keys)}")
    missing_keys = sorted(allowed_keys - set(notes))
    if missing_keys:
        raise ValueError(f"Missing release notes key(s): {', '.join(missing_keys)}")

    version = notes.get("version")
    if not isinstance(version, str) or not SEMVER_RE.fullmatch(version):
        raise ValueError(f"Release notes version must be valid SemVer, got {version!r}")
    if expected_version is not None:
        normalized_expected = normalize_version(expected_version)
        if version != normalized_expected:
            raise ValueError(
                f"Release notes version {version!r} does not match "
                f"expected version {normalized_expected!r}"
            )

    _validate_iso8601(notes.get("published_at"), field_name="release_notes.published_at")

    for locale in RELEASE_NOTES_LOCALES:
        locale_notes = notes.get(locale)
        if not isinstance(locale_notes, dict):
            raise ValueError(f"release_notes.{locale} must be a JSON object")
        unknown_categories = sorted(set(locale_notes) - set(RELEASE_NOTES_CATEGORIES))
        if unknown_categories:
            raise ValueError(
                f"Unknown category key(s) in release_notes.{locale}: "
                f"{', '.join(unknown_categories)}"
            )
        missing_categories = sorted(set(RELEASE_NOTES_CATEGORIES) - set(locale_notes))
        if missing_categories:
            raise ValueError(
                f"Missing category key(s) in release_notes.{locale}: "
                f"{', '.join(missing_categories)}"
            )
        entry_count = 0
        for category in RELEASE_NOTES_CATEGORIES:
            items = locale_notes[category]
            if not isinstance(items, list):
                raise ValueError(f"release_notes.{locale}.{category} must be an array")
            for index, item in enumerate(items):
                if not isinstance(item, str) or not item.strip():
                    raise ValueError(
                        f"release_notes.{locale}.{category}[{index}] "
                        "must be a non-empty string"
                    )
            entry_count += len(items)
        if entry_count == 0:
            raise ValueError(
                f"release_notes.{locale} must contain at least one non-empty entry"
            )


def load_release_notes(
    path: Path, *, expected_version: str | None = None
) -> dict[str, Any]:
    """Load and validate a release-notes JSON file."""
    if not path.is_file():
        raise ValueError(f"Release notes file does not exist: {path}")
    try:
        raw = path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as exc:
        raise ValueError(f"Unable to read release notes file {path}: {exc}") from exc
    try:
        notes = json.loads(raw)
    except json.JSONDecodeError as exc:
        raise ValueError(f"Invalid JSON in release notes file {path}: {exc}") from exc
    validate_release_notes(notes, expected_version=expected_version)
    return notes


def render_release_notes_markdown(notes: dict[str, Any]) -> str:
    """Render single-version English and Simplified Chinese release notes."""
    validate_release_notes(notes)
    lines = [f"# RookieView v{notes['version']}"]
    for locale in RELEASE_NOTES_LOCALES:
        selected = notes[locale]
        section_title = "English" if locale == "en" else "简体中文"
        lines.extend(["", f"## {section_title}"])
        labels = RELEASE_NOTES_CATEGORY_LABELS[locale]
        for category in RELEASE_NOTES_CATEGORIES:
            items = selected[category]
            if not items:
                continue
            lines.extend(["", f"### {labels[category]}"])
            lines.extend(f"- {item.strip()}" for item in items)
    return "\n".join(lines) + "\n"


def _write_markdown_file(output_path: Path, markdown: str) -> None:
    if output_path == Path("-"):
        raise ValueError("--emit-release-notes-md requires a file path, not '-'")
    payload = markdown.encode("utf-8")
    if not payload:
        raise ValueError("Rendered release notes Markdown is empty")
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_bytes(payload)


def write_release_notes_markdown(notes: dict[str, Any], output_path: Path) -> None:
    """Write rendered release notes Markdown as UTF-8 with LF newlines."""
    _write_markdown_file(output_path, render_release_notes_markdown(notes))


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

    if "notes" in entry:
        validate_release_notes(entry["notes"], expected_version=version)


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
    release_notes: dict[str, Any] | None = None,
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
    if release_notes is not None:
        validate_release_notes(release_notes, expected_version=clean_version)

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
    if release_notes is not None:
        release_entry["notes"] = release_notes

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


def _decode_embedded_key(raw: bytes) -> bytes:
    if b"-----BEGIN" in raw:
        return raw if raw.endswith(b"\n") else raw + b"\n"
    compact = re.sub(rb"\s+", b"", raw)
    try:
        decoded = base64.b64decode(compact, validate=True)
    except (binascii.Error, ValueError):
        decoded = b""
    if b"-----BEGIN" in decoded and b"PRIVATE KEY-----" in decoded:
        return decoded if decoded.endswith(b"\n") else decoded + b"\n"
    return raw if raw.endswith(b"\n") else raw + b"\n"


def load_signing_key(key_file: Path | None) -> bytes | None:
    """Resolve a signing key from a file path or RV_UPDATE_SIGNING_KEY."""
    if key_file is not None:
        try:
            raw = key_file.read_bytes()
        except OSError as exc:
            raise ValueError(f"Unable to read signing key file: {key_file}") from exc
        if not raw.strip():
            raise ValueError("Signing key is empty")
        return _decode_embedded_key(raw)

    env_value = os.environ.get("RV_UPDATE_SIGNING_KEY")
    if env_value is None or not env_value.strip():
        return None
    stripped = env_value.strip()
    if "-----BEGIN" not in stripped:
        env_path: Path | None = None
        try:
            candidate = Path(stripped)
            if candidate.is_file():
                env_path = candidate
        except (OSError, ValueError):
            env_path = None
        if env_path is not None:
            try:
                raw = env_path.read_bytes()
            except OSError as exc:
                raise ValueError(
                    "Unable to read file referenced by RV_UPDATE_SIGNING_KEY"
                ) from exc
            if not raw.strip():
                raise ValueError("Signing key referenced by RV_UPDATE_SIGNING_KEY is empty")
            return _decode_embedded_key(raw)
    return _decode_embedded_key(stripped.encode("utf-8"))


def sign_manifest_bytes(
    manifest_bytes: bytes, key_bytes: bytes, *, openssl_cmd: str = "openssl"
) -> bytes:
    """Sign exact manifest bytes with OpenSSL Ed25519 and return 64 raw bytes."""
    openssl_path = shutil.which(openssl_cmd)
    if openssl_path is None:
        raise ValueError(f"OpenSSL executable not found: {openssl_cmd}")

    with tempfile.TemporaryDirectory(prefix="rv-manifest-sign-") as tmp:
        tmp_dir = Path(tmp)
        key_path = tmp_dir / "signing-key.pem"
        manifest_path = tmp_dir / "manifest.json"
        sig_path = tmp_dir / "manifest.sig"
        key_path.write_bytes(key_bytes)
        try:
            key_path.chmod(0o600)
        except OSError:
            pass
        manifest_path.write_bytes(manifest_bytes)
        cmd = [
            openssl_path,
            "pkeyutl",
            "-sign",
            "-rawin",
            "-inkey",
            str(key_path),
            "-in",
            str(manifest_path),
            "-out",
            str(sig_path),
        ]
        try:
            proc = subprocess.run(cmd, capture_output=True, check=False)
        except OSError as exc:
            raise ValueError("Unable to execute OpenSSL for manifest signing") from exc
        if proc.returncode != 0:
            stderr = proc.stderr.decode("utf-8", errors="replace").strip()
            detail = f": {stderr}" if stderr else ""
            raise ValueError(
                f"OpenSSL manifest signing failed (exit {proc.returncode}){detail}"
            )
        if not sig_path.is_file():
            raise ValueError("OpenSSL did not create a manifest signature")
        signature = sig_path.read_bytes()

    if len(signature) != 64:
        raise ValueError(
            f"OpenSSL produced an unexpected Ed25519 signature length: {len(signature)}"
        )
    return signature


def write_signed_manifest(out_path: Path, payload: bytes, signature: bytes) -> None:
    """Stage a signed manifest and its base64 .sig companion before publishing them."""
    sig_path = Path(str(out_path) + ".sig")
    sig_payload = base64.b64encode(signature) + b"\n"
    out_path.parent.mkdir(parents=True, exist_ok=True)
    staged_out: Path | None = None
    staged_sig: Path | None = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="wb",
            dir=out_path.parent,
            prefix=f".{out_path.name}.",
            suffix=".tmp",
            delete=False,
        ) as handle:
            staged_out = Path(handle.name)
            handle.write(payload)
            handle.flush()
            os.fsync(handle.fileno())
        with tempfile.NamedTemporaryFile(
            mode="wb",
            dir=out_path.parent,
            prefix=f".{sig_path.name}.",
            suffix=".tmp",
            delete=False,
        ) as handle:
            staged_sig = Path(handle.name)
            handle.write(sig_payload)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(staged_out, out_path)
        staged_out = None
        os.replace(staged_sig, sig_path)
        staged_sig = None
    finally:
        for path in (staged_out, staged_sig):
            if path is not None:
                try:
                    path.unlink()
                except OSError:
                    pass


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Generate and validate RookieView latest.json (v1) or channels.json (v2) "
            "manifest, validate bilingual release notes, and optionally sign manifests."
        ),
        epilog=(
            "Notes-only modes: --check-release-notes PATH [--version VER] validates "
            "without generating a manifest; --release-notes PATH [--version VER] "
            "--emit-release-notes-md OUT renders Markdown without generating a manifest."
        ),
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
        default=None,
        help=(
            "Release SemVer version (e.g. 0.1.0 or v0.1.0). Required for manifest "
            "generation; optional with notes validation/rendering."
        ),
    )
    parser.add_argument(
        "--base-url",
        default=None,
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
        default=None,
        help="Directory containing release artifact files.",
    )
    parser.add_argument(
        "--release-notes",
        type=Path,
        default=None,
        help=("Bilingual release-notes JSON to validate and embed under the release "
              "entry's 'notes' field."),
    )
    parser.add_argument(
        "--check-release-notes",
        type=Path,
        default=None,
        help=("Validate a release-notes JSON file and exit without generating a "
              "manifest. Combine with --version to enforce a matching version."),
    )
    parser.add_argument(
        "--emit-release-notes-md",
        type=Path,
        default=None,
        help="Render validated release notes as single-version UTF-8 Markdown to this path.",
    )
    parser.add_argument(
        "--sign-key-file",
        type=Path,
        default=None,
        help=("Ed25519 private key PEM file for signing --output. Defaults to "
              "RV_UPDATE_SIGNING_KEY when omitted."),
    )
    parser.add_argument(
        "--require-signature",
        action="store_true",
        help="Fail closed unless the manifest is successfully signed with Ed25519.",
    )
    parser.add_argument(
        "--openssl",
        default="openssl",
        help="OpenSSL executable used for signing (default: openssl on PATH).",
    )
    parser.add_argument(
        "--output",
        default="-",
        help=("Output path for generated JSON, or '-' for stdout (default: '-'). "
              "Signing requires a file path."),
    )
    return parser.parse_args(argv)


def _validate_notes_for_cli(path: Path, raw_version: str | None) -> dict[str, Any]:
    expected_version = normalize_version(raw_version) if raw_version is not None else None
    return load_release_notes(path, expected_version=expected_version)


def _run_check_release_notes(args: argparse.Namespace) -> None:
    if args.release_notes is not None:
        raise ValueError("Use either --check-release-notes or --release-notes, not both")
    if args.base_url is not None or args.artifacts_dir is not None:
        raise ValueError(
            "--check-release-notes cannot be combined with manifest generation options"
        )
    if args.sign_key_file is not None or args.require_signature:
        raise ValueError("--check-release-notes cannot be combined with signing options")
    if args.output != "-":
        raise ValueError("--check-release-notes does not accept --output")
    notes = _validate_notes_for_cli(args.check_release_notes, args.version)
    if args.emit_release_notes_md is not None:
        write_release_notes_markdown(notes, args.emit_release_notes_md)


def _run_manifest(args: argparse.Namespace) -> int:
    for option, value in (
        ("--version", args.version),
        ("--base-url", args.base_url),
        ("--artifacts-dir", args.artifacts_dir),
    ):
        if value is None:
            raise ValueError(f"Manifest generation requires {option}")

    notes: dict[str, Any] | None = None
    if args.release_notes is not None:
        notes = _validate_notes_for_cli(args.release_notes, args.version)
    markdown: str | None = None
    if args.emit_release_notes_md is not None:
        if notes is None:
            raise ValueError(
                "--emit-release-notes-md requires --release-notes when generating a manifest"
            )
        if args.emit_release_notes_md == Path("-"):
            raise ValueError("--emit-release-notes-md requires a file path, not '-'")
        markdown = render_release_notes_markdown(notes)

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
        release_notes=notes,
    )

    payload = (json.dumps(manifest, indent=2) + "\n").encode("utf-8")
    env_key = os.environ.get("RV_UPDATE_SIGNING_KEY")
    key_provided = args.sign_key_file is not None or bool(env_key and env_key.strip())
    sign_requested = args.require_signature or key_provided
    if sign_requested:
        if args.output == "-":
            raise ValueError("Signing requires a file path for --output; cannot sign stdout")
        key_bytes = load_signing_key(args.sign_key_file)
        if key_bytes is None:
            raise ValueError(
                "Signing requested but no signing key is available; "
                "pass --sign-key-file or set RV_UPDATE_SIGNING_KEY"
            )
        signature = sign_manifest_bytes(payload, key_bytes, openssl_cmd=args.openssl)
        write_signed_manifest(Path(args.output), payload, signature)
    elif args.output == "-":
        sys.stdout.write(payload.decode("utf-8"))
    else:
        out_path = Path(args.output)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_bytes(payload)

    if markdown is not None:
        _write_markdown_file(args.emit_release_notes_md, markdown)
    return 0


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    try:
        if args.check_release_notes is not None:
            _run_check_release_notes(args)
            return 0
        manifest_requested = (
            args.base_url is not None
            or args.artifacts_dir is not None
            or args.output != "-"
        )
        if args.emit_release_notes_md is not None and not manifest_requested:
            if args.release_notes is None:
                raise ValueError(
                    "--emit-release-notes-md without manifest generation requires --release-notes"
                )
            if args.sign_key_file is not None or args.require_signature:
                raise ValueError("Signing options require manifest generation")
            notes = _validate_notes_for_cli(args.release_notes, args.version)
            markdown = render_release_notes_markdown(notes)
            _write_markdown_file(args.emit_release_notes_md, markdown)
            return 0
        if not manifest_requested:
            raise ValueError(
                "Manifest generation requires --version, --base-url, and --artifacts-dir; "
                "use --check-release-notes for validation only"
            )
        return _run_manifest(args)
    except (ValueError, OSError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
