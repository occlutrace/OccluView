import re

STEP_PREFIX = "\n      - name: "
USES = re.compile(r"^\s*(?:-\s*)?uses:\s*(\S+)", re.MULTILINE)
STEP_START = "\n      - "
JOB_START = "\n  "


def step_body(workflow: str, name: str) -> str:
    """Return the workflow text from the named step to the next step or end of file."""
    start = workflow.index(STEP_PREFIX + name)
    job = workflow.find(JOB_START, start + 1)
    while job != -1 and workflow.startswith(" ", job + len(JOB_START)):
        job = workflow.find(JOB_START, job + len(JOB_START))
    end = min(
        (
            position
            for position in (workflow.find(STEP_START, start + 1), job)
            if position != -1
        ),
        default=len(workflow),
    )
    return workflow[start:end]
