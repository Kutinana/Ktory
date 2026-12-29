"""Read-only preflight by default. Only a matching source tag may publish."""
import argparse
import gzip
import json
import os
import subprocess
import time
import urllib.error
import urllib.request

from branches import git, pin_upm, ref
from package import OUT, sha, verify_digest
from version import sync

REPOSITORY = "Kutinana/Ktory"
REGISTRIES = ("npm", "marketplace", "openvsx")


def fetch(url):
    headers = {"User-Agent": "Ktory-release-check"}
    if url.startswith("https://api.github.com/") and os.getenv("GH_TOKEN"):
        headers["Authorization"] = "Bearer " + os.environ["GH_TOKEN"]
    for attempt in range(4):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=45) as response:
                body = response.read()
                return gzip.decompress(body) if response.headers.get("Content-Encoding") == "gzip" else body
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return None
            if e.code != 429 and e.code < 500:
                raise
            if attempt == 3:
                raise
        except (TimeoutError, urllib.error.URLError):
            if attempt == 3:
                raise
        time.sleep(2**attempt)


def url(channel, v):
    return {
        "npm": f"https://registry.npmjs.org/ktory-wasm/-/ktory-wasm-{v}.tgz",
        "openvsx": f"https://open-vsx.org/api/ktory/ktory/{v}/file/ktory.ktory-{v}.vsix",
        "marketplace": f"https://marketplace.visualstudio.com/_apis/public/gallery/publishers/ktory/vsextensions/ktory/{v}/vspackage",
    }[channel]


def occupied(channel, v, file):
    if channel in ("openvsx", "npm"):
        metadata = (f"https://open-vsx.org/api/ktory/ktory/{v}" if channel == "openvsx"
                    else f"https://registry.npmjs.org/ktory-wasm/{v}")
        result = fetch(metadata)
        if result is None:
            return False
        if json.loads(result)["version"] != v:
            raise ValueError(f"{channel}: unexpected version in registry response")
    remote = fetch(url(channel, v))
    if remote is None and channel == "marketplace":
        return False
    if remote is not None and channel == "marketplace" and remote.startswith(b"\x1f\x8b"):
        remote = gzip.decompress(remote)
    if remote != file.read_bytes():
        raise ValueError(f"{channel}: {v} is occupied and its contents could not be verified")
    return True


def report(message):
    print(message, flush=True)
    if os.getenv("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
            print("- " + message, file=summary)


def publish_registry(name, v, file, write):
    if occupied(name, v, file):
        report(f"{name} {v} already matches byte for byte. Skipping.")
        return
    if not write:
        report(f"{name} {v} available")
        return
    command = {
        "npm": ["npm", "publish", str(file), "--access", "public", "--provenance"],
        "marketplace": ["npx", "--yes", "@vscode/vsce@4.1.1", "publish", "--oidc", "--packagePath", str(file)],
        "openvsx": ["npx", "--yes", "ovsx@1.4.0", "publish", str(file), "--trusted-publishing"],
    }[name]
    subprocess.run(command, check=True)
    for _ in range(40):
        if occupied(name, v, file):
            report(f"{name} {v} published and verified")
            return
        time.sleep(10)
    raise RuntimeError(f"{name} did not return the published file in time. Retry failed jobs.")


def github(v, write):
    tag = "v" + v
    assets = {f.name: f for f in OUT.iterdir() if f.name != "notes.md"}
    result = fetch(f"https://api.github.com/repos/{REPOSITORY}/releases/tags/{tag}")
    if result is None:
        if not write:
            report(f"GitHub Release {tag} available")
            return
        subprocess.run(["gh", "release", "create", tag, "--verify-tag", "--title", f"Ktory {v}",
                        "--notes-file", OUT / "notes.md", *assets.values()], check=True)
        return
    release = json.loads(result)
    if release["draft"] or release["tag_name"] != tag:
        raise ValueError("Unexpected existing release")
    for asset in release["assets"]:
        file = assets.pop(asset["name"], None)
        if not file or asset.get("digest") != "sha256:" + sha(file):
            raise ValueError(f"Conflicting or unverifiable release asset {asset['name']}")
    if assets:
        raise ValueError(f"Incomplete existing release, inspect missing files: {sorted(assets)}")
    report(f"Existing GitHub Release {tag} matches")


def authorized(env, version, source):
    return (env.get("GITHUB_EVENT_NAME") == "push"
            and env.get("GITHUB_REPOSITORY") == REPOSITORY
            and env.get("GITHUB_REF") == "refs/tags/v" + version
            and env.get("GITHUB_SHA") == source)


def run(channel, digest):
    write = channel != "check"
    data = verify_digest(digest)
    v = sync()
    if write and not authorized(os.environ, v, data["source"]):
        raise ValueError("Only a matching version tag pushed to the upstream repository can publish")
    if write and ref("refs/tags/v" + v) != data["source"]:
        raise ValueError("Remote source tag moved or is missing")
    if ref("refs/tags/v" + v) not in (None, data["source"]):
        raise ValueError("Source version already used by another commit")
    upm = data["unity"]
    if ref("refs/tags/" + upm["tag"]) not in (None, upm["commit"]):
        raise ValueError("Conflicting UPM tag")
    if not write:
        report(f"Read-only release rehearsal for {v} from {data['source']}")
        report(f"Verified {len(data['files'])} archives. Unity {upm['tag']} → {upm['commit']}")
    for name in REGISTRIES:
        if not write or channel == name:
            package = data["files"]["npm" if name == "npm" else "vsix"]
            publish_registry(name, v, OUT / package, write)
    if channel == "unity":
        pin_upm(OUT / data["files"]["unity"], upm)
    if not write or channel == "github":
        github(v, write)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("channel", choices=["check", *REGISTRIES, "unity", "github"])
    run(parser.parse_args().channel, os.environ["CANDIDATE_SHA256"])
