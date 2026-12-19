#!/usr/bin/env python3
"""Unit tests for scripts/release/generate-latest-json.py."""

from __future__ import annotations

import hashlib
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest

MODULE_PATH = Path(__file__).resolve().parent / "generate-latest-json.py"


def load_module():
    spec = importlib.util.spec_from_file_location("generate_latest_json", MODULE_PATH)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load module from {MODULE_PATH}")
    module = importlib.util.module_from_spec(spec)
    sys.modules["generate_latest_json"] = module
    spec.loader.exec_module(module)
    return module


class GenerateLatestJsonTests(unittest.TestCase):
    def setUp(self) -> None:
        self.mod = load_module()

    def test_parse_sha256sums_valid_and_binary_marker(self) -> None:
        digest_a = "a" * 64
        digest_b = "0123456789abcdef" * 4
        text = (
            f"{digest_a}  RookieView-v0.1.0-win-x64.zip\n"
            f"{digest_b} *RookieView-v0.1.0-win-x64-setup.exe\n"
            "\n"
        )
        parsed = self.mod.parse_sha256sums(text)
        self.assertEqual(
            parsed,
            {
                "RookieView-v0.1.0-win-x64.zip": digest_a,
                "RookieView-v0.1.0-win-x64-setup.exe": digest_b,
            },
        )

    def test_parse_sha256sums_rejects_invalid_digest(self) -> None:
        with self.assertRaises(ValueError):
            self.mod.parse_sha256sums("deadbeef  RookieView-v0.1.0-win-x64.zip\n")

        with self.assertRaises(ValueError):
            self.mod.parse_sha256sums(("g" * 64) + "  RookieView-v0.1.0-win-x64.zip\n")

    def test_build_manifest_and_cli_verifies_sizes_and_hashes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            zip_name = "RookieView-v0.1.0-win-x64.zip"
            exe_name = "RookieView-v0.1.0-win-x64-setup.exe"
            tar_name = "RookieView-v0.1.0-linux-x64.tar.gz"

            zip_bytes = b"portable-zip-payload"
            exe_bytes = b"inno-setup-payload-1234"
            tar_bytes = b"linux-tarball-payload-987654"

            (tmp_dir / zip_name).write_bytes(zip_bytes)
            (tmp_dir / exe_name).write_bytes(exe_bytes)
            (tmp_dir / tar_name).write_bytes(tar_bytes)

            zip_sha = hashlib.sha256(zip_bytes).hexdigest()
            exe_sha = hashlib.sha256(exe_bytes).hexdigest()
            tar_sha = hashlib.sha256(tar_bytes).hexdigest()

            sums_path = tmp_dir / "SHA256SUMS.txt"
            sums_path.write_text(
                f"{zip_sha}  {zip_name}\n"
                f"{exe_sha}  {exe_name}\n"
                f"{tar_sha}  {tar_name}\n",
                encoding="utf-8",
            )

            out_path = tmp_dir / "latest.json"
            exit_code = self.mod.main(
                [
                    "--version",
                    "0.1.0",
                    "--base-url",
                    "https://github.com/rookieview/RookieView/releases/download/v0.1.0",
                    "--release-notes-url",
                    "https://github.com/rookieview/RookieView/releases/tag/v0.1.0",
                    "--min-supported-version",
                    "0.0.1",
                    "--published-at",
                    "2026-12-17T16:00:00Z",
                    "--checksums",
                    str(sums_path),
                    "--artifacts-dir",
                    str(tmp_dir),
                    "--output",
                    str(out_path),
                ]
            )
            self.assertEqual(exit_code, 0)

            manifest = json.loads(out_path.read_text(encoding="utf-8"))
            self.mod.validate_manifest(manifest)

            self.assertEqual(manifest["schema_version"], 1)
            self.assertEqual(manifest["version"], "0.1.0")
            self.assertEqual(manifest["published_at"], "2026-12-17T16:00:00Z")
            self.assertEqual(
                manifest["release_notes_url"],
                "https://github.com/rookieview/RookieView/releases/tag/v0.1.0",
            )
            self.assertEqual(manifest["min_supported_version"], "0.0.1")

            assets = manifest["assets"]
            self.assertEqual(
                set(assets.keys()),
                {"windows-x64-installer", "windows-x64-portable", "linux-x64-tarball"},
            )
            self.assertEqual(assets["windows-x64-portable"]["sha256"], zip_sha)
            self.assertEqual(assets["windows-x64-portable"]["size"], len(zip_bytes))
            self.assertEqual(
                assets["windows-x64-portable"]["url"],
                f"https://github.com/rookieview/RookieView/releases/download/v0.1.0/{zip_name}",
            )
            self.assertEqual(assets["windows-x64-installer"]["size"], len(exe_bytes))
            self.assertEqual(assets["linux-x64-tarball"]["size"], len(tar_bytes))

    def test_rejects_checksum_mismatch_against_artifact_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            zip_name = "RookieView-v0.1.0-win-x64.zip"
            (tmp_dir / zip_name).write_bytes(b"actual-content")
            sums_path = tmp_dir / "SHA256SUMS.txt"
            sums_path.write_text(("0" * 64) + f"  {zip_name}\n", encoding="utf-8")

            with self.assertRaises(ValueError):
                self.mod.build_manifest(
                    version="0.1.0",
                    base_url="https://github.com/rookieview/RookieView/releases/download/v0.1.0",
                    release_notes_url="https://github.com/rookieview/RookieView/releases/tag/v0.1.0",
                    min_supported_version="0.0.1",
                    published_at="2026-12-17T16:00:00Z",
                    checksums_path=sums_path,
                    artifacts_dir=tmp_dir,
                )

    def test_validate_manifest_rejects_missing_version_and_invalid_sha256(self) -> None:
        valid = {
            "schema_version": 1,
            "version": "0.1.0",
            "published_at": "2026-12-17T16:00:00Z",
            "release_notes_url": "https://github.com/rookieview/RookieView/releases/tag/v0.1.0",
            "min_supported_version": "0.0.1",
            "assets": {
                "windows-x64-portable": {
                    "url": "https://github.com/rookieview/RookieView/releases/download/v0.1.0/RookieView-v0.1.0-win-x64.zip",
                    "sha256": "a" * 64,
                    "size": 1234,
                }
            },
        }
        self.mod.validate_manifest(valid)

        missing_version = dict(valid)
        missing_version["version"] = ""
        with self.assertRaises(ValueError):
            self.mod.validate_manifest(missing_version)

        bad_semver = dict(valid)
        bad_semver["version"] = "not-a-semver"
        with self.assertRaises(ValueError):
            self.mod.validate_manifest(bad_semver)

        bad_sha = json.loads(json.dumps(valid))
        bad_sha["assets"]["windows-x64-portable"]["sha256"] = "A" * 64
        with self.assertRaises(ValueError):
            self.mod.validate_manifest(bad_sha)

        short_sha = json.loads(json.dumps(valid))
        short_sha["assets"]["windows-x64-portable"]["sha256"] = "a" * 63
        with self.assertRaises(ValueError):
            self.mod.validate_manifest(short_sha)

        bad_url = json.loads(json.dumps(valid))
        bad_url["assets"]["windows-x64-portable"]["url"] = "http://insecure.example.com/file.zip"
        with self.assertRaises(ValueError):
            self.mod.validate_manifest(bad_url)

    def test_schema_v2_incremental_updates_preserve_other_channel(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            channels_path = tmp_dir / "channels.json"

            # 1. Create initial v2 channels.json with stable 0.1.0
            stable_zip = "RookieView-v0.1.0-win-x64.zip"
            stable_bytes = b"stable-0.1.0-zip"
            (tmp_dir / stable_zip).write_bytes(stable_bytes)
            stable_sha = hashlib.sha256(stable_bytes).hexdigest()

            exit_code = self.mod.main(
                [
                    "--schema-version",
                    "2",
                    "--channel",
                    "stable",
                    "--version",
                    "0.1.0",
                    "--base-url",
                    "https://github.com/rookieview/RookieView/releases/download/v0.1.0",
                    "--published-at",
                    "2026-12-18T00:00:00Z",
                    "--artifacts-dir",
                    str(tmp_dir),
                    "--output",
                    str(channels_path),
                ]
            )
            self.assertEqual(exit_code, 0)

            manifest_v2 = json.loads(channels_path.read_text(encoding="utf-8"))
            self.mod.validate_manifest(manifest_v2)
            self.assertEqual(manifest_v2["schema_version"], 2)
            self.assertEqual(manifest_v2["channels"]["stable"]["version"], "0.1.0")
            self.assertIsNone(manifest_v2["channels"].get("preview"))

            # 2. Incrementally add preview 0.2.0-preview.1 without erasing stable
            preview_zip = "RookieView-v0.2.0-preview.1-win-x64.zip"
            preview_bytes = b"preview-0.2.0-preview.1-zip"
            (tmp_dir / preview_zip).write_bytes(preview_bytes)
            preview_sha = hashlib.sha256(preview_bytes).hexdigest()

            exit_code = self.mod.main(
                [
                    "--schema-version",
                    "2",
                    "--channel",
                    "preview",
                    "--version",
                    "0.2.0-preview.1",
                    "--base-url",
                    "https://github.com/rookieview/RookieView/releases/download/v0.2.0-preview.1",
                    "--published-at",
                    "2026-12-20T00:00:00Z",
                    "--artifacts-dir",
                    str(tmp_dir),
                    "--existing-channels",
                    str(channels_path),
                    "--output",
                    str(channels_path),
                ]
            )
            self.assertEqual(exit_code, 0)

            updated = json.loads(channels_path.read_text(encoding="utf-8"))
            self.mod.validate_manifest(updated)
            self.assertEqual(updated["channels"]["stable"]["version"], "0.1.0")
            self.assertEqual(
                updated["channels"]["stable"]["published_at"], "2026-12-18T00:00:00Z"
            )
            self.assertEqual(
                updated["channels"]["stable"]["assets"]["windows-x64-portable"]["sha256"],
                stable_sha,
            )
            self.assertEqual(
                updated["channels"]["preview"]["version"], "0.2.0-preview.1"
            )
            self.assertEqual(
                updated["channels"]["preview"]["assets"]["windows-x64-portable"]["sha256"],
                preview_sha,
            )

            # 3. Incrementally bump stable 0.2.0 without erasing preview
            stable2_zip = "RookieView-v0.2.0-win-x64.zip"
            (tmp_dir / stable2_zip).write_bytes(b"stable-0.2.0-zip")
            exit_code = self.mod.main(
                [
                    "--schema-version",
                    "2",
                    "--channel",
                    "stable",
                    "--version",
                    "0.2.0",
                    "--base-url",
                    "https://github.com/rookieview/RookieView/releases/download/v0.2.0",
                    "--published-at",
                    "2026-12-25T00:00:00Z",
                    "--artifacts-dir",
                    str(tmp_dir),
                    "--existing-channels",
                    str(channels_path),
                    "--output",
                    str(channels_path),
                ]
            )
            self.assertEqual(exit_code, 0)

            updated2 = json.loads(channels_path.read_text(encoding="utf-8"))
            self.mod.validate_manifest(updated2)
            self.assertEqual(updated2["channels"]["stable"]["version"], "0.2.0")
            self.assertEqual(
                updated2["channels"]["preview"]["version"], "0.2.0-preview.1"
            )

    def test_schema_v2_validation_and_cli_guards(self) -> None:
        valid_entry = {
            "version": "0.1.0",
            "published_at": "2026-12-18T00:00:00Z",
            "release_notes_url": "https://github.com/rookieview/RookieView/releases/tag/v0.1.0",
            "min_supported_version": "0.0.1",
            "assets": {
                "windows-x64-portable": {
                    "url": "https://github.com/rookieview/RookieView/releases/download/v0.1.0/RookieView-v0.1.0-win-x64.zip",
                    "sha256": "a" * 64,
                    "size": 1234,
                }
            },
        }
        valid_v2 = {
            "schema_version": 2,
            "generated_at": "2026-12-18T00:00:00Z",
            "channels": {
                "stable": valid_entry,
                "preview": None,
            },
        }
        self.mod.validate_manifest(valid_v2)

        empty_channels = {
            "schema_version": 2,
            "generated_at": "2026-12-18T00:00:00Z",
            "channels": {"stable": None, "preview": None},
        }
        with self.assertRaises(ValueError):
            self.mod.validate_manifest(empty_channels)

        unknown_channel = {
            "schema_version": 2,
            "generated_at": "2026-12-18T00:00:00Z",
            "channels": {"beta": valid_entry},
        }
        with self.assertRaises(ValueError):
            self.mod.validate_manifest(unknown_channel)

        bad_preview = json.loads(json.dumps(valid_v2))
        bad_preview["channels"]["preview"] = json.loads(json.dumps(valid_entry))
        bad_preview["channels"]["preview"]["assets"]["windows-x64-portable"]["url"] = (
            "http://insecure.example.com/file.zip"
        )
        with self.assertRaises(ValueError):
            self.mod.validate_manifest(bad_preview)

        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            (tmp_dir / "RookieView-v0.1.0-win-x64.zip").write_bytes(b"zip")
            with self.assertRaises(ValueError):
                self.mod.build_manifest(
                    version="0.1.0",
                    base_url="https://github.com/rookieview/RookieView/releases/download/v0.1.0",
                    artifacts_dir=tmp_dir,
                    schema_version=1,
                    channel="preview",
                )
            with self.assertRaises(ValueError):
                self.mod.build_manifest(
                    version="0.2.0-preview.1",
                    base_url="https://github.com/rookieview/RookieView/releases/download/v0.2.0-preview.1",
                    artifacts_dir=tmp_dir,
                    schema_version=2,
                    channel="preview",
                    existing_channels_path=tmp_dir / "missing.json",
                )


if __name__ == "__main__":
    unittest.main()
