"""Build the Rust runtime plugins and their Unity PluginImporter settings."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import tempfile

from _native_build import (
    MACOS_TARGETS,
    ROOT,
    TARGET,
    android_targets,
    assemble_universal_dylib,
    build_web,
    run,
    windows_target_and_env,
)

PLUGINS = ROOT / "src/Ktory.Unity/Runtime/Plugins"
ANDROID_CPUS = {
    "arm64-v8a": "ARM64",
    "armeabi-v7a": "ARMv7",
    "x86_64": "X86_64",
}


def build(target, name, kind="cdylib", *, env=None):
    run("cargo", "rustc", "--locked", "--profile", "unity-native", "--lib", "-p", "ktory-ffi",
        "--target", target, "--crate-type", kind, env=env)
    return TARGET / target / "unity-native" / name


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
    libs = [build(target, name) for target in MACOS_TARGETS]
    with tempfile.TemporaryDirectory() as tmp:
        lib = assemble_universal_dylib(libs, Path(tmp) / name)
        stage(lib, "macOS", "Standalone: OSXUniversal", "AnyCPU", "OSX")


def windows():
    target, env = windows_target_and_env()
    lib = build(target, "ktory_ffi.dll", env=env)
    stage(lib, "Windows/x86_64", "Standalone: Win64", "x86_64", "Windows")


def linux():
    lib = build("x86_64-unknown-linux-gnu", "libktory_ffi.so")
    stage(lib, "Linux/x86_64", "Standalone: Linux64", "x86_64", "Linux")


def android():
    for abi, target, env in android_targets():
        lib = build(target, "libktory_ffi.so", env=env)
        stage(lib, "Android/" + abi, "Android: Android", ANDROID_CPUS[abi])


def ios():
    lib = build("aarch64-apple-ios", "libktory_ffi.a", "staticlib")
    stage(lib, "iOS", "iPhone: iOS")


def webgl():
    lib = build_web("ktory-ffi", "libktory_ffi.a", crate_type="staticlib")
    stage(lib, "WebGL", "WebGL: WebGL")


if __name__ == "__main__":
    platforms = {p.__name__: p for p in (windows, macos, linux, android, ios, webgl)}
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=platforms, nargs="+")
    for selected in parser.parse_args().platform:
        platforms[selected]()
