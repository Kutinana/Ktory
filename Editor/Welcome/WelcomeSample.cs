using System;
using System.IO;
using System.Linq;
using UnityEditor;
using UnityEditor.PackageManager.UI;

namespace Ktory.Unity.Editor
{
    // Unity owns the sample list, destination paths and import operation. Templates
    // become project files on import, including when they're from an older release.
    internal readonly struct WelcomeSample
    {
        internal readonly Sample Sample;
        internal readonly string Folder;
        internal readonly string? Existing;
        internal readonly string Entry;
        internal bool IsStage => Folder == "StageStandard";
        internal bool IsProbe => Folder == "Debugging";

        internal WelcomeSample(Sample sample)
        {
            Sample = sample;
            Folder = Path.GetFileName(sample.resolvedPath.TrimEnd('/', '\\'));
            Existing = FindCopy(sample.importPath);
            Entry = Folder switch
            {
                "StageStandard" => "StageStandard.prefab",
                "MinimalUI" => "MinimalUI.prefab",
                "Debugging" => "DebuggableKtoryProbe.cs",
                _ => ""
            };
        }

        internal static string? FindCopy(string destination)
        {
            if (Directory.Exists(destination)) return destination;
            // Assets/Samples/<package>/<version>/<display name>. Importing a second
            // copy would duplicate scripts and GUIDs even if the first was edited.
            var target = new DirectoryInfo(destination);
            var package = target.Parent?.Parent;
            if (package == null || !package.Exists) return null;
            return package.EnumerateDirectories()
                .Select(version => Path.Combine(version.FullName, target.Name))
                .Where(Directory.Exists).OrderBy(path => path, StringComparer.Ordinal).FirstOrDefault();
        }

        internal string? SelectionPath()
        {
            var copy = FindCopy(Sample.importPath);
            if (copy == null) return null;
            var file = Path.Combine(copy, Entry);
            return FileUtil.GetProjectRelativePath(File.Exists(file) ? file : copy).Replace('\\', '/');
        }

        internal bool Import()
        {
            // Recheck at click time in case Package Manager changed the project
            // since our last repaint. Never request OverridePreviousImports.
            if (FindCopy(Sample.importPath) != null || !Directory.Exists(Sample.resolvedPath))
                return false;
            return Sample.Import(Sample.ImportOptions.None);
        }
    }
}
