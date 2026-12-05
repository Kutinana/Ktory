using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Text.Json;
using Ktory.Core.Ast;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;
using Ktory.Wasm;
using Xunit;

namespace Ktory.Core.Tests
{
    /// <summary>
    /// Every script shipped to users (reader catalog, website showcase) must parse with the current syntax.
    /// When this fails, update the sample to the current syntax rather than relaxing the parser.
    /// </summary>
    public class BundledSampleTests
    {
        public static IEnumerable<object[]> Samples()
        {
            var root = FindRepoRoot();
            return new[] { "samples", Path.Combine("website", "src", "assets") }
                .Select(d => Path.Combine(root, d))
                .Where(Directory.Exists)
                .SelectMany(d => Directory.GetFiles(d, "*.ktr").Concat(Directory.GetFiles(d, "*.ktory")))
                .Select(f => new object[] { Path.GetRelativePath(root, f) });
        }

        [Theory]
        [MemberData(nameof(Samples))]
        public void BundledSample_ParsesAndStarts(string relativePath)
        {
            var source = File.ReadAllText(Path.Combine(FindRepoRoot(), relativePath));
            var file = KtoryParser.Parse(source);
            var sequencer = new KtorySequencer(file);
            Assert.NotNull(sequencer);
        }

        [Fact]
        public void BundledSamples_AreDiscovered() => Assert.NotEmpty(Samples());

        [Fact]
        public void SampleHasNoWarningsWithItsProjectTagsOrWithLegacyLint()
        {
            var source = File.ReadAllText(Path.Combine(FindRepoRoot(), "samples", "sample.ktr"));
            var parsed = KtoryTagDeclarations.Parse(File.ReadAllText(
                Path.Combine(FindRepoRoot(), "samples", KtoryTagDeclarations.FileName)));

            Assert.Empty(parsed.Errors);
            Assert.Empty(KtoryLinter.Analyze(source));
            Assert.Empty(KtoryLinter.Analyze(source, null));
            Assert.Empty(KtoryLinter.Analyze(source, Assert.IsType<KtoryTagDeclarations>(parsed.Declarations)));
            Assert.Empty(KtoryLinter.Analyze("#.playBgm(theme)", parsed.Declarations));
            Assert.Contains(KtoryLinter.Analyze("#.playBgm(theme)", new KtoryTagDeclarations(Array.Empty<KtoryTagDeclaration>())),
                diagnostic => diagnostic.Code == "KTR_W007");
        }

        [Fact]
        public void WasmReaderUsesItsEmbeddedDeclarationForSampleAndEditorSource()
        {
            var bridge = new KtoryWasmBridge();
            var script = File.ReadAllText(Path.Combine(FindRepoRoot(), "samples", "sample.ktr"));
            Assert.Equal("[]", bridge.LintSample(script));
            Assert.Equal("[]", bridge.LintSample("#.playBgm(theme)"));
            using var diagnostics = JsonDocument.Parse(bridge.LintSample("#.unlisted"));
            Assert.Equal("KTR_W007", diagnostics.RootElement[0].GetProperty("code").GetString());
            Assert.Equal("[]", bridge.LintSample("@tagCheck: off\n#.unlisted"));
        }

        [Fact]
        public void EmbeddedAnnouncementsUseEnglishSourceAndKeepTheirClockTags()
        {
            var source = File.ReadAllText(Path.Combine(FindRepoRoot(), "samples", "sample.ktr"));
            Assert.Equal(source, EmbeddedSamples.Catalog["The Last Ferry"]);
            var file = KtoryParser.Parse(source);
            Assert.Equal("zh", file.RootBlock.Languages.DefaultLanguage);
            var announcements = file.Blocks["Announcements"];
            Assert.Equal("en", announcements.Languages.DefaultLanguage);
            Assert.Equal("en", announcements.Languages.PrimaryLanguage);
            var lines = announcements.Steps.OfType<TextStep>().ToArray();
            Assert.Equal(2, lines.Length);
            Assert.All(lines, line => Assert.Equal(new[] { "", "ja", "zh" }, line.TextVariants.Keys.OrderBy(key => key)));
            Assert.Equal("Attention, please.", lines[0].TextVariants[""]);
            Assert.All(lines, line => Assert.Equal("dock", line.GetTag("at")!.GetNamed<string>("clock", "")));
            Assert.Equal(2, lines[0].GetTag("at")!.GetNamed<double>("value", 0));
            Assert.Equal(5, lines[^1].GetTag("at")!.GetNamed<double>("value", 0));
            Assert.Equal(4, lines[^1].GetTag("duration")!.GetNamed<double>("seconds", 0));
        }

        [Fact]
        public void HttpReaderLoadsItsSampleDeclaration()
        {
            var declarations = Assert.IsType<KtoryTagDeclarations>(SampleScripts.LoadTagDeclarations());
            var sample = Assert.Single(SampleScripts.Catalog);
            Assert.Equal("The Last Ferry", sample.Key);
            var script = sample.Value;
            Assert.Empty(KtoryLinter.Analyze(script, declarations));
            Assert.Equal("KTR_W007", Assert.Single(KtoryLinter.Analyze("#.unlisted", declarations)).Code);
            Assert.Empty(KtoryLinter.Analyze("@tagCheck: off\n#.unlisted", declarations));
        }

        [Fact]
        public void MinimalUiDeclarationsCoverEverySampleHandler()
        {
            var sample = Path.Combine(FindRepoRoot(), "src", "Ktory.Unity", "Samples~", "MinimalUI");
            var parsed = KtoryTagDeclarations.Parse(File.ReadAllText(Path.Combine(sample, KtoryTagDeclarations.FileName)));
            Assert.Empty(parsed.Errors);
            var declarations = Assert.IsType<KtoryTagDeclarations>(parsed.Declarations);
            var handlerSources = Directory.EnumerateFiles(sample, "*.cs", SearchOption.AllDirectories)
                .Select(File.ReadAllText)
                .Where(source => Regex.IsMatch(source, @"\bclass\s+\w+\s*:\s*KtoryTagHandler\b"))
                .ToArray();
            Assert.NotEmpty(handlerSources);
            foreach (var source in handlerSources)
            {
                // Lifecycle-only handlers (such as StoryEndPanel) own no script tags.
                if (Regex.IsMatch(source, @"\bTagNames\s*=>\s*Array\.Empty<string>\(\)")) continue;
                var tagNames = Regex.Match(source, @"\bTagNames\s*=>\s*new\[\]\s*\{([^}]*)\}");
                Assert.True(tagNames.Success, "Update this check when a sample handler changes how it declares TagNames.");
                var names = Regex.Matches(tagNames.Groups[1].Value, "\"([^\"]+)\"").Select(match => match.Groups[1].Value);
                Assert.NotEmpty(names);
                Assert.All(names, name => Assert.Contains(name, declarations.Tags.Keys));
            }
        }

        private static string FindRepoRoot()
        {
            var dir = new DirectoryInfo(AppContext.BaseDirectory);
            while (dir != null && !File.Exists(Path.Combine(dir.FullName, "Directory.Build.targets"))) dir = dir.Parent;
            return dir?.FullName ?? throw new DirectoryNotFoundException("Repository root (Directory.Build.targets) not found.");
        }
    }
}
