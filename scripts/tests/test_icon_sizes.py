from pathlib import Path
import re
import struct
import unittest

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


class IconSizeTests(unittest.TestCase):
    def test_hicolor_sizes_match_deb_installs(self):
        sizes = (
            generator_sizes(),
            shell_icon_sizes(BUILD_DEB),
            shell_icon_sizes(CHECK_DEB),
        )
        for value in sizes:
            self.assertEqual(value, EXPECTED_SIZES)
        for size in EXPECTED_SIZES:
            png = ICONS / f"{size}x{size}" / "apps" / "occluview.png"
            data = png.read_bytes()
            self.assertEqual(data[:8], b"\x89PNG\r\n\x1a\n")
            self.assertEqual(data[12:16], b"IHDR")
            width, height = struct.unpack(">II", data[16:24])
            self.assertEqual((width, height), (size, size))


if __name__ == "__main__":
    unittest.main()
