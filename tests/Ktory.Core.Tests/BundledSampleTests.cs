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

        private static string FindRepoRoot()
        {
            var dir = new DirectoryInfo(AppContext.BaseDirectory);
            while (dir != null && !File.Exists(Path.Combine(dir.FullName, "Directory.Build.targets"))) dir = dir.Parent;
            return dir?.FullName ?? throw new DirectoryNotFoundException("Repository root (Directory.Build.targets) not found.");
        }
    }
}
