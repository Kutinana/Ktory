using System;
using System.Collections.Generic;
using System.IO;
using UnityEngine;
using Object = UnityEngine.Object;

namespace Ktory.Unity.Stage
{
    /// <summary>Optional replacement for Resources, e.g. a project-owned preloaded Addressables catalog.</summary>
    public abstract class StageAssets : MonoBehaviour
    {
        public abstract Object Find(string relativePath, Type type);
    }

    internal sealed class StageResolver
    {
        private readonly StageStandard stage;
        private readonly HashSet<string> warnings = new HashSet<string>();
        private static readonly string[] Images = { ".webp", ".png", ".jpg", ".jpeg" };
        private static readonly string[] Audio = { ".ogg", ".mp3", ".wav" };
        private static readonly Dictionary<string, string[]> Folders = new Dictionary<string, string[]> {
            ["bg"] = new[] { "backgrounds" }, ["cg"] = new[] { "cg", "backgrounds" },
            ["portrait"] = new[] { "portraits" }, ["bgm"] = new[] { "audio", "bgm" },
            ["ambience"] = new[] { "audio", "ambience", "bgm" },
            ["se"] = new[] { "audio", "se" }, ["voice"] = new[] { "audio", "voice" }
        };

        internal StageResolver(StageStandard stage) { this.stage = stage; }

        internal T Load<T>(string kind, StageCue item) where T : Object
        {
            if (item == null || item.Empty) return null;
            string stem = Path.ChangeExtension(item.id, null);
            var ids = string.IsNullOrEmpty(item.expression) ? new[] { item.id } :
                new[] { stem + "_" + item.expression, stem + "/" + item.expression, item.expression, item.id };
            var paths = new List<string>();
            foreach (string id in ids)
            {
                if (id.StartsWith("/") || id.Contains(":") || id.Contains("\\") || Array.IndexOf(id.Split('/'), "..") >= 0) continue;
                var extensions = Path.HasExtension(id) ? new[] { "" } : typeof(T) == typeof(AudioClip) ? Audio : Images;
                foreach (string folder in Folders[kind])
                foreach (string ext in extensions)
                {
                    var path = (stage.assetRoot.Trim('/') + "/" + folder + "/" + id + ext).TrimStart('/');
                    paths.Add(path);
                    T asset;
                    if (stage.provider != null) asset = stage.provider.Find(path, typeof(T)) as T;
                    else
                    {
                        // Resources uses extensionless keys. The editor checks the actual source suffix too.
                        asset = Resources.Load<T>(Path.ChangeExtension(path, null));
#if UNITY_EDITOR
                        if (asset != null && !UnityEditor.AssetDatabase.GetAssetPath(asset).EndsWith("/" + path, StringComparison.OrdinalIgnoreCase))
                            asset = null;
#endif
                    }
                    if (asset == null) continue;
                    if (id != ids[0]) Warn($"Stage line {item.expressionLine}: expression '{item.expression}' fell back to {path}.");
                    return asset;
                }
            }
            Warn($"Stage line {item.line}: missing {kind} '{item.id}' ({string.Join(", ", paths)}).");
            return null;
        }

        private void Warn(string warning)
        {
            if (warnings.Add(warning)) Debug.LogWarning(warning, stage);
        }
    }
}
