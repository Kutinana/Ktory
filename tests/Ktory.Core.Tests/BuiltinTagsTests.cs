using Ktory.Core.Ast;
using Ktory.Core.Common;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;

namespace Ktory.Core.Tests;

public class BuiltinTagsTests
{
    private static readonly string[] ExpectedNames =
    [
        "wait", "next", "duration", "skippable", "loop", "at", "clock", "defaultClock",
        "resetClock", "track", "stopTrack", "awaitTrack", "await"
    ];

    [Fact]
    public void ListContainsEveryBuiltinAndLookupIgnoresCase()
    {
        Assert.Equal(ExpectedNames.Order(), BuiltinTags.Names.Order());
        foreach (var name in ExpectedNames)
        {
            Assert.True(BuiltinTags.Contains(name));
            Assert.True(BuiltinTags.Contains(name.ToUpperInvariant()));
        }
    }

    [Fact]
    public void EveryListedNameUsesBuiltinArgumentValidation()
    {
        foreach (var name in BuiltinTags.Names)
        {
            string tag = name.ToUpperInvariant();
            string preceding = name == "await" ? ".track(source=Child)" : "";
            string script = $"#{preceding}.{tag}(unknown=true)\n=== Child ===\n  : child";
            var error = Assert.Throws<KtoryException>(() => KtoryParser.Parse(script));
            Assert.Equal(1, error.Line);
            Assert.Contains($".{tag} does not accept argument 'unknown'", error.Message);
        }
    }

    [Fact]
    public void AutoIsADirectiveAndDotAutoIsAHostTag()
    {
        Assert.False(BuiltinTags.Contains("auto"));
        var sequencer = new KtorySequencer(KtoryParser.Parse("#AUTO.wait(1)\n: text .auto"));
        var dispatched = new List<string>();
        void Record(TurnResult result)
        {
            foreach (var tags in result.TagDispatches) dispatched.AddRange(tags.Select(tag => tag.Name));
        }

        Record(sequencer.Start());

        Assert.Equal(1, sequencer.CurrentPayload!.AutoPolicy!.DefaultWaitSeconds);
        Assert.Contains("auto", dispatched);
    }
}
