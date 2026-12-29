using System;
using Ktory.Core.Common;
using Ktory.Core.Runtime;
using UnityEngine;
#if UNITY_EDITOR
using System.IO;
using UnityEditor;
#endif

namespace Ktory.Unity
{
    internal static class KtoryReleases
    {
        // A player contains only direct maps. Baselines stay in the source project.
        internal const string ResourceFolder = "Ktory/SaveMigrations/";
        internal static string Key(string from, string to) => from + "_" + to;

        internal static string? Find(KtorySequencer sequencer, string save, UnityEngine.Object asset)
        {
            string from = SnapshotJson.Read(save).Field("scriptFingerprint").String().ToLowerInvariant();
            if (from.Length != 64 || !Array.TrueForAll(from.ToCharArray(), Uri.IsHexDigit))
                throw new KtorySnapshotException("Invalid snapshot.scriptFingerprint.");
            string to = sequencer.ScriptFingerprint;
            if (from == to) return null;
#if UNITY_EDITOR
            // Preview a release save against the working copy without recording a build.
            var directory = History(asset);
            if (directory == null) return null;
            var file = Path.Combine(directory, from + ".json");
            try
            {
                return File.Exists(file) ? sequencer.BuildSnapshotMigration(File.ReadAllText(file)) : null;
            }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException || e is KtoryException)
            {
                throw new KtorySnapshotException($"Could not read Ktory release {from}. {e.Message}");
            }
#else
            var map = Resources.Load<TextAsset>(ResourceFolder + Key(from, to));
            return map == null ? null : map.text;
#endif
        }

#if UNITY_EDITOR
        internal static string? History(UnityEngine.Object asset)
        {
            var path = AssetDatabase.GetAssetPath(asset);
            if (string.IsNullOrEmpty(path)) return null;
            var guid = AssetDatabase.AssetPathToGUID(path);
            if (string.IsNullOrEmpty(guid)) return null;
            // A .ktr may provide both a TextAsset and a linked project subasset.
            return Path.Combine("ProjectSettings", "KtoryReleases", guid, asset is KtoryProjectAsset ? "project" : "script");
        }
#endif
    }
}
