import subprocess
import unittest
from pathlib import Path
from unittest.mock import patch

from script_under_test import load

publish_release = load("publish-release.py", "publish_release")

REPO = "occlutrace/OccluView"
KEPT = {"OccluView-Linux.deb"}
NEW = ["latest.json", "latest.json.minisig", "OccluView-Linux.deb"]


class PublishedRelease:
    """The asset operations of one published release, as the GitHub API answers them."""

    def __init__(self, names):
        self.assets = {}
        for name in names:
            self.add(name)

    def add(self, name):
        assert name not in self.assets.values(), f"duplicate asset name {name}"
        self.assets[len(self.assets) + 1 + max(self.assets, default=0)] = name

    def state(self):
        assets = [{"id": key, "name": name} for key, name in self.assets.items()]
        return {"id": 7, "upload_url": "https://uploads.invalid/assets{?name}", "assets": assets}

    def api(self, repo, path, method="GET", payload=None):
        if path == "releases/7" and method == "GET":
            return self.state()
        key = int(path.removeprefix("releases/assets/"))
        if method == "DELETE":
            del self.assets[key]
            return None
        assert method == "PATCH", method
        assert payload["name"] not in self.assets.values(), "duplicate asset name"
        self.assets[key] = payload["name"]
        return None


class ReplacePublishedAssetsTests(unittest.TestCase):
    def replace(self, release, upload):
        with (
            patch.object(publish_release, "api", release.api),
            patch.object(publish_release, "upload_assets", upload),
        ):
            publish_release.replace_published_assets(
                REPO, release.state(), Path("assets"), NEW, KEPT
            )

    def uploading(self, release, fail_at=None):
        def upload(_url, _folder, names, kept):
            for name in names:
                if name == fail_at:
                    raise subprocess.CalledProcessError(1, "gh")
                if name not in kept:
                    release.add(name)

        return upload

    def test_a_failed_upload_leaves_the_published_files_in_place(self):
        release = PublishedRelease(["latest.json", "latest.json.minisig", "OccluView-Linux.deb"])
        before = dict(release.assets)
        with self.assertRaises(subprocess.CalledProcessError):
            self.replace(release, self.uploading(release, fail_at="latest.json.minisig"))
        self.assertEqual(release.assets, before)

    def test_a_replaced_release_holds_only_the_new_files(self):
        release = PublishedRelease(["latest.json", "latest.json.minisig", "OccluView-Linux.deb"])
        old = set(release.assets)
        self.replace(release, self.uploading(release))
        self.assertEqual(sorted(release.assets.values()), sorted(NEW))
        kept = {key for key, name in release.assets.items() if name in KEPT}
        self.assertEqual(old & set(release.assets), kept)

    def test_leftovers_of_an_interrupted_run_are_restored_or_removed(self):
        release = PublishedRelease(
            ["latest.json.previous", "latest.json.minisig", "latest.json.minisig.previous"]
        )
        before = sorted(["latest.json", "latest.json.minisig"])
        with self.assertRaises(subprocess.CalledProcessError):
            self.replace(release, self.uploading(release, fail_at="latest.json"))
        self.assertEqual(sorted(release.assets.values()), before)


if __name__ == "__main__":
    unittest.main()
