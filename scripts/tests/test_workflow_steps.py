import unittest

from workflow_steps import step_body


class WorkflowStepTests(unittest.TestCase):
    def test_step_body_stops_at_unnamed_step_and_job_boundary(self):
        workflow = (
            "jobs:\n"
            "  first:\n"
            "    steps:\n"
            "      - name: target\n"
            "        run: echo target\n"
            "      - uses: actions/checkout@0123456789abcdef0123456789abcdef01234567\n"
            "  second:\n"
            "    steps:\n"
            "      - name: other\n"
            "        run: echo other\n"
        )
        body = step_body(workflow, "target")
        self.assertIn("run: echo target", body)
        self.assertNotIn("actions/checkout", body)
        self.assertNotIn("other", body)


if __name__ == "__main__":
    unittest.main()
