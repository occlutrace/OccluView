from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "checks.yml"
STEP_PREFIX = "\n      - name: "


def step_body(workflow: str, name: str) -> str:
    start = workflow.index(STEP_PREFIX + name)
    end = workflow.find(STEP_PREFIX, start + 1)
    return workflow[start:] if end == -1 else workflow[start:end]


class ChecksWorkflowTests(unittest.TestCase):
    def test_cargo_doc_step_is_locked(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        self.assertIn(
            "cargo doc --workspace --no-deps --all-features --locked",
            step_body(workflow, "cargo doc (no warnings)"),
        )


if __name__ == "__main__":
    unittest.main()
