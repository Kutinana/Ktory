import json
import os
import shutil
import subprocess
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

import branches
import package
import publish
import version
from plan import select


class TempRepo(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        environment = patch.dict(os.environ, {})
        environment.start()
        self.addCleanup(environment.stop)
        os.environ.pop("GITHUB_STEP_SUMMARY", None)
        self.root = Path(tmp.name)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(self.root)


class Versions(TempRepo):
    def setUp(self):
        super().setUp()
        for pattern in ("Cargo.lock", "crates/*/Cargo.toml", "godot/addons/ktory/plugin.cfg",
                        "packages/ktory-wasm/package.json", "src/Ktory.Unity/package.json",
                        "src/Ktory.VSCode/package.json", "src/Ktory.VSCode/CHANGELOG.md"):
            for file in version.ROOT.glob(pattern):
                dest = self.root / file.relative_to(version.ROOT)
                dest.parent.mkdir(exist_ok=True, parents=True)
                shutil.copyfile(file, dest)
        Path("docs/releases").mkdir(parents=True)
        Path("docs/releases/0.8.2.md").write_text("# Ktory 0.8.2\n\n## VS Code\n\n- Fixes\n")

    def test_prepare_check_and_drift(self):
        version.sync(self.root, "0.8.2")
        version.sync(self.root, "0.8.2")
        self.assertEqual(version.sync(self.root, tag="v0.8.2"), "0.8.2")
        self.assertEqual(Path("src/Ktory.VSCode/CHANGELOG.md").read_text().count("## 0.8.2\n"), 1)
        self.assertEqual(Path("Cargo.lock").read_text().count('version = "0.8.2"'), 6)
        for tag in ["js-v0.8.2", "vscode-v0.8.2", "core-v0.8.2", "v0.8.1", "v0.8.2-rc.1"]:
            with self.assertRaises(ValueError):
                version.sync(self.root, tag=tag)
        file = Path("src/Ktory.Unity/package.json")
        file.write_text(file.read_text().replace("preview.1", "preview.2"))
        with self.assertRaisesRegex(ValueError, "Version drift"):
            version.sync(self.root)

    def test_missing_notes_leave_versions_intact(self):
        before = version.read_version(self.root)
        with self.assertRaises(FileNotFoundError):
            version.sync(self.root, "0.9.1")
        self.assertEqual(version.read_version(self.root), before)

    def test_dependency_selection(self):
        self.assertFalse(any(select(["docs/intro.md"]).values()))
        self.assertTrue(select(["src/Ktory.VSCode/package.json"])["web"])
        self.assertFalse(select(["src/Ktory.VSCode/package.json"])["godot"])
        for key in ("rust", "web", "unity", "godot"):
            self.assertTrue(select(["crates/ktory-core/src/lib.rs"])[key])
            self.assertTrue(select([], full=True)[key])
            self.assertTrue(select(["docs/releases/0.6.0.md"])[key])


class Deployment(TempRepo):
    def setUp(self):
        super().setUp()
        self.git = branches.git
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.name", "Test")
        self.git("config", "user.email", "test@example.invalid")
        self.git("commit", "-q", "--allow-empty", "-m", "initial")
        self.git("init", "-q", "--bare", "remote.git")
        self.git("remote", "add", "origin", str(self.root / "remote.git"))
        self.file = Path("site.zip")
        with zipfile.ZipFile(self.file, "w") as archive:
            archive.writestr("index.html", "tested")
        self.tag = "upm-v0.6.0-preview.1"

    def test_same_tree_pin_and_stale_deploy(self):
        proposed = branches.upm_record(self.file, self.tag)
        original = self.git("rev-parse", "HEAD")
        branches.roll("upm", self.file)
        self.assertEqual(proposed, branches.upm_record(self.file, self.tag))
        self.assertEqual(self.git("show", "origin/upm:index.html"), "tested")
        self.git("commit", "-q", "--allow-empty", "-m", "next")
        branches.roll("upm", self.file)
        latest = self.git("rev-parse", "origin/upm")
        self.git("checkout", "-q", "--detach", original)
        branches.roll("upm", self.file)
        self.assertEqual(self.git("rev-parse", "origin/upm"), latest)
        branches.pin_upm(self.file, proposed)
        self.git("fetch", "-q", "--tags", "origin")
        branches.pin_upm(self.file, proposed)
        self.assertEqual(self.git("rev-parse", self.tag), proposed["commit"])
        self.assertNotEqual(proposed["commit"], latest)
        with zipfile.ZipFile(self.file, "w") as archive:
            archive.writestr("index.html", "different")
        with self.assertRaisesRegex(ValueError, "Conflicting"):
            branches.upm_record(self.file, self.tag)

    def test_reject_traversal(self):
        with zipfile.ZipFile(self.file, "w") as archive:
            archive.writestr("../index.html", "untrusted")
        with self.assertRaisesRegex(ValueError, "Invalid path"):
            branches.tree(self.file)

    def test_seal_rejects_post_test_change(self):
        v = version.read_version()
        with patch.object(package, "OUT", self.root / "candidate"):
            package.OUT.mkdir()
            files = {key: package.OUT / name for key, name in package.names(v).items()}
            for file in files.values():
                file.write_bytes(b"sample")
            (package.OUT / "notes.md").write_text("notes")
            (package.OUT / "release.json").write_text(json.dumps(dict(
                version=v, source=self.git("rev-parse", "HEAD"), files=package.names(v))))
            sums = package.OUT / "SHA256SUMS"
            sums.write_text("".join(f"{package.sha(p)}  {p.name}\n" for p in sorted(package.OUT.iterdir())))
            digest = package.sha(sums)
            package.verify_digest(digest)
            files["npm"].write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "Candidate changed"):
                package.verify_digest(digest)


class Channels(TempRepo):
    def setUp(self):
        super().setUp()
        output = patch("publish.report")
        output.start()
        self.addCleanup(output.stop)

    def test_no_write_from_rehearsal(self):
        env = dict(GITHUB_EVENT_NAME="push", GITHUB_REPOSITORY="Kutinana/Ktory",
                   GITHUB_REF="refs/tags/v0.6.0", GITHUB_SHA="abc")
        self.assertTrue(publish.authorized(env, "0.6.0", "abc"))
        for key, value in (("GITHUB_EVENT_NAME", "workflow_dispatch"), ("GITHUB_REF", "refs/heads/main"),
                           ("GITHUB_SHA", "def"), ("GITHUB_REPOSITORY", "fork/Ktory")):
            self.assertFalse(publish.authorized({**env, key: value}, "0.6.0", "abc"))

    @patch("publish.subprocess.run")
    @patch("publish.fetch")
    def test_matches_skip_and_mismatch_stops(self, fetch, execute):
        file = Path("sample.vsix")
        file.write_bytes(b"original")
        fetch.side_effect = (None, b"original", b"different")
        publish.publish_registry("marketplace", "0.6.0", file, False)
        publish.publish_registry("marketplace", "0.6.0", file, True)
        with self.assertRaises(ValueError):
            publish.publish_registry("marketplace", "0.6.0", file, True)
        execute.assert_not_called()

    @patch("publish.subprocess.run")
    @patch("publish.occupied")
    def test_partial_failure_only_retries_missing(self, occupied, execute):
        occupied.side_effect = [True, False, True, False, True]
        execute.side_effect = [subprocess.CalledProcessError(1, "mock"), None]
        for attempt in range(2):
            publish.publish_registry("npm", "0.6.0", Path("sample.tgz"), True)
            if attempt == 0:
                with self.assertRaises(subprocess.CalledProcessError):
                    publish.publish_registry("openvsx", "0.6.0", Path("sample.vsix"), True)
            else:
                publish.publish_registry("openvsx", "0.6.0", Path("sample.vsix"), True)
        self.assertEqual(execute.call_count, 2)
        for call in execute.call_args_list:
            self.assertIn("ovsx@1.4.0", call.args[0])
