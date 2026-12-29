"""One version input. Prepare locally, then verify the committed projections in CI."""
import argparse
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CORE = "crates/ktory-core/Cargo.toml"
NUM = r"(?:0|[1-9][0-9]*)"
VERSION = rf"{NUM}\.{NUM}\.{NUM}"


def read_version(root=ROOT):
    match = re.search(rf'^version = "({VERSION})"$', (root / CORE).read_text("utf-8"), re.M)
    if not match:
        raise ValueError("Core must declare a numeric major.minor.patch version")
    return match[1]


def unity_version(version):
    return version + "-preview.1"


def sync(root=ROOT, version=None, tag=None):
    writing = version is not None
    if not writing:
        version = read_version(root)
    if not re.fullmatch(VERSION, version) or (tag is not None and tag != "v" + version):
        raise ValueError(f"Invalid version or tag mismatch: {version}, {tag}")
    notes = (root / f"docs/releases/{version}.md").read_text("utf-8")
    if notes.splitlines()[0] != "# Ktory " + version:
        raise ValueError("Release title does not match Core")
    section = re.split(r"^## VS Code\s*$", notes, flags=re.M)
    body = re.split(r"^## ", section[-1], flags=re.M)[0].strip()
    if len(section) != 2 or not body:
        raise ValueError("Write the VS Code section of the release notes first")
    edits = {}

    def replace(name, pattern, value):
        path = root / name
        source = edits.get(path, path.read_text("utf-8"))
        updated, count = re.subn(pattern, lambda m: m[1] + value + m[2], source, flags=re.M)
        if count != 1:
            raise ValueError(f"Expected one version in {name} matching {pattern}")
        if source != updated:
            edits[path] = updated

    manifests = sorted(root.glob("crates/ktory-*/Cargo.toml"))
    if not manifests:
        raise ValueError("Missing workspace members")
    for path in manifests:
        crate = path.parent.name
        replace(path.relative_to(root), r'^(version = ")[^"]+("$)', version)
        replace("Cargo.lock", rf'^(name = "{re.escape(crate)}"\nversion = ")[^"]+("$)', version)
    for package in ("packages/ktory-wasm", "src/Ktory.VSCode", "src/Ktory.Unity"):
        name = package + "/package.json"
        expected = unity_version(version) if package.endswith(".Unity") else version
        replace(name, r'^(  "version": ")[^"]+(",?$)', expected)
        path = root / name
        if json.loads(edits.get(path, path.read_text("utf-8")))["version"] != expected:
            raise ValueError(f"Invalid package version in {name}")
    replace("godot/addons/ktory/plugin.cfg", r'^(version=")[^"]+("$)', version)
    changelog = root / "src/Ktory.VSCode/CHANGELOG.md"
    old = changelog.read_text("utf-8")
    entries = re.split(r"(?=^## )", old, flags=re.M)
    heading = "## " + version + "\n"
    text = entries[0] + heading + "\n" + body + "\n\n" + "".join(
        entry for entry in entries[1:] if not entry.startswith(heading))
    if text != old:
        edits[changelog] = text
    names = ", ".join(str(path.relative_to(root)) for path in edits)
    if not writing and edits:
        raise ValueError(f"Version drift in {names}. Run python3 scripts/release/version.py prepare {version}")
    for path, text in edits.items():
        path.write_bytes(text.encode())
    return version


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    subs = parser.add_subparsers(dest="command", required=True)
    subs.add_parser("prepare").add_argument("version")
    subs.add_parser("check").add_argument("--tag")
    args = parser.parse_args()
    print(sync(version=getattr(args, "version", None), tag=getattr(args, "tag", None)))
