using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using NUnit.Framework;
using UnityEditor;
using UnityEditor.PackageManager.UI;
using UnityEngine;
using UnityEngine.UIElements;
using PackageInfo = UnityEditor.PackageManager.PackageInfo;

namespace Ktory.Unity.Editor.Tests
{
    public sealed class WelcomeWindowTests
    {
        [Test]
        public void InstalledPackageHasWelcomeAssetsAndAllSampleTargets()
        {
            var package = PackageInfo.FindForAssembly(typeof(KtoryWelcomeWindow).Assembly);
            var assets = "Packages/" + package.name + "/Editor/Welcome/";
            Assert.NotNull(AssetDatabase.LoadAssetAtPath<StyleSheet>(assets + "Welcome.uss"));
            Assert.NotNull(AssetDatabase.LoadAssetAtPath<Texture2D>(assets + "Logo.png"));
            var samples = Sample.FindByPackage(package.name, package.version)
                .Select(item => new WelcomeSample(item)).ToArray();
            CollectionAssert.IsSubsetOf(new[] { "StageStandard", "MinimalUI", "Debugging" },
                samples.Select(s => s.Folder));
            foreach (var sample in samples.Where(s => s.Entry.Length > 0))
                Assert.IsTrue(File.Exists(Path.Combine(sample.Sample.resolvedPath, sample.Entry)), sample.Entry);
        }

        [Test]
        public void AnEditedSampleFromAnOlderVersionIsNotAnImportTarget()
        {
            string root = Path.Combine(Path.GetTempPath(), "KtoryWelcome-" + Guid.NewGuid().ToString("N"));
            string older = Path.Combine(root, "0.5.0", "Stage Standard UI");
            string current = Path.Combine(root, "0.6.0", "Stage Standard UI");
            try
            {
                Assert.IsNull(WelcomeSample.FindCopy(current));
                Directory.CreateDirectory(older);
                File.WriteAllText(Path.Combine(older, "Custom.prefab"), "user changes");
                Assert.AreEqual(older, WelcomeSample.FindCopy(current));
                Assert.IsFalse(Directory.Exists(current));
                Directory.CreateDirectory(current);
                Assert.AreEqual(current, WelcomeSample.FindCopy(current));
            }
            finally
            {
                if (Directory.Exists(root)) Directory.Delete(root, true);
            }
        }

        [TestCase(false, true, true, false)]
        [TestCase(true, false, true, false)]
        [TestCase(true, true, false, false)]
        [TestCase(true, true, true, true)]
        public void UITemplatesRequireTheirAssembliesButNotImportedSettings(bool ui, bool tmp, bool audio, bool enabled)
        {
            Assert.AreEqual(enabled, new WelcomeRequirements(ui, tmp, audio, false).CanCompileUI);
            Assert.AreEqual(enabled, new WelcomeRequirements(ui, tmp, audio, true).CanCompileUI);
        }

        [Test]
        public void UpdateCheckUsesTheResolvedPackageCommitEvenWhenVersionsMatch()
        {
            var hash = new string('a', 40);
            var reference = "{\"object\":{\"sha\":\"" + hash + "\"}}";
            const string manifest = "{\"name\":\"com.ktory.unity\",\"version\":\"0.6.0-preview.1\"}";
            var calls = new System.Collections.Generic.List<string>();
            var result = WelcomeUpdate.Check(url =>
            {
                calls.Add(url);
                return Task.FromResult(calls.Count == 1 ? reference : manifest);
            }).GetAwaiter().GetResult();
            Assert.AreEqual(2, calls.Count);
            StringAssert.EndsWith("/git/ref/heads/upm", calls[0]);
            StringAssert.EndsWith("/" + hash + "/package.json", calls[1]);
            Assert.AreEqual("https://github.com/Kutinana/Ktory.git#" + hash, result.GitUrl);
            Assert.AreEqual(WelcomeUpdate.Match.SameCommit, result.Compare(hash, "0.6.0-preview.1"));
            Assert.AreEqual(WelcomeUpdate.Match.DifferentCommit, result.Compare(new string('b', 40), "0.6.0-preview.1"));
            Assert.AreEqual(WelcomeUpdate.Match.SameVersion, result.Compare(null, "0.6.0-preview.1"));
            Assert.AreEqual(WelcomeUpdate.Match.DifferentVersion, result.Compare(null, "0.5.0"));
        }

        [Test]
        public void UnexpectedUpdateResponseCannotSupplyAnInstallAddress()
        {
            Assert.Throws<FormatException>(() => WelcomeUpdate.Check(_ => Task.FromResult("{}")).GetAwaiter().GetResult());
            var reference = "{\"object\":{\"sha\":\"" + new string('a', 40) + "\"}}";
            Assert.Throws<FormatException>(() => WelcomeUpdate.Check(url => Task.FromResult(
                url.EndsWith("upm") ? reference : "{\"name\":\"other\",\"version\":\"2.0.0\"}")).GetAwaiter().GetResult());
        }

        [Test]
        public void UnattendedImportDoesNotOpenAWindow()
        {
            if (!Application.isBatchMode) Assert.Ignore("Only applies to the unattended editor.");
            Assert.IsFalse(EditorWindow.HasOpenInstances<KtoryWelcomeWindow>());
        }
    }
}
