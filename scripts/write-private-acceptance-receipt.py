#!/usr/bin/env python3
"""Validate the target's structured output and write a path-free receipt.

Inputs: ``PRIVATE_MANIFEST`` and ``PRIVATE_CORPUS`` (validated) name the manifest
and corpus root, ``PRIVATE_RESULT`` the target's results file, ``PRIVATE_RECEIPT``
the output path, and ``PRIVATE_STARTED``, ``PRIVATE_FINISHED``, ``PRIVATE_REVISION``,
``PRIVATE_TREE``, ``PRIVATE_RUSTC``, ``PRIVATE_CARGO``, ``PRIVATE_PROFILE`` and
``PRIVATE_FEATURES`` run facts.
The receipt is written only when every manifest, corpus and result check passes.
"""

from __future__ import annotations

import hashlib
import json
import math
import os
import pathlib
import re
import stat
import tempfile
from typing import Protocol

CONFIDENCE_RANK = {"weak": 0, "ambiguous": 1, "probable": 2, "verified": 3}
KNOWN_REASONS = {
    "insufficient_support",
    "unobservable_motion",
    "close_rival",
    "policy_conflict",
    "suspected_units_or_deformation",
    "missing_normals",
    "unvalidated_input",
    "budget_exhausted",
    "invalid_seed",
    "landmark_rejected",
    "uniqueness_not_established",
    "invalid_topology",
}
MANIFEST_REASONS = KNOWN_REASONS - {
    "unvalidated_input",
    "budget_exhausted",
    "invalid_seed",
    "landmark_rejected",
}
NUMERIC_FIELDS = (
    "rotation_error_deg",
    "translation_error_mm",
    "maximum_control_landmark_error_mm",
    "overlap_smaller",
    "rms_mm",
    "p95_mm",
    "elapsed_ms",
)
MAX_FAMILY = 255
MAX_PROPOSAL = 0xFFFFFFFF


class Digest(Protocol):
    def update(self, data: bytes, /) -> None: ...


manifest_path = pathlib.Path(os.environ["PRIVATE_MANIFEST"])
try:
    corpus_root = pathlib.Path(os.environ["PRIVATE_CORPUS"]).resolve(strict=True)
except (OSError, RuntimeError):
    raise SystemExit(
        "private acceptance corpus changed during receipt validation; no receipt was written"
    ) from None
try:
    manifest_bytes = manifest_path.read_bytes()
except OSError:
    raise SystemExit(
        "private acceptance manifest changed during receipt validation; no receipt was written"
    ) from None
manifest_sha = hashlib.sha256(manifest_bytes).digest()
try:
    manifest = json.loads(manifest_bytes)
except ValueError:
    raise SystemExit(
        "private acceptance manifest schema is invalid; no receipt was written"
    ) from None
if (
    not isinstance(manifest, dict)
    or type(manifest.get("schema_version")) is not int
    or manifest.get("schema_version") != 1
    or not isinstance(manifest.get("cases"), list)
):
    raise SystemExit("private acceptance manifest schema is invalid; no receipt was written")
cases = manifest["cases"]
if not cases:
    raise SystemExit("private acceptance manifest has no cases; no receipt was written")
if any(not isinstance(case, dict) for case in cases):
    raise SystemExit("private acceptance manifest schema is invalid; no receipt was written")
for case in cases:
    if not all(isinstance(case.get(role), dict) for role in ("moving", "fixed")):
        raise SystemExit(
            "private acceptance manifest has an invalid asset path; no receipt was written"
        )

case_ids = [case.get("id") for case in cases]
if any(
    not isinstance(case_id, str) or not re.fullmatch(r"case_[0-9a-f]{12}", case_id)
    for case_id in case_ids
):
    raise SystemExit(
        "private acceptance manifest contains an invalid case ID; no receipt was written"
    )
if len(set(case_ids)) != len(case_ids):
    raise SystemExit(
        "private acceptance manifest contains duplicate case IDs; no receipt was written"
    )


def update_field(digest: Digest, value: bytes) -> None:
    digest.update(len(value).to_bytes(8, "big"))
    digest.update(value)


def manifest_bound(container: dict[str, object], key: str, default: int | float) -> int | float:
    value = container.get(key, default)
    if type(value) is int:
        numeric: int | float = value
    elif type(value) is float:
        numeric = value
    else:
        raise SystemExit("private acceptance manifest schema is invalid; no receipt was written")
    try:
        finite = math.isfinite(numeric)
    except OverflowError:
        finite = False
    if not finite:
        raise SystemExit("private acceptance manifest schema is invalid; no receipt was written")
    return numeric


def resolve_asset(relative: pathlib.PurePosixPath) -> tuple[pathlib.Path, pathlib.Path]:
    candidate = corpus_root
    try:
        for component in relative.parts:
            candidate = candidate / component
            if stat.S_ISLNK(candidate.lstat().st_mode):
                raise ValueError
        resolved = candidate.resolve(strict=True)
        resolved.relative_to(corpus_root)
        if not resolved.is_file():
            raise ValueError
        return candidate, resolved
    except (OSError, RuntimeError, ValueError):
        raise SystemExit(
            "private acceptance asset is unavailable or uses a symlink; no receipt was written"
        ) from None


def hash_checked_asset(relative: pathlib.PurePosixPath) -> bytes:
    candidate, resolved = resolve_asset(relative)
    try:
        before = resolved.stat()
        digest = hashlib.sha256()
        read_size = 0
        with resolved.open("rb") as stream:
            while chunk := stream.read(1024 * 1024):
                read_size += len(chunk)
                if read_size > before.st_size:
                    raise OSError("asset grew during receipt validation")
                digest.update(chunk)
        candidate_after, resolved_after = resolve_asset(relative)
        after = resolved_after.stat()
    except (OSError, RuntimeError):
        raise SystemExit(
            "private acceptance asset changed during receipt validation; no receipt was written"
        ) from None
    before_identity = (before.st_dev, before.st_ino, before.st_size, before.st_mtime_ns)
    after_identity = (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns)
    if (
        candidate_after != candidate
        or resolved_after != resolved
        or before_identity != after_identity
        or read_size != before.st_size
    ):
        raise SystemExit(
            "private acceptance asset changed during receipt validation; no receipt was written"
        )
    return digest.digest()


def write_receipt(path: pathlib.Path, text: str) -> None:
    try:
        descriptor, temporary = tempfile.mkstemp(prefix=f".{path.name}.", dir=path.parent)
    except OSError:
        raise SystemExit(
            "private acceptance receipt path is unavailable; no receipt was written"
        ) from None
    try:
        with os.fdopen(descriptor, "w", encoding="utf-8") as stream:
            stream.write(text)
        try:
            os.link(temporary, path)
        except FileExistsError:
            raise SystemExit(
                "private acceptance receipt path already exists; no receipt was written"
            ) from None
        except OSError:
            raise SystemExit(
                "private acceptance receipt path is unavailable; no receipt was written"
            ) from None
    finally:
        os.unlink(temporary)


corpus_digest = hashlib.sha256()
update_field(corpus_digest, b"occluview-private-acceptance-corpus-v1")
update_field(corpus_digest, manifest_sha)
for case in cases:
    case_id = case["id"]
    for role in ("moving", "fixed"):
        asset = case[role]
        if not isinstance(asset.get("file"), str):
            raise SystemExit(
                "private acceptance manifest has an invalid asset path; no receipt was written"
            )
        relative = pathlib.PurePosixPath(asset["file"])
        parts = asset["file"].split("/")
        if relative.is_absolute() or not parts or any(part in ("", ".", "..") for part in parts):
            raise SystemExit(
                "private acceptance manifest has an unsafe asset path; no receipt was written"
            )
        if "\\" in asset["file"] or ":" in asset["file"]:
            raise SystemExit(
                "private acceptance manifest has an unsafe asset path; no receipt was written"
            )
        file_sha = hash_checked_asset(relative)
        update_field(corpus_digest, case_id.encode("utf-8"))
        update_field(corpus_digest, asset["file"].encode("utf-8"))
        update_field(corpus_digest, file_sha)

try:
    result = json.loads(pathlib.Path(os.environ["PRIVATE_RESULT"]).read_bytes())
except (OSError, ValueError):
    raise SystemExit("private acceptance result is invalid; no receipt was written") from None
if not isinstance(result, dict):
    raise SystemExit("private acceptance result is invalid; no receipt was written")
if type(result.get("schema_version")) is not int or result.get("schema_version") != 1:
    raise SystemExit("private acceptance result is invalid; no receipt was written")
if result.get("all_passed") is not True:
    raise SystemExit("private acceptance result is incomplete or failed; no receipt was written")
if result.get("manifest_sha256") != manifest_sha.hex():
    raise SystemExit("private acceptance manifest changed during execution; no receipt was written")
if result.get("corpus_sha256") != corpus_digest.hexdigest():
    raise SystemExit("private acceptance corpus changed during execution; no receipt was written")
actual = result.get("cases")
if (
    not isinstance(actual, list)
    or any(not isinstance(item, dict) for item in actual)
    or [item.get("case_id") for item in actual] != case_ids
):
    raise SystemExit(
        "private acceptance cases are missing, duplicated, or out of order; no receipt was written"
    )

receipt_cases = []
for planned, observed in zip(cases, actual, strict=True):
    if (
        observed.get("passed") is not True
        or observed.get("completion") != "complete"
        or observed.get("input_check_complete") is not True
    ):
        raise SystemExit("private acceptance contains an incomplete case; no receipt was written")
    confidence = observed.get("confidence")
    if not isinstance(confidence, str) or confidence not in CONFIDENCE_RANK:
        raise SystemExit(
            "private acceptance contains an unknown confidence; no receipt was written"
        )
    candidates = observed.get("candidate_evidence")
    if not isinstance(candidates, list) or not candidates:
        raise SystemExit("private acceptance candidate evidence is missing; no receipt was written")
    for candidate in candidates:
        if not isinstance(candidate, dict):
            raise SystemExit(
                "private acceptance candidate evidence is malformed; no receipt was written"
            )
        if (
            type(candidate.get("family")) is not int
            or not 0 <= candidate["family"] <= MAX_FAMILY
            or type(candidate.get("proposal")) is not int
            or not 0 <= candidate["proposal"] <= MAX_PROPOSAL
            or not isinstance(candidate.get("confidence"), str)
            or candidate["confidence"] not in CONFIDENCE_RANK
            or not isinstance(candidate.get("reasons"), list)
            or any(
                not isinstance(reason, str) or reason not in KNOWN_REASONS
                for reason in candidate["reasons"]
            )
        ):
            raise SystemExit(
                "private acceptance candidate evidence is malformed; no receipt was written"
            )
        if set(candidate) != {"family", "proposal", "confidence", "reasons"}:
            raise SystemExit(
                "private acceptance candidate evidence is malformed; no receipt was written"
            )
    selected = candidates[0]
    if (
        type(observed.get("candidate_family")) is not int
        or type(observed.get("candidate_proposal")) is not int
        or observed["candidate_family"] != selected["family"]
        or observed["candidate_proposal"] != selected["proposal"]
        or confidence != selected["confidence"]
        or observed.get("reasons") != selected["reasons"]
    ):
        raise SystemExit(
            "private acceptance selected candidate does not match its evidence; "
            "no receipt was written"
        )
    for field in NUMERIC_FIELDS:
        value = observed.get(field)
        if value is None:
            continue
        if type(value) not in (int, float):
            raise SystemExit(
                "private acceptance contains a non-finite result; no receipt was written"
            )
        try:
            finite = math.isfinite(value)
        except OverflowError:
            finite = False
        if not finite:
            raise SystemExit(
                "private acceptance contains a non-finite result; no receipt was written"
            )
    expectation = planned.get("expectation", {})
    if not isinstance(expectation, dict):
        raise SystemExit("private acceptance manifest schema is invalid; no receipt was written")
    kind = expectation.get("type")
    if kind == "pose":
        tolerance = expectation.get("transform_tolerance", {})
        quality = expectation.get("quality", {})
        if not isinstance(tolerance, dict) or not isinstance(quality, dict):
            raise SystemExit(
                "private acceptance manifest schema is invalid; no receipt was written"
            )
        minimum_confidence = quality.get("minimum_confidence")
        if not isinstance(minimum_confidence, str) or minimum_confidence not in CONFIDENCE_RANK:
            raise SystemExit(
                "private acceptance manifest schema is invalid; no receipt was written"
            )
        checks = (
            observed.get("rotation_error_deg") is not None
            and observed["rotation_error_deg"] <= manifest_bound(tolerance, "rotation_deg", -1)
            and observed.get("translation_error_mm") is not None
            and observed["translation_error_mm"] <= manifest_bound(tolerance, "translation_mm", -1)
            and observed.get("maximum_control_landmark_error_mm") is not None
            and observed["maximum_control_landmark_error_mm"]
            <= manifest_bound(expectation, "maximum_control_landmark_error_mm", -1)
            and observed.get("overlap_smaller") is not None
            and observed["overlap_smaller"] >= manifest_bound(quality, "minimum_overlap_smaller", 2)
            and observed.get("rms_mm") is not None
            and observed["rms_mm"] <= manifest_bound(quality, "maximum_rms_mm", -1)
            and observed.get("p95_mm") is not None
            and observed["p95_mm"] <= manifest_bound(quality, "maximum_p95_mm", -1)
            and CONFIDENCE_RANK[confidence] >= CONFIDENCE_RANK.get(minimum_confidence, 99)
        )
        if not checks:
            raise SystemExit(
                "private acceptance pose result no longer satisfies its manifest; "
                "no receipt was written"
            )
    elif kind == "not_verified":
        maximum = expectation.get("maximum_confidence")
        required_reason = expectation.get("required_reason")
        if (
            not isinstance(maximum, str)
            or maximum not in CONFIDENCE_RANK
            or maximum == "verified"
            or any(
                CONFIDENCE_RANK[candidate["confidence"]] > CONFIDENCE_RANK[maximum]
                for candidate in candidates
            )
        ):
            raise SystemExit(
                "private acceptance rejection result does not meet the all-candidate "
                "confidence cap; no receipt was written"
            )
        if not isinstance(required_reason, str) or required_reason not in MANIFEST_REASONS:
            raise SystemExit(
                "private acceptance manifest schema is invalid; no receipt was written"
            )
        if required_reason not in selected["reasons"]:
            raise SystemExit(
                "private acceptance rejection reason is missing; no receipt was written"
            )
    else:
        raise SystemExit(
            "private acceptance manifest has an unknown expectation; no receipt was written"
        )
    for field in ("examined_poses", "iterations"):
        value = observed.get(field)
        if value is not None and (type(value) is not int or value < 0):
            raise SystemExit(
                "private acceptance contains an invalid counter; no receipt was written"
            )
    receipt_cases.append(
        {
            "case_id": observed["case_id"],
            **{
                field: observed.get(field)
                for field in (
                    "completion",
                    "input_check_complete",
                    "confidence",
                    "reasons",
                    "candidate_family",
                    "candidate_proposal",
                    "candidate_evidence",
                    *NUMERIC_FIELDS,
                    "examined_poses",
                    "iterations",
                )
            },
        }
    )

tree_state, tree_digest = os.environ["PRIVATE_TREE"].split(" ", 1)
receipt = {
    "schema_version": 1,
    "kind": "occluview-private-align-acceptance",
    "generated_at_utc": os.environ["PRIVATE_FINISHED"],
    "started_at_utc": os.environ["PRIVATE_STARTED"],
    "source": {
        "git_sha": os.environ["PRIVATE_REVISION"],
        "worktree": tree_state,
        "worktree_diff_sha256": tree_digest,
        "worktree_diff_identity": "git-diff-and-untracked-v2",
    },
    "toolchain": {
        "rustc_version_verbose": os.environ["PRIVATE_RUSTC"],
        "cargo_version": os.environ["PRIVATE_CARGO"],
    },
    "build": {
        "profile": os.environ["PRIVATE_PROFILE"],
        "default_features": False,
        "features": os.environ["PRIVATE_FEATURES"].split(",")
        if os.environ["PRIVATE_FEATURES"]
        else [],
        "test_target": "private_acceptance::private_acceptance_manifest",
    },
    "manifest_sha256": manifest_sha.hex(),
    "corpus_content_sha256": corpus_digest.hexdigest(),
    "executed_case_ids": case_ids,
    "cases": receipt_cases,
    "verdict": "passed",
}
write_receipt(
    pathlib.Path(os.environ["PRIVATE_RECEIPT"]),
    json.dumps(receipt, indent=2, allow_nan=False) + "\n",
)
