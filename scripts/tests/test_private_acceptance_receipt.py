import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "write-private-acceptance-receipt.py"


class PrivateAcceptanceReceiptTests(unittest.TestCase):
    def test_malformed_manifest_is_reported(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            manifest = root / "manifest.json"
            manifest.write_text('{"schema_version": 1,', encoding="utf-8")
            corpus = root / "corpus"
            corpus.mkdir()
            result = root / "result.json"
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
            self.assertEqual(completed.returncode, 1)
            self.assertIn(
                "private acceptance manifest schema is invalid; no receipt was written",
                completed.stderr,
            )
            self.assertNotIn("Traceback", completed.stderr)
            self.assertFalse(receipt.exists())


if __name__ == "__main__":
    unittest.main()
