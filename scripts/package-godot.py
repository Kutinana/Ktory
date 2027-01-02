"""Assemble the Godot project and addon from the six platform builds."""

import argparse
import configparser
from pathlib import Path
import plistlib
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
PROJECT = ROOT / "godot"
ADDON = Path("addons/ktory")
DEMO_SCENE = "res://addons/ktory/examples/demo_menu.tscn"
PROJECT_SETTINGS = {
    "config/name": '"Ktory Demos"',
    "run/main_scene": f'"{DEMO_SCENE}"',
}


def addon_config(path):
    config = configparser.ConfigParser(interpolation=None)
    with path.open(encoding="utf-8") as file:
        config.read_file(file)
    return config


def package_version():
    plugin = addon_config(PROJECT / ADDON / "plugin.cfg")["plugin"]["version"].strip('"')
    cargo = (ROOT / "crates/ktory-gdext/Cargo.toml").read_text(encoding="utf-8")
    match = re.search(r'^version\s*=\s*"([^"]+)"$', cargo, re.MULTILINE)
    if not match or plugin != match[1]:
        raise ValueError("Godot plugin.cfg and ktory-gdext/Cargo.toml must use the same version.")
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.-]+)*", plugin):
        raise ValueError(f"Invalid Godot addon version {plugin!r}.")
    return plugin


def validate_xcframework(bundle):
    with (bundle / "Info.plist").open("rb") as file:
        info = plistlib.load(file)
    required = {("ios", "", "arm64"), ("ios", "simulator", "arm64"), ("ios", "simulator", "x86_64")}
    available = set()
    for library in info["AvailableLibraries"]:
        binary = bundle / library["LibraryIdentifier"] / library["LibraryPath"]
        if not binary.is_file() or binary.stat().st_size == 0:
            raise ValueError(f"Missing XCFramework archive {binary}.")
        available.update(
            (library["SupportedPlatform"], library.get("SupportedPlatformVariant", ""), arch)
            for arch in library["SupportedArchitectures"]
        )
    if not required.issubset(available):
        raise ValueError("XCFramework must include an arm64 iOS slice and both simulator slices.")


def stage_binaries(binaries, addon):
    descriptor = addon_config(addon / "ktory.gdextension")
    bin_dir = addon / "bin"
    bin_dir.mkdir()
    (bin_dir / ".gdignore").touch()
    for value in dict.fromkeys(descriptor["libraries"].values()):
        path = value.strip('"')
        relative = Path(path.removeprefix("res://addons/ktory/bin/"))
        if not path.startswith("res://addons/ktory/bin/") or relative.is_absolute() or ".." in relative.parts:
            raise ValueError(f"Library path is outside the addon bin directory: {path}")
        source = binaries / relative
        destination = bin_dir / relative
        if source.suffix == ".xcframework":
            validate_xcframework(source)
            shutil.copytree(source, destination)
        else:
            if not source.is_file() or source.stat().st_size == 0:
                raise ValueError(f"Missing Godot build {source}.")
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, destination)


def stage_addon(project, binaries, asset_library):
    exclude = ["bin", "generated", ".DS_Store", ".gitignore", "*.import"]
    if asset_library:
        # The Phosphorescence story and media have a demonstration-only license.
        exclude.extend(["phosphorescence", "demo_menu.*"])
    shutil.copytree(
        PROJECT / ADDON,
        project / ADDON,
        ignore=shutil.ignore_patterns(*exclude),
    )
    stage_binaries(binaries, project / ADDON)
    shutil.copyfile(ROOT / "LICENSE", project / ADDON / "LICENSE")
    # Keep declarations opt-in. A ktory.tags.json here would affect every story.
    for name in ("ktory.stage.v1.tags.json", "ktory.stage.v1.animations.json"):
        shutil.copyfile(ROOT / "docs" / name, project / ADDON / "examples/stage_standard" / name)


def stage_demo_project(project):
    for file in ("export_presets.cfg", "icon.png", "smoke.tscn", "smoke.gd", "smoke.gd.uid"):
        shutil.copyfile(PROJECT / file, project / file)

    config = (PROJECT / "project.godot").read_text(encoding="utf-8")
    for key, value in PROJECT_SETTINGS.items():
        config, replaced = re.subn(rf"^{re.escape(key)}=.*$", f"{key}={value}", config, flags=re.MULTILINE)
        if replaced != 1:
            raise ValueError(f"Expected exactly one {key} property in project.godot.")
    if not (project / DEMO_SCENE.removeprefix("res://")).is_file():
        raise ValueError(f"Missing package entry scene {DEMO_SCENE}.")
    (project / "project.godot").write_text(config, encoding="utf-8")
    subprocess.run(
        [sys.executable, ROOT / "scripts/stage-godot-samples.py", "--project", project],
        cwd=ROOT,
        check=True,
    )


def write_archive(project, destination):
    # Keep archive ordering, timestamps and modes independent of the runner.
    with zipfile.ZipFile(destination, "w") as archive:
        for entry in sorted(project.rglob("*")):
            if not entry.is_file():
                continue
            info = zipfile.ZipInfo(entry.relative_to(project).as_posix())
            mode = 0o755 if entry.suffix in {".dylib", ".so"} else 0o644
            info.create_system = 3
            info.external_attr = (stat.S_IFREG | mode) << 16
            archive.writestr(info, entry.read_bytes(), zipfile.ZIP_DEFLATED)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binaries", type=Path, default=PROJECT / ADDON / "bin")
    parser.add_argument("--output-dir", type=Path, default=ROOT / "artifacts/godot/packages")
    parser.add_argument("--asset-library", action="store_true", help="include only the redistributable addon")
    args = parser.parse_args()

    try:
        version = package_version()
        output_dir = args.output_dir.resolve()
        output_dir.mkdir(parents=True, exist_ok=True)
        suffix = "-assetlib" if args.asset_library else ""
        destination = output_dir / f"ktory-godot-{version}{suffix}.zip"
        with tempfile.TemporaryDirectory(dir=output_dir) as temp:
            work = Path(temp)
            project = work / "project"
            stage_addon(project, args.binaries.resolve(), args.asset_library)
            if not args.asset_library:
                stage_demo_project(project)
            archive = work / destination.name
            write_archive(project, archive)
            archive.replace(destination)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
    print(destination)


if __name__ == "__main__":
    main()
