from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[2]
GENERATOR = ROOT / "install" / "assets" / "gen-hicolor-icons.py"
BUILD_DEB = ROOT / "install" / "linux" / "build-deb.sh"
CHECK_DEB = ROOT / "install" / "linux" / "check-deb.sh"
ICONS = ROOT / "install" / "assets" / "icons" / "hicolor"
EXPECTED_SIZES = (16, 22, 24, 32, 48, 64, 128, 256, 512)


def generator_sizes() -> tuple[int, ...]:
    match = re.search(
        r"^SIZES = \(([^)]*)\)",
        GENERATOR.read_text(encoding="utf-8"),
        re.MULTILINE,
    )
    if match is None:
        raise AssertionError("gen-hicolor-icons.py declares SIZES")
    return tuple(int(value) for value in match.group(1).split(","))


def shell_icon_sizes(script: Path) -> tuple[int, ...]:
    match = re.search(
        r"for icon_size in ([^;]+); do",
        script.read_text(encoding="utf-8"),
    )
    if match is None:
        raise AssertionError(f"{script.name} iterates over icon_size")
    return tuple(int(value) for value in match.group(1).split())
