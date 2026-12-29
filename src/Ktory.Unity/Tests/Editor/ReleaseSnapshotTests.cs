using System.IO;
using UnityEditor;
using UnityEngine;
using Ktory.Core.Common;
using Ktory.Core.Runtime;
using NUnit.Framework;

namespace Ktory.Unity.Editor.Tests
{
    public class ReleaseSnapshotTests
    {
        [Test]
        public void ProjectAssetReimportUsesArchivedBaselineAndPreservesTheCaller()
        {
            string name = "KtoryReleaseTest-" + System.Guid.NewGuid().ToString("N");
            string root = "Assets/" + name;
            string path = root + "/_project.ktr";
            AssetDatabase.CreateFolder("Assets", name);
            var host = new GameObject();
            string history = null;
            try
            {
                File.WriteAllText(path, "@entry: main.ktr");
                File.WriteAllText(root + "/main.ktr", "=> chapter#visit\n: Back");
                File.WriteAllText(root + "/chapter.ktr", "=== visit ===\n  : Inside\n  -> return");
                AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
                var player = host.AddComponent<KtoryPlayer>();
                player.Play(AssetDatabase.LoadAssetAtPath<KtoryProjectAsset>(path));
                var old = player.CurrentSequencer!;
                string save = player.SaveSnapshot();
                string guid = AssetDatabase.AssetPathToGUID(path);
                Assert.IsNotEmpty(guid);
                string archive = Path.Combine("ProjectSettings", "KtoryReleases", guid);
                Assert.IsFalse(Directory.Exists(archive));
                history = archive;
                string directory = Path.Combine(archive, "project");
                Directory.CreateDirectory(directory);
                string file = Path.Combine(directory, old.ScriptFingerprint + ".json");
                File.WriteAllText(file, old.ExportReleaseBaseline());
                player.Stop();
                File.WriteAllText(root + "/main.ktr", ": Added\n=> chapter#visit\n: Back");
                File.WriteAllText(root + "/chapter.ktr", "=== visit ===\n  : Added\n  : Inside\n  -> return");
                AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
                player.project = AssetDatabase.LoadAssetAtPath<KtoryProjectAsset>(path);
                Assert.True(player.LoadSnapshot(save));
                Assert.AreEqual("Inside", player.CurrentSequencer!.CurrentPayload!.Content);
                player.CurrentSequencer.Step();
                Assert.AreEqual("Back", player.CurrentSequencer.CurrentPayload!.Content);
                Assert.AreEqual(1, Directory.GetFiles(directory).Length);
                File.WriteAllText(file, "{}");
                Assert.Throws<KtorySnapshotException>(() => player.LoadSnapshot(save));
                Assert.AreEqual("Back", player.CurrentSequencer.CurrentPayload!.Content);
            }
            finally
            {
                Object.DestroyImmediate(host);
                AssetDatabase.DeleteAsset(root);
                if (history != null && Directory.Exists(history)) Directory.Delete(history, true);
            }
        }

        [Test]
        public void DirectMapSurvivesSkippedReleasesAndRenewsTheSession()
        {
            using var old = new KtorySequencer(": A\n: B\n: C");
            var baseline = old.ExportReleaseBaseline();
            old.Start();
            old.Step();
            var saved = old.ExportSnapshot();

            using var current = new KtorySequencer(": A\n: Added\n: B\n: Next\n: C");
            current.Start();
            var active = current.CurrentPresentationToken;
            Assert.Throws<KtorySnapshotException>(() => current.RestoreReleaseSnapshot(saved));
            Assert.Throws<KtorySnapshotException>(() => current.RestoreReleaseSnapshot(saved, "{}"));
            Assert.AreEqual(active, current.CurrentPresentationToken);
            var map = current.BuildSnapshotMigration(baseline);
            Assert.True(current.RestoreReleaseSnapshot(saved, map).ScriptChanged);
            Assert.AreEqual("B", current.CurrentPayload!.Content);
            Assert.AreNotEqual(active.SessionId, current.CurrentSessionId);
            Assert.False(current.RestoreReleaseSnapshot(current.ExportSnapshot()).ScriptChanged);
            current.Step();
            Assert.AreEqual("Next", current.CurrentPayload!.Content);
        }

        [Test]
        public void DeletedLineCannotRedirectToItsSameKindNeighbour()
        {
            using var old = new KtorySequencer(": Deleted\n: Next");
            old.Start();
            using var current = new KtorySequencer(": Next\n: Last");
            var map = current.BuildSnapshotMigration(old.ExportReleaseBaseline());
            Assert.Throws<KtorySnapshotException>(() => current.RestoreReleaseSnapshot(old.ExportSnapshot(), map));
        }
    }
}
