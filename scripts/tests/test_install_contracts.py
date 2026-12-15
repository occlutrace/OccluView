from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[2]
COLLECTOR = (
    ROOT / "install" / "diagnostics" / "Collect-PreviewDiagnostics.ps1"
)
INSTALLER = ROOT / "install" / "occluview.wxs"
GENERATOR = ROOT / "install" / "assets" / "gen-hicolor-icons.py"
BUILD_DEB = ROOT / "install" / "linux" / "build-deb.sh"
CHECK_DEB = ROOT / "install" / "linux" / "check-deb.sh"
ICONS = ROOT / "install" / "assets" / "icons" / "hicolor"
EXPECTED_ICON_SIZES = (16, 22, 24, 32, 48, 64, 128, 256, 512)


def powershell_value(text: str, name: str) -> str:
    match = re.search(rf'^\${name} = "([^"]+)"', text, re.MULTILINE)
    if match is None:
        raise AssertionError(f"Collect-PreviewDiagnostics.ps1 declares ${name}")
    return match.group(1)


def powershell_extensions(text: str) -> set[str]:
    match = re.search(r"^\$extensions = @\(([^)]*)\)", text, re.MULTILINE)
    if match is None:
        raise AssertionError("Collect-PreviewDiagnostics.ps1 declares $extensions")
    return set(re.findall(r'"([^"]+)"', match.group(1)))


def wxs_define(text: str, name: str) -> str:
    match = re.search(rf'<\?define {name} = "([^"]+)" \?>', text)
    if match is None:
        raise AssertionError(f"occluview.wxs defines {name}")
    return match.group(1)


def wxs_association_extensions(text: str) -> set[str]:
    return set(
        re.findall(
            r"SystemFileAssociations\\(\.[^\\]+)\\ShellEx",
            text,
        )
    )


def generator_icon_sizes() -> tuple[int, ...]:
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


def hicolor_icon_sizes() -> tuple[int, ...]:
    sizes = set()
    for path in ICONS.iterdir():
        if not path.is_dir():
            continue
        match = re.fullmatch(r"(\d+)x(\d+)", path.name)
        if match is None:
            continue
        width, height = (int(value) for value in match.groups())
        if width != height:
            raise AssertionError(f"non-square hicolor directory: {path.name}")
        sizes.add(width)
    return tuple(sorted(sizes))


class InstallContractTests(unittest.TestCase):
    def test_collector_registry_constants_match_installer(self):
        collector = COLLECTOR.read_text(encoding="utf-8")
        installer = INSTALLER.read_text(encoding="utf-8")
        pairs = {
            "thumbnailClsid": "ShellClsid",
            "previewClsid": "PreviewClsid",
            "thumbnailCategory": "ThumbnailProviderCategory",
            "previewCategory": "PreviewHandlerCategory",
        }
        for variable, define in pairs.items():
            with self.subTest(variable=variable):
                self.assertEqual(
                    powershell_value(collector, variable),
                    wxs_define(installer, define),
                )
        self.assertEqual(
            powershell_extensions(collector),
            wxs_association_extensions(installer),
        )

    def test_icon_sizes_match_install_scripts(self):
        hicolor = hicolor_icon_sizes()
        self.assertEqual(hicolor, EXPECTED_ICON_SIZES)
        script_sizes = {
            BUILD_DEB.name: shell_icon_sizes(BUILD_DEB),
            CHECK_DEB.name: shell_icon_sizes(CHECK_DEB),
            GENERATOR.name: generator_icon_sizes(),
        }
        for name, sizes in script_sizes.items():
            with self.subTest(script=name):
                self.assertEqual(sizes, hicolor)


if __name__ == "__main__":
    unittest.main()
