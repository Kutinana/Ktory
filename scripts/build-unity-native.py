"""Build the Rust runtime plugins and their Unity PluginImporter settings."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PLUGINS = ROOT / "src/Ktory.Unity/Runtime/Plugins"
TARGET = (ROOT / os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
WEB_TARGET = "wasm32-unknown-emscripten"
WEB_RUST = "nightly-2026-05-01"


def run(*args, env=None):
    subprocess.run(args, cwd=ROOT, env=env, check=True)


def build(target, name, kind="cdylib", *, env=None, web=False):
    cargo = ["cargo"]
    profile = "unity-native"
    if web:
        cargo += ["+" + WEB_RUST]
        profile = "wasm-release"
    args = ["rustc", "--locked", "--profile", profile, "--lib", "-p", "ktory-ffi",
            "--target", target, "--crate-type", kind]
    if web:
        args += ["-Zbuild-std=std,panic_abort"]
    run(*cargo, *args, env=env)
    return TARGET / target / profile / name


def importer(path, platform, cpu=None, editor_os=None):
    guid = hashlib.md5(("runtime/plugins/" + path.relative_to(PLUGINS).as_posix().lower()).encode()).hexdigest()
    data = f"""fileFormatVersion: 2
guid: {guid}
PluginImporter:
  externalObjects: {{}}
  serializedVersion: 2
  iconMap: {{}}
  executionOrder: {{}}
  defineConstraints: []
  isPreloaded: 0
  isOverridable: 0
  isExplicitlyReferenced: 0
  validateReferences: 1
  platformData:
"""
    entries = [("Any:", False, {}), ("Editor: Editor", bool(editor_os), {
        "CPU": cpu if editor_os else "AnyCPU", "OS": editor_os or "AnyOS", "DefaultValueInitialized": "true"
    }), (platform, True, {"CPU": cpu} if cpu else {})]
    for key, enabled, settings in entries:
        data += f"  - first:\n      {key}\n    second:\n      enabled: {int(enabled)}\n"
        data += "      settings:" + ("\n" if settings else " {}\n")
        for field, value in settings.items():
            data += f"        {field}: {value}\n"
    return data + "  userData:\n  assetBundleName:\n  assetBundleVariant:\n"


def stage(binary, directory, platform, cpu=None, editor_os=None):
    path = PLUGINS / directory / binary.name
    path.parent.mkdir(parents=True, exist_ok=True)
    # Replace the inode: a running Editor may already have the old dylib mapped.
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        with binary.open("rb") as source:
            shutil.copyfileobj(source, tmp)
    os.chmod(tmp.name, 0o644)
    os.replace(tmp.name, path)
    path.with_name(path.name + ".meta").write_text(importer(path, platform, cpu, editor_os), encoding="utf-8")
    print(path.relative_to(ROOT), flush=True)


def macos():
    name = "libktory_ffi.dylib"
    libs = [build(arch + "-apple-darwin", name) for arch in ("aarch64", "x86_64")]
    with tempfile.TemporaryDirectory() as tmp:
        lib = Path(tmp) / name
        run("lipo", "-create", *libs, "-output", lib)
        run("install_name_tool", "-id", "@rpath/" + name, lib)
        run("codesign", "--force", "--sign", "-", lib)
        stage(lib, "macOS", "Standalone: OSXUniversal", "AnyCPU", "OSX")


def windows():
    env = os.environ.copy()
    target = "x86_64-pc-windows-msvc" if os.name == "nt" else "x86_64-pc-windows-gnullvm"
    if os.name != "nt":
        # The standalone DLL must not depend on llvm-mingw's libunwind.dll.
        key = "CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS"
        env[key] = (env.get(key, "") + " -C target-feature=+crt-static").strip()
    lib = build(target, "ktory_ffi.dll", env=env)
    stage(lib, "Windows/x86_64", "Standalone: Win64", "x86_64", "Windows")


def linux():
    lib = build("x86_64-unknown-linux-gnu", "libktory_ffi.so")
    stage(lib, "Linux/x86_64", "Standalone: Linux64", "x86_64", "Linux")


def android():
    if "ANDROID_NDK_HOME" not in os.environ:
        sys.exit("Set ANDROID_NDK_HOME to the Android NDK directory.")
    host = {"darwin": "darwin-x86_64", "linux": "linux-x86_64", "win32": "windows-x86_64"}[sys.platform]
    ndk_bin = Path(os.environ["ANDROID_NDK_HOME"]) / "toolchains/llvm/prebuilt" / host / "bin"
    for abi, cpu, target, clang in (
        ("arm64-v8a", "ARM64", "aarch64-linux-android", "aarch64-linux-android"),
        ("armeabi-v7a", "ARMv7", "armv7-linux-androideabi", "armv7a-linux-androideabi"),
        ("x86_64", "X86_64", "x86_64-linux-android", "x86_64-linux-android"),
    ):
        env = os.environ.copy()
        env["CARGO_TARGET_" + target.upper().replace("-", "_") + "_LINKER"] = str(
            ndk_bin / (clang + "24-clang" + (".cmd" if os.name == "nt" else "")))
        lib = build(target, "libktory_ffi.so", env=env)
        stage(lib, "Android/" + abi, "Android: Android", cpu)


def ios():
    lib = build("aarch64-apple-ios", "libktory_ffi.a", "staticlib")
    stage(lib, "iOS", "iPhone: iOS")


def webgl():
    env = os.environ.copy()
    # Emit wasm objects with Emscripten's older exception convention, not LLVM IR.
    env["CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_RUSTFLAGS"] = (
        "-C llvm-args=-enable-emscripten-cxx-exceptions=0 -Z emscripten-wasm-eh=false")
    lib = build(WEB_TARGET, "libktory_ffi.a", "staticlib", env=env, web=True)
    stage(lib, "WebGL", "WebGL: WebGL")


if __name__ == "__main__":
    platforms = {p.__name__: p for p in (windows, macos, linux, android, ios, webgl)}
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=platforms, nargs="+")
    for selected in parser.parse_args().platform:
        platforms[selected]()
