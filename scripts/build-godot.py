"""Build and stage the selected Godot extension next to its descriptor."""
import argparse
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from _native_build import (
    EMSCRIPTEN_VERSION,
    MACOS_TARGETS,
    ROOT,
    TARGET,
    android_targets,
    assemble_universal_dylib,
    build_web,
    require_architectures,
    run,
    windows_target_and_env,
)

BIN = ROOT / "godot/addons/ktory/bin"


def build(target, file, *, static=False, env=None):
    args = ["rustc", "--lib", "--crate-type", "staticlib"] if static else ["build"]
    run("cargo", *args, "--release", "--locked", "-p", "ktory-gdext", "--target", target, env=env)
    return TARGET / target / "release" / file


def macos():
    name = "libktory_gdext.dylib"
    slices = [build(target, name) for target in MACOS_TARGETS]
    assemble_universal_dylib(slices, BIN / name)


def ios():
    name = "libktory_gdext.a"
    device = build("aarch64-apple-ios", name, static=True)
    slices = [build(target, name, static=True) for target in ("aarch64-apple-ios-sim", "x86_64-apple-ios")]
    with tempfile.TemporaryDirectory() as temp:
        sim = Path(temp) / name
        bundle = Path(temp) / "ktory_gdext.xcframework"
        run("lipo", "-create", *slices, "-output", sim)
        require_architectures(device, {"arm64"})
        require_architectures(sim, {"arm64", "x86_64"})
        run("xcodebuild", "-create-xcframework", "-library", device, "-library", sim, "-output", bundle)
        shutil.copytree(bundle, BIN / bundle.name, dirs_exist_ok=True)


def android():
    for abi, target, env in android_targets():
        lib = build(target, "libktory_gdext.so", env=env)
        (BIN / abi).mkdir(exist_ok=True)
        shutil.copy2(lib, BIN / abi / lib.name)


def web():
    emcc = shutil.which("emcc")
    if not emcc or subprocess.check_output([emcc, "-dumpversion"], text=True).strip() != EMSCRIPTEN_VERSION:
        sys.exit(f"Activate emsdk {EMSCRIPTEN_VERSION} to match the Godot 4.7.2 Web template.")
    lib = build_web(
        "ktory-gdext",
        "ktory_gdext.wasm",
        extra_rustflags=(
            "-C link-arg=-sSIDE_MODULE=2",
            "-Z default-visibility=hidden",
            "-Z link-native-libraries=no",
        ),
    )
    shutil.copy2(lib, BIN)


def windows():
    target, env = windows_target_and_env()
    shutil.copy2(build(target, "ktory_gdext.dll", env=env), BIN)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=("windows", "macos", "linux", "android", "ios", "web"))
    args = parser.parse_args()
    BIN.mkdir(parents=True, exist_ok=True)
    (BIN / ".gdignore").touch()
    if args.platform == "linux":
        shutil.copy2(build("x86_64-unknown-linux-gnu", "libktory_gdext.so"), BIN)
    else:
        {"windows": windows, "macos": macos, "ios": ios, "android": android, "web": web}[args.platform]()


if __name__ == "__main__":
    main()
