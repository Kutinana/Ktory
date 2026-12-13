using System;
using System.Collections;
using System.IO;
using System.Linq;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;
using NUnit.Framework;
using UnityEditor;
using UnityEditor.AssetImporters;
using UnityEngine;
using UnityEngine.TestTools;

namespace Ktory.Unity.Editor.Tests
{
    public class TagDeclarationImportTests
    {
        private const string UnknownTag = "ktoryTestUnlistedTag";
        private const string Script = ": Test line ." + UnknownTag;

        [TestCase("", true)]
        [TestCase("@tagCheck: off\n", false)]
        public void ProjectTagsAreImportWarningsAndScriptStillImports(string header, bool expectWarning)
        {
            var name = "KtoryTagImportTests-" + Guid.NewGuid().ToString("N");
            var folder = "Assets/" + name;
            var scriptPath = folder + "/story.ktr";
            var declarationPath = folder + "/" + KtoryTagDeclarations.FileName;
            AssetDatabase.CreateFolder("Assets", name);
            try
            {
                File.WriteAllText(declarationPath, "{\"tags\":{\"ktoryTestKnownTag\":{}}}");
                AssetDatabase.ImportAsset(declarationPath, ImportAssetOptions.ForceSynchronousImport);
                File.WriteAllText(scriptPath, header + Script);
                AssetDatabase.ImportAsset(scriptPath, ImportAssetOptions.ForceSynchronousImport);

                var asset = AssetDatabase.LoadAssetAtPath<TextAsset>(scriptPath);
                Assert.That(asset, Is.Not.Null);
                Assert.That(asset.text, Is.EqualTo(header + Script));
                var entries = AssetImporter.GetImportLog(scriptPath)?.logEntries ?? Array.Empty<ImportLog.ImportLogEntry>();
                var warnings = entries.Where(entry => entry.message.Contains("KTR_W007") && entry.message.Contains(UnknownTag)).ToArray();
                Assert.That(warnings.Length, Is.EqualTo(expectWarning ? 1 : 0));
                if (expectWarning)
                {
                    Assert.That(warnings[0].flags.HasFlag(ImportLogFlags.Warning), Is.True);
                    StringAssert.Contains($"{scriptPath} (Line 1, Col", warnings[0].message);
                }
            }
            finally
            {
                AssetDatabase.DeleteAsset(folder);
            }
        }

        [Test]
        public void ProjectImportKeepsTagPolicyAndReimportsEditedChapters()
        {
            var name = "KtoryProjectImportTests-" + Guid.NewGuid().ToString("N");
            var folder = "Assets/" + name;
            var project = folder + "/_project.ktr";
            var chapter = folder + "/chapter.ktr";
            AssetDatabase.CreateFolder("Assets", name);
            try
            {
                File.WriteAllText(project, "@entry: main.ktr\n@defaultLang: en\n@title: en=\"Test Project\"\n" +
                    "@tagCheck: off\n@speaker actor: en=\"Shared\"");
                File.WriteAllText(folder + "/main.ktr", ": Opening\n=> ./chapter.ktr#scene\n: Returned");
                foreach (var line in new[] { "Original", "Revised chapter" })
                {
                    File.WriteAllText(chapter, $"=== scene ===\n  actor: {line} .{UnknownTag}\n  -> return");
                    // Only the chapter changes on the second pass. Let Unity invalidate its dependents.
                    AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
                    var asset = AssetDatabase.LoadAssetAtPath<KtoryProjectAsset>(project);
                    Assert.IsNotNull(asset);
                    Assert.AreEqual("Test Project", asset.GetTitle("en"));
                    var log = AssetImporter.GetImportLog(chapter)?.logEntries ?? Array.Empty<ImportLog.ImportLogEntry>();
                    Assert.IsFalse(log.Any(e => e.message.Contains("KTR_W007") && e.message.Contains(UnknownTag)));

                    var host = new GameObject();
                    try
                    {
                        var player = host.AddComponent<KtoryPlayer>();
                        player.Play(asset);
                        var sequence = player.CurrentSequencer!;
                        Assert.AreEqual("Opening", sequence.CurrentPayload!.Content);
                        sequence.Step();
                        Assert.AreEqual("Shared", sequence.CurrentPayload!.Speaker);
                        Assert.AreEqual(line, sequence.CurrentPayload.Content);
                        sequence.Step();
                        Assert.AreEqual("Returned", sequence.CurrentPayload!.Content);
                    }
                    finally { UnityEngine.Object.DestroyImmediate(host); }
                }
            }
            finally { AssetDatabase.DeleteAsset(folder); }
        }

        [UnityTest]
        public IEnumerator ExternalDeclarationEditsReimportDependentScripts()
        {
            var name = "KtoryDependencyTest-" + Guid.NewGuid().ToString("N");
            var assets = "Assets/" + name;
            var script = assets + "/story.ktr";
            var outsideAssets = Path.GetFullPath(name);
            var declaration = Path.Combine(outsideAssets, KtoryTagDeclarations.FileName);
            AssetDatabase.CreateFolder("Assets", name);
            Directory.CreateDirectory(outsideAssets);
            bool warned() => (AssetImporter.GetImportLog(script)?.logEntries ?? Array.Empty<ImportLog.ImportLogEntry>())
                .Any(e => e.message.Contains("KTR_W007") && e.message.Contains(UnknownTag));
            IEnumerator waitFor(bool warning)
            {
                var deadline = EditorApplication.timeSinceStartup + 10;
                while (warned() != warning && EditorApplication.timeSinceStartup < deadline) yield return null;
                Assert.AreEqual(warning, warned(), "Dependent .ktr was not reimported after a declaration change");
            }
            try
            {
                File.WriteAllText(script, Script);
                AssetDatabase.ImportAsset(script, ImportAssetOptions.ForceSynchronousImport);
                // An imported UI sample may already supply a project-wide declaration file.
                bool baseline = warned();
                File.WriteAllText(declaration, "{\"tags\":{\"differentTag\":{}}}");
                yield return waitFor(true);
                File.WriteAllText(declaration, "{\"tags\":{\"" + UnknownTag + "\":{}}}");
                yield return waitFor(false);
                File.Move(declaration, declaration + ".disabled");
                yield return null;
                File.WriteAllText(declaration, "{\"tags\":{\"differentTag\":{}}}");
                yield return waitFor(true);
                if (baseline)
                {
                    // Make deletion flip the warning in projects with or without a sample.
                    File.WriteAllText(declaration, "{\"tags\":{\"" + UnknownTag + "\":{}}}");
                    yield return waitFor(false);
                }
                File.Delete(declaration);
                yield return waitFor(baseline);
            }
            finally
            {
                AssetDatabase.DeleteAsset(assets);
                Directory.Delete(outsideAssets, true);
            }
        }

        [Test]
        public void ImportCheckWithoutProjectDeclarationsDoesNotWarn()
        {
            var root = Path.Combine(Path.GetTempPath(), "KtoryImportTests-" + Guid.NewGuid().ToString("N"));
            var library = Path.Combine(root, "Library");
            Directory.CreateDirectory(library);
            try
            {
                File.WriteAllText(Path.Combine(library, KtoryTagDeclarations.FileName), "{\"tags\":{}}");
                var report = KtoryImporter.LintProject(Script, root, message => Assert.Fail(message));
                Assert.That(report.Field("declarationDiagnostics").Elements(), Is.Empty);
                Assert.That(report.Field("scriptDiagnostics").Elements(), Is.Empty);

                File.WriteAllText(Path.Combine(root, KtoryTagDeclarations.FileName), "{\"tags\":{\"rootTag\":{}}}");
                var package = Path.Combine(root, "Packages", "embedded");
                Directory.CreateDirectory(package);
                File.WriteAllText(Path.Combine(package, KtoryTagDeclarations.FileName), "{\"tags\":{\"packageTag\":{}}}");
                report = KtoryImporter.LintProject(": Test .rootTag.packageTag", root, message => Assert.Fail(message));
                Assert.That(report.Field("scriptDiagnostics").Elements(), Is.Empty);
                var diagnostic = report.Field("declarationDiagnostics").Elements().Single().Field("diagnostic");
                Assert.That(diagnostic.Str("code"), Is.EqualTo("KTR_D003"));
            }
            finally
            {
                Directory.Delete(root, true);
            }
        }
    }
}
