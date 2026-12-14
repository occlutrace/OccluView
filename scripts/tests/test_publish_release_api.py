import importlib.util
from pathlib import Path
import subprocess
import unittest
from unittest import mock

SCRIPT = Path(__file__).resolve().parents[1] / "publish-release.py"
spec = importlib.util.spec_from_file_location("publish_release", SCRIPT)
publish_release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(publish_release)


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
