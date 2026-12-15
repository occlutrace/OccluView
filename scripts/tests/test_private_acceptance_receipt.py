import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "write-private-acceptance-receipt.py"


class PrivateAcceptanceReceiptTests(unittest.TestCase):
    def run_receipt(self, manifest_text, result_text=None, assets=None, extra_env=None, symlinks=None):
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
        for name, target in (symlinks or {}).items():
            path = corpus / name
            path.parent.mkdir(parents=True, exist_ok=True)
            os.symlink(target, path)
        result = root / "result.json"
        if result_text is not None:
            result.write_text(result_text, encoding="utf-8")
        receipt = root / "receipt.json"
        env = {
            **os.environ,
            "PRIVATE_MANIFEST": str(manifest),
            "PRIVATE_CORPUS": str(corpus),
            "PRIVATE_RESULT": str(result),
            "PRIVATE_RECEIPT": str(receipt),
        }
        env.update(extra_env or {})
        completed = subprocess.run(
            [sys.executable, str(SCRIPT)],
            env=env,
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

    def run_valid_receipt(self, case_updates=None, candidate_updates=None):
        manifest_text = (
            '{"schema_version": 1, "cases": [{"id": "case_0123456789ab", '
            '"moving": {"file": "moving.stl", "scale_to_mm": 1.0}, '
            '"fixed": {"file": "fixed.stl", "scale_to_mm": 1.0}, '
            '"expectation": {"type": "not_verified", "maximum_confidence": "probable", '
            '"required_reason": "close_rival"}}]}'
        )
        manifest_digest = hashlib.sha256(manifest_text.encode("utf-8")).digest()
        asset_bytes = {"moving.stl": b"a", "fixed.stl": b"b"}

        def update_field(digest, value):
            digest.update(len(value).to_bytes(8, "big"))
            digest.update(value)

        corpus_digest = hashlib.sha256()
        update_field(corpus_digest, b"occluview-private-acceptance-corpus-v1")
        update_field(corpus_digest, manifest_digest)
        for name, content in asset_bytes.items():
            update_field(corpus_digest, b"case_0123456789ab")
            update_field(corpus_digest, name.encode("utf-8"))
            update_field(corpus_digest, hashlib.sha256(content).digest())

        candidate = {
            "family": 1,
            "proposal": 7,
            "confidence": "ambiguous",
            "reasons": ["close_rival"],
            **(candidate_updates or {}),
        }
        observed = {
            "case_id": "case_0123456789ab",
            "passed": True,
            "completion": "complete",
            "input_check_complete": True,
            "confidence": "ambiguous",
            "reasons": ["close_rival"],
            "candidate_family": 1,
            "candidate_proposal": 7,
            "candidate_evidence": [candidate],
            "examined_poses": 12,
            "iterations": 3,
            "elapsed_ms": 4.0,
            **(case_updates or {}),
        }
        result = {
            "schema_version": 1,
            "all_passed": True,
            "manifest_sha256": manifest_digest.hex(),
            "corpus_sha256": corpus_digest.hexdigest(),
            "cases": [observed],
        }
        return self.run_receipt(
            manifest_text,
            result_text=json.dumps(result),
            assets={"moving.stl": "a", "fixed.stl": "b"},
            extra_env={
                "PRIVATE_STARTED": "2026-01-01T00:00:00Z",
                "PRIVATE_FINISHED": "2026-01-01T00:00:05Z",
                "PRIVATE_REVISION": "0123456789abcdef0123456789abcdef01234567",
                "PRIVATE_TREE": "clean " + "0123456789abcdef" * 4,
                "PRIVATE_RUSTC": "rustc 1.98.0",
                "PRIVATE_CARGO": "cargo 1.98.0",
                "PRIVATE_PROFILE": "debug",
                "PRIVATE_FEATURES": "",
            },
        )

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

    def test_unsafe_asset_paths_are_rejected(self):
        for asset in ("../outside.stl", "/abs.stl", "dir\\moving.stl", "C:outside.stl"):
            with self.subTest(asset=asset):
                manifest_text = json.dumps({
                    "schema_version": 1,
                    "cases": [{
                        "id": "case_0123456789ab",
                        "moving": {"file": asset, "scale_to_mm": 1.0},
                        "fixed": {"file": "fixed.stl", "scale_to_mm": 1.0},
                    }],
                })
                completed, receipt = self.run_receipt(manifest_text)
                self.assert_rejected(
                    completed,
                    receipt,
                    "private acceptance manifest has an unsafe asset path; no receipt was written",
                )

    @unittest.skipUnless(os.name == "posix", "symlinks require POSIX")
    def test_symlink_asset_is_rejected(self):
        manifest_text = json.dumps({
            "schema_version": 1,
            "cases": [{
                "id": "case_0123456789ab",
                "moving": {"file": "linked.stl", "scale_to_mm": 1.0},
                "fixed": {"file": "fixed.stl", "scale_to_mm": 1.0},
            }],
        })
        completed, receipt = self.run_receipt(
            manifest_text,
            assets={"fixed.stl": "b"},
            symlinks={"linked.stl": "fixed.stl"},
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance asset is unavailable or uses a symlink; no receipt was written",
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

    def test_valid_run_writes_a_path_free_receipt(self):
        completed, receipt = self.run_valid_receipt()

        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertTrue(receipt.exists())
        receipt_text = receipt.read_text(encoding="utf-8")
        receipt_json = json.loads(receipt_text)
        self.assertEqual(receipt_json["schema_version"], 1)
        self.assertEqual(receipt_json["kind"], "occluview-private-align-acceptance")
        self.assertEqual(receipt_json["verdict"], "passed")
        self.assertEqual(receipt_json["executed_case_ids"], ["case_0123456789ab"])
        self.assertEqual(receipt_json["cases"][0]["case_id"], "case_0123456789ab")
        self.assertNotIn(str(receipt.parent), receipt_text)

    def test_candidate_evidence_with_an_unknown_field_is_rejected(self):
        completed, receipt = self.run_valid_receipt(candidate_updates={"note": float("nan")})
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance candidate evidence is malformed; no receipt was written",
        )

    def test_non_finite_counter_is_rejected(self):
        completed, receipt = self.run_valid_receipt(case_updates={"examined_poses": float("nan")})
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance contains an invalid counter; no receipt was written",
        )


if __name__ == "__main__":
    unittest.main()
