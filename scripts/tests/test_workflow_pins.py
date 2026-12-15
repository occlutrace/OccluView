from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github" / "workflows"
USES = re.compile(r"^\s*(?:-\s*)?uses:\s*(\S+)", re.MULTILINE)
PINNED = re.compile(r"^[^@\s]+@[0-9a-f]{40}$")


class WorkflowPinTests(unittest.TestCase):
    def test_every_workflow_action_is_pinned_to_a_full_commit_sha(self):
        uses = []
        for workflow in sorted(WORKFLOWS.glob("*.yml")):
            text = workflow.read_text(encoding="utf-8")
            for value in USES.findall(text):
                if value.startswith("./"):
                    continue
                uses.append((workflow.name, value))
        self.assertTrue(uses)
        for workflow_name, value in uses:
            with self.subTest(workflow=workflow_name, uses=value):
                self.assertRegex(value, PINNED)


if __name__ == "__main__":
    unittest.main()
