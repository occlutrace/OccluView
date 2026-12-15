import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "write-latest-json.py"


class WriteLatestJsonTests(unittest.TestCase):
    def test_partial_macos_arguments_are_rejected(self):
        for macos_name, macos_sha256, macos_signature in (
            ("OccluView.pkg", "0" * 64, ""),
            ("OccluView.pkg", "", "OccluView.pkg.minisig"),
            ("", "0" * 64, "OccluView.pkg.minisig"),
        ):
            with self.subTest(
                name=macos_name, sha256=macos_sha256, signature=macos_signature
            ):
                directory = tempfile.TemporaryDirectory()
                self.addCleanup(directory.cleanup)
                root = Path(directory.name)
                windows_signature = root / "OccluView-Windows-Setup.msi.minisig"
                windows_signature.write_text("windows signature", encoding="utf-8")
                linux_signature = root / "OccluView-Linux.deb.minisig"
                linux_signature.write_text("linux signature", encoding="utf-8")
                output = root / "dist" / "latest.json"
                completed = subprocess.run(
                    [
                        sys.executable,
                        str(SCRIPT),
                        "1.3.0",
                        "v1.3.0",
                        "OccluView-Windows-Setup.msi",
                        "0" * 64,
                        str(windows_signature),
                        "OccluView-Linux.deb",
                        "0" * 64,
                        str(linux_signature),
                        macos_name,
                        macos_sha256,
                        macos_signature,
                        "--output",
                        str(output),
                    ],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(completed.returncode, 2)
                self.assertIn(
                    "the macOS artifact requires name, SHA-256, and signature together",
                    completed.stderr,
                )
                self.assertNotIn("Traceback", completed.stderr)
                self.assertFalse(output.exists())

    def test_invalid_manifest_arguments_are_rejected(self):
        for version, tag, windows_sha256, expected in (
            ("1.3", "v1.3.0", "0" * 64, "version must be X.Y.Z"),
            ("1.3.0", "v1.4.0", "0" * 64, "tag must be v followed by version"),
            (
                "1.3.0",
                "v1.3.0",
                "0" * 63,
                "windows_sha256 must be a lowercase hexadecimal SHA-256",
            ),
        ):
            with self.subTest(
                version=version, tag=tag, windows_sha256=windows_sha256
            ):
                directory = tempfile.TemporaryDirectory()
                self.addCleanup(directory.cleanup)
                root = Path(directory.name)
                windows_signature = root / "OccluView-Windows-Setup.msi.minisig"
                windows_signature.write_text("windows signature", encoding="utf-8")
                linux_signature = root / "OccluView-Linux.deb.minisig"
                linux_signature.write_text("linux signature", encoding="utf-8")
                output = root / "dist" / "latest.json"
                completed = subprocess.run(
                    [
                        sys.executable,
                        str(SCRIPT),
                        version,
                        tag,
                        "OccluView-Windows-Setup.msi",
                        windows_sha256,
                        str(windows_signature),
                        "OccluView-Linux.deb",
                        "0" * 64,
                        str(linux_signature),
                        "--output",
                        str(output),
                    ],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(completed.returncode, 2)
                self.assertIn(expected, completed.stderr)
                self.assertNotIn("Traceback", completed.stderr)
                self.assertFalse(output.exists())

    def test_unreadable_signature_file_is_rejected_without_traceback(self):
        for kind in ("missing", "directory", "non-utf8"):
            with self.subTest(kind=kind):
                directory = tempfile.TemporaryDirectory()
                self.addCleanup(directory.cleanup)
                root = Path(directory.name)
                linux_signature = root / "OccluView-Linux.deb.minisig"
                linux_signature.write_text("linux signature", encoding="utf-8")
                if kind == "missing":
                    windows_signature = root / "missing.minisig"
                elif kind == "directory":
                    windows_signature = root / "signatures"
                    windows_signature.mkdir()
                else:
                    windows_signature = root / "OccluView-Windows-Setup.msi.minisig"
                    windows_signature.write_bytes(b"\xff\xfe")
                output = root / "dist" / "latest.json"
                completed = subprocess.run(
                    [
                        sys.executable,
                        str(SCRIPT),
                        "1.3.0",
                        "v1.3.0",
                        "OccluView-Windows-Setup.msi",
                        "0" * 64,
                        str(windows_signature),
                        "OccluView-Linux.deb",
                        "0" * 64,
                        str(linux_signature),
                        "--output",
                        str(output),
                    ],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(completed.returncode, 2)
                self.assertIn("signature file is unreadable", completed.stderr)
                self.assertNotIn("Traceback", completed.stderr)
                self.assertFalse(output.exists())

    def test_manifest_notes_use_ascii_dashes(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        windows_signature = root / "OccluView-Windows-Setup.msi.minisig"
        windows_signature.write_text("windows signature", encoding="utf-8")
        linux_signature = root / "OccluView-Linux.deb.minisig"
        linux_signature.write_text("linux signature", encoding="utf-8")
        output = root / "latest.json"
        completed = subprocess.run(
            [
                sys.executable,
                str(SCRIPT),
                "1.3.0",
                "v1.3.0",
                "OccluView-Windows-Setup.msi",
                "0" * 64,
                str(windows_signature),
                "OccluView-Linux.deb",
                "0" * 64,
                str(linux_signature),
                "--output",
                str(output),
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertNotIn(
            "\u2014", json.loads(output.read_text(encoding="utf-8"))["notes"]
        )


if __name__ == "__main__":
    unittest.main()
