#!/usr/bin/env python3
"""Upload, verify, and publish a signed release using its stable numeric ID.

The script works on a draft release for ``--tag``. With ``--assets-dir`` it
creates the draft when needed, replaces its assets with the given package set,
and uploads them. A published release is re-run only to add its missing macOS
packages: its Windows and Linux installers must be byte-identical to the rebuilt
ones and are kept, and the rest of its assets are replaced. It then re-downloads
every asset, checks the GitHub SHA-256 digest, verifies each package and
``latest.json`` with the minisign key compiled into the source commit, and checks
the update manifest against the files. It publishes the draft only when the asset
snapshot is unchanged.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import tempfile
from pathlib import Path
from typing import Any
from urllib.parse import urlencode

MACOS_PACKAGES = ("OccluView-macOS-AppleSilicon.dmg", "OccluView-macOS-AppleSilicon.pkg")

PLATFORM_PACKAGES = {
    "windows-x86_64": "OccluView-Windows-Setup.msi",
    "linux-x86_64": "OccluView-Linux.deb",
}

MACOS_PLATFORM = "macos-aarch64"
MACOS_PACKAGE = "OccluView-macOS-AppleSilicon.pkg"

# Suffix of an asset moved aside while its successor is uploaded.
PREVIOUS_SUFFIX = ".previous"
KEPT_INSTALLERS = (
    "OccluView-Windows-Setup.msi",
    "OccluView-Windows-Portable.zip",
    "OccluView-Linux.deb",
)


class ReleaseTarget:
    repo: str
    tag: str
    source_sha: str

    def __init__(self, repo: str, tag: str, source_sha: str) -> None:
        self.repo = repo
        self.tag = tag
        self.source_sha = source_sha


def api(repo: str, path: str, method: str = "GET", payload: object | None = None) -> Any:
    command = ["gh", "api", f"repos/{repo}/{path}", "--method", method]
    if payload is not None:
        command += ["--input", "-"]
    result = subprocess.run(
        command,
        input=json.dumps(payload) if payload is not None else None,
        text=True,
        capture_output=True,
        check=False,
    )
    if result.returncode != 0:
        raise SystemExit(
            result.stderr.strip() or f"gh api failed with exit code {result.returncode}."
        )
    return json.loads(result.stdout) if result.stdout.strip() else None


def find_release(repo: str, tag: str) -> dict[str, Any] | None:
    page = 1
    while releases := api(repo, f"releases?per_page=100&page={page}"):
        matches: list[dict[str, Any]] = [
            release for release in releases if release["tag_name"] == tag
        ]
        if len(matches) > 1:
            raise SystemExit("Multiple releases use the requested tag.")
        if matches:
            return matches[0]
        page += 1
    return None


def sha256(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def require(condition: object, message: str) -> None:
    if not condition:
        raise SystemExit(message)


def asset_path(folder: Path, name: str) -> Path:
    require(
        name == Path(name).name and "\\" not in name and name not in {"", ".", ".."},
        "Release asset name is not a file name.",
    )
    return folder / name


def signed_asset_names(primaries: list[str]) -> list[str]:
    names = ["latest.json", "latest.json.minisig"]
    for name in primaries:
        names.extend((name, name + ".sha256", name + ".minisig"))
    return names


def validate_manifest(
    manifest: dict[str, Any], tag: str, repo: str, primaries: list[str], folder: Path
) -> None:
    require(isinstance(manifest, dict), "The update manifest is not a JSON object.")
    require(
        type(manifest.get("schema")) is int and manifest.get("schema") == 1,
        "The update manifest schema is not supported.",
    )
    require(manifest.get("version") == tag[1:], "The update manifest names a different version.")
    platforms = manifest.get("platforms")
    if not isinstance(platforms, dict):
        raise SystemExit("The update manifest has no platform table.")
    expected = dict(PLATFORM_PACKAGES)
    macos_present = [name for name in MACOS_PACKAGES if name in primaries]
    require(
        len(macos_present) in (0, len(MACOS_PACKAGES)),
        "Release files are incomplete.",
    )
    if macos_present:
        expected[MACOS_PLATFORM] = MACOS_PACKAGE
    require(
        set(platforms) == set(expected),
        "The update manifest platforms do not match the release packages.",
    )
    release_prefix = f"https://github.com/{repo}/releases/download/{tag}/"
    for platform_name, package_name in expected.items():
        platform = platforms[platform_name]
        require(
            isinstance(platform, dict),
            f"The update manifest entry for {platform_name} is not an object.",
        )
        url = platform.get("url")
        require(
            isinstance(url, str) and url.startswith(release_prefix),
            "An update URL points outside this release.",
        )
        name = url[len(release_prefix) :]
        require(
            name == package_name,
            "An update URL does not name the expected release package.",
        )
        require(
            platform.get("sha256") == sha256(folder / name),
            "An update hash differs from its package.",
        )
        require(
            platform.get("signature") == (folder / (name + ".minisig")).read_text(),
            "An update signature differs from its sidecar.",
        )


def validate_source(
    repo: str, release: dict[str, Any], tag: str, source_sha: str, republish: bool = False
) -> None:
    remote_sha = api(repo, f"commits/{tag}")["sha"]
    require(remote_sha == source_sha, "The remote tag does not match the build source.")
    require(release["tag_name"] == tag, "The release tag changed.")
    require(republish or release["draft"] is True, "Only an unpublished draft can be finalized.")
    source_link = f"https://github.com/{repo}/commit/{source_sha}"
    require(source_link in (release.get("body") or ""), "The draft names a different source.")


def installers_to_keep(
    release: dict[str, Any], macos_packages: list[str], assets_dir: Path
) -> set[str]:
    existing = {asset["name"]: asset for asset in release["assets"]}
    require(
        macos_packages and not any(name in existing for name in MACOS_PACKAGES),
        "A published release is re-run only to add its missing macOS packages.",
    )
    for name in KEPT_INSTALLERS:
        digest = existing.get(name, {}).get("digest")
        require(
            digest == "sha256:" + sha256(assets_dir / name),
            f"The published {name} differs from the rebuilt package; keep the published one.",
        )
    return set(KEPT_INSTALLERS)


def verify_release_assets(
    target: ReleaseTarget,
    assets: dict[str, dict[str, Any]],
    primaries: list[str],
    assets_dir: Path | None,
) -> None:
    source = subprocess.check_output(
        ["git", "show", f"{target.source_sha}:crates/occluview-update/src/lib.rs"], text=True
    )
    key_match = re.search(r'^pub const UPDATE_PUBKEY: &str = "([^"]+)";', source, re.M)
    if key_match is None:
        raise SystemExit("Cannot read the public key compiled into this release.")
    with tempfile.TemporaryDirectory(prefix="occluview-release-assets-") as directory:
        folder = Path(directory)
        for name, asset in assets.items():
            path = asset_path(folder, name)
            with path.open("wb") as stream:
                subprocess.run(
                    [
                        "gh",
                        "api",
                        f"repos/{target.repo}/releases/assets/{asset['id']}",
                        "--header",
                        "Accept: application/octet-stream",
                    ],
                    check=True,
                    stdout=stream,
                )
            digest = sha256(path)
            require(
                asset.get("digest") == "sha256:" + digest, f"GitHub asset digest mismatch: {name}"
            )
            if assets_dir:
                require(
                    sha256(assets_dir / name) == digest,
                    f"Uploaded asset differs from the build: {name}",
                )
        for name in ["latest.json", *primaries]:
            subprocess.run(
                [
                    "minisign",
                    "-V",
                    "-P",
                    key_match[1],
                    "-m",
                    str(folder / name),
                    "-x",
                    str(folder / (name + ".minisig")),
                ],
                check=True,
                stdout=subprocess.DEVNULL,
            )
            if name != "latest.json":
                recorded = (folder / (name + ".sha256")).read_text().split()
                require(
                    recorded == [sha256(folder / name), name], f"Checksum sidecar mismatch: {name}"
                )
        manifest = json.loads((folder / "latest.json").read_text())
        validate_manifest(manifest, target.tag, target.repo, primaries, folder)


def upload_assets(upload_url: str, assets_dir: Path, names: list[str], kept: set[str]) -> None:
    """Upload every release file that is not already published and kept."""
    base_url = upload_url.split("{", 1)[0]
    for name in names:
        if name in kept:
            continue
        subprocess.run(
            [
                "gh",
                "api",
                base_url + "?" + urlencode({"name": name}),
                "--method",
                "POST",
                "--header",
                "Content-Type: application/octet-stream",
                "--input",
                str(assets_dir / name),
            ],
            check=True,
            stdout=subprocess.DEVNULL,
        )


def rename_asset(repo: str, asset_id: int, name: str) -> None:
    api(repo, f"releases/assets/{asset_id}", "PATCH", {"name": name})


def settle_leftovers(repo: str, assets: list[dict[str, Any]]) -> None:
    """Finish what an interrupted swap left: put back a file that has no successor."""
    present = {asset["name"] for asset in assets}
    for asset in assets:
        name = asset["name"]
        if not name.endswith(PREVIOUS_SUFFIX):
            continue
        original = name.removesuffix(PREVIOUS_SUFFIX)
        if original in present:
            api(repo, f"releases/assets/{asset['id']}", "DELETE")
        else:
            rename_asset(repo, asset["id"], original)
            present.add(original)


def replace_published_assets(
    repo: str, release: dict[str, Any], assets_dir: Path, names: list[str], kept: set[str]
) -> None:
    """Swap the files of a release for new ones, putting the old ones back if a step fails.

    A published release is what installed copies update from, so it never stands without
    its manifest: old files are only moved aside until every new one is up.
    """
    path = f"releases/{release['id']}"
    settle_leftovers(repo, release["assets"])
    old = [asset for asset in api(repo, path)["assets"] if asset["name"] not in kept]
    moved: list[dict[str, Any]] = []
    try:
        for asset in old:
            rename_asset(repo, asset["id"], asset["name"] + PREVIOUS_SUFFIX)
            moved.append(asset)
        upload_assets(release["upload_url"], assets_dir, names, kept)
    except BaseException:
        before = {asset["id"] for asset in old}
        for asset in api(repo, path)["assets"]:
            if asset["id"] not in before and asset["name"] not in kept:
                api(repo, f"releases/assets/{asset['id']}", "DELETE")
        for asset in moved:
            rename_asset(repo, asset["id"], asset["name"])
        raise
    for asset in old:
        api(repo, f"releases/assets/{asset['id']}", "DELETE")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--source-sha", required=True)
    parser.add_argument("--assets-dir", type=Path)
    args = parser.parse_args()
    target = ReleaseTarget(args.repo, args.tag, args.source_sha)
    require(re.fullmatch(r"v\d+\.\d+\.\d+", args.tag), "Expected a versioned release tag.")
    require(re.fullmatch(r"[0-9a-f]{40}", args.source_sha), "Expected a complete source SHA.")

    primaries = [
        "OccluView-Windows-Setup.msi",
        "OccluView-Windows-Portable.zip",
        "OccluView-Linux.deb",
        f"OccluView-{args.tag[1:]}-verification.zip",
    ]
    release = find_release(target.repo, target.tag)
    republish = bool(args.assets_dir) and release is not None and release["draft"] is False
    kept: set[str] = set()
    if args.assets_dir:
        notes = (args.assets_dir / "release-notes.md").read_text()
        macos_packages = [name for name in MACOS_PACKAGES if (args.assets_dir / name).is_file()]
        require(
            len(macos_packages) in (0, len(MACOS_PACKAGES)),
            "Release files are incomplete.",
        )
        primaries.extend(macos_packages)
        names = signed_asset_names(primaries)
        require(
            all((args.assets_dir / name).is_file() for name in names),
            "Release files are incomplete.",
        )
        if release:
            validate_source(target.repo, release, target.tag, target.source_sha, republish)
            if republish:
                kept = installers_to_keep(release, macos_packages, args.assets_dir)
            release = api(
                target.repo,
                f"releases/{release['id']}",
                "PATCH",
                {"name": f"OccluView {args.tag}", "body": notes},
            )
        else:
            release = api(
                target.repo,
                "releases",
                "POST",
                {
                    "tag_name": args.tag,
                    "target_commitish": args.source_sha,
                    "name": f"OccluView {args.tag}",
                    "body": notes,
                    "draft": True,
                },
            )
        validate_source(target.repo, release, target.tag, target.source_sha, republish)
        replace_published_assets(target.repo, release, args.assets_dir, names, kept)

    if release is None:
        raise SystemExit("No draft exists for this release; hand off its source first.")
    release_id = release["id"]
    release = api(target.repo, f"releases/{release_id}")
    validate_source(target.repo, release, target.tag, target.source_sha, republish)
    assets = {asset["name"]: asset for asset in release["assets"]}
    require(len(assets) == len(release["assets"]), "Release asset names are duplicated.")
    if not args.assets_dir:
        primaries += [name for name in MACOS_PACKAGES if name in assets]
    expected_names = set(signed_asset_names(primaries))
    require(
        set(assets) == expected_names,
        "Release assets do not match the expected signed packages.",
    )

    verify_release_assets(target, assets, primaries, args.assets_dir)

    current = api(target.repo, f"releases/{release_id}")
    validate_source(target.repo, current, target.tag, target.source_sha, republish)

    def snapshot(item: dict[str, Any]) -> set[tuple[Any, Any, Any]]:
        return {(asset["id"], asset["name"], asset.get("digest")) for asset in item["assets"]}

    require(snapshot(current) == snapshot(release), "The draft assets changed during verification.")
    published = api(
        target.repo,
        f"releases/{release_id}",
        "PATCH",
        {"draft": False, "make_latest": "true"},
    )
    require(published["draft"] is False, "GitHub did not publish the release.")
    print(published["html_url"])


if __name__ == "__main__":
    main()
