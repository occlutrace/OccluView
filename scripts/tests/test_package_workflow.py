import unittest
from pathlib import Path

from workflow_steps import step_body

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "package.yml"


class PackageWorkflowTests(unittest.TestCase):
    def test_diagnostic_package_is_never_signed(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        certificate = step_body(workflow, "Prepare optional signing certificate")
        self.assertIn("if: inputs.windows_configuration != 'diagnostic'", certificate)
        build = step_body(workflow, "Build MSI")
        self.assertIn(
            '$signMode = if ($configuration -eq "diagnostic") { "none" } else { "auto" }',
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
        # While the pin lags, the notes say that the shell fixes do not ship with this release.
        self.assertIn("commits_behind", notes)
        self.assertIn("ship in a later release, after verification in Explorer", notes)

    def test_signing_cleanup_removes_temporary_secret_files(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        windows = step_body(workflow, "Remove release signing certificate")
        self.assertIn('Join-Path $env:RUNNER_TEMP "occluview-signing.pfx"', windows)
        self.assertIn("Remove-Item", windows)
        macos = step_body(workflow, "Remove the signing keychain")
        for path in (
            "$RUNNER_TEMP/app.p12",
            "$RUNNER_TEMP/installer.p12",
            "$RUNNER_TEMP/notary.p8",
        ):
            with self.subTest(path=path):
                self.assertIn(path, macos)

    def test_diagnostic_run_never_publishes(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        publish = workflow[workflow.index("\n  publish:\n") :]
        self.assertIn("inputs.windows_configuration != 'diagnostic'", publish)

    def test_no_unused_actions_read_permission(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        self.assertNotIn("actions: read", workflow)
        publish = workflow[workflow.index("\n  publish:\n") :]
        self.assertIn("contents: write", publish)
        self.assertIn("id-token: write", publish)
        self.assertIn("attestations: write", publish)


if __name__ == "__main__":
    unittest.main()
