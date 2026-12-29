"""Find both tested Apple artifacts from a single trusted run of the release commit."""
import json
import os
import re
import subprocess

REPO = "Kutinana/Ktory"
PRODUCERS = (("ci.yml", "push"), ("release.yml", "workflow_dispatch"))
NAMES = {"unity": "unity-native-apple", "godot": "ktory-godot-bin-apple"}


def api(path):
    return json.loads(subprocess.check_output(
        ["gh", "api", f"repos/{REPO}/actions/{path}"], timeout=25))


def find(source):
    for filename, event in PRODUCERS:
        runs = api(f"workflows/{filename}/runs?branch=main&event={event}"
                   f"&status=success&head_sha={source}&per_page=5")
        for run in runs["workflow_runs"]:
            if not (run["event"] == event and run["path"] == ".github/workflows/" + filename
                    and run["head_branch"] == "main" and run["head_sha"] == source
                    and run["head_repository"]["full_name"] == REPO
                    and run["status"] == "completed" and run["conclusion"] == "success"):
                continue
            artifacts = api(f"runs/{run['id']}/artifacts?per_page=100")["artifacts"]
            files = {a["name"]: a["id"] for a in artifacts
                     if not a["expired"] and a["workflow_run"]["id"] == run["id"]
                     and a["workflow_run"]["head_sha"] == source
                     and re.fullmatch(r"sha256:[0-9a-f]{64}", a.get("digest") or "")}
            if all(name in files for name in NAMES.values()):
                return dict(run=run["id"], **{key: files[name] for key, name in NAMES.items()})


def lookup(source):
    try:
        return find(source)
    except (subprocess.SubprocessError, OSError, ValueError, KeyError, TypeError) as err:
        print(f"Apple artifact lookup unavailable ({type(err).__name__}). Building from source.")


if __name__ == "__main__":
    # The caller already verified the source tag and its ancestry on main.
    match = lookup(os.environ["GITHUB_SHA"])
    if match:
        print(f"Reusing tested Apple libraries from https://github.com/{REPO}/actions/runs/{match['run']}")
        with open(os.environ["GITHUB_OUTPUT"], "a") as out:
            for key, value in match.items():
                print(f"{key}={int(value)}", file=out)
    else:
        print("No matching Apple build. Requesting one macOS runner.")
