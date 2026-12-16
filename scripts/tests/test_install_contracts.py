from pathlib import Path
import re
import unittest

from icon_sizes import (
    BUILD_DEB,
    CHECK_DEB,
    GENERATOR,
    ICONS,
    EXPECTED_SIZES as EXPECTED_ICON_SIZES,
    generator_sizes as generator_icon_sizes,
    shell_icon_sizes,
)

ROOT = Path(__file__).resolve().parents[2]
COLLECTOR = (
    ROOT / "install" / "diagnostics" / "Collect-PreviewDiagnostics.ps1"
)
INSTALLER = ROOT / "install" / "occluview.wxs"
REGISTRATION = ROOT / "install" / "occluview-shell-registration.reg"


def powershell_value(text: str, name: str) -> str:
    match = re.search(rf'^\${name} = "([^"]+)"', text, re.MULTILINE)
    if match is None:
        raise AssertionError(f"Collect-PreviewDiagnostics.ps1 does not declare ${name}")
    return match.group(1)


def powershell_extensions(text: str) -> set[str]:
    match = re.search(r"^\$extensions = @\(([^)]*)\)", text, re.MULTILINE)
    if match is None:
        raise AssertionError("Collect-PreviewDiagnostics.ps1 does not declare $extensions")
    return set(re.findall(r'"([^"]+)"', match.group(1)))


def wxs_define(text: str, name: str) -> str:
    match = re.search(rf'<\?define {name} = "([^"]+)" \?>', text)
    if match is None:
        raise AssertionError(f"occluview.wxs does not define {name}")
    return match.group(1)


def wxs_association_extensions(text: str) -> set[str]:
    return set(
        re.findall(
            r"SystemFileAssociations\\(\.[^\\]+)\\ShellEx",
            text,
        )
    )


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
    def test_missing_declaration_message_states_absence(self):
        with self.assertRaisesRegex(AssertionError, "does not declare"):
            powershell_value("", "thumbnailClsid")
        with self.assertRaisesRegex(AssertionError, "does not declare"):
            powershell_extensions("")
        with self.assertRaisesRegex(AssertionError, "does not define"):
            wxs_define("", "ShellClsid")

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

    def test_registration_file_matches_installer(self):
        installer = INSTALLER.read_text(encoding="utf-8")
        registration = REGISTRATION.read_text(encoding="utf-8")
        sections = set(
            re.findall(r"^\[([^\]]+)\]$", registration, re.MULTILINE)
        )
        for define in ("ShellClsid", "PreviewClsid"):
            clsid = wxs_define(installer, define)
            with self.subTest(define=define):
                self.assertIn(f"HKEY_CLASSES_ROOT\\CLSID\\{clsid}", sections)
                self.assertIn(
                    f"HKEY_CLASSES_ROOT\\CLSID\\{clsid}\\InprocServer32",
                    sections,
                )
        for define in ("ThumbnailProviderCategory", "PreviewHandlerCategory"):
            with self.subTest(define=define):
                self.assertIn(wxs_define(installer, define), registration)
        self.assertIn(wxs_define(installer, "PrevhostAppId"), registration)
        extensions = wxs_association_extensions(installer)
        registration_extensions = set(
            re.findall(
                r"SystemFileAssociations\\(\.[^\\]+)\\ShellEx",
                registration,
            )
        )
        self.assertEqual(registration_extensions, extensions)
        for extension in sorted(extensions):
            with self.subTest(extension=extension):
                self.assertIn(
                    f"HKEY_CLASSES_ROOT\\SystemFileAssociations\\{extension}\\shell\\OccluView.Edit",
                    sections,
                )
                self.assertIn(
                    f"HKEY_CLASSES_ROOT\\SystemFileAssociations\\{extension}\\shell\\OccluView.Edit\\command",
                    sections,
                )
        self.assertEqual(
            registration.count('@="Edit in OccluView"'), len(extensions)
        )
        self.assertEqual(
            registration.count('"Icon"="<APP_EXE_PATH>"'), len(extensions)
        )

    def test_check_deb_requires_exact_exec_lines(self):
        script = (ROOT / "install" / "linux" / "check-deb.sh").read_text(
            encoding="utf-8"
        )
        self.assertIn(
            'grep -Fxq "Exec=occluview %F" '
            '"$root/usr/share/applications/ai.occlutrace.OccluView.desktop" >/dev/null',
            script,
        )
        self.assertIn(
            'grep -Fxq "Exec=occluview-cli thumbnail %i -o %o --size %s" '
            '"$root/usr/share/thumbnailers/ai.occlutrace.OccluView.thumbnailer" >/dev/null',
            script,
        )
        self.assertNotIn('grep -F "Exec=', script)

    def test_build_msi_join_path_lines_use_single_separators(self):
        script = ROOT / "install" / "build-msi.ps1"
        join_path_lines = [
            (number, line)
            for number, line in enumerate(
                script.read_text(encoding="utf-8").splitlines(), start=1
            )
            if "Join-Path" in line
        ]
        self.assertTrue(join_path_lines)
        for number, line in join_path_lines:
            with self.subTest(line=number):
                self.assertNotIn("\\\\", line)

    def test_build_msi_cargo_commands_pass_manifest_path(self):
        script = ROOT / "install" / "build-msi.ps1"
        script_text = script.read_text(encoding="utf-8")
        lines = script_text.splitlines()

        def array_block(variable: str) -> str:
            start = next(
                index
                for index, line in enumerate(lines)
                if line.strip() == f"${variable} = @("
            )
            end = next(
                index
                for index in range(start + 1, len(lines))
                if lines[index].strip() == ")"
            )
            return "\n".join(lines[start : end + 1])

        manifest_argument = '"--manifest-path", $cargoToml'
        self.assertEqual(script_text.count(manifest_argument), 2)
        self.assertEqual(array_block("cargoArgs").count(manifest_argument), 1)
        self.assertEqual(array_block("shellCargoArgs").count(manifest_argument), 1)
        self.assertIn(
            "& cargo clean -p manifold-csg-sys --manifest-path $cargoToml",
            [line.strip() for line in lines],
        )


if __name__ == "__main__":
    unittest.main()
