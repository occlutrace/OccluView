import hashlib
import json
import os
import subprocess
import sys
import tempfile
import unittest
from dataclasses import dataclass
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "write-private-acceptance-receipt.py"


@dataclass
class ReceiptOverrides:
    candidate_updates: dict | None = None
    expectation: dict | None = None
    observed_updates: dict | None = None
    manifest_schema_version: object = None
    result_schema_version: object = None
    receipt_path: Path | None = None
    result_updates: dict | None = None


def pose_expectation():
    return {
        "type": "pose",
        "transform_tolerance": {"rotation_deg": 5.0, "translation_mm": 5.0},
        "maximum_control_landmark_error_mm": 1.0,
        "quality": {
            "minimum_overlap_smaller": 0.1,
            "maximum_rms_mm": 1.0,
            "maximum_p95_mm": 1.0,
            "minimum_confidence": "weak",
        },
    }


def pose_observed():
    return {
        "rotation_error_deg": 0.1,
        "translation_error_mm": 0.1,
        "maximum_control_landmark_error_mm": 0.1,
        "overlap_smaller": 0.5,
        "rms_mm": 0.1,
        "p95_mm": 0.1,
    }


def single_case_manifest(moving_file="moving.stl", fixed_file="fixed.stl"):
    return json.dumps(
        {
            "schema_version": 1,
            "cases": [
                {
                    "id": "case_0123456789ab",
                    "moving": {"file": moving_file, "scale_to_mm": 1.0},
                    "fixed": {"file": fixed_file, "scale_to_mm": 1.0},
                }
            ],
        }
    )


class PrivateAcceptanceReceiptTests(unittest.TestCase):
    def run_receipt(
        self, manifest_text, result_text=None, assets=None, extra_env=None, symlinks=None
    ):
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

    def run_valid_receipt(self, overrides=None):
        if overrides is None:
            overrides = ReceiptOverrides()
        candidate_updates = overrides.candidate_updates
        expectation = overrides.expectation
        observed_updates = overrides.observed_updates
        manifest_schema_version = overrides.manifest_schema_version
        result_schema_version = overrides.result_schema_version
        receipt_path = overrides.receipt_path
        result_updates = overrides.result_updates
        if expectation is None and manifest_schema_version is None:
            manifest_text = (
                '{"schema_version": 1, "cases": [{"id": "case_0123456789ab", '
                '"moving": {"file": "moving.stl", "scale_to_mm": 1.0}, '
                '"fixed": {"file": "fixed.stl", "scale_to_mm": 1.0}, '
                '"expectation": {"type": "not_verified", "maximum_confidence": "probable", '
                '"required_reason": "close_rival"}}]}'
            )
        else:
            manifest_text = json.dumps(
                {
                    "schema_version": 1
                    if manifest_schema_version is None
                    else manifest_schema_version,
                    "cases": [
                        {
                            "id": "case_0123456789ab",
                            "moving": {"file": "moving.stl", "scale_to_mm": 1.0},
                            "fixed": {"file": "fixed.stl", "scale_to_mm": 1.0},
                            "expectation": {
                                "type": "not_verified",
                                "maximum_confidence": "probable",
                                "required_reason": "close_rival",
                            }
                            if expectation is None
                            else expectation,
                        }
                    ],
                }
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
            **(observed_updates or {}),
        }
        result = {
            "schema_version": 1 if result_schema_version is None else result_schema_version,
            "all_passed": True,
            "manifest_sha256": manifest_digest.hex(),
            "corpus_sha256": corpus_digest.hexdigest(),
            "cases": [observed],
            **(result_updates or {}),
        }
        extra_env = {
            "PRIVATE_STARTED": "2026-01-01T00:00:00Z",
            "PRIVATE_FINISHED": "2026-01-01T00:00:05Z",
            "PRIVATE_REVISION": "0123456789abcdef0123456789abcdef01234567",
            "PRIVATE_TREE": "clean " + "0123456789abcdef" * 4,
            "PRIVATE_RUSTC": "rustc 1.98.0",
            "PRIVATE_CARGO": "cargo 1.98.0",
            "PRIVATE_PROFILE": "debug",
            "PRIVATE_FEATURES": "",
        }
        if receipt_path is not None:
            extra_env["PRIVATE_RECEIPT"] = str(receipt_path)
        return self.run_receipt(
            manifest_text,
            result_text=json.dumps(result),
            assets={"moving.stl": "a", "fixed.stl": "b"},
            extra_env=extra_env,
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
        completed, receipt = self.run_receipt('{"schema_version": 1, "cases": [0]}')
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
                manifest_text = single_case_manifest(moving_file=asset)
                completed, receipt = self.run_receipt(manifest_text)
                self.assert_rejected(
                    completed,
                    receipt,
                    "private acceptance manifest has an unsafe asset path; no receipt was written",
                )

    def test_leading_current_directory_asset_path_is_rejected(self):
        manifest_text = single_case_manifest(moving_file="./moving.stl")
        completed, receipt = self.run_receipt(manifest_text)
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance manifest has an unsafe asset path; no receipt was written",
        )

    def test_interior_current_directory_asset_path_is_rejected(self):
        for asset in ("dir/./moving.stl", "dir//moving.stl"):
            with self.subTest(asset=asset):
                manifest_text = single_case_manifest(moving_file=asset)
                completed, receipt = self.run_receipt(manifest_text)
                self.assert_rejected(
                    completed,
                    receipt,
                    "private acceptance manifest has an unsafe asset path; no receipt was written",
                )

    @unittest.skipUnless(os.name == "posix", "symlinks require POSIX")
    def test_symlink_asset_is_rejected(self):
        manifest_text = single_case_manifest(moving_file="linked.stl")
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

    @unittest.skipUnless(os.name == "posix", "symlink test requires POSIX")
    def test_asset_symlink_is_rejected(self):
        manifest_text = single_case_manifest()
        completed, receipt = self.run_receipt(
            manifest_text,
            assets={"fixed.stl": "b"},
            symlinks={"moving.stl": str(SCRIPT)},
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance asset is unavailable or uses a symlink; no receipt was written",
        )

    @unittest.skipUnless(os.name == "posix", "symlinks require POSIX")
    def test_symlink_directory_component_is_rejected(self):
        manifest_text = single_case_manifest(moving_file="linked/moving.stl")
        completed, receipt = self.run_receipt(
            manifest_text,
            assets={"real/moving.stl": "a", "fixed.stl": "b"},
            symlinks={"linked": "real"},
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance asset is unavailable or uses a symlink; no receipt was written",
        )

    def test_result_that_is_not_an_object_is_reported(self):
        completed, receipt = self.run_receipt(
            single_case_manifest(),
            result_text="[]",
            assets={"moving.stl": "a", "fixed.stl": "b"},
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance result is invalid; no receipt was written",
        )

    def test_missing_result_file_is_reported(self):
        manifest_text = (
            '{"schema_version": 1, "cases": [{"id": "case_0123456789ab", '
            '"moving": {"file": "moving.stl", "scale_to_mm": 1.0}, '
            '"fixed": {"file": "fixed.stl", "scale_to_mm": 1.0}, '
            '"expectation": {"type": "not_verified", "maximum_confidence": "probable", '
            '"required_reason": "close_rival"}}]}'
        )
        completed, receipt = self.run_receipt(
            manifest_text,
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

    def test_tampered_result_metadata_is_rejected(self):
        for result_updates, message in (
            (
                {"manifest_sha256": "0" * 64},
                "private acceptance manifest changed during execution; no receipt was written",
            ),
            (
                {"corpus_sha256": "0" * 64},
                "private acceptance corpus changed during execution; no receipt was written",
            ),
            (
                {"all_passed": False},
                "private acceptance result is incomplete or failed; no receipt was written",
            ),
            (
                {"cases": []},
                "private acceptance cases are missing, duplicated, or out of order; "
                "no receipt was written",
            ),
        ):
            with self.subTest(result_updates=result_updates):
                completed, receipt = self.run_valid_receipt(
                    ReceiptOverrides(result_updates=result_updates)
                )
                self.assert_rejected(completed, receipt, message)

    def test_candidate_evidence_with_an_unknown_field_is_rejected(self):
        completed, receipt = self.run_valid_receipt(
            ReceiptOverrides(candidate_updates={"note": float("nan")})
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance candidate evidence is malformed; no receipt was written",
        )

    def test_non_finite_counter_is_rejected(self):
        completed, receipt = self.run_valid_receipt(
            ReceiptOverrides(observed_updates={"examined_poses": float("nan")})
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance contains an invalid counter; no receipt was written",
        )

    def test_non_integer_schema_version_is_rejected(self):
        with self.subTest(source="manifest"):
            completed, receipt = self.run_valid_receipt(
                ReceiptOverrides(manifest_schema_version=True)
            )
            self.assert_rejected(
                completed,
                receipt,
                "private acceptance manifest schema is invalid; no receipt was written",
            )
        with self.subTest(source="result"):
            completed, receipt = self.run_valid_receipt(
                ReceiptOverrides(result_schema_version=True)
            )
            self.assert_rejected(
                completed,
                receipt,
                "private acceptance result is invalid; no receipt was written",
            )

    def test_numeric_result_that_overflows_a_float_is_rejected(self):
        completed, receipt = self.run_valid_receipt(
            ReceiptOverrides(observed_updates={"rms_mm": 10**400})
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance contains a non-finite result; no receipt was written",
        )

    def test_malformed_pose_expectation_is_rejected_cleanly(self):
        base = pose_expectation()
        observed = pose_observed()
        malformed = {
            "non_object_expectation": "pose",
            "string_transform_tolerance": {**base, "transform_tolerance": "strict"},
            "string_quality": {**base, "quality": "strict"},
            "string_rotation_deg": {
                **base,
                "transform_tolerance": {"rotation_deg": "5", "translation_mm": 5.0},
            },
            "list_minimum_confidence": {
                **base,
                "quality": {**base["quality"], "minimum_confidence": ["weak"]},
            },
        }
        for name, expectation in malformed.items():
            with self.subTest(expectation=name):
                completed, receipt = self.run_valid_receipt(
                    ReceiptOverrides(expectation=expectation, observed_updates=observed)
                )
                self.assert_rejected(
                    completed,
                    receipt,
                    "private acceptance manifest schema is invalid; no receipt was written",
                )

    def test_invalid_minimum_confidence_is_rejected_as_an_invalid_manifest(self):
        base = pose_expectation()
        observed = pose_observed()
        unknown = {
            **base,
            "quality": {**base["quality"], "minimum_confidence": "strongest"},
        }
        missing = {
            **base,
            "quality": {
                key: value for key, value in base["quality"].items() if key != "minimum_confidence"
            },
        }
        for name, expectation in (("unknown", unknown), ("missing", missing)):
            with self.subTest(expectation=name):
                completed, receipt = self.run_valid_receipt(
                    ReceiptOverrides(expectation=expectation, observed_updates=observed)
                )
                self.assert_rejected(
                    completed,
                    receipt,
                    "private acceptance manifest schema is invalid; no receipt was written",
                )

    def test_pose_result_within_all_bounds_writes_a_receipt(self):
        completed, receipt = self.run_valid_receipt(
            ReceiptOverrides(
                expectation=pose_expectation(),
                observed_updates=pose_observed(),
            )
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertTrue(receipt.exists())
        self.assertEqual(
            json.loads(receipt.read_text(encoding="utf-8"))["verdict"],
            "passed",
        )

    def test_pose_result_over_p95_bound_is_rejected(self):
        completed, receipt = self.run_valid_receipt(
            ReceiptOverrides(
                expectation=pose_expectation(),
                observed_updates={**pose_observed(), "p95_mm": 1.1},
            )
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance pose result no longer satisfies its manifest; "
            "no receipt was written",
        )

    def test_manifest_cannot_require_a_result_only_reason(self):
        completed, receipt = self.run_valid_receipt(
            ReceiptOverrides(
                expectation={
                    "type": "not_verified",
                    "maximum_confidence": "probable",
                    "required_reason": "budget_exhausted",
                },
                candidate_updates={"reasons": ["budget_exhausted"]},
                observed_updates={"reasons": ["budget_exhausted"]},
            )
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance manifest schema is invalid; no receipt was written",
        )

    def test_not_verified_verified_candidate_is_rejected(self):
        completed, receipt = self.run_valid_receipt(
            ReceiptOverrides(
                candidate_updates={"confidence": "verified"},
                observed_updates={"confidence": "verified"},
            )
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance rejection result does not meet the all-candidate "
            "confidence cap; no receipt was written",
        )

    def test_not_verified_missing_required_reason_is_rejected(self):
        completed, receipt = self.run_valid_receipt(
            ReceiptOverrides(
                expectation={
                    "type": "not_verified",
                    "maximum_confidence": "probable",
                    "required_reason": "insufficient_support",
                }
            )
        )
        self.assert_rejected(
            completed,
            receipt,
            "private acceptance rejection reason is missing; no receipt was written",
        )

    @unittest.skipUnless(os.name == "posix", "symlinks require POSIX")
    def test_existing_receipt_path_is_not_overwritten(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        regular_receipt = root / "existing.json"
        regular_receipt.write_bytes(b"existing receipt")
        symlink_receipt = root / "linked.json"
        os.symlink(str(root / "sentinel.json"), symlink_receipt)
        for receipt_path in (regular_receipt, symlink_receipt):
            with self.subTest(receipt=receipt_path.name):
                completed, _ = self.run_valid_receipt(ReceiptOverrides(receipt_path=receipt_path))
                self.assertEqual(completed.returncode, 1)
                self.assertIn(
                    "private acceptance receipt path already exists; no receipt was written",
                    completed.stderr,
                )
                self.assertNotIn("Traceback", completed.stderr)
                self.assertEqual(regular_receipt.read_bytes(), b"existing receipt")
                self.assertFalse((root / "sentinel.json").exists())


if __name__ == "__main__":
    unittest.main()
