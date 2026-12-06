using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.CompilerServices;
using UnityEngine;
using UnityEditor;
using UnityEditor.AssetImporters;
using Ktory.Core.Ast;
using Ktory.Core.Parser;
using Ktory.Core.Common;

[assembly: InternalsVisibleTo("Ktory.Unity.Editor.Tests")]

namespace Ktory.Unity.Editor
{
    /// <summary>
    /// ScriptedImporter for Ktory narrative script files (*.ktr).
    /// Generates a TextAsset as the main asset and runs static validation during import.
    /// </summary>
    [ScriptedImporter(2, "ktr")]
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

            KtoryFile file;
            try
            {
                file = KtoryParser.Parse(scriptText);
            }
            catch (KtoryException ex)
            {
                ctx.LogImportError($"[Ktory Syntax Error] {ctx.assetPath} (Line {ex.Line}, Col {ex.Column}): {ex.Message}");
                return;
            }
            catch (Exception ex)
            {
                ctx.LogImportError($"[Ktory Import Error] {ctx.assetPath}: {ex.Message}");
                return;
            }

            var projectRoot = Path.GetDirectoryName(Application.dataPath)!;
            var project = LoadProjectDeclarations(projectRoot, message => ctx.LogImportWarning(message));
            foreach (var item in project.Diagnostics)
            {
                var diagnostic = item.Diagnostic;
                ctx.LogImportWarning($"[Ktory {diagnostic.Code}] {item.Path} (Line {diagnostic.Line}, Col {diagnostic.Column}): {diagnostic.Message}");
            }
            foreach (var diagnostic in KtoryLinter.AnalyzeTags(file, project.Declarations))
                ctx.LogImportWarning($"[Ktory {diagnostic.Code}] {ctx.assetPath} (Line {diagnostic.Line}, Col {diagnostic.Column}): {diagnostic.Message}");
        }

        internal static KtoryTagDeclarationMergeResult LoadProjectDeclarations(string root, Action<string> warn)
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

            return KtoryTagDeclarations.Merge(files);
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
