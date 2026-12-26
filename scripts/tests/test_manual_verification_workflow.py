import re
import unittest
from pathlib import Path

from workflow_steps import USES

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "manual-verification.yml"

JOB_HEADER = re.compile(r"^  ([A-Za-z0-9_-]+):\s*$")
STEP_START = re.compile(r"^      - ", re.MULTILINE)
RUN = re.compile(r"^(\s*)(?:-\s*)?run:\s*(.*)$")
COMPONENTS = re.compile(r"^\s*components:\s*(.+?)\s*$", re.MULTILINE)


def parse_jobs(workflow: str) -> dict[str, str]:
    lines = workflow.splitlines()
    try:
        start = lines.index("jobs:") + 1
    except ValueError as error:
        raise AssertionError("workflow has no jobs section") from error
    jobs: dict[str, list[str]] = {}
    current = None
    for line in lines[start:]:
        if line and not line.startswith(" "):
            break
        header = JOB_HEADER.match(line)
        if header:
            current = header.group(1)
            jobs[current] = []
        elif current is not None:
            jobs[current].append(line)
    return {name: "\n".join(body) for name, body in jobs.items()}


def parse_steps(job: str) -> list[str]:
    starts = [match.start() for match in STEP_START.finditer(job)]
    if not starts:
        return []
    ends = [*starts[1:], len(job)]
    return [job[start:end] for start, end in zip(starts, ends, strict=True)]


def step_run(step: str) -> str:
    lines = step.splitlines()
    for index, line in enumerate(lines):
        match = RUN.match(line)
        if match is None:
            continue
        indent = len(match.group(1))
        value = match.group(2).strip()
        if value not in ("|", ">", "|-", ">-"):
            return value
        body = []
        for following in lines[index + 1 :]:
            if following.strip() and len(following) - len(following.lstrip()) <= indent:
                break
            body.append(following)
        return "\n".join(body)
    return ""


def step_uses(step: str) -> str:
    match = USES.search(step)
    return "" if match is None else match.group(1)


def step_components(step: str) -> list[str]:
    components = []
    for match in COMPONENTS.finditer(step):
        value = match.group(1).split("#", 1)[0].strip().strip("\"'")
        components.extend(part for part in re.split(r"[,\s]+", value) if part)
    return components


class ManualVerificationWorkflowTests(unittest.TestCase):
    def test_clippy_jobs_install_clippy_component(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        clippy_jobs = {
            name: job
            for name, job in parse_jobs(workflow).items()
            if any("cargo clippy" in step_run(step) for step in parse_steps(job))
        }
        self.assertTrue(clippy_jobs)
        for name, job in clippy_jobs.items():
            with self.subTest(job=name):
                toolchains = [
                    step
                    for step in parse_steps(job)
                    if step_uses(step).startswith("dtolnay/rust-toolchain@")
                ]
                self.assertTrue(toolchains)
                for step in toolchains:
                    self.assertIn("clippy", step_components(step))

    def test_the_installer_that_ships_is_built_and_exercised(self):
        # A release MSI takes its shell DLL from the pinned revision, so testing the
        # diagnostic build alone never loads the DLL users get.
        workflow = WORKFLOW.read_text(encoding="utf-8")
        steps = parse_steps(parse_jobs(workflow)["windows-preview-package"])
        commands = "\n".join(step_run(step) for step in steps)
        self.assertIn("build-msi.ps1 -Configuration release", commands)
        tested = r"test-msi-lifecycle\.ps1 -MsiPath \$release\.FullName(?! -Diag)"
        self.assertRegex(commands, tested)


if __name__ == "__main__":
    unittest.main()
