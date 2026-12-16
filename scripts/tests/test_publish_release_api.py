import subprocess
import unittest
from unittest import mock

from script_under_test import load

publish_release = load("publish-release.py", "publish_release")


class ApiFailureTests(unittest.TestCase):
    def test_api_failure_reports_stderr(self):
        result = subprocess.CompletedProcess(
            [], 1, "", "HTTP 403: Resource not accessible by integration\n"
        )
        with mock.patch.object(publish_release.subprocess, "run", return_value=result):
            with self.assertRaises(SystemExit) as raised:
                publish_release.api("owner/repo", "releases")
        self.assertEqual(
            str(raised.exception), "HTTP 403: Resource not accessible by integration"
        )


class ApiResultTests(unittest.TestCase):
    def test_json_response_is_returned(self):
        result = subprocess.CompletedProcess([], 0, '{"id": 7}', "")
        with mock.patch.object(publish_release.subprocess, "run", return_value=result):
            self.assertEqual(
                publish_release.api("owner/repo", "releases/7"), {"id": 7}
            )

    def test_empty_response_returns_none(self):
        result = subprocess.CompletedProcess([], 0, "  \n", "")
        with mock.patch.object(publish_release.subprocess, "run", return_value=result):
            self.assertIsNone(publish_release.api("owner/repo", "releases"))


if __name__ == "__main__":
    unittest.main()
