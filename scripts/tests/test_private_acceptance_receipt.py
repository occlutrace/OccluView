import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "write-private-acceptance-receipt.py"


class PrivateAcceptanceReceiptTests(unittest.TestCase):
    def run_receipt(self, manifest_text, result_text=None, assets=None):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        manifest = root / "manifest.json"
        manifest.write_text(manifest_text, encoding="utf-8")
        corpus = root / "corpus"
        corpus.mkdir()
        for name, content in (assets or {}).items():
            path = corpus / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8")
        result = root / "result.json"
        if result_text is not None:
            result.write_text(result_text, encoding="utf-8")
        receipt = root / "receipt.json"
        completed = subprocess.run(
            [sys.executable, str(SCRIPT)],
            env={
                **os.environ,
                "PRIVATE_MANIFEST": str(manifest),
                "PRIVATE_CORPUS": str(corpus),
                "PRIVATE_RESULT": str(result),
                "PRIVATE_RECEIPT": str(receipt),
            },
            capture_output=True,
            text=True,
            check=False,
        )
        return completed, receipt

    def assert_rejected(self, completed, receipt, message):
        self.assertEqual(completed.returncode, 1)
        self.assertIn(message, completed.stderr)
        self.assertNotIn("Traceback", completed.stderr)
        self.assertFalse(receipt.exists())

    def test_malformed_manifest_is_reported(self):
        completed, receipt = self.run_receipt('{"schema_version": 1,')
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance manifest schema is invalid; no receipt was written",
        )

    def test_manifest_that_is_not_an_object_is_reported(self):
        completed, receipt = self.run_receipt("[]")
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance manifest schema is invalid; no receipt was written",
        )

    def test_case_that_is_not_an_object_is_reported(self):
        completed, receipt = self.run_receipt(
            '{"schema_version": 1, "cases": [0]}'
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance manifest schema is invalid; no receipt was written",
        )

    def test_case_without_asset_objects_is_reported(self):
        completed, receipt = self.run_receipt(
            '{"schema_version": 1, "cases": [{"id": "case_0123456789ab"}]}'
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance manifest has an invalid asset path; no receipt was written",
        )

    def test_result_that_is_not_an_object_is_reported(self):
        completed, receipt = self.run_receipt(
            '{"schema_version": 1, "cases": [{"id": "case_0123456789ab", '
            '"moving": {"file": "moving.stl", "scale_to_mm": 1.0}, '
            '"fixed": {"file": "fixed.stl", "scale_to_mm": 1.0}}]}',
            result_text="[]",
            assets={"moving.stl": "a", "fixed.stl": "b"},
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance result is invalid; no receipt was written",
        )


if __name__ == "__main__":
    unittest.main()
