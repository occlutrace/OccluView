import unittest
from unittest import mock

from script_under_test import load

publish_release = load("publish-release.py", "publish_release")

SHA = "a" * 40


def release(draft=True, body=None):
    if body is None:
        body = f"See [build](https://github.com/occlutrace/OccluView/commit/{SHA})."
    return {"tag_name": "v1.2.3", "draft": draft, "body": body}


class ReleaseSourceTests(unittest.TestCase):
    def test_matching_draft_source_is_accepted(self):
        with mock.patch.object(publish_release, "api", return_value={"sha": SHA}):
            self.assertIsNone(
                publish_release.validate_source(
                    "occlutrace/OccluView", release(), "v1.2.3", SHA
                )
            )

    def test_validate_source_accepts_bare_source_url(self):
        body = f"Source SHA: https://github.com/occlutrace/OccluView/commit/{SHA}"
        with mock.patch.object(publish_release, "api", return_value={"sha": SHA}):
            self.assertIsNone(
                publish_release.validate_source(
                    "occlutrace/OccluView", release(body=body), "v1.2.3", SHA
                )
            )

    def test_bare_source_url_naming_another_commit_is_rejected(self):
        other = "b" * 40
        with mock.patch.object(publish_release, "api", return_value={"sha": SHA}):
            with self.assertRaises(SystemExit) as raised:
                publish_release.validate_source(
                    "occlutrace/OccluView",
                    release(
                        body="Source SHA: "
                        f"https://github.com/occlutrace/OccluView/commit/{other}"
                    ),
                    "v1.2.3",
                    SHA,
                )
        self.assertEqual(str(raised.exception), "The draft names a different source.")

    def test_published_release_is_not_finalized(self):
        with mock.patch.object(publish_release, "api", return_value={"sha": SHA}):
            with self.assertRaises(SystemExit) as raised:
                publish_release.validate_source(
                    "occlutrace/OccluView", release(draft=False), "v1.2.3", SHA
                )
        self.assertEqual(str(raised.exception), "Only an unpublished draft can be finalized.")

    def test_draft_naming_another_source_is_rejected(self):
        with mock.patch.object(publish_release, "api", return_value={"sha": SHA}):
            with self.assertRaises(SystemExit) as raised:
                publish_release.validate_source(
                    "occlutrace/OccluView",
                    release(body="See [build](https://example.invalid)."),
                    "v1.2.3",
                    SHA,
                )
        self.assertEqual(str(raised.exception), "The draft names a different source.")

    def test_remote_tag_at_another_commit_is_rejected(self):
        with mock.patch.object(publish_release, "api", return_value={"sha": "b" * 40}):
            with self.assertRaises(SystemExit) as raised:
                publish_release.validate_source(
                    "occlutrace/OccluView", release(), "v1.2.3", SHA
                )
        self.assertEqual(
            str(raised.exception), "The remote tag does not match the build source."
        )

    def test_release_tag_mismatch_is_rejected(self):
        with mock.patch.object(publish_release, "api", return_value={"sha": SHA}):
            with self.assertRaises(SystemExit) as raised:
                publish_release.validate_source(
                    "occlutrace/OccluView", release(), "v1.2.4", SHA
                )
        self.assertEqual(str(raised.exception), "The release tag changed.")


if __name__ == "__main__":
    unittest.main()
