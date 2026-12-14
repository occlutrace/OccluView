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


if __name__ == "__main__":
    unittest.main()
