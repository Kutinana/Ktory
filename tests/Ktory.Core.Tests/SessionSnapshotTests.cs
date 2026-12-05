using Ktory.Core.Common;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;

namespace Ktory.Core.Tests;

public class SessionSnapshotTests
{
    private static KtorySequencer Create(string source) => new(KtoryParser.Parse(source));

    private static KtorySequencer Restore(KtorySequencer original, string source, params string[] expectedOutput)
    {
        var snapshot = original.ExportSnapshot();
        var restored = Create(source);
        var outputs = new List<StoryOutput>();
        restored.OnOutput += outputs.Add;
        void UnexpectedTags(LaneTagDispatch _) => Assert.Fail("Snapshot restore dispatched a tag.");
        restored.OnLaneTagsDispatched += UnexpectedTags;
        Assert.False(restored.RestoreSnapshot(snapshot).ScriptChanged);
        restored.OnLaneTagsDispatched -= UnexpectedTags;
        Assert.NotEqual(original.CurrentSessionId, restored.CurrentSessionId);
        Assert.Equal(original.Status, restored.Status);
        Assert.Equal(expectedOutput, outputs.Select(Contents));
        Assert.All(outputs, output => Assert.Equal(StoryOutputKind.SnapshotRestored, output.Kind));
        Assert.Equal(snapshot, restored.ExportSnapshot());
        return restored;
    }

    private static string Contents(StoryOutput output) =>
        output.Payload?.Content ?? string.Join("/", output.Choice?.Options.Select(option => option.Label) ?? []);

    private static string[] Continue(KtorySequencer seq, Action<KtorySequencer> continuation)
    {
        var observed = new List<string>();
        seq.OnOutput += output => observed.Add($"output {output.Sequence} {output.TrackId} {output.Kind} {output.Token.PresentationId} {Contents(output)}");
        seq.OnLaneTagsDispatched += dispatch =>
            observed.Add($"tags {dispatch.LaneId} {dispatch.LineNumber} {string.Join(" ", dispatch.Tags)}");
        seq.OnTrace += entry =>
            observed.Add($"trace {entry.LaneId} {entry.Kind} {entry.Block} {entry.LineNumber} {entry.Message}");
        continuation(seq);
        observed.Add($"status {seq.Status} {seq.CurrentBlockLabel} {seq.CurrentLineNumber}");
        return observed.ToArray();
    }

    [Fact]
    public void MainBeatRoundTripsWithoutReplayingTagsAndOldTokensExpire()
    {
        const string source = ": first .effect\n: second .effect\n: third .later";
        var original = Create(source);
        original.Start();
        original.Step();
        var restored = Restore(original, source, "second");

        restored.Step(original.CurrentPresentationToken);
        Assert.Equal("second", restored.CurrentPayload!.Content);
        Assert.Equal(original.CurrentPayload!.StepId, restored.CurrentPayload.StepId);
        Assert.Equal(Continue(original, Run), Continue(restored, Run));

        static void Run(KtorySequencer seq)
        {
            seq.Step(seq.CurrentPresentationToken);
            Assert.Equal("third", seq.CurrentPayload!.Content);
            seq.Step(seq.CurrentPresentationToken);
            Assert.Equal(ExecutionStatus.Completed, seq.Status);
        }
    }

    [Fact]
    public void PendingChoiceKeepsSelectableResultsAndDoesNotCallTheEvaluatorOnRestore()
    {
        const string source = """
            #choice.menu
              * ? {hasKey} [Enter] .picked
                : Inside .arrive
              + ? {locked} [Locked]
            : Home
            """;
        var original = Create(source);
        original.Evaluator = new GuardEvaluator(expression => expression == "hasKey");
        original.Start();
        var restored = Create(source);
        int reads = 0;
        restored.Evaluator = new GuardEvaluator(_ => { reads++; return false; });

        var snapshot = original.ExportSnapshot();
        restored.RestoreSnapshot(snapshot);
        var delivery = Assert.Single(restored.LastOutputs);
        Assert.Equal(StoryOutputKind.SnapshotRestored, delivery.Kind);
        Assert.Equal("Enter/Locked", Contents(delivery));
        Assert.True(delivery.Choice!.Options[0].CanSelect);
        Assert.False(delivery.Choice.Options[1].CanSelect);
        Assert.Equal(0, reads);
        Assert.Equal(snapshot, restored.ExportSnapshot());

        var choiceId = original.CurrentChoice!.Options[0].Id;
        Assert.Equal(Continue(original, Seq), Continue(restored, Seq));

        void Seq(KtorySequencer seq)
        {
            seq.SubmitChoice(choiceId, seq.CurrentPresentationToken);
            Assert.Equal("Inside", seq.CurrentPayload!.Content);
            seq.Step();
            Assert.Equal("Home", seq.CurrentPayload!.Content);
        }
    }

    [Fact]
    public void LoopRestoresConsumedChoiceAndIterationFromInlineBranch()
    {
        const string source = """
            #choice.loop(3)
              * [Once] .take
                : Obtained .show
              + [Again] .again
                : Repeated
            : Finished
            """;
        var original = Create(source);
        original.Start();
        original.SubmitChoice("Once");
        var restored = Restore(original, source, "Obtained");

        Assert.Single(restored.VisitedItemIds);
        Assert.Equal(CallFrameType.InlineBranch, Assert.Single(restored.CallStack).FrameType);
        Assert.Equal(1, Assert.Single(restored.GetActiveLoopsSnapshot()).Iteration);
        Assert.Equal(Continue(original, Run), Continue(restored, Run));

        static void Run(KtorySequencer seq)
        {
            seq.Step();
            Assert.Equal(2, Assert.Single(seq.GetActiveLoopsSnapshot()).Iteration);
            Assert.True(seq.CurrentChoice!.Options[0].IsConsumed);
            Assert.False(seq.CurrentChoice.Options[0].CanSelect);
            seq.SubmitChoice("Again");
            seq.Step();
            Assert.Equal(3, Assert.Single(seq.GetActiveLoopsSnapshot()).Iteration);
            seq.SubmitChoice("Again");
            seq.Step();
            Assert.Equal("Finished", seq.CurrentPayload!.Content);
        }
    }

    [Fact]
    public void SectionCallReturnsThroughNestedFramesAndKeepsAutoPolicy()
    {
        const string source = """
            #AUTO.wait(3)
            => First
            : Root
            -> end
            === First ===
              => Second
              : First .firstEffect
              -> return
            === Second ===
              : Second .secondEffect
              -> return
            """;
        var original = Create(source);
        original.Start();
        var restored = Restore(original, source, "Second");
        Assert.Equal(new[] { "First", "root" }, restored.CallStack.Select(frame => frame.Block.Label));
        Assert.Equal(3, restored.CallStack.Last().SavedAutoPolicy!.DefaultWaitSeconds);

        Assert.Equal(Continue(original, Run), Continue(restored, Run));

        static void Run(KtorySequencer seq)
        {
            seq.Step();
            Assert.Equal("First", seq.CurrentPayload!.Content);
            seq.Step();
            Assert.Equal("Root", seq.CurrentPayload!.Content);
            Assert.Equal(3, seq.CurrentPayload.AutoPolicy!.DefaultWaitSeconds);
            seq.Step();
        }
    }

    [Theory]
    [InlineData(false, false)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public void TracksRestoreGlobalAndLocalClocksRetainedTextAndAnAwaitCursor(bool suspendAtAwait, bool anonymousAwait)
    {
        string wait = anonymousAwait ? "track(source=Delayed).await" : "awaitTrack(name=words)";
        string source = $$"""
            => Initialize
            #.track(source=Anon)
            : Main .open
            #.before.{{wait}}.after
            => Initialize
            : Done .done
            -> end
            === Initialize ===
              #.clock(name=global).track(source=Setup, name=boot).await
              #.track(source=Words, name=words)
              -> return
            === Setup ===
              : Boot .boot
            === Words ===
              => WordLine
              : Words end .wordsEnd
            === WordLine ===
              : Word .at(value=3, clock=global).word
              -> return
            === Anon ===
              #.clock()
              : Local .at(value=2).local
              : Local end .at(value=4).localEnd
            === Delayed ===
              : Delay .at(value=4, clock=global).delay
            """;
        var original = Create(source);
        original.Start();
        original.UpdateClocks(2, original.CurrentSessionId);
        if (suspendAtAwait) original.Step();
        Assert.Equal(suspendAtAwait ? ExecutionStatus.WaitingForTrack : ExecutionStatus.SuspendedAtBeat, original.Status);

        var restored = Restore(original, source, "Boot", "Main", "Local");
        Assert.Equal(2, restored.ElapsedSeconds);
        Assert.Equal(new (string?, double?)[] { ("global", 2), (null, 2) },
            restored.GetClocks().Select(clock => (clock.Name, clock.Position)));
        Assert.Equal(original.GetPendingClockGates().Select(gate => (gate.LaneId, gate.ClockId, gate.Position)),
            restored.GetPendingClockGates().Select(gate => (gate.LaneId, gate.ClockId, gate.Position)));
        var uninterrupted = Continue(original, Run);
        Assert.Equal(uninterrupted, Continue(restored, Run));
        Assert.Single(uninterrupted, entry => entry.StartsWith("tags root") && entry.EndsWith(".after"));
        Assert.DoesNotContain(uninterrupted, entry => entry.StartsWith("tags track-") && entry.EndsWith(".boot"));

        void Run(KtorySequencer seq)
        {
            if (!suspendAtAwait) seq.Step();
            seq.UpdateClocks(1, seq.CurrentSessionId);
            seq.UpdateClocks(1, seq.CurrentSessionId);
            Assert.Equal(StepType.Directive, seq.CurrentPayload!.StepType);
            seq.Step();
            Assert.Equal("Done", seq.CurrentPayload!.Content);
            seq.Step();
        }
    }

    [Fact]
    public void MainClockWaitRestoresRetainedOutputAndPendingGate()
    {
        const string source = "#.clock()\n: visible .seen\n: timed .at(5).arrive";
        var original = Create(source);
        original.Start();
        original.Step();
        original.UpdateClocks(2.5, original.CurrentSessionId);
        var restored = Restore(original, source, "visible");
        Assert.Equal(ExecutionStatus.WaitingForClock, restored.Status);
        Assert.Null(restored.CurrentPayload);
        Assert.Equal(2.5, Assert.Single(restored.GetPendingClockGates()).ClockPosition);
        Assert.Equal(Continue(original, Run), Continue(restored, Run));

        static void Run(KtorySequencer seq)
        {
            seq.UpdateClocks(2.5, seq.CurrentSessionId);
            Assert.Equal("timed", seq.CurrentPayload!.Content);
        }
    }

    [Fact]
    public void RestoreDoesNotReadOrResetHostClockSources()
    {
        const string source = """
            #.clock(name=pushed, source=music).clock()
            : Start
            : Held .at(3)
            """;
        int factories = 0, reads = 0, resets = 0;
        double position = 1.25;
        ClockSourceBinding Factory(ClockCreationRequest _)
        {
            factories++;
            return new ClockSourceBinding(() => { reads++; return position; }, () => resets++);
        }
        var original = Create(source);
        original.ClockFactory = Factory;
        original.Start();
        original.UpdateClocks(0.5, new Dictionary<string, double?> { ["music"] = 4.25 }, original.CurrentSessionId);
        original.Step();
        var snapshot = original.ExportSnapshot();
        Assert.Equal(1, factories);
        int previousReads = reads;
        var restored = Create(source);
        restored.ClockFactory = Factory;
        restored.BindOptionalClock("music", () => { reads++; return 4.25; }, () => resets++);

        restored.RestoreSnapshot(snapshot);
        Assert.Equal(1, factories);
        Assert.Equal(previousReads, reads);
        Assert.Equal(0, resets);
        Assert.Equal(new double?[] { 4.25, 1.25 }, restored.GetClocks().Select(clock => clock.Position));
        Assert.Equal(snapshot, restored.ExportSnapshot());

        position = 3;
        restored.PollClocks(restored.CurrentSessionId);
        Assert.Equal(2, factories);
        Assert.Equal("Held", restored.CurrentPayload!.Content);
        Assert.Equal(0, resets);
    }

    [Fact]
    public void ChangedScriptResolvesBySectionAndPathAndUsesHostLanguage()
    {
        const string source = """
            @defaultLang: en
            -> Scene
            === Scene ===
              : First
              : Second .noReplay
                @ja: 二行目
              : Third
            """;
        var original = Create(source);
        original.Start(requestedLocale: "en", secondaryLocale: "ja");
        original.Step();
        var snapshot = original.ExportSnapshot();
        var restored = Create("\n" + source.Replace("二行目", "更新した二行目"));
        restored.SetLanguageOutput("ja", null);

        Assert.True(restored.RestoreSnapshot(snapshot).ScriptChanged);
        Assert.Equal("更新した二行目", Assert.Single(restored.LastOutputs).Payload!.Content);
        Assert.Equal("ja", restored.RequestedLanguage);
        Assert.Null(restored.SecondaryLanguage);
        restored.Step();
        Assert.Equal("Third", restored.CurrentPayload!.Content);
    }

    [Fact]
    public void ChangedScriptRemapsConsumedIdsAndPreservesTheAlreadyDisplayedMenu()
    {
        const string source = """
            #choice.loop(3)
              * [Once]
                : Got it
              + [Again]
                : Repeat
            : Done
            """;
        var original = Create(source);
        original.Start();
        original.SubmitChoice("Once");
        original.Step();
        var originalId = original.CurrentChoice!.Options[0].Id;

        var updated = "\n" + source.Replace(": Done", "  + [New]\n    : New branch\n: Done");
        var restored = Create(updated);
        Assert.True(restored.RestoreSnapshot(original.ExportSnapshot()).ScriptChanged);
        var menu = restored.CurrentChoice!;
        Assert.Equal(2, menu.Options.Count);
        Assert.NotEqual(originalId, menu.Options[0].Id);
        Assert.Contains(menu.Options[0].Id, restored.VisitedItemIds);
        Assert.False(menu.Options[0].CanSelect);
        restored.SetLanguage("ja");
        restored.SubmitChoice(menu.Options[1].Id);
        restored.Step();
        Assert.Equal(3, restored.CurrentChoice!.Options.Count);
    }

    [Fact]
    public void InvalidFormatVersionOrLocationDoesNotReplaceTheExistingSession()
    {
        const string source = ": first\n: second\n: third";
        var original = Create(source);
        original.Start();
        original.Step();
        var snapshot = original.ExportSnapshot();
        var existing = Create(": first\n#second\n: third");
        existing.Start();
        var token = existing.CurrentPresentationToken;

        var error = Assert.Throws<KtorySnapshotException>(() => existing.RestoreSnapshot(snapshot));
        Assert.Contains("root", error.Message);
        Assert.Contains("TextStep", error.Message);
        Assert.Throws<KtorySnapshotException>(() => existing.RestoreSnapshot("{broken json"));
        Assert.Throws<KtorySnapshotException>(() => existing.RestoreSnapshot("{}"));
        Assert.Throws<KtorySnapshotException>(() => existing.RestoreSnapshot(snapshot.Replace("\"version\":1", "\"version\":2")));
        Assert.Throws<KtorySnapshotException>(() => existing.RestoreSnapshot(snapshot.Replace("\"presentationCounter\":2", "\"presentationCounter\":0")));
        Assert.Equal(token, existing.CurrentPresentationToken);
        Assert.Equal("first", existing.CurrentPayload!.Content);
    }

    [Fact]
    public void ExportRequiresASettledDeliveryBoundary()
    {
        var seq = Create("#.clock()\n: gated .at(3).effect");
        Assert.Throws<KtoryControlFlowException>(() => seq.ExportSnapshot());
        seq.OnLaneTagsDispatched += _ => Assert.Throws<KtoryControlFlowException>(() => seq.ExportSnapshot());
        seq.Start();
        Assert.Throws<KtoryControlFlowException>(() => seq.ExportSnapshot());
        seq.UpdateClocks(3, seq.CurrentSessionId);
        Assert.Equal("gated", seq.CurrentPayload!.Content);
        Assert.NotEmpty(seq.ExportSnapshot());
        seq.Step();
        Assert.Throws<KtoryControlFlowException>(() => seq.ExportSnapshot());
    }

    private sealed class GuardEvaluator(Func<string, bool> evaluate) : IExpressionEvaluator
    {
        public bool EvaluateCondition(string expression) => evaluate(expression);
    }
}
