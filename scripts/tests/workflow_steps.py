STEP_PREFIX = "\n      - name: "


def step_body(workflow: str, name: str) -> str:
    start = workflow.index(STEP_PREFIX + name)
    end = workflow.find(STEP_PREFIX, start + 1)
    return workflow[start:] if end == -1 else workflow[start:end]
