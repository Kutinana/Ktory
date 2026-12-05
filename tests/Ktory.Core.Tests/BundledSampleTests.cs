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
                .Where(f => !string.Equals(Path.GetFileName(f), "phosphorescence.ktr", StringComparison.OrdinalIgnoreCase))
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
        public void EmbeddedSampleHasThreeLanguagesAndTheOpeningMediaTags()
        {
            var source = File.ReadAllText(Path.Combine(FindRepoRoot(), "samples", "sample.ktr"));
            var sample = Assert.Single(EmbeddedSamples.Catalog);
            Assert.Equal("磷光", sample.Key);
            Assert.Equal(source, sample.Value);
            Assert.DoesNotContain(typeof(EmbeddedSamples).Assembly.GetManifestResourceNames(),
                name => name.EndsWith(".phosphorescence.ktr", StringComparison.OrdinalIgnoreCase));
            var file = KtoryParser.Parse(source);
            Assert.Equal("zh", file.RootBlock.Languages.DefaultLanguage);
            var steps = file.RootBlock.Steps;
            Assert.Equal(2, steps.OfType<DirectiveStep>().Count());
            var bgm = Assert.IsType<TagData>(steps[0].GetTag("playBgm"));
            Assert.Equal("phosphorescence.mp3", bgm.GetPositional<string>(0));
            Assert.Equal(0.6, bgm.GetNamed<double>("volume"));
            Assert.True(bgm.GetNamed<bool>("loop"));
            Assert.Equal(2, steps[1].GetTag("wait")!.GetNamed<double>("seconds"));
            Assert.NotNull(steps[1].GetTag("next"));

            var lines = steps.OfType<TextStep>().ToArray();
            Assert.Equal(64, lines.Length);
            Assert.All(lines, line =>
            {
                foreach (var locale in new[] { "zh", "ja", "en" })
                {
                    Assert.NotEmpty(line.GetText(locale, "zh", out var actualLocale));
                    Assert.Equal(locale, actualLocale);
                }
            });
            Assert.Collection(file.Speakers,
                speaker => AssertSampleSpeaker(speaker, "phos", "right", "磷光", "燐光", "Phosphorescence"),
                speaker => AssertSampleSpeaker(speaker, "hakumei", "left", "薄明", "薄明", "Hakumei"));
        }

        private static void AssertSampleSpeaker(SpeakerDefinition speaker, string id, string side, string zh, string ja, string en)
        {
            Assert.Equal(id, speaker.Id);
            Assert.Equal(zh, speaker.DisplayNames["zh"]);
            Assert.Equal(ja, speaker.DisplayNames["ja"]);
            Assert.Equal(en, speaker.DisplayNames["en"]);
            var portrait = Assert.Single(speaker.DefaultTags);
            Assert.Equal("portrait", portrait.Name);
            Assert.Equal(id, portrait.GetPositional<string>(0));
            Assert.Equal(side, portrait.GetPositional<string>(1));
        }

        [Fact]
        public void TimedSectionUsesItsOwnLanguageAndRetainsClockTags()
        {
            var file = KtoryParser.Parse("""
                @defaultLang: zh
                #.clock(name="cue")
                #.track(source="Captions")
                : 开场
                === Captions ===
                  @defaultLang: en
                  @primaryLang: en
                  : Welcome. .at(value=2, clock="cue")
                    @zh: 欢迎。
                    @ja: ようこそ。
                  : The show is starting. .at(value=5, clock="cue").duration(seconds=4)
                    @zh: 演出即将开始。
                    @ja: まもなく開演です。
                """);
            var captions = file.Blocks["Captions"];
            Assert.Equal("en", captions.Languages.DefaultLanguage);
            Assert.Equal("en", captions.Languages.PrimaryLanguage);
            var lines = captions.Steps.OfType<TextStep>().ToArray();
            Assert.Equal(2, lines.Length);
            Assert.All(lines, line => Assert.Equal(new[] { "", "ja", "zh" }, line.TextVariants.Keys.OrderBy(key => key)));
            Assert.Equal("Welcome.", lines[0].TextVariants[""]);
            Assert.All(lines, line => Assert.Equal("cue", line.GetTag("at")!.GetNamed<string>("clock", "")));
            Assert.Equal(2, lines[0].GetTag("at")!.GetNamed<double>("value", 0));
            Assert.Equal(5, lines[^1].GetTag("at")!.GetNamed<double>("value", 0));
            Assert.Equal(4, lines[^1].GetTag("duration")!.GetNamed<double>("seconds", 0));
        }

        [Fact]
        public void HttpReaderLoadsItsSampleDeclaration()
        {
            var declarations = Assert.IsType<KtoryTagDeclarations>(SampleScripts.LoadTagDeclarations());
            var sample = Assert.Single(SampleScripts.Catalog);
            Assert.Equal("磷光", sample.Key);
            Assert.Equal(File.ReadAllText(Path.Combine(FindRepoRoot(), "samples", "sample.ktr")), sample.Value);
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
