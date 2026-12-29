"""Project sealed archives into Git trees, without checking out a deployment branch."""
import hashlib
import os
import re
import subprocess
import tarfile
import tempfile
import zipfile
from pathlib import Path, PurePosixPath


def git(*args, env=None):
    return subprocess.check_output(["git", *args], text=True, env=env).strip()


def ref(name):
    # Do not use ambiguous short branch/tag names.
    if subprocess.run(["git", "show-ref", "--verify", "--quiet", name]).returncode:
        return None
    return git("rev-parse", name + "^{commit}")


def unpack(archive, directory):
    def write(name, data):
        parts = PurePosixPath(name)
        if parts.is_absolute() or any(p.lower() in ("..", ".git") for p in parts.parts):
            raise ValueError(f"Invalid path in archive: {name}")
        path = directory / parts
        path.parent.mkdir(exist_ok=True, parents=True)
        with path.open("xb") as out:
            out.write(data)

    if archive.suffix == ".tgz":
        with tarfile.open(archive, "r:gz") as package:
            for entry in package:
                if not entry.isfile() or not entry.name.startswith("package/"):
                    raise ValueError("Unexpected UPM archive entry")
                write(entry.name[len("package/"):], package.extractfile(entry).read())
    else:
        with zipfile.ZipFile(archive) as package:
            for entry in package.namelist():
                write(entry, package.read(entry))


def tree(archive):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / "files"
        root.mkdir()
        unpack(archive, root)
        env = dict(os.environ, GIT_INDEX_FILE=str(root.parent / "index"), GIT_WORK_TREE=str(root))
        git("-c", "core.autocrlf=false", "add", "-f", "-A", env=env)
        return git("write-tree", env=env)


def source_of(commit):
    match = re.search(r" from ([0-9a-f]{40})\b", git("show", "-s", "--format=%s", commit))
    return match[1] if match else None


def project(branch, tree_id, parent):
    """Fixed metadata lets verification and publication independently derive the same commit."""
    source = git("rev-parse", "HEAD")
    kind = "upm" if branch == "upm" else "reader"
    product = "unified com.ktory.unity" if branch == "upm" else "static site"
    message = f"chore({kind}): publish {product} from {source}"
    env = os.environ.copy()
    for role in ("AUTHOR", "COMMITTER"):
        env[f"GIT_{role}_NAME"] = "github-actions[bot]"
        env[f"GIT_{role}_EMAIL"] = "41898282+github-actions[bot]@users.noreply.github.com"
        env[f"GIT_{role}_DATE"] = git("show", "-s", "--format=%cI", source)
    parents = ["-p", parent] if parent else []
    return git("commit-tree", tree_id, *parents, "-m", message, env=env)


def upm_record(archive, tag):
    tree_id = tree(archive)
    source = git("rev-parse", "HEAD")
    pinned = ref("refs/tags/" + tag)
    parent = ref("refs/remotes/origin/upm")
    # A rerun can find the same source at the tip, or an already pinned package.
    candidate = pinned or parent
    if candidate and source_of(candidate) == source and git("rev-parse", candidate + "^{tree}") == tree_id:
        return dict(commit=candidate, tree=tree_id, tag=tag,
                    parent=git("show", "-s", "--format=%P", candidate) or None)
    if pinned:
        raise ValueError(f"Conflicting immutable Unity tag {tag}")
    return dict(commit=project("upm", tree_id, parent), tree=tree_id, tag=tag, parent=parent)


def pin_upm(archive, record):
    if tree(archive) != record["tree"]:
        raise ValueError("UPM tree differs from verified archive")
    commit = record["commit"]
    missing = subprocess.run(["git", "cat-file", "-e", commit]).returncode
    if missing and project("upm", record["tree"], record["parent"]) != commit:
        raise ValueError("Could not reproduce the verified UPM commit")
    if source_of(commit) != git("rev-parse", "HEAD") or git("rev-parse", commit + "^{tree}") != record["tree"]:
        raise ValueError("UPM package is from a different source")
    tag = "refs/tags/" + record["tag"]
    existing = ref(tag)
    if existing and existing != commit:
        raise ValueError(f"Refusing to move {tag}")
    if not existing:
        git("push", "origin", commit + ":" + tag)


def roll(branch, archive):
    source = git("rev-parse", "HEAD")
    parent = ref("refs/remotes/origin/" + branch)
    if parent:
        previous = source_of(parent)
        if not previous or subprocess.run(["git", "merge-base", "--is-ancestor", previous, source]).returncode:
            print(f"Keeping {branch} at {parent}: newer or unrelated source")
            return
        if previous == source:
            print(f"{branch} already tracks this source")
            return
    commit = project(branch, tree(archive), parent)
    # No force. Concurrent external writes must be inspected instead of discarded.
    git("push", "origin", f"{commit}:refs/heads/{branch}")


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("branch", choices=["upm", "deploy-reader"])
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    if hashlib.sha256(args.archive.read_bytes()).hexdigest() != os.environ["EXPECTED_SHA256"]:
        raise ValueError("Archive did not match the original build")
    roll(args.branch, args.archive)
