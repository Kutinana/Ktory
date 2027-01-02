"""Select dependent builds. Main release-preparation changes run a full rehearsal."""
import os
import subprocess

from branches import ref
from version import sync

RELEASE = ("docs/releases/", "scripts/release/", ".github/workflows/release.yml",
           ".github/workflows/verify.yml", ".github/workflows/ci.yml")
COMMON = ("Cargo.", "rust-toolchain.toml", "crates/ktory-core/", "crates/ktory-bridge/",
          "docs/ktory.stage.v1.tags.json", "docs/ktory.stage.v1.animations.json",
          "packages/ktory-web-player/standard_tags.json",
          "LICENSE", ".github/actions/")
NATIVE = ("scripts/_native_build.py",)
UNITY = ("src/Ktory.Managed/", "src/Ktory.Unity/", "crates/ktory-ffi/", "scripts/build-unity",
         "src/Ktory.VSCode/icon.png",
         "scripts/publish-upm", ".github/workflows/build-unity", "docs/ktory-unity", "README.md",
         "godot/addons/ktory/examples/stage_standard/observatory/",
         "godot/addons/ktory/examples/minimal_ui/fonts/")
GODOT = ("godot/", "crates/ktory-gdext/", "samples/", "scripts/build-godot", "scripts/package-godot",
         ".github/workflows/build-godot", "scripts/stage-godot", "scripts/subset-godot",
         "src/Ktory.Reader/wwwroot/audio/", "src/Ktory.Reader/wwwroot/portraits/")
WEB = ("packages/", "src/Ktory.Reader/", "src/Ktory.Highlighting/", "src/Ktory.VSCode/",
       "tests/", "samples/", "scripts/reader-", "scripts/build-reader", "scripts/build-js",
       "scripts/rust-wasm", "crates/ktory-wasm/", "website/astro.config.mjs")


def select(paths, full=False, version_tagged=False):
    def hit(prefixes):
        return any(path.startswith(prefixes) for path in paths)

    # A CI fix after a tag still needs every build and rolling deployment. Never
    # seal another commit as that same version in an automatic main/PR run.
    common = full or hit(RELEASE) or hit(COMMON)
    full = full or (hit(RELEASE) and not version_tagged)
    return dict(full=full, rust=common or hit(("crates/", "tests/") + WEB),
                web=common or hit(WEB), godot=common or hit(NATIVE + GODOT),
                unity=common or hit(NATIVE + UNITY), website=hit(("website/",)))


def diff(before, after):
    if not before or not before.strip("0"):
        return ["scripts/release/"]
    # A force push can remove the previous head. In that case test everything.
    if subprocess.run(["git", "cat-file", "-e", before + "^{commit}"]).returncode:
        return ["scripts/release/", "website/"]
    return subprocess.check_output(
        ["git", "diff", "--no-renames", "--name-only", "-z", before, after],
        text=True).split("\0")


if __name__ == "__main__":
    tag = os.environ["GITHUB_REF_NAME"] if os.environ["GITHUB_REF_TYPE"] == "tag" else None
    version = sync(tag=tag)
    if tag:
        subprocess.run(["git", "merge-base", "--is-ancestor", "HEAD", "origin/main"], check=True)
        if subprocess.check_output(["git", "rev-parse", f"refs/tags/{tag}^{{commit}}"],
                                   text=True).strip() != os.environ["GITHUB_SHA"]:
            raise ValueError("Release tag moved")
    plan = select(diff(os.getenv("BASE"), "HEAD"), os.getenv("FULL") == "true",
                  version_tagged=ref("refs/tags/v" + version) is not None)
    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        print("version=" + version, file=out)
        for key, enabled in plan.items():
            print(key + "=" + str(enabled).lower(), file=out)
    print(version, tag or "validation", plan)
