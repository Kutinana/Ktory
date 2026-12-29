"""Shared Rust cross-compilation constants and helpers for native engine builds."""
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
TARGET = (ROOT / os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
WEB_RUST = "nightly-2026-05-01"
WEB_TARGET = "wasm32-unknown-emscripten"
WEB_PROFILE = "wasm-release"
WEB_BASE_RUSTFLAGS = (
    "-C llvm-args=-enable-emscripten-cxx-exceptions=0",
    "-Z emscripten-wasm-eh=false",
)
EMSCRIPTEN_VERSION = "4.0.20"
NDK_REVISION = "29.0.14206865"
MACOS_TARGETS = ("aarch64-apple-darwin", "x86_64-apple-darwin")
ANDROID = {
    "arm64-v8a": ("aarch64-linux-android", "aarch64-linux-android"),
    "armeabi-v7a": ("armv7-linux-androideabi", "armv7a-linux-androideabi"),
    "x86_64": ("x86_64-linux-android", "x86_64-linux-android"),
}


def run(*args, env=None):
    subprocess.run(args, cwd=ROOT, check=True, env=env)


def require_architectures(binary, expected):
    output = subprocess.check_output(["lipo", "-archs", binary], text=True).split()
    if set(output) != expected:
        sys.exit(f"{binary} has architectures {', '.join(output)}, expected {', '.join(sorted(expected))}.")


def assemble_universal_dylib(slices, output):
    output = Path(output)
    run("lipo", "-create", *slices, "-output", output)
    require_architectures(output, {"arm64", "x86_64"})
    run("install_name_tool", "-id", "@rpath/" + output.name, output)
    run("codesign", "--force", "--sign", "-", output)
    return output


def windows_target_and_env():
    target = "x86_64-pc-windows-msvc" if os.name == "nt" else "x86_64-pc-windows-gnullvm"
    env = os.environ.copy()
    if target.endswith("gnullvm"):
        # llvm-mingw otherwise emits a runtime dependency on the toolchain's libunwind.dll.
        key = "CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS"
        env[key] = (env.get(key, "") + " -C target-feature=+crt-static").strip()
    return target, env


def android_ndk_bin():
    ndk_home = os.environ.get("ANDROID_NDK_HOME", "")
    ndk = Path(ndk_home)
    metadata = ndk / "source.properties"
    if not ndk_home or not metadata.is_file():
        sys.exit(f"Set ANDROID_NDK_HOME to the Android NDK {NDK_REVISION} directory.")
    revision = re.search(r"^Pkg\.Revision\s*=\s*(\S+)", metadata.read_text(encoding="utf-8"), re.MULTILINE)
    if not revision or revision[1] != NDK_REVISION:
        sys.exit(f"This build uses Android NDK {NDK_REVISION}. Check ANDROID_NDK_HOME.")
    hosts = {"darwin": "darwin-x86_64", "linux": "linux-x86_64", "win32": "windows-x86_64"}
    host = hosts.get(sys.platform)
    if not host:
        sys.exit(f"Unsupported host platform for Android NDK: {sys.platform}.")
    return ndk / "toolchains/llvm/prebuilt" / host / "bin"


def android_targets():
    tools = android_ndk_bin()
    suffix = "24-clang" + (".cmd" if os.name == "nt" else "")
    for abi, (target, prefix) in ANDROID.items():
        env = os.environ.copy()
        env["CARGO_TARGET_" + target.upper().replace("-", "_") + "_LINKER"] = str(tools / (prefix + suffix))
        yield abi, target, env


def web_env(extra_rustflags=()):
    env = os.environ.copy()
    # Emit wasm objects with Emscripten's older exception convention, not LLVM IR.
    env["CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_RUSTFLAGS"] = " ".join(
        (*WEB_BASE_RUSTFLAGS, *extra_rustflags)
    )
    return env


def build_web(package, artifact, *, crate_type=None, extra_rustflags=()):
    env = web_env(extra_rustflags)
    args = ["rustc", "--lib", "--crate-type", crate_type] if crate_type else ["build"]
    run(
        "cargo", "+" + WEB_RUST, *args,
        "-Zbuild-std=std,panic_abort",
        "--locked",
        "--profile", WEB_PROFILE,
        "-p", package,
        "--target", WEB_TARGET,
        env=env,
    )
    return TARGET / WEB_TARGET / WEB_PROFILE / artifact
