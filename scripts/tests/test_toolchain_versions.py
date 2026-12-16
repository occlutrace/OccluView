import re
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github" / "workflows"
EXPECTED_MAJOR_MINOR = "1.98"
EXPECTED_CHANNEL = "1.98.0"
MIN_VERSION_PARTS = 2


def major_minor(version: str) -> str:
    parts = version.split(".")
    if len(parts) < MIN_VERSION_PARTS:
        raise AssertionError(f"not a version: {version}")
    return ".".join(parts[:MIN_VERSION_PARTS])


def workflow_toolchains() -> list[str]:
    values = []
    for workflow in sorted(WORKFLOWS.glob("*.yml")):
        text = workflow.read_text(encoding="utf-8")
        for match in re.finditer(r"^\s*toolchain:\s*(.+?)\s*$", text, re.MULTILINE):
            value = match.group(1).split("#", 1)[0].strip().strip("\"'")
            if value.startswith(("nightly", "${{", "[")):
                continue
            values.append(value)
    return values


class ToolchainVersionTests(unittest.TestCase):
    def test_declared_rust_versions_match(self):
        with (ROOT / "rust-toolchain.toml").open("rb") as handle:
            channel = tomllib.load(handle)["toolchain"]["channel"]
        with (ROOT / "Cargo.toml").open("rb") as handle:
            rust_version = tomllib.load(handle)["workspace"]["package"]["rust-version"]
        with (ROOT / "clippy.toml").open("rb") as handle:
            msrv = tomllib.load(handle)["msrv"]
        workflow_versions = workflow_toolchains()
        self.assertEqual(channel, EXPECTED_CHANNEL)
        self.assertTrue(workflow_versions)
        for version in (channel, rust_version, msrv, *workflow_versions):
            with self.subTest(version=version):
                self.assertEqual(major_minor(version), EXPECTED_MAJOR_MINOR)
        for value in workflow_versions:
            with self.subTest(workflow_toolchain=value):
                self.assertEqual(value, channel)


if __name__ == "__main__":
    unittest.main()
