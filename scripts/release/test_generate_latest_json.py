#!/usr/bin/env python3
"""Unit tests for scripts/release/generate-latest-json.py."""

from __future__ import annotations

import base64
import contextlib
import copy
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

MODULE_PATH = Path(__file__).resolve().parent / "generate-latest-json.py"


def load_module():
    spec = importlib.util.spec_from_file_location("generate_latest_json", MODULE_PATH)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load module from {MODULE_PATH}")
    module = importlib.util.module_from_spec(spec)
    sys.modules["generate_latest_json"] = module
    spec.loader.exec_module(module)
    return module


def find_openssl() -> str | None:
    candidates = [
        os.environ.get("RV_OPENSSL"),
        shutil.which("openssl"),
        r"C:\Users\hui\workspace\tools\Git\usr\bin\openssl.exe",
    ]
    for candidate in candidates:
        if not candidate:
            continue
        if Path(candidate).is_file():
            return candidate
        resolved = shutil.which(candidate)
        if resolved:
            return resolved
    return None


OPENSSL_BIN = find_openssl()


def make_notes(version: str = "0.1.2") -> dict:
    return {
        "version": version,
        "published_at": "2026-12-19T00:00:00Z",
        "en": {
            "added": ["English added item"],
            "changed": ["English changed item"],
            "fixed": ["English fixed item"],
        },
        "zh-CN": {
            "added": ["中文新增项"],
            "changed": ["中文变更项"],
            "fixed": ["中文修复项"],
        },
    }


def write_json(path: Path, payload: object) -> None:
    path.write_text(
        json.dumps(payload, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )


def write_release_artifact(directory: Path, version: str = "0.1.2") -> Path:
    filename = f"RookieView-v{version}-win-x64.zip"
    payload = f"portable-{version}-payload".encode("utf-8")
    (directory / filename).write_bytes(payload)
    digest = hashlib.sha256(payload).hexdigest()
    sums_path = directory / "SHA256SUMS.txt"
    sums_path.write_text(f"{digest}  {filename}\n", encoding="utf-8")
    return sums_path


def generate_keypair(openssl: str, directory: Path) -> tuple[Path, Path]:
    private_key = directory / "ed25519-private.pem"
    public_key = directory / "ed25519-public.pem"
    subprocess.run(
        [openssl, "genpkey", "-algorithm", "Ed25519", "-out", str(private_key)],
        check=True,
        capture_output=True,
    )
    subprocess.run(
        [openssl, "pkey", "-in", str(private_key), "-pubout", "-out", str(public_key)],
        check=True,
        capture_output=True,
    )
    return private_key, public_key


def verify_signature(
    openssl: str,
    public_key: Path,
    manifest_path: Path,
    signature: bytes,
    directory: Path,
) -> subprocess.CompletedProcess:
    signature_path = directory / "verify-signature.bin"
    signature_path.write_bytes(signature)
    return subprocess.run(
        [
            openssl,
            "pkeyutl",
            "-verify",
            "-rawin",
            "-pubin",
            "-inkey",
            str(public_key),
            "-in",
            str(manifest_path),
            "-sigfile",
            str(signature_path),
        ],
        capture_output=True,
        check=False,
    )


class GenerateLatestJsonTests(unittest.TestCase):
    def setUp(self) -> None:
        self.mod = load_module()
        env_patch = mock.patch.dict(os.environ, {}, clear=False)
        env_patch.start()
        self.addCleanup(env_patch.stop)
        os.environ.pop("RV_UPDATE_SIGNING_KEY", None)

    def _run_main(self, argv: list[str]) -> tuple[int, str]:
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            exit_code = self.mod.main(argv)
        return exit_code, stderr.getvalue()

    def _manifest_args(
        self,
        tmp_dir: Path,
        *,
        output: Path | str,
        notes_path: Path | None = None,
        schema_version: int = 1,
        channel: str = "stable",
    ) -> list[str]:
        argv: list[str] = []
        if schema_version == 2:
            argv.extend(["--schema-version", "2", "--channel", channel])
        argv.extend(
            [
                "--version",
                "0.1.2",
                "--base-url",
                "https://github.com/rookieview/RookieView/releases/download/v0.1.2",
                "--published-at",
                "2026-12-19T00:00:00Z",
                "--artifacts-dir",
                str(tmp_dir),
                "--output",
                str(output),
            ]
        )
        if notes_path is not None:
            argv.extend(["--release-notes", str(notes_path)])
        return argv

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

    def test_build_manifest_ignores_extra_libraw_source_tarball_in_checksums(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            zip_name = "RookieView-v0.2.3-win-x64.zip"
            libraw_tar = "LibRaw-0.22.3.tar.gz"
            zip_bytes = b"portable-0.2.3-payload"
            libraw_bytes = b"libraw-source-tarball-payload"
            (tmp_dir / zip_name).write_bytes(zip_bytes)
            (tmp_dir / libraw_tar).write_bytes(libraw_bytes)

            zip_sha = hashlib.sha256(zip_bytes).hexdigest()
            libraw_sha = hashlib.sha256(libraw_bytes).hexdigest()
            sums_path = tmp_dir / "SHA256SUMS.txt"
            sums_path.write_text(
                f"{libraw_sha}  {libraw_tar}\n{zip_sha}  {zip_name}\n",
                encoding="utf-8",
            )

            manifest = self.mod.build_manifest(
                version="0.2.3",
                base_url="https://github.com/rookieview/RookieView/releases/download/v0.2.3",
                published_at="2026-12-25T00:00:00Z",
                checksums_path=sums_path,
                artifacts_dir=tmp_dir,
            )
            self.mod.validate_manifest(manifest)
            self.assertEqual(set(manifest["assets"].keys()), {"windows-x64-portable"})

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



    def test_release_notes_validation_errors(self) -> None:
        notes = make_notes()
        self.mod.validate_release_notes(notes, expected_version="v0.1.2")

        cases: dict[str, tuple[dict, str | None]] = {}
        missing_zh = copy.deepcopy(notes)
        del missing_zh["zh-CN"]
        cases["missing zh-CN"] = (missing_zh, "0.1.2")

        unknown_locale = copy.deepcopy(notes)
        unknown_locale["fr"] = copy.deepcopy(notes["en"])
        cases["unknown locale"] = (unknown_locale, "0.1.2")

        empty_locale = copy.deepcopy(notes)
        empty_locale["zh-CN"] = {"added": [], "changed": [], "fixed": []}
        cases["empty zh-CN entries"] = (empty_locale, "0.1.2")

        empty_item = copy.deepcopy(notes)
        empty_item["en"]["added"] = [" "]
        cases["empty entry string"] = (empty_item, "0.1.2")

        bad_category = copy.deepcopy(notes)
        bad_category["en"]["misc"] = ["unexpected"]
        cases["unknown category"] = (bad_category, "0.1.2")

        bad_category_type = copy.deepcopy(notes)
        bad_category_type["en"]["fixed"] = "not a list"
        cases["category not array"] = (bad_category_type, "0.1.2")

        bad_date = copy.deepcopy(notes)
        bad_date["published_at"] = "not-a-timestamp"
        cases["bad published_at"] = (bad_date, "0.1.2")

        cases["version mismatch"] = (copy.deepcopy(notes), "0.1.3")

        for case_name, (bad_notes, expected_version) in cases.items():
            with self.subTest(case=case_name):
                with self.assertRaises(ValueError):
                    self.mod.validate_release_notes(
                        bad_notes, expected_version=expected_version
                    )

    def test_repository_release_version_and_notes_are_consistent(self) -> None:
        repo_root = Path(__file__).resolve().parents[2]
        cargo_toml = (repo_root / "Cargo.toml").read_text(encoding="utf-8")
        match = re.search(
            r'^\[workspace\.package\][^\[]*?^version\s*=\s*"([^"]+)"',
            cargo_toml,
            flags=re.MULTILINE | re.DOTALL,
        )
        self.assertIsNotNone(match, "workspace.package version not found in Cargo.toml")
        assert match is not None
        version = match.group(1)
        self.assertEqual(version, "0.2.3")
        notes_path = repo_root / "release-notes" / f"v{version}.json"
        self.assertTrue(notes_path.is_file(), f"missing release notes: {notes_path}")
        notes = self.mod.load_release_notes(notes_path, expected_version=version)
        self.assertEqual(notes["version"], version)
        host_adapters_rs = (
            repo_root / "crates" / "rv-app" / "src" / "host_adapters.rs"
        ).read_text(encoding="utf-8")
        self.assertIn(f"release-notes/v{version}.json", host_adapters_rs)
        installer = (
            repo_root / "installer" / "windows" / "rookieview.iss"
        ).read_text(encoding="utf-8")
        self.assertIn(f'#define AppVersion "{version}"', installer)

    def test_notes_embedding_v1_and_v2_and_legacy_manifests(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            write_release_artifact(tmp_dir)
            notes = make_notes()
            notes_path = tmp_dir / "notes.json"
            write_json(notes_path, notes)

            v1_path = tmp_dir / "latest.json"
            exit_code, stderr = self._run_main(
                self._manifest_args(tmp_dir, output=v1_path, notes_path=notes_path)
            )
            self.assertEqual(exit_code, 0, stderr)
            manifest_v1 = json.loads(v1_path.read_text(encoding="utf-8"))
            self.mod.validate_manifest(manifest_v1)
            self.assertEqual(manifest_v1["notes"], notes)
            legacy_v1 = copy.deepcopy(manifest_v1)
            del legacy_v1["notes"]
            self.mod.validate_manifest(legacy_v1)

            v2_path = tmp_dir / "channels.json"
            exit_code, stderr = self._run_main(
                self._manifest_args(
                    tmp_dir,
                    output=v2_path,
                    notes_path=notes_path,
                    schema_version=2,
                )
            )
            self.assertEqual(exit_code, 0, stderr)
            manifest_v2 = json.loads(v2_path.read_text(encoding="utf-8"))
            self.mod.validate_manifest(manifest_v2)
            self.assertEqual(manifest_v2["channels"]["stable"]["notes"], notes)
            self.assertIsNone(manifest_v2["channels"].get("preview"))

    def test_check_release_notes_cli(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            notes_path = tmp_dir / "notes.json"
            write_json(notes_path, make_notes())

            exit_code, stderr = self._run_main(
                ["--check-release-notes", str(notes_path), "--version", "v0.1.2"]
            )
            self.assertEqual(exit_code, 0, stderr)

            exit_code, stderr = self._run_main(
                ["--check-release-notes", str(notes_path), "--version", "0.1.3"]
            )
            self.assertNotEqual(exit_code, 0)
            self.assertIn("does not match", stderr)

    def test_emit_bilingual_release_notes_markdown(self) -> None:
        notes = make_notes()
        notes["en"]["changed"] = []
        notes["zh-CN"]["fixed"] = []
        expected = (
            "# RookieView v0.1.2\n"
            "\n"
            "## English\n"
            "\n"
            "### Added\n"
            "- English added item\n"
            "\n"
            "### Fixed\n"
            "- English fixed item\n"
            "\n"
            "## 简体中文\n"
            "\n"
            "### 新增\n"
            "- 中文新增项\n"
            "\n"
            "### 变更\n"
            "- 中文变更项\n"
        )
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            notes_path = tmp_dir / "notes.json"
            write_json(notes_path, notes)
            markdown_path = tmp_dir / "dist" / "RELEASE_NOTES_v0.1.2.md"
            exit_code, stderr = self._run_main(
                [
                    "--release-notes",
                    str(notes_path),
                    "--version",
                    "0.1.2",
                    "--emit-release-notes-md",
                    str(markdown_path),
                ]
            )
            self.assertEqual(exit_code, 0, stderr)
            raw = markdown_path.read_bytes()
            self.assertTrue(raw)
            self.assertNotIn(b"\r", raw)
            self.assertTrue(raw.endswith(b"\n"))
            self.assertEqual(raw.decode("utf-8"), expected)

            full_notes_path = tmp_dir / "full-notes.json"
            write_json(full_notes_path, make_notes())
            combined_path = tmp_dir / "check-and-render.md"
            exit_code, stderr = self._run_main(
                [
                    "--check-release-notes",
                    str(full_notes_path),
                    "--version",
                    "0.1.2",
                    "--emit-release-notes-md",
                    str(combined_path),
                ]
            )
            self.assertEqual(exit_code, 0, stderr)
            combined = combined_path.read_text(encoding="utf-8")
            self.assertIn("### Changed", combined)
            self.assertIn("### 修复", combined)

    def test_signing_missing_key_fails_without_outputs(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            write_release_artifact(tmp_dir)
            notes_path = tmp_dir / "notes.json"
            write_json(notes_path, make_notes())
            output_path = tmp_dir / "channels.json"
            argv = self._manifest_args(
                tmp_dir, output=output_path, notes_path=notes_path
            )
            argv.append("--require-signature")

            os.environ.pop("RV_UPDATE_SIGNING_KEY", None)
            exit_code, stderr = self._run_main(argv)
            self.assertNotEqual(exit_code, 0)
            self.assertIn("no signing key", stderr)
            self.assertFalse(output_path.exists())
            self.assertFalse(Path(str(output_path) + ".sig").exists())

            with mock.patch.dict(os.environ, {"RV_UPDATE_SIGNING_KEY": "   "}):
                exit_code, stderr = self._run_main(argv)
            self.assertNotEqual(exit_code, 0)
            self.assertIn("no signing key", stderr)
            self.assertFalse(output_path.exists())
            self.assertFalse(Path(str(output_path) + ".sig").exists())

    def test_signing_missing_openssl_fails_without_outputs(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            write_release_artifact(tmp_dir)
            notes_path = tmp_dir / "notes.json"
            write_json(notes_path, make_notes())
            key_path = tmp_dir / "dummy-key.pem"
            key_path.write_text("dummy key material\n", encoding="utf-8")
            output_path = tmp_dir / "channels.json"
            argv = self._manifest_args(
                tmp_dir, output=output_path, notes_path=notes_path
            )
            argv.extend(
                [
                    "--require-signature",
                    "--sign-key-file",
                    str(key_path),
                    "--openssl",
                    "definitely-not-openssl-for-rookieview-tests",
                ]
            )
            exit_code, stderr = self._run_main(argv)
            self.assertNotEqual(exit_code, 0)
            self.assertIn("OpenSSL executable not found", stderr)
            self.assertFalse(output_path.exists())
            self.assertFalse(Path(str(output_path) + ".sig").exists())

    def test_signing_refuses_stdout_output(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            write_release_artifact(tmp_dir)
            notes_path = tmp_dir / "notes.json"
            write_json(notes_path, make_notes())
            key_path = tmp_dir / "dummy-key.pem"
            key_path.write_text("dummy key material\n", encoding="utf-8")
            argv = self._manifest_args(tmp_dir, output="-", notes_path=notes_path)
            argv.extend(["--sign-key-file", str(key_path)])
            stdout = io.StringIO()
            stderr = io.StringIO()
            with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
                exit_code = self.mod.main(argv)
            self.assertNotEqual(exit_code, 0)
            self.assertEqual(stdout.getvalue(), "")
            self.assertIn("cannot sign stdout", stderr.getvalue())


    @unittest.skipUnless(OPENSSL_BIN, "OpenSSL executable not available")
    def test_sign_manifest_roundtrip_and_tamper_detection(self) -> None:
        assert OPENSSL_BIN is not None
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            write_release_artifact(tmp_dir)
            notes_path = tmp_dir / "notes.json"
            write_json(notes_path, make_notes())
            private_key, public_key = generate_keypair(OPENSSL_BIN, tmp_dir)
            output_path = tmp_dir / "channels.json"
            argv = self._manifest_args(
                tmp_dir, output=output_path, notes_path=notes_path, schema_version=2
            )
            argv.extend(
                [
                    "--require-signature",
                    "--sign-key-file",
                    str(private_key),
                    "--openssl",
                    OPENSSL_BIN,
                ]
            )
            exit_code, stderr = self._run_main(argv)
            self.assertEqual(exit_code, 0, stderr)
            self.assertTrue(output_path.is_file())
            signature_file = Path(str(output_path) + ".sig")
            self.assertTrue(signature_file.is_file())

            signature_text = signature_file.read_text(encoding="ascii")
            self.assertTrue(signature_text.endswith("\n"))
            signature = base64.b64decode(signature_text.strip(), validate=True)
            self.assertEqual(len(signature), 64)

            verified = verify_signature(
                OPENSSL_BIN, public_key, output_path, signature, tmp_dir
            )
            self.assertEqual(
                verified.returncode,
                0,
                verified.stderr.decode("utf-8", errors="replace"),
            )

            tampered_path = tmp_dir / "tampered.json"
            tampered_path.write_bytes(output_path.read_bytes() + b" ")
            rejected = verify_signature(
                OPENSSL_BIN, public_key, tampered_path, signature, tmp_dir
            )
            self.assertNotEqual(rejected.returncode, 0)

    @unittest.skipUnless(OPENSSL_BIN, "OpenSSL executable not available")
    def test_sign_manifest_with_env_key_variants(self) -> None:
        assert OPENSSL_BIN is not None
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            write_release_artifact(tmp_dir)
            notes_path = tmp_dir / "notes.json"
            write_json(notes_path, make_notes())
            private_key, public_key = generate_keypair(OPENSSL_BIN, tmp_dir)
            variants = {
                "pem-content": private_key.read_text(encoding="utf-8"),
                "file-path": str(private_key),
                "base64-pem": base64.b64encode(private_key.read_bytes()).decode("ascii"),
            }
            for name, env_value in variants.items():
                with self.subTest(variant=name):
                    output_path = tmp_dir / f"channels-{name}.json"
                    argv = self._manifest_args(
                        tmp_dir,
                        output=output_path,
                        notes_path=notes_path,
                        schema_version=2,
                    )
                    argv.extend(["--require-signature", "--openssl", OPENSSL_BIN])
                    with mock.patch.dict(
                        os.environ, {"RV_UPDATE_SIGNING_KEY": env_value}
                    ):
                        exit_code, stderr = self._run_main(argv)
                    self.assertEqual(exit_code, 0, stderr)
                    signature_file = Path(str(output_path) + ".sig")
                    signature = base64.b64decode(
                        signature_file.read_text(encoding="ascii").strip(),
                        validate=True,
                    )
                    self.assertEqual(len(signature), 64)
                    verified = verify_signature(
                        OPENSSL_BIN, public_key, output_path, signature, tmp_dir
                    )
                    self.assertEqual(
                        verified.returncode,
                        0,
                        verified.stderr.decode("utf-8", errors="replace"),
                    )

    @unittest.skipUnless(OPENSSL_BIN, "OpenSSL executable not available")
    def test_signing_invalid_or_empty_key_fails_without_outputs(self) -> None:
        assert OPENSSL_BIN is not None
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            write_release_artifact(tmp_dir)
            notes_path = tmp_dir / "notes.json"
            write_json(notes_path, make_notes())
            invalid_key = tmp_dir / "invalid.pem"
            invalid_key.write_text("not a private key\n", encoding="utf-8")
            empty_key = tmp_dir / "empty.pem"
            empty_key.write_text("", encoding="utf-8")
            for name, key_path in (("invalid", invalid_key), ("empty", empty_key)):
                with self.subTest(case=name):
                    output_path = tmp_dir / f"channels-{name}.json"
                    argv = self._manifest_args(
                        tmp_dir, output=output_path, notes_path=notes_path
                    )
                    argv.extend(
                        ["--sign-key-file", str(key_path), "--openssl", OPENSSL_BIN]
                    )
                    exit_code, stderr = self._run_main(argv)
                    self.assertNotEqual(exit_code, 0)
                    self.assertTrue(stderr)
                    self.assertFalse(output_path.exists())
                    self.assertFalse(Path(str(output_path) + ".sig").exists())


class ReleaseWorkflowHardeningTests(unittest.TestCase):
    def test_release_build_commands_never_enable_override_features(self) -> None:
        workflow_path = Path(__file__).resolve().parents[2] / ".github" / "workflows" / "release.yml"
        workflow = workflow_path.read_text(encoding="utf-8")
        build_lines = [
            line.strip() for line in workflow.splitlines() if "cargo build --release" in line
        ]
        self.assertGreaterEqual(len(build_lines), 2)
        for line in build_lines:
            with self.subTest(line=line):
                self.assertNotIn("--features", line)
                self.assertNotIn("--all-features", line)
        self.assertIn("check-release-hardening.ps1", workflow)


if __name__ == "__main__":
    unittest.main()
