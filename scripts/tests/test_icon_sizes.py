import struct
import unittest

from icon_sizes import (
    BUILD_DEB,
    CHECK_DEB,
    EXPECTED_SIZES,
    ICONS,
    generator_sizes,
    shell_icon_sizes,
)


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
