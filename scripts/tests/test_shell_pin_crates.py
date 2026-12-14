"""Check that the shell pin lists the shell's workspace dependency closure."""

import json
import pathlib
import tomllib
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
SHELL_PIN = ROOT / "install" / "shell-pin.json"
CRATES = ROOT / "crates"


def load_manifests():
    """Return each workspace package's normal dependencies by package name."""
    manifests = {}
    for path in sorted(CRATES.glob("*/Cargo.toml")):
        manifest = tomllib.loads(path.read_text(encoding="utf-8"))
        names = set()
        tables = [manifest.get("dependencies", {})]
        tables += [
            target.get("dependencies", {})
            for target in manifest.get("target", {}).values()
        ]
        for table in tables:
            for key, spec in table.items():
                names.add(spec.get("package", key) if isinstance(spec, dict) else key)
        manifests[manifest["package"]["name"]] = names
    return manifests


def shell_dependency_closure(manifests):
    """Return workspace crates reachable from the shell by normal dependencies."""
    closure = set()
    pending = ["occluview-shell"]
    while pending:
        name = pending.pop()
        if name in closure:
            continue
        closure.add(name)
        pending.extend(manifests.get(name, set()) & set(manifests))
    return closure


class ShellPinCratesTests(unittest.TestCase):
    def test_shell_crates_match_the_shell_dependency_closure(self):
        pin = json.loads(SHELL_PIN.read_text(encoding="utf-8"))
        self.assertEqual(
            set(pin["shell_crates"]), shell_dependency_closure(load_manifests())
        )

    def test_shell_crates_lists_each_crate_once(self):
        pin = json.loads(SHELL_PIN.read_text(encoding="utf-8"))
        self.assertEqual(len(pin["shell_crates"]), len(set(pin["shell_crates"])))


if __name__ == "__main__":
    unittest.main()
