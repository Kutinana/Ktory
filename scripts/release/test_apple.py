import subprocess
import unittest
from unittest.mock import patch

import apple
from plan import select


class AppleArtifacts(unittest.TestCase):
    source = "a" * 40

    def setUp(self):
        self.run = dict(id=71, event="push", path=".github/workflows/ci.yml",
                        head_branch="main", head_sha=self.source, status="completed",
                        conclusion="success", head_repository={"full_name": apple.REPO})
        self.files = [dict(id=i, name=name, expired=False, digest="sha256:" + "1" * 64,
                           workflow_run=dict(id=71, head_sha=self.source))
                      for i, name in enumerate(apple.NAMES.values(), 1)]

    def check(self, run, files):
        def response(path):
            if path.startswith("runs/"):
                self.assertEqual(path, "runs/71/artifacts?per_page=100")
                return {"artifacts": files}
            self.assertIn("head_sha=" + self.source, path)
            return {"workflow_runs": [run]}

        with patch("apple.api", side_effect=response):
            return apple.find(self.source)

    def test_allow_main_ci_and_main_rehearsal(self):
        expected = dict(run=71, unity=1, godot=2)
        self.assertEqual(self.check(self.run, self.files), expected)
        rehearsal = dict(self.run, path=".github/workflows/release.yml", event="workflow_dispatch")
        self.assertEqual(self.check(rehearsal, self.files), expected)

    def test_reject_other_sources_and_incomplete_runs(self):
        for field, value in (("head_sha", "b" * 40), ("event", "pull_request"),
                             ("head_repository", {"full_name": "another/Ktory"}),
                             ("head_branch", "testing"), ("status", "in_progress"),
                             ("path", ".github/workflows/release.yml"), ("conclusion", "failure")):
            with self.subTest(field=field):
                self.assertIsNone(self.check(dict(self.run, **{field: value}), self.files))

    def test_require_both_current_artifacts_from_one_run_with_hashes(self):
        for change in (dict(expired=True), dict(digest=None), dict(digest="sha256:abcd"),
                       dict(workflow_run=dict(id=72, head_sha=self.source)),
                       dict(workflow_run=dict(id=71, head_sha="b" * 40))):
            with self.subTest(change=change):
                self.assertIsNone(self.check(self.run, [self.files[0], dict(self.files[1], **change)]))
        self.assertIsNone(self.check(self.run, self.files[:1]))

    @patch("apple.api", side_effect=subprocess.TimeoutExpired("gh", 25))
    def test_lookup_outage_falls_back_to_a_build(self, _api):
        self.assertIsNone(apple.lookup(self.source))

    def test_after_tag_main_still_builds_and_rolls_without_resealing(self):
        files = [".github/workflows/verify.yml"]
        plan = select(files, version_tagged=True)
        self.assertFalse(plan["full"])
        self.assertTrue(all(plan[engine] for engine in ("rust", "web", "unity", "godot")))
        self.assertTrue(select(files)["full"])
        self.assertTrue(select(files, full=True, version_tagged=True)["full"])
