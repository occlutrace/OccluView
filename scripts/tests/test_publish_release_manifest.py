import hashlib
from pathlib import Path
import tempfile
import unittest

from script_under_test import load

publish_release = load("publish-release.py", "publish_release")

TAG = "v1.3.0"
REPO = "occlutrace/OccluView"
PACKAGES = {
    "windows-x86_64": "OccluView-Windows-Setup.msi",
    "linux-x86_64": "OccluView-Linux.deb",
}
MACOS_PACKAGE = "OccluView-macOS-AppleSilicon.pkg"
MACOS_DMG = "OccluView-macOS-AppleSilicon.dmg"


def write_assets(folder: Path, *names: str) -> None:
    for name in names:
        (folder / name).write_bytes(f"package bytes for {name}".encode())
        (folder / (name + ".minisig")).write_text(
            f"signature for {name}\n", encoding="utf-8"
        )


def manifest_for(folder: Path, platforms: dict[str, str]) -> dict:
    prefix = f"https://github.com/{REPO}/releases/download/{TAG}/"
    entries = {}
    for platform, name in platforms.items():
        entries[platform] = {
            "url": prefix + name,
            "signature": (folder / (name + ".minisig")).read_text(encoding="utf-8"),
            "sha256": hashlib.sha256((folder / name).read_bytes()).hexdigest(),
        }
    return {"schema": 1, "version": "1.3.0", "notes": "", "platforms": entries}


class ReleaseManifestTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.folder = Path(directory.name)

    def validate(self, manifest, primaries):
        publish_release.validate_manifest(
            manifest, TAG, REPO, primaries, self.folder
        )

    def assert_rejected(self, manifest, primaries, message):
        with self.assertRaises(SystemExit) as raised:
            self.validate(manifest, primaries)
        self.assertEqual(str(raised.exception), message)

    def test_matching_manifest_is_accepted(self):
        write_assets(self.folder, *PACKAGES.values())
        primaries = [*PACKAGES.values(), "OccluView-1.3.0-verification.zip"]
        self.validate(manifest_for(self.folder, PACKAGES), primaries)

    def test_macos_platform_is_required_with_macos_packages(self):
        write_assets(self.folder, *PACKAGES.values(), MACOS_PACKAGE, MACOS_DMG)
        primaries = [
            *PACKAGES.values(),
            MACOS_PACKAGE,
            MACOS_DMG,
            "OccluView-1.3.0-verification.zip",
        ]
        self.assert_rejected(
            manifest_for(self.folder, PACKAGES),
            primaries,
            "The update manifest platforms do not match the release packages.",
        )
        platforms = {**PACKAGES, "macos-aarch64": MACOS_PACKAGE}
        self.validate(manifest_for(self.folder, platforms), primaries)

    def test_partial_macos_package_set_is_rejected(self):
        write_assets(self.folder, *PACKAGES.values(), MACOS_PACKAGE)
        primaries = [*PACKAGES.values(), MACOS_PACKAGE]
        self.assert_rejected(
            manifest_for(self.folder, PACKAGES),
            primaries,
            "Release files are incomplete.",
        )

    def test_wrong_package_for_platform_is_rejected(self):
        portable = "OccluView-Windows-Portable.zip"
        write_assets(self.folder, *PACKAGES.values(), portable)
        platforms = {
            "windows-x86_64": portable,
            "linux-x86_64": PACKAGES["linux-x86_64"],
        }
        manifest = manifest_for(self.folder, platforms)
        self.assert_rejected(
            manifest,
            [*PACKAGES.values()],
            "An update URL does not name the expected release package.",
        )

    def test_manifest_schema_and_version_are_checked(self):
        write_assets(self.folder, *PACKAGES.values())
        manifest = manifest_for(self.folder, PACKAGES)
        manifest["schema"] = True
        self.assert_rejected(
            manifest,
            [*PACKAGES.values()],
            "The update manifest schema is not supported.",
        )
        manifest["schema"] = 1
        manifest["version"] = "1.3.1"
        self.assert_rejected(
            manifest,
            [*PACKAGES.values()],
            "The update manifest names a different version.",
        )


if __name__ == "__main__":
    unittest.main()
