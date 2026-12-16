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

    def test_commit_message_check_uses_the_pull_request_range(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        body = step_body(workflow, "check commit message policy")
        self.assertIn(
            "COMMIT_BASE_SHA: ${{ github.event.pull_request.base.sha }}", body
        )
        self.assertIn(
            "COMMIT_HEAD_SHA: ${{ github.event.pull_request.head.sha }}", body
        )


if __name__ == "__main__":
    unittest.main()
