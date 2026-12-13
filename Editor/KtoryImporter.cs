using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.CompilerServices;
using UnityEngine;
using UnityEditor;
using UnityEditor.AssetImporters;
using System.Linq;
using System.Threading;
using Ktory.Core.Runtime;
using Ktory.Core.Parser;

[assembly: InternalsVisibleTo("Ktory.Unity.Editor.Tests")]

namespace Ktory.Unity.Editor
{
    /// <summary>
    /// ScriptedImporter for Ktory narrative script files (*.ktr).
    /// Generates a TextAsset as the main asset and runs static validation during import.
    /// </summary>
    [ScriptedImporter(5, "ktr")]
    public class KtoryImporter : ScriptedImporter
    {
        private static readonly HashSet<string> ExcludedDirectories = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
        {
            "node_modules", ".git", "Library", "Temp", "Logs", "obj", "bin", "artifacts",
            "Intermediate", "Saved", ".godot", "UserSettings", ".vs", ".idea", "Build", "Builds",
            "MemoryCaptures", "Recordings"
        };
        private const string DeclarationDependency = "Ktory/ProjectTagDeclarations";
        private static readonly Dictionary<string, FileSystemWatcher[]> watches = new Dictionary<string, FileSystemWatcher[]>();
        private static bool pollDeclarations;
        private static DateTime nextPoll;
        private static int revision, cachedRevision = -1, registeredRevision = -1;
        private static Hash128? registeredHash;
        private static string declarationsJson = "{}", projectRoot = "";
        private static readonly List<string> discoveryWarnings = new List<string>();
        [Serializable] private sealed class DeclarationCache
        {
            public string json = "{}";
            public string[] warnings = Array.Empty<string>();
        }
        private static string CacheFile => Path.Combine(projectRoot, "Library", "Ktory", "tag-declarations.json");

        [InitializeOnLoadMethod]
        private static void InitializeDeclarations()
        {
            projectRoot = Path.GetDirectoryName(Application.dataPath);
            // Import workers have their own cache. Register dependencies only in the editor.
            if (!AssetDatabase.IsAssetImportWorkerProcess())
                EditorApplication.update += RegisterDeclarations;
            AssemblyReloadEvents.beforeAssemblyReload += CloseWatchers;
            EditorApplication.quitting += CloseWatchers;
        }

        private static void CloseWatchers()
        {
            foreach (var watchers in watches.Values)
                foreach (var watcher in watchers) watcher.Dispose();
            watches.Clear();
        }

        internal static void InvalidateDeclarations() => Interlocked.Increment(ref revision);

        private static void OnDirectoryChange(object sender, FileSystemEventArgs e)
        {
            bool included(string absolutePath) => !Path.GetRelativePath(projectRoot, absolutePath)
                .Split(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar)
                .Any(segment => ExcludedDirectories.Contains(segment) || segment.EndsWith("~", StringComparison.Ordinal));
            if (included(e.FullPath) || e is RenamedEventArgs renamed && included(renamed.OldFullPath))
                InvalidateDeclarations();
        }

        private static FileSystemWatcher Watch(string root, string filter, NotifyFilters notify, bool recursive)
        {
            var watcher = new FileSystemWatcher(root, filter) { IncludeSubdirectories = recursive, NotifyFilter = notify };
            watcher.Created += OnDirectoryChange;
            watcher.Changed += OnDirectoryChange;
            watcher.Deleted += OnDirectoryChange;
            watcher.Renamed += OnDirectoryChange;
            watcher.Error += (_, __) => InvalidateDeclarations();
            try { watcher.EnableRaisingEvents = true; }
            catch { watcher.Dispose(); throw; }
            return watcher;
        }

        private static void UpdateWatchers()
        {
            if (pollDeclarations) return;
            try
            {
                var roots = new HashSet<string> { projectRoot };
                var options = new EnumerationOptions { IgnoreInaccessible = true, AttributesToSkip = FileAttributes.ReparsePoint };
                foreach (var child in new DirectoryInfo(projectRoot).EnumerateDirectories("*", options))
                    if (!ExcludedDirectories.Contains(child.Name) && !child.Name.EndsWith("~", StringComparison.Ordinal)) roots.Add(child.FullName);
                foreach (var path in watches.Keys.Where(path => !roots.Contains(path)).ToArray())
                {
                    foreach (var watcher in watches[path]) watcher.Dispose();
                    watches.Remove(path);
                }
                foreach (var root in roots)
                {
                    if (watches.ContainsKey(root)) continue;
                    // Watching the project root recursively would also subscribe to Library and build outputs.
                    var names = Watch(root, KtoryTagDeclarations.FileName, NotifyFilters.FileName | NotifyFilters.LastWrite | NotifyFilters.Size, root != projectRoot);
                    try { watches.Add(root, new[] { names, Watch(root, "*", NotifyFilters.DirectoryName, root != projectRoot) }); }
                    catch { names.Dispose(); throw; }
                }
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException || ex is NotSupportedException ||
                                       ex is ArgumentException || ex is System.ComponentModel.Win32Exception)
            {
                CloseWatchers();
                pollDeclarations = true;
            }
        }

        private static void PollIfNeeded()
        {
            if (!pollDeclarations || DateTime.UtcNow < nextPoll) return;
            nextPoll = DateTime.UtcNow.AddSeconds(2);
            InvalidateDeclarations();
        }

        private static string ProjectDeclarations()
        {
            if (projectRoot.Length == 0) projectRoot = Path.GetDirectoryName(Application.dataPath);
            // The editor publishes the input before registering its dependency hash.
            // A worker can start an import before a filesystem notification reaches it.
            if (AssetDatabase.IsAssetImportWorkerProcess())
            {
                discoveryWarnings.Clear();
                try
                {
                    using var stream = new FileStream(CacheFile, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
                    using var reader = new StreamReader(stream);
                    var cache = JsonUtility.FromJson<DeclarationCache>(reader.ReadToEnd());
                    if (cache?.json != null)
                    {
                        discoveryWarnings.AddRange(cache.warnings ?? Array.Empty<string>());
                        return cache.json;
                    }
                }
                catch (IOException) {}
                catch (ArgumentException) {}
                return DeclarationJson(projectRoot, discoveryWarnings.Add);
            }
            PollIfNeeded();
            int current = Volatile.Read(ref revision);
            if (cachedRevision != current)
            {
                UpdateWatchers();
                discoveryWarnings.Clear();
                declarationsJson = DeclarationJson(projectRoot, discoveryWarnings.Add);
                cachedRevision = current;
            }
            return declarationsJson;
        }

        private static void RegisterDeclarations()
        {
            PollIfNeeded();
            if (registeredRevision == Volatile.Read(ref revision) || EditorApplication.isCompiling || EditorApplication.isUpdating) return;
            var json = ProjectDeclarations();
            var contents = JsonUtility.ToJson(new DeclarationCache { json = json, warnings = discoveryWarnings.ToArray() });
            var hash = Hash128.Compute(contents);
            if (registeredHash == hash) { registeredRevision = cachedRevision; return; }
            string file = CacheFile;
            Directory.CreateDirectory(Path.GetDirectoryName(file));
            string temporary = file + ".tmp";
            File.WriteAllText(temporary, contents);
            if (File.Exists(file)) File.Replace(temporary, file, null);
            else File.Move(temporary, file);
            AssetDatabase.RegisterCustomDependency(DeclarationDependency, hash);
            registeredHash = hash;
            registeredRevision = cachedRevision;
            AssetDatabase.Refresh();
        }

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
                ctx.DependsOnCustomDependency(DeclarationDependency);
                bool project = ImportStoryProject(ctx, scriptText, out bool projectTagCheckDisabled);
                var report = NativeApi.LintProject(scriptText, ProjectDeclarations());
                foreach (var warning in discoveryWarnings) ctx.LogImportWarning(warning);
                foreach (var item in report.Field("declarationDiagnostics").Elements())
                    ctx.LogImportWarning(FormatDiagnostic(item.Str("path"), item.Field("diagnostic")));
                foreach (var diagnostic in report.Field("scriptDiagnostics").Elements())
                {
                    var code = diagnostic.Str("code");
                    if (project && (diagnostic.Num("severity") == 1 || code == "KTR_W002")) continue;
                    if (projectTagCheckDisabled && StringComparer.Ordinal.Compare(code, "KTR_W007") >= 0 &&
                        StringComparer.Ordinal.Compare(code, "KTR_W012") <= 0) continue;
                    var message = FormatDiagnostic(ctx.assetPath, diagnostic);
                    if (diagnostic.Num("severity") == 1) ctx.LogImportError(message);
                    else ctx.LogImportWarning(message);
                }
            }
            catch (Exception ex) { ctx.LogImportError($"[Ktory Import Error] {ctx.assetPath}: {ex.Message}"); }
        }

        private static bool ImportStoryProject(AssetImportContext context, string currentSource, out bool tagCheckDisabled)
        {
            tagCheckDisabled = false;
            const string declarations = "_project.ktr";
            string asset = context.assetPath.Replace('\\', '/');
            string[] parts = asset.Split('/');
            string root = parts[0] == "Packages" && parts.Length > 2 ? "Packages/" + parts[1] : parts[0];
            string directory = Path.GetDirectoryName(asset)!.Replace('\\', '/');
            for (string? candidate = directory; candidate != null && candidate.Length >= root.Length;
                candidate = Path.GetDirectoryName(candidate)?.Replace('\\', '/'))
            {
                if (!File.Exists(Path.Combine(candidate, declarations))) continue;
                root = candidate;
                break;
            }
            string current = asset.Substring(root.Length + 1);
            var files = new SortedDictionary<string, string>(StringComparer.Ordinal);
            var directories = new Stack<DirectoryInfo>();
            directories.Push(new DirectoryInfo(root));
            while (directories.Count != 0)
            {
                var folder = directories.Pop();
                foreach (var child in folder.EnumerateDirectories())
                    if (!ExcludedDirectories.Contains(child.Name) && !child.Name.EndsWith("~", StringComparison.Ordinal) &&
                        (child.Attributes & FileAttributes.ReparsePoint) == 0) directories.Push(child);
                foreach (var file in folder.EnumerateFiles())
                {
                    if (!file.Extension.Equals(".ktr", StringComparison.OrdinalIgnoreCase) ||
                        (file.Attributes & FileAttributes.ReparsePoint) != 0) continue;
                    string relative = Path.GetRelativePath(root, file.FullName).Replace('\\', '/');
                    files.Add(relative, relative == current ? currentSource : File.ReadAllText(file.FullName));
                }
            }
            if (files.Count <= 1 && !files.ContainsKey(declarations)) return false;

            var project = ScriptableObject.CreateInstance<KtoryProjectAsset>();
            project.name = "Ktory Project";
            project.SetSources(files, current == declarations ? "" : current);
            var inspection = NativeApi.InspectProject(project.Request(null, current, navigation: false));
            tagCheckDisabled = inspection.Field("tagCheckDisabled").Bool();
            project.SetTitles(inspection.Field("titles").Fields()
                .Select(item => new KeyValuePair<string, string>(item.Key, item.Value.String())));
            foreach (var item in inspection.Field("diagnostics").Elements())
                context.LogImportError(FormatDiagnostic(root + "/" + item.Str("filePath"), item));
            foreach (var file in files.Keys)
                if (file != current) context.DependsOnSourceAsset(root + "/" + file);
            context.AddObjectToAsset("project", project);
            if (current == declarations) context.SetMainObject(project);
            return true;
        }

        private static string FormatDiagnostic(string path, SnapshotJson diagnostic) =>
            $"[Ktory {diagnostic.Str("code")}] {path} (Line {diagnostic.Num("line")}, Col {diagnostic.Num("column")}): {diagnostic.Str("message")}";

        internal static SnapshotJson LintProject(string source, string root, Action<string> warn)
        {
            return NativeApi.LintProject(source, DeclarationJson(root, warn));
        }

        private static string DeclarationJson(string root, Action<string> warn) => SnapshotJson.Write(
            ReadDeclarations(root, warn).OrderBy(k => k.Key, StringComparer.Ordinal).ToDictionary(k => k.Key, k => (object?)k.Value));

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
            InvalidateDeclarations();
            foreach (var path in AssetDatabase.GetAllAssetPaths())
                if (path.EndsWith(".ktr", StringComparison.OrdinalIgnoreCase) && AssetImporter.GetAtPath(path) is KtoryImporter)
                    AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceUpdate);
        }
    }

    internal sealed class KtoryDeclarationPostprocessor : AssetPostprocessor
    {
        private static void OnPostprocessAllAssets(string[] imported, string[] deleted, string[] moved, string[] previous)
        {
            bool hasDeclaration(string[] paths) => Array.Exists(paths, p => Path.GetFileName(p) == KtoryTagDeclarations.FileName);
            if (hasDeclaration(imported) || hasDeclaration(deleted) || hasDeclaration(moved) || hasDeclaration(previous))
                KtoryImporter.InvalidateDeclarations();
        }
    }
}
