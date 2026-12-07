"""Build and stage the selected Godot extension next to its descriptor."""
import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "godot/addons/ktory/bin"
TARGET = (ROOT / os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
WEB_RUST = "nightly-2026-05-01"
WEB_TARGET = "wasm32-unknown-emscripten"
EMSCRIPTEN_VERSION = "4.0.20"
NDK_REVISION = "29.0.14206865"
ANDROID = {
    "arm64-v8a": ("aarch64-linux-android", "aarch64-linux-android"),
    "armeabi-v7a": ("armv7-linux-androideabi", "armv7a-linux-androideabi"),
    "x86_64": ("x86_64-linux-android", "x86_64-linux-android"),
}


def run(*args, env=None):
    subprocess.run(args, cwd=ROOT, check=True, env=env)


def build(target, file, *, static=False, env=None):
    args = ["rustc", "--lib", "--crate-type", "staticlib"] if static else ["build"]
    run("cargo", *args, "--release", "--locked", "-p", "ktory-gdext", "--target", target, env=env)
    return TARGET / target / "release" / file


def require_architectures(binary, expected):
    output = subprocess.check_output(["lipo", "-archs", binary], text=True).split()
    if set(output) != expected:
        sys.exit(f"{binary} has architectures {', '.join(output)}, expected {', '.join(sorted(expected))}.")


def macos():
    name = "libktory_gdext.dylib"
    slices = [build(arch + "-apple-darwin", name) for arch in ("aarch64", "x86_64")]
    run("lipo", "-create", *slices, "-output", BIN / name)
    require_architectures(BIN / name, {"arm64", "x86_64"})
    run("install_name_tool", "-id", "@rpath/" + name, BIN / name)
    run("codesign", "--force", "--sign", "-", BIN / name)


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
    ndk = Path(os.environ.get("ANDROID_NDK_HOME", ""))
    metadata = ndk / "source.properties"
    if not metadata.is_file():
        sys.exit(f"Set ANDROID_NDK_HOME to the Android NDK {NDK_REVISION} directory.")
    revision = re.search(r"^Pkg\.Revision\s*=\s*(\S+)", metadata.read_text(), re.MULTILINE)
    if not revision or revision[1] != NDK_REVISION:
        sys.exit(f"The Godot build uses Android NDK {NDK_REVISION}. Check ANDROID_NDK_HOME.")
    hosts = {"darwin": "darwin-x86_64", "linux": "linux-x86_64", "win32": "windows-x86_64"}
    tools = ndk / "toolchains/llvm/prebuilt" / hosts[sys.platform] / "bin"
    for abi, (target, prefix) in ANDROID.items():
        env = os.environ.copy()
        linker = prefix + "24-clang" + (".cmd" if os.name == "nt" else "")
        env["CARGO_TARGET_" + target.upper().replace("-", "_") + "_LINKER"] = str(tools / linker)
        lib = build(target, "libktory_gdext.so", env=env)
        (BIN / abi).mkdir(exist_ok=True)
        shutil.copy2(lib, BIN / abi / lib.name)


def web():
    emcc = shutil.which("emcc")
    if not emcc or subprocess.check_output([emcc, "-dumpversion"], text=True).strip() != EMSCRIPTEN_VERSION:
        sys.exit(f"Activate emsdk {EMSCRIPTEN_VERSION} to match the Godot 4.7.2 Web template.")
    env = os.environ.copy()
    env["CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_RUSTFLAGS"] = (
        "-C link-arg=-sSIDE_MODULE=2 -C llvm-args=-enable-emscripten-cxx-exceptions=0 "
        "-Z default-visibility=hidden -Z link-native-libraries=no -Z emscripten-wasm-eh=false"
    )
    profile = "wasm-release"
    run("cargo", "+" + WEB_RUST, "build", "-Zbuild-std=std,panic_abort", "--locked", "--profile", profile,
        "-p", "ktory-gdext", "--target", WEB_TARGET, env=env)
    shutil.copy2(TARGET / WEB_TARGET / profile / "ktory_gdext.wasm", BIN)


def windows():
    target = "x86_64-pc-windows-msvc" if os.name == "nt" else "x86_64-pc-windows-gnullvm"
    env = os.environ.copy()
    if target.endswith("gnullvm"):
        # llvm-mingw otherwise emits a runtime dependency on the toolchain's libunwind.dll.
        key = "CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS"
        env[key] = (env.get(key, "") + " -C target-feature=+crt-static").strip()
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
