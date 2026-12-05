using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Ktory.Unity;
using NUnit.Framework;
using UnityEditor.PackageManager;

public sealed class RuntimeBoundaryTests
{
    [Test]
    public void RuntimeDoesNotReferencePresentationOrInputAssemblies()
    {
        var forbidden = new[] { "Unity.TextMeshPro", "UnityEngine.UI", "Unity.Timeline", "Unity.InputSystem" };
        var refs = typeof(KtoryPlayer).Assembly.GetReferencedAssemblies().Select(x => x.Name);
        CollectionAssert.IsEmpty(refs.Intersect(forbidden), "Place concrete UI/input integrations in Samples~/MinimalUI or project code.");
    }

    [Test]
    public void RuntimeSourceHasNoPresentationOrInputApis()
    {
        var package = PackageInfo.FindForAssembly(typeof(KtoryPlayer).Assembly);
        var dir = Path.Combine(package.resolvedPath, "Runtime", "Unity");
        var forbidden = new Regex(@"\b(TMPro|UnityEngine\.UI|UnityEngine\.Playables|UnityEngine\.Timeline|UnityEngine\.InputSystem|UnityEngine\.Input|Input\s*\.|Cursor\s*\.)|Assets/");
        foreach (var file in Directory.GetFiles(dir, "*.cs", SearchOption.AllDirectories))
        {
            var match = forbidden.Match(File.ReadAllText(file));
            Assert.False(match.Success, $"{file}: '{match.Value}' belongs in Samples~/MinimalUI or project code, not Ktory.Unity.");
        }
    }
}
