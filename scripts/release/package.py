"""Archive the exact build outputs and seal a release candidate for all channels."""
import argparse
import gzip
import hashlib
import json
import os
import shutil
import subprocess
import tarfile
import tempfile
import zipfile
from pathlib import Path

from branches import git, upm_record
from version import read_version, sync, unity_version

OUT = Path("artifacts/candidate")


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def names(v):
    return {
        "core": f"ktory-core-{v}.zip", "reader": f"ktory-reader-{v}.zip",
        "npm": f"ktory-wasm-{v}.tgz", "vsix": f"ktory-vscode-{v}.vsix",
        "unity": f"com.ktory.unity-{unity_version(v)}.tgz",
        "godot": f"ktory-godot-{v}.zip", "assetlib": f"ktory-godot-{v}-assetlib.zip",
    }


def zip_files(target, files):
    with zipfile.ZipFile(target, "w") as z:
        for name, content in files:
            z.writestr(zipfile.ZipInfo(name), content, compress_type=zipfile.ZIP_DEFLATED)


def core(target, v):
    root = Path("crates/ktory-core")
    prefix = f"ktory-core-{v}/"
    tracked = git("ls-files", "--", root).splitlines()
    files = [(prefix + "LICENSE", Path("LICENSE").read_bytes())]
    files.extend((prefix + Path(p).relative_to(root).as_posix(), Path(p).read_bytes()) for p in tracked)
    zip_files(target, files)
    with tempfile.TemporaryDirectory() as tmp:
        with zipfile.ZipFile(target) as z:
            z.extractall(tmp)
        subprocess.run(["cargo", "test", "--release", "--offline", "--manifest-path",
                        Path(tmp) / prefix / "Cargo.toml"], check=True)


def unity(target):
    root = Path("artifacts/upm/com.ktory.unity")
    with target.open("wb") as out, gzip.GzipFile(filename="", mode="wb", fileobj=out, mtime=0) as gz:
        with tarfile.open(mode="w", fileobj=gz, format=tarfile.GNU_FORMAT) as tar:
            for p in sorted(root.rglob("*")):
                if not p.is_file():
                    continue
                name = p.relative_to(root).as_posix()
                info = tarfile.TarInfo("package/" + name)
                info.size = p.stat().st_size
                with p.open("rb") as src:
                    tar.addfile(info, src)


def web(files, v):
    root = Path("artifacts/reader/wwwroot")
    zip_files(files["reader"], ((p.relative_to(root).as_posix(), p.read_bytes())
                                for p in sorted(root.rglob("*")) if p.is_file()))
    shutil.copyfile(Path("artifacts/npm") / files["npm"].name, files["npm"])
    shutil.copyfile(Path("artifacts/vscode/packages") / files["vsix"].name, files["vsix"])
    with zipfile.ZipFile(files["vsix"]) as ext, tarfile.open(files["npm"]) as js:
        wasm = js.extractfile("package/ktory_wasm.wasm").read()
        if wasm != ext.read("extension/reader/ktory_wasm.wasm") or wasm != Path(os.environ["KTORY_FULL_WASM"]).read_bytes():
            raise ValueError("JS and VSIX must embed the same verified full WASM")
        if json.load(js.extractfile("package/package.json"))["version"] != v or json.loads(ext.read("extension/package.json"))["version"] != v:
            raise ValueError("JS or VSIX version mismatch")
        build = json.loads(ext.read("extension/reader/build-info.json"))
        if build["sourceCommit"] != git("rev-parse", "HEAD") or build["dirty"]:
            raise ValueError("VSIX is not from a clean checkout of this commit")
        print("Shared WASM SHA-256:", hashlib.sha256(wasm).hexdigest())


def verify_archives(files, v):
    for key, file in files.items():
        if file.suffix == ".zip" or key == "vsix":
            with zipfile.ZipFile(file) as z:
                if z.testzip() or not z.namelist():
                    raise ValueError(f"Invalid {file}")
                if key in ("godot", "assetlib"):
                    config = z.read("addons/ktory/plugin.cfg")
                    if f'version="{v}"'.encode() not in config:
                        raise ValueError("Unexpected Godot version")
                if key == "reader":
                    z.getinfo("index.html")
                    z.getinfo("ktory_wasm.wasm")
    with tarfile.open(files["unity"]) as package:
        if json.load(package.extractfile("package/package.json"))["version"] != unity_version(v):
            raise ValueError("Unexpected Unity version")
        libs = [p for p in package.getnames() if p.endswith((".so", ".dll", ".dylib", ".a"))]
        if len(libs) != 8 or any(not package.getmember(p + ".meta").size for p in libs):
            raise ValueError("Incomplete Unity native plugins")


def seal(files, v):
    verify_archives(files, v)
    source = git("rev-parse", "HEAD")
    upm = upm_record(files["unity"], "upm-v" + unity_version(v))
    metadata = dict(version=v, source=source, unity=upm, files=names(v),
                    sha256={path.name: sha(path) for path in files.values()})
    (OUT / "release.json").write_text(json.dumps(metadata, indent=2, sort_keys=True) + "\n")
    notes = Path(f"docs/releases/{v}.md").read_text(encoding="utf-8")
    notes += (f"\n## Build\n\nSource [\x60{source[:7]}\x60](https://github.com/Kutinana/Ktory/commit/{source})"
              f" · Unity [\x60{upm['commit'][:7]}\x60](https://github.com/Kutinana/Ktory/commit/{upm['commit']})"
              f"\n\nInstall Unity with \x60https://github.com/Kutinana/Ktory.git#{upm['tag']}\x60.\n\n"
              "CI verifies Rust tests and conformance, standalone Core, web and extension tests, "
              "six-platform engine packaging and the Godot smoke project. Unity player testing is separate.\n")
    (OUT / "notes.md").write_text(notes, encoding="utf-8")
    assets = sorted([*files.values(), OUT / "notes.md", OUT / "release.json"])
    sums = OUT / "SHA256SUMS"
    sums.write_text("".join(f"{sha(path)}  {path.name}\n" for path in assets))
    print(sums.read_text())
    if os.getenv("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a") as out:
            print("digest=" + sha(sums), file=out)


def verify_digest(expected):
    sums = OUT / "SHA256SUMS"
    if not expected or sha(sums) != expected:
        raise ValueError("Candidate checksum list does not match the verification job")
    v = read_version()
    allowed = {*names(v).values(), "release.json", "notes.md"}
    wanted = "".join(f"{sha(OUT / name)}  {name}\n" for name in sorted(allowed))
    if wanted != sums.read_text() or {f.name for f in OUT.iterdir()} != allowed | {"SHA256SUMS"}:
        raise ValueError("Candidate changed since verification")
    data = json.loads((OUT / "release.json").read_text())
    if data["version"] != v or data["source"] != git("rev-parse", "HEAD") or data["files"] != names(v):
        raise ValueError("Wrong source or version")
    return data


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=["core", "web", "unity", "seal"])
    target = parser.parse_args().target
    version = sync()
    OUT.mkdir(parents=True, exist_ok=True)
    paths = {k: OUT / name for k, name in names(version).items()}
    if target == "core":
        core(paths["core"], version)
    elif target == "web":
        web(paths, version)
    elif target == "unity":
        unity(paths["unity"])
    else:
        seal(paths, version)
