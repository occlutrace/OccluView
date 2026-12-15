from pathlib import Path
import unittest

from workflow_steps import step_body

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "checks.yml"


class ChecksWorkflowTests(unittest.TestCase):
    def test_cargo_doc_step_is_locked(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        self.assertIn(
            "cargo doc --workspace --no-deps --all-features --locked",
            step_body(workflow, "cargo doc (no warnings)"),
        )

    def test_cargo_doc_step_denies_warnings(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        self.assertIn(
            "RUSTDOCFLAGS: -D warnings",
            step_body(workflow, "cargo doc (no warnings)"),
        )


if __name__ == "__main__":
    unittest.main()
