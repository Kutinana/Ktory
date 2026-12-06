using System;
using System.IO;
using System.Linq;
using Ktory.Core.Parser;
using NUnit.Framework;
using UnityEditor;
using UnityEditor.AssetImporters;
using UnityEngine;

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
        public void ImportCheckWithoutProjectDeclarationsDoesNotWarn()
        {
            var root = Path.Combine(Path.GetTempPath(), "KtoryImportTests-" + Guid.NewGuid().ToString("N"));
            var library = Path.Combine(root, "Library");
            Directory.CreateDirectory(library);
            try
            {
                File.WriteAllText(Path.Combine(library, KtoryTagDeclarations.FileName), "{\"tags\":{}}");
                var project = KtoryImporter.LoadProjectDeclarations(root, message => Assert.Fail(message));
                Assert.That(project.Diagnostics, Is.Empty);
                Assert.That(project.Declarations, Is.Null);
                Assert.That(KtoryLinter.AnalyzeTags(KtoryParser.Parse(Script), project.Declarations), Is.Empty);

                File.WriteAllText(Path.Combine(root, KtoryTagDeclarations.FileName), "{\"tags\":{\"rootTag\":{}}}");
                var package = Path.Combine(root, "Packages", "embedded");
                Directory.CreateDirectory(package);
                File.WriteAllText(Path.Combine(package, KtoryTagDeclarations.FileName), "{\"tags\":{\"packageTag\":{}}}");
                project = KtoryImporter.LoadProjectDeclarations(root, message => Assert.Fail(message));
                Assert.That(project.Declarations!.Tags.Keys, Is.EquivalentTo(new[] { "rootTag", "packageTag" }));
                Assert.That(project.Diagnostics.Single().Diagnostic.Code, Is.EqualTo("KTR_D003"));
            }
            finally
            {
                Directory.Delete(root, true);
            }
        }
    }
}
