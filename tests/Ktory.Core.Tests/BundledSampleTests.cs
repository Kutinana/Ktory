using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;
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
            var parsed = KtoryTagDeclarations.Parse("""
                {
                  "tags": {
                    "playBgm": {"params": [
                      {"name": "track", "type": "string", "required": true, "positional": true},
                      {"name": "volume", "type": "number"},
                      {"name": "loop", "type": "boolean"}
                    ]},
                    "setBgmVolume": {"params": [
                      {"name": "volume", "type": "number", "required": true, "positional": true},
                      {"name": "seconds", "type": "number"}
                    ]},
                    "pauseBgm": {},
                    "stopBgm": {"params": [
                      {"name": "seconds", "type": "number", "positional": true}
                    ]},
                    "portrait": {"params": [
                      {"name": "id", "type": "string", "required": true, "positional": true},
                      {"name": "side", "type": "string", "positional": true}
                    ]}
                  }
                }
                """);

            Assert.Empty(parsed.Errors);
            Assert.Empty(KtoryLinter.Analyze(source));
            Assert.Empty(KtoryLinter.Analyze(source, null));
            Assert.Empty(KtoryLinter.Analyze(source, Assert.IsType<KtoryTagDeclarations>(parsed.Declarations)));
            Assert.Contains(KtoryLinter.Analyze(source, new KtoryTagDeclarations(Array.Empty<KtoryTagDeclaration>())),
                diagnostic => diagnostic.Code == "KTR_W007");
        }

        private static string FindRepoRoot()
        {
            var dir = new DirectoryInfo(AppContext.BaseDirectory);
            while (dir != null && !File.Exists(Path.Combine(dir.FullName, "Directory.Build.targets"))) dir = dir.Parent;
            return dir?.FullName ?? throw new DirectoryNotFoundException("Repository root (Directory.Build.targets) not found.");
        }
    }
}
