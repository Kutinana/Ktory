using System;
using System.IO;
using System.Linq;
using System.Text;
using Ktory.Core.Common;
using Ktory.Core.Runtime;
using UnityEditor;
using UnityEditor.Build;
using UnityEditor.Build.Reporting;
using UnityEngine;

namespace Ktory.Unity.Editor
{
    // Importing or entering Play Mode never promotes an editing draft to a release.
    // Keep pending data on disk because building a Player can reload the domain.
    internal sealed class KtoryReleaseBuild : IPreprocessBuildWithReport, IPostprocessBuildWithReport
    {
        private const string Pending = "Library/Ktory/ReleaseBuild";
        private const string Scratch = "Assets/__KtoryReleaseBuild";
        private const string Maps = Scratch + "/Resources/" + KtoryReleases.ResourceFolder;
        private const string Owner = Scratch + "/.ktory-generated";
        private static readonly Encoding Utf8 = new UTF8Encoding(false);
        public int callbackOrder => int.MaxValue;

        [InitializeOnLoadMethod]
        private static void OnLoad() => EditorApplication.delayCall += CleanupAfterBuild;

        // Postprocess callbacks are not guaranteed for aborted builds.
        private static void CleanupAfterBuild()
        {
            if (BuildPipeline.isBuildingPlayer)
            {
                EditorApplication.delayCall += CleanupAfterBuild;
                return;
            }
            Cleanup();
        }

        private static void Cleanup()
        {
            if (File.Exists(Owner)) AssetDatabase.DeleteAsset(Scratch);
            if (Directory.Exists(Pending)) Directory.Delete(Pending, true);
        }

        public void OnPreprocessBuild(BuildReport report)
        {
            Cleanup();
            bool archive = (report.summary.options & BuildOptions.Development) == 0;
            EditorApplication.delayCall += CleanupAfterBuild;
            try
            {
                foreach (var path in AssetDatabase.GetAllAssetPaths()
                    .Where(p => p.StartsWith("Assets/", StringComparison.Ordinal) && p.EndsWith(".ktr", StringComparison.OrdinalIgnoreCase))
                    .OrderBy(p => p, StringComparer.Ordinal))
                {
                    if (!(AssetImporter.GetAtPath(path) is KtoryImporter)) continue;
                    foreach (var asset in AssetDatabase.LoadAllAssetsAtPath(path))
                    {
                        if (!(asset is TextAsset || asset is KtoryProjectAsset)) continue;
                        if (asset is TextAsset && Path.GetFileName(path) == "_project.ktr") continue;
                        using var sequencer = Open(asset);
                        if (sequencer == null) continue;
                        Prepare(sequencer, KtoryReleases.History(asset)!, archive);
                    }
                }
                if (File.Exists(Owner)) AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            }
            catch (Exception e)
            {
                Cleanup();
                throw new BuildFailedException($"[Ktory] Unable to prepare save migrations. {e.Message}");
            }
        }

        private static KtorySequencer? Open(UnityEngine.Object asset)
        {
            try
            {
                return asset is KtoryProjectAsset project
                    ? KtorySequencer.FromProject(project.Request(null))
                    : new KtorySequencer(((TextAsset)asset).text);
            }
            catch (KtoryException e)
            {
                // A project-only chapter need not parse as a standalone TextAsset.
                // Only skip an unusable entry point. Never discard its history.
                Debug.LogWarning($"[Ktory] Cannot open {AssetDatabase.GetAssetPath(asset)} as {asset.GetType().Name} for release saves. {e.Message}", asset);
                return null;
            }
        }

        private static void Prepare(KtorySequencer current, string history, bool archive)
        {
            string to = current.ScriptFingerprint;
            var target = Path.Combine(history, to + ".json");
            if (Directory.Exists(history))
            {
                foreach (var file in Directory.EnumerateFiles(history, "*.json").OrderBy(p => p, StringComparer.Ordinal))
                {
                    string from = Path.GetFileNameWithoutExtension(file);
                    if (from == to) continue;
                    var map = current.BuildSnapshotMigration(File.ReadAllText(file));
                    if (SnapshotJson.Read(map).Field("data").Str("from") != from)
                        throw new InvalidDataException($"Release fingerprint does not match {file}.");
                    if (!File.Exists(Owner))
                    {
                        if (Directory.Exists(Scratch)) throw new IOException($"Build folder already exists at {Scratch}.");
                        Directory.CreateDirectory(Maps);
                        File.WriteAllText(Owner, "");
                    }
                    var output = Maps + KtoryReleases.Key(from, to) + ".bytes";
                    if (!File.Exists(output)) File.WriteAllText(output, map, Utf8);
                }
            }
            if (!archive || File.Exists(target)) return;
            var pending = Path.Combine(Pending, target);
            Directory.CreateDirectory(Path.GetDirectoryName(pending)!);
            File.WriteAllText(pending, current.ExportReleaseBaseline(), Utf8);
        }

        public void OnPostprocessBuild(BuildReport report)
        {
            try
            {
                if (!Directory.Exists(Pending) || report.summary.result == BuildResult.Failed ||
                    report.summary.result == BuildResult.Cancelled || report.summary.totalErrors != 0) return;
                foreach (var file in Directory.EnumerateFiles(Pending, "*.json", SearchOption.AllDirectories))
                {
                    string target = Path.GetRelativePath(Pending, file);
                    Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                    if (!File.Exists(target)) File.Move(file, target);
                }
            }
            finally { Cleanup(); }
        }
    }
}
