import os
import re
import shutil
import subprocess
import tempfile
import tomllib
import unittest
from pathlib import Path

from workflow_steps import step_body

ROOT = Path(__file__).resolve().parents[2]
FUZZ = ROOT / "fuzz"
WORKFLOW = ROOT / ".github" / "workflows" / "manual-verification.yml"
FUZZ_WORKFLOW = ROOT / ".github" / "workflows" / "fuzz.yml"


def step_script(body: str) -> str:
    """Extract a shell ``run: |`` script from one workflow step body."""
    lines = body.splitlines()
    for index, line in enumerate(lines):
        match = re.match(r"^(\s*)run:\s*\|\s*$", line)
        if match is None:
            continue
        indent = len(match.group(1))
        script = []
        for following in lines[index + 1 :]:
            if following.strip() and len(following) - len(following.lstrip()) <= indent:
                break
            script.append(following)
        indents = [len(line) - len(line.lstrip()) for line in script if line.strip()]
        if not indents:
            return ""
        strip = min(indents)
        return "\n".join(line[strip:] for line in script).strip() + "\n"
    raise AssertionError("workflow step has no block script")


def step_if(body: str) -> str:
    """Extract the ``if:`` expression from one workflow step body."""
    match = re.search(r"^\s*if:\s*(.+?)\s*$", body, re.MULTILINE)
    if match is None:
        raise AssertionError("workflow step has no condition")
    return match.group(1)


def condition_holds(expression: str, *, failed: bool, outputs: dict[str, str]) -> bool:
    """Evaluate the subset of workflow expressions the fuzz issue step uses."""
    for term in (part.strip() for part in expression.split("&&")):
        if term == "failure()":
            if not failed:
                return False
            continue
        match = re.fullmatch(r"steps\.crash\.outputs\.found\s*==\s*'([^']*)'", term)
        if match is None:
            raise AssertionError(f"unsupported condition term: {term}")
        if outputs.get("found") != match.group(1):
            return False
    return True


def run_crash_detection(workflow: str, root: Path, *, crash: bool) -> dict[str, str]:
    """Run the crash-detection step script in ``root`` and return its outputs."""
    script = step_script(step_body(workflow, "Detect fuzz crash artifacts"))
    artifacts = root / "fuzz" / "artifacts"
    if artifacts.exists():
        shutil.rmtree(artifacts)
    if crash:
        artifacts.mkdir(parents=True)
        (artifacts / "crash-0001").write_text("fuzz input", encoding="utf-8")
    else:
        artifacts.mkdir(parents=True)

    bin_dir = root / "bin"
    bin_dir.mkdir(exist_ok=True)
    gh = bin_dir / "gh"
    gh.write_text(
        '#!/usr/bin/env bash\necho "$@" >> "$GH_LOG"\nexit 0\n',
        encoding="utf-8",
    )
    gh.chmod(0o755)

    output_path = root / "github-output.txt"
    if output_path.exists():
        output_path.unlink()
    env = dict(os.environ)
    env["PATH"] = f"{bin_dir}:{env.get('PATH', '')}"
    env["GITHUB_OUTPUT"] = str(output_path)
    env["GH_LOG"] = str(root / "gh-calls.log")
    result = subprocess.run(
        ["bash", "-c", script],
        cwd=root,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        raise AssertionError(
            f"crash detection script failed ({result.returncode}): {result.stderr}"
        )
    return dict(
        line.split("=", 1)
        for line in output_path.read_text(encoding="utf-8").splitlines()
        if "=" in line
    )


class FuzzTargetTests(unittest.TestCase):
    def test_crash_issue_reports_only_when_a_crash_artifact_exists(self):
        workflow = FUZZ_WORKFLOW.read_text(encoding="utf-8")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            crashed = run_crash_detection(workflow, root, crash=True)
            clean = run_crash_detection(workflow, root, crash=False)
        self.assertEqual(
            crashed.get("found"),
            "true",
            "a file under fuzz/artifacts must be reported as a crash artifact",
        )
        self.assertEqual(
            clean.get("found"),
            "false",
            "an infrastructure failure with no artifact must not claim a crash",
        )

        issue_step = step_body(workflow, "Open or update fuzz crash issue")
        condition = step_if(issue_step)
        self.assertTrue(
            condition_holds(condition, failed=True, outputs=crashed),
            "a failed job with a crash artifact must open or update the crash issue",
        )
        self.assertFalse(
            condition_holds(condition, failed=True, outputs=clean),
            "a failed job with no crash artifact must not be reported as a crash",
        )
        self.assertFalse(
            condition_holds(condition, failed=False, outputs=crashed),
            "a passing job must not open the crash issue",
        )

    def test_fuzz_targets_have_parsers_seeds_and_ci_entries(self):
        manifest = tomllib.loads((FUZZ / "Cargo.toml").read_text(encoding="utf-8"))
        targets = manifest["bin"]
        names = {target["name"] for target in targets}
        for target in targets:
            path = FUZZ / target["path"]
            self.assertTrue(path.is_file(), path)
            seeds = FUZZ / "seeds" / target["name"]
            self.assertTrue(seeds.is_dir(), seeds)
            self.assertTrue(any(seeds.iterdir()), seeds)
        seed_directories = {path.name for path in (FUZZ / "seeds").iterdir() if path.is_dir()}
        self.assertEqual(names, seed_directories)
        workflow = WORKFLOW.read_text(encoding="utf-8")
        invocations = re.findall(r"\bscripts/run-fuzz\.sh\s+(\S+)", workflow)
        for name in names:
            self.assertIn(name, invocations)
        self.assertEqual(set(invocations), names)

    def test_run_fuzz_rejects_path_like_target(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scripts = root / "scripts"
            scripts.mkdir()
            shutil.copy(ROOT / "scripts" / "run-fuzz.sh", scripts / "run-fuzz.sh")
            (root / "fuzz" / "seeds" / "stl").mkdir(parents=True)
            bin_dir = root / "bin"
            bin_dir.mkdir()
            cargo = bin_dir / "cargo"
            cargo.write_text(
                '#!/usr/bin/env bash\ntouch "$(dirname "$0")/../cargo-ran"\n',
                encoding="utf-8",
            )
            cargo.chmod(0o755)
            env = dict(os.environ)
            env["PATH"] = f"{bin_dir}:{env.get('PATH', '')}"
            result = subprocess.run(
                ["bash", "scripts/run-fuzz.sh", "../seeds/stl", "60", "1024"],
                cwd=directory,
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            marker = root / "cargo-ran"
            self.assertEqual(result.returncode, 2, result.stderr)
            self.assertIn("invalid fuzz target name", result.stderr)
            self.assertFalse(marker.exists())

    def test_run_fuzz_rejects_non_numeric_limits(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scripts = root / "scripts"
            scripts.mkdir()
            shutil.copy(ROOT / "scripts" / "run-fuzz.sh", scripts / "run-fuzz.sh")
            (root / "fuzz" / "seeds" / "stl").mkdir(parents=True)
            bin_dir = root / "bin"
            bin_dir.mkdir()
            cargo = bin_dir / "cargo"
            cargo.write_text(
                '#!/usr/bin/env bash\ntouch "$(dirname "$0")/../cargo-ran"\n',
                encoding="utf-8",
            )
            cargo.chmod(0o755)
            env = dict(os.environ)
            env["PATH"] = f"{bin_dir}:{env.get('PATH', '')}"
            cases = (
                (["60s", "1024"], "invalid fuzz seconds"),
                (["60", "abc"], "invalid fuzz max-len"),
            )
            for limits, message in cases:
                with self.subTest(message=message):
                    result = subprocess.run(
                        ["bash", "scripts/run-fuzz.sh", "stl", *limits],
                        cwd=directory,
                        env=env,
                        capture_output=True,
                        text=True,
                        check=False,
                    )
                    marker = root / "cargo-ran"
                    self.assertEqual(result.returncode, 2, result.stderr)
                    self.assertIn(message, result.stderr)
                    self.assertFalse(marker.exists())


if __name__ == "__main__":
    unittest.main()
