from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "package.yml"
STEP_PREFIX = "\n      - name: "


def step_body(workflow: str, name: str) -> str:
    start = workflow.index(STEP_PREFIX + name)
    end = workflow.find(STEP_PREFIX, start + 1)
    return workflow[start:] if end == -1 else workflow[start:end]


class PackageWorkflowTests(unittest.TestCase):
    def test_diagnostic_package_is_never_signed(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        certificate = step_body(workflow, "Prepare optional signing certificate")
        self.assertIn("if: inputs.windows_configuration != 'diagnostic'", certificate)
        build = step_body(workflow, "Build MSI")
        self.assertIn(
            '$signMode = if ($configuration -eq "diagnostic") '
            '{ "none" } else { "auto" }',
            build,
        )
        self.assertIn("SignMode = $signMode", build)

    def test_checksums_are_written_after_the_sbom(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        self.assertLess(
            workflow.index("Generate SBOM (Windows)"),
            workflow.index("Write Windows checksums"),
        )
        self.assertLess(
            workflow.index("Generate SBOM (Linux)"),
            workflow.index("Write Linux checksums"),
        )

    def test_release_notes_use_ascii_dashes(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        self.assertNotIn("\u2014", step_body(workflow, "Write release notes"))

    def test_verification_bundle_includes_shell_revision(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        bundle = step_body(workflow, "Bundle verification material")
        self.assertLess(
            bundle.index("occluview-shell-revision.json"),
            bundle.index("zip -q"),
        )

    def test_release_notes_name_the_shell_pin(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        notes = step_body(workflow, "Write release notes")
        self.assertIn("occluview-shell-revision.json", notes)
        self.assertIn("Explorer shell:", notes)


if __name__ == "__main__":
    unittest.main()
