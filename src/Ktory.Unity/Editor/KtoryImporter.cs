using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.CompilerServices;
using UnityEngine;
using UnityEditor;
using UnityEditor.AssetImporters;
using System.Linq;
using Ktory.Core.Runtime;
using Ktory.Core.Parser;

[assembly: InternalsVisibleTo("Ktory.Unity.Editor.Tests")]

namespace Ktory.Unity.Editor
{
    /// <summary>
    /// ScriptedImporter for Ktory narrative script files (*.ktr).
    /// Generates a TextAsset as the main asset and runs static validation during import.
    /// </summary>
    [ScriptedImporter(3, "ktr")]
    public class KtoryImporter : ScriptedImporter
    {
        private static readonly HashSet<string> ExcludedDirectories = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
        {
            "node_modules", ".git", "Library", "Temp", "Logs", "obj", "bin", "artifacts",
            "Intermediate", "Saved", ".godot", "UserSettings", ".vs", ".idea", "Build", "Builds",
            "MemoryCaptures", "Recordings"
        };

        public override void OnImportAsset(AssetImportContext ctx)
        {
            string scriptText;
            try
            {
                scriptText = File.ReadAllText(ctx.assetPath);
            }
            catch (Exception ex)
            {
                ctx.LogImportError($"Failed to read file {ctx.assetPath}: {ex.Message}");
                return;
            }

            // Create TextAsset as the main imported asset so it can be assigned to Unity serialized fields
            var textAsset = new TextAsset(scriptText);
            ctx.AddObjectToAsset("main", textAsset);
            ctx.SetMainObject(textAsset);

            try
            {
                var report = LintProject(scriptText, Path.GetDirectoryName(Application.dataPath)!, message => ctx.LogImportWarning(message));
                foreach (var item in report.Field("declarationDiagnostics").Elements())
                    ctx.LogImportWarning(FormatDiagnostic(item.Str("path"), item.Field("diagnostic")));
                foreach (var diagnostic in report.Field("scriptDiagnostics").Elements())
                {
                    var message = FormatDiagnostic(ctx.assetPath, diagnostic);
                    if (diagnostic.Num("severity") == 1) ctx.LogImportError(message);
                    else ctx.LogImportWarning(message);
                }
            }
            catch (Exception ex) { ctx.LogImportError($"[Ktory Import Error] {ctx.assetPath}: {ex.Message}"); }
        }

        private static string FormatDiagnostic(string path, SnapshotJson diagnostic) =>
            $"[Ktory {diagnostic.Str("code")}] {path} (Line {diagnostic.Num("line")}, Col {diagnostic.Num("column")}): {diagnostic.Str("message")}";

        internal static SnapshotJson LintProject(string source, string root, Action<string> warn)
        {
            var files = ReadDeclarations(root, warn);
            return NativeApi.LintProject(source, SnapshotJson.Write(files.ToDictionary(k => k.Key, k => (object?)k.Value)));
        }

        private static Dictionary<string, string> ReadDeclarations(string root, Action<string> warn)
        {
            var files = new Dictionary<string, string>(StringComparer.Ordinal);
            var directories = new Stack<DirectoryInfo>();
            var options = new EnumerationOptions
            {
                IgnoreInaccessible = true,
                AttributesToSkip = FileAttributes.ReparsePoint
            };
            directories.Push(new DirectoryInfo(root));
            while (directories.Count > 0)
            {
                var directory = directories.Pop();
                try
                {
                    foreach (var file in directory.EnumerateFiles(KtoryTagDeclarations.FileName, options))
                    {
                        if (file.Name != KtoryTagDeclarations.FileName) continue;
                        var relative = Path.GetRelativePath(root, file.FullName).Replace('\\', '/');
                        try
                        {
                            files.Add(relative, File.ReadAllText(file.FullName));
                        }
                        catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
                        {
                            warn($"[Ktory] Could not read {relative}: {ex.Message}");
                        }
                    }

                    foreach (var child in directory.EnumerateDirectories("*", options))
                        if (!ExcludedDirectories.Contains(child.Name) && !child.Name.EndsWith("~", StringComparison.Ordinal))
                            directories.Push(child);
                }
                catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
                {
                    warn($"[Ktory] Could not search {directory.FullName}: {ex.Message}");
                }
            }

            return files;
        }

        [MenuItem("Tools/Ktory/Recheck Scripts")]
        private static void RecheckScripts()
        {
            foreach (var path in AssetDatabase.GetAllAssetPaths())
                if (path.EndsWith(".ktr", StringComparison.OrdinalIgnoreCase) && AssetImporter.GetAtPath(path) is KtoryImporter)
                    AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceUpdate);
        }
    }
}
