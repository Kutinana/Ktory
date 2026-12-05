using Ktory.Core.Common;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;

namespace Ktory.Core.Tests;

public class ClockDeclarationRuntimeTests
{
    [Fact]
    public void LateDeclarationStartsAtZero_WhenEarlierSessionTimeHasElapsed()
    {
        var seq = Create(": before\n#.clock(name=\"scene\")\n: after .at(value=2, clock=\"scene\")");
        seq.Start(); seq.UpdateClocks(10, seq.CurrentSessionId);
        Assert.Empty(seq.GetClocks());
        seq.Step();
        Assert.Equal(10, Clock(seq, "scene").DeclaredAtElapsedSeconds);
        Assert.Equal(0, Clock(seq, "scene").Position);
        seq.UpdateClocks(1.5, seq.CurrentSessionId);
        Assert.Empty(seq.GetActivePresentations());
        seq.UpdateClocks(.5, seq.CurrentSessionId);
        Assert.Equal("after", seq.CurrentPayload!.Content);
        Assert.Equal(12, seq.ElapsedSeconds);
    }

    [Fact]
    public void ResetRetainsIdentityAndChangesValueForEveryPendingAuxiliary()
    {
        var seq = Create("""
            #.clock(name="shared").track(source="First", name="first").track(source="Second", name="second")
            : ready
            #.resetClock("shared")
            : after reset
            === First ===
              : first .at(value=5, clock="shared")
            === Second ===
              : second .at(value=7, clock="shared")
            """);
        seq.Start();
        long original = Clock(seq, "shared").ClockId;
        seq.UpdateClocks(4, seq.CurrentSessionId); seq.Step();
        Assert.Equal(original, Clock(seq, "shared").ClockId);
        Assert.Equal(0, Clock(seq, "shared").Position);
        Assert.Equal(0, Clock(seq, "shared").DeclaredAtElapsedSeconds);
        Assert.Equal(2, seq.GetPendingClockGates().Count);
        Assert.All(seq.GetPendingClockGates(), gate => Assert.Equal(original, gate.ClockId));
        seq.UpdateClocks(5, seq.CurrentSessionId);
        Assert.Equal("second", Assert.Single(seq.GetPendingClockGates()).LaneName);
        seq.UpdateClocks(2, seq.CurrentSessionId);
        Assert.Empty(seq.GetPendingClockGates());
        Assert.Equal("after reset", seq.CurrentPayload!.Content);
    }

    [Fact]
    public void ClockOnlyDirective_IsTransparentAndNeverDispatchesClockOperationsToHost()
    {
        var seq = Create("#.clock(name=\"a\").clock(name=\"b\").resetClock(name=\"a\")\n: visible");
        int legacy = 0, lane = 0;
        void Record(TurnResult result)
        {
            legacy += result.TagDispatches.Count;
            lane += result.LaneTagDispatches.Count;
        }
        Record(seq.Start());
        Assert.Equal("visible", seq.CurrentPayload!.Content);
        Assert.Equal(1, seq.CurrentPresentationId);
        Assert.Equal(2, seq.GetClocks().Count);
        Assert.Equal(0, legacy); Assert.Equal(0, lane);
        Assert.Equal(1, Clock(seq, "a").ClockId);
    }

    [Fact]
    public void ClockOnlyScript_CompletesWithoutProducingAClickStop()
    {
        var seq = Create("#.clock(name=\"a\")\n#.resetClock(name=\"a\")");
        seq.Start();
        Assert.Equal(ExecutionStatus.Completed, seq.Status);
        Assert.Empty(seq.GetActivePresentations());
        Assert.Empty(seq.GetClocks());
    }

    [Theory]
    [InlineData(".playBgm(\"new\").clock(name=\"song\", source=\"music.position\")")]
    [InlineData(".clock(name=\"song\", source=\"music.position\").playBgm(\"new\")")]
    public void MusicAndClockOnSameBeat_HostAppliesTagsBeforePushingTheNewPosition(string tags)
    {
        var seq = Create("#music" + tags + "\n: lyric .at(value=1, clock=\"song\")");
        double audioPosition = 40;
        var start = seq.Start();
        foreach (var dispatch in start.TagDispatches)
        {
            if (dispatch.Any(tag => tag.Name == "playBgm")) audioPosition = 0;
            Assert.DoesNotContain(dispatch, tag => tag.Name == "clock");
        }
        seq.PublishClockPosition("music.position", audioPosition, seq.CurrentSessionId);
        var manager = new MultiTrackPresentationController(seq);
        manager.Synchronize();
        Assert.Single(seq.GetPendingClockGates());
        Assert.Empty(seq.GetActivePresentations());
        Assert.Equal(0, Clock(seq, "song").Position);
        seq.PublishClockPosition("music.position", 1, seq.CurrentSessionId);
        Assert.Equal("lyric", seq.CurrentPayload!.Content);
    }

    [Fact]
    public void InterleavedTagDeliveriesPreserveSourceOrderAroundClockReset()
    {
        var seq = Create("#music.before.clock(name=\"a\", source=host).middle.resetClock(name=\"a\").after");
        var turn = seq.Start();
        var traceOrder = turn.Diagnostics.Where(entry => entry.Kind == ExecutionTraceKind.Tag)
            .Select(entry => entry.Message.Split('(')[0]);
        Assert.Equal(new[] { ".before", ".clock", ".middle", ".resetClock", ".after" }, traceOrder);
        var deliveryOrder = turn.Deliveries.Where(d => d.Kind is TurnDeliveryKind.LaneTags or TurnDeliveryKind.ClockReset)
            .Select(d => d.Kind == TurnDeliveryKind.ClockReset ? "reset" : Assert.Single(turn.LaneTagDispatches[d.Index].Tags).Name);
        Assert.Equal(new[] { "before", "middle", "reset", "after" }, deliveryOrder);
        Assert.Equal(Clock(seq, "a").ClockId, Assert.Single(turn.ClockResetRequests).ClockId);
    }

    [Fact]
    public void LanguageRefreshDoesNotDeclareOrResetClockAgain()
    {
        var seq = Create(":\n  @zh: 你好\n  @en: Hello\n  .clock(name=\"scene\").effect");
        int effects = 0;
        void Record(TurnResult result)
        {
            effects += result.TagDispatches.Count;
        }
        Record(seq.Start(requestedLocale: "zh")); Record(seq.UpdateClocks(3, seq.CurrentSessionId));
        var before = Clock(seq, "scene"); var token = seq.CurrentPresentationToken;
        Record(seq.SetLanguageOutput("en", "zh")); Record(seq.SetSecondaryLanguage(null));
        var after = Clock(seq, "scene");
        Assert.Equal(before.ClockId, after.ClockId); Assert.Equal(before.Position, after.Position);
        Assert.Equal(before.DeclaredAtElapsedSeconds, after.DeclaredAtElapsedSeconds);
        Assert.Equal(token, seq.CurrentPresentationToken); Assert.Equal(1, effects);
    }

    [Fact]
    public void NamedClockOutlivesItsCreatingAuxiliaryUntilSessionInvalidation()
    {
        var seq = Create("""
            #.track(source="Declare", name="declare").awaitTrack(name="declare")
            #.track(source="Use", name="use")
            : ready
            : parent .at(value=2, clock="shared")
            === Declare ===
              #.clock(name="shared")
            === Use ===
              : child .at(value=1, clock="shared")
            """);
        seq.Start();
        var id = Clock(seq, "shared").ClockId;
        Assert.Equal("use", Assert.Single(seq.GetPendingClockGates()).LaneName);
        seq.UpdateClocks(1, seq.CurrentSessionId); seq.Step();
        Assert.Equal("root", Assert.Single(seq.GetPendingClockGates()).LaneId);
        Assert.Equal(id, Clock(seq, "shared").ClockId);
        seq.UpdateClocks(1, seq.CurrentSessionId);
        Assert.Equal("parent", seq.CurrentPayload!.Content);
        seq.InvalidateSession();
        Assert.Empty(seq.GetClocks()); Assert.Empty(seq.GetPendingClockGates());
    }

    [Fact]
    public void RestartClearsInstancesAndRequiresNewSamples()
    {
        var seq = Create(": before\n#.clock(name=\"inner\").clock(name=\"source\", source=\"host.value\")\n: wait .at(value=2, clock=\"source\")");
        seq.Start(); seq.Step();
        seq.UpdateClocks(10, new Dictionary<string, double> { ["host.value"] = 1 }, seq.CurrentSessionId);
        Assert.Equal(10, Clock(seq, "inner").Position);
        string old = seq.CurrentSessionId; seq.Start();
        Assert.NotEqual(old, seq.CurrentSessionId); Assert.Empty(seq.GetClocks());
        Assert.Equal(0, seq.ElapsedSeconds);
        seq.Step();
        Assert.Null(Clock(seq, "source").Position);
        Assert.Single(seq.GetPendingClockGates());
        seq.PublishClockPosition("host.value", 2, seq.CurrentSessionId);
        Assert.Equal("wait", seq.CurrentPayload!.Content);
        Assert.Equal(0, Clock(seq, "inner").Position);
    }

    [Fact]
    public void FrameTimeAndPushedValuesAreValidatedAndPublishedAtomically()
    {
        var seq = Create("#.clock(name=\"internal\").clock(name=\"external\", source=\"host.value\")\n: visible");
        seq.Start();
        seq.PublishClockPosition("host.value", 1, seq.CurrentSessionId);
        var invalid = new Dictionary<string, double> { ["host.value"] = double.NaN };
        Assert.Throws<ArgumentException>(() => seq.UpdateClocks(4, invalid, seq.CurrentSessionId));
        Assert.Equal(0, seq.ElapsedSeconds); Assert.Equal(0, Clock(seq, "internal").Position);
        Assert.Equal(1, Clock(seq, "external").Position);
        seq.UpdateClocks(2, new Dictionary<string, double> { ["host.value"] = 5 }, seq.CurrentSessionId);
        Assert.Equal(2, seq.ElapsedSeconds); Assert.Equal(2, Clock(seq, "internal").Position);
        Assert.Equal(5, Clock(seq, "external").Position);
    }

    [Fact]
    public void UnavailableSourceIsIsolatedFromBuiltInClocksAndDoesNotFabricateAValue()
    {
        var seq = Create("#.clock(name=\"internal\").clock(name=\"external\", source=\"host.value\")\n: visible");
        seq.Start(); seq.UpdateClocks(4, seq.CurrentSessionId); seq.PollClocks(seq.CurrentSessionId);
        Assert.Equal(4, seq.ElapsedSeconds); Assert.Equal(4, Clock(seq, "internal").Position);
        Assert.Null(Clock(seq, "external").Position);
        Assert.Equal(ExecutionStatus.SuspendedAtBeat, seq.Status);
    }

    [Fact]
    public void ClockCreatedDuringReleaseDoesNotReceivePrecedingFrameDelta()
    {
        var seq = Create("#.clock(name=\"timer\").defaultClock(name=\"timer\")\n#.at(value=5).clock(name=\"late\")\n: visible");
        seq.Start(); seq.UpdateClocks(5, seq.CurrentSessionId);
        Assert.Equal("visible", seq.CurrentPayload!.Content);
        Assert.Equal(5, Clock(seq, "timer").Position); Assert.Equal(0, Clock(seq, "late").Position);
        Assert.Equal(5, Clock(seq, "late").DeclaredAtElapsedSeconds);
        seq.UpdateClocks(.5, seq.CurrentSessionId); Assert.Equal(.5, Clock(seq, "late").Position);
    }

    [Fact]
    public void ObservationIsReadOnlyAndSharedClocksSeeTheSamePublishedSample()
    {
        var seq = Create("#.clock(name=\"a\", source=\"host.value\").clock(name=\"b\", source=\"host.value\")\n: visible");
        seq.Start();
        for (int i = 0; i < 5; i++)
        {
            Assert.Equal(2, seq.GetClocks().Count);
            Assert.All(seq.GetClocks(), clock => Assert.Null(clock.Position));
            Assert.Empty(seq.GetPendingClockGates());
        }
        seq.PublishClockPosition("host.value", 1, seq.CurrentSessionId);
        Assert.Equal(1, Clock(seq, "a").Position); Assert.Equal(1, Clock(seq, "b").Position);
        seq.UpdateClocks(10, seq.CurrentSessionId);
        Assert.Equal(1, Clock(seq, "a").Position); Assert.Equal(1, Clock(seq, "b").Position);
        seq.PublishClockPosition("host.value", 2, seq.CurrentSessionId);
        Assert.Equal(2, Clock(seq, "a").Position); Assert.Equal(2, Clock(seq, "b").Position);
    }

    [Theory]
    [InlineData(": missing .at(value=1)")]
    [InlineData(": missing .at(value=1, clock=\"declared\")")]
    [InlineData("#.resetClock(name=\"declared\")")]
    public void DynamicEntryStillDefendsAgainstUncreatedInstances(string statement)
    {
        var seq = Create("#.clock(name=\"declared\")\n: root\n=== Entry ===\n  " + statement);
        var error = Assert.Throws<KtoryException>(() => seq.Start("Entry"));
        Assert.Equal(4, error.Line); Assert.Equal(ExecutionStatus.Error, seq.Status); Assert.Empty(seq.GetClocks());
    }

    [Fact]
    public void SameNamedDeclarationReusesInstanceAndLoopsStillHaveInstructionBudget()
    {
        var finite = Create("#.clock(name=\"a\").loop(count=3)\n: after"); finite.Start();
        Assert.Equal("after", finite.CurrentPayload!.Content); Assert.Equal(1, Clock(finite, "a").ClockId);
        Assert.Equal(0, finite.ActiveLoopCount);
        var infinite = Create("#.clock(name=\"a\").loop"); infinite.MaxInstructionBudgetPerAdvance = 16;
        var error = Assert.Throws<KtoryInstructionBudgetExceededException>(() => infinite.Start());
        Assert.Contains("budget", error.Message, StringComparison.OrdinalIgnoreCase);
        Assert.Equal(ExecutionStatus.Error, infinite.Status);
    }

    [Fact]
    public void ExternalFirstCreationAndRepeatedDeclarationDoNotReset_ExplicitResetKeepsIdentity()
    {
        var seq = Create("=> Declare\n: first\n=> Declare\n: second\n#.resetClock(name=\"song\")\n: third\n=== Declare ===\n  #.clock(name=\"song\", source=\"music.position\")\n  -> return");
        Assert.Empty(seq.Start().ClockResetRequests);
        seq.PublishClockPosition("music.position", 40, seq.CurrentSessionId);
        long id = Clock(seq, "song").ClockId;
        Assert.Empty(seq.Step().ClockResetRequests);
        Assert.Equal(id, Clock(seq, "song").ClockId); Assert.Equal(40, Clock(seq, "song").Position);
        var request = Assert.Single(seq.Step().ClockResetRequests);
        Assert.Equal((seq.CurrentSessionId, "music.position", id, 5),
            (request.SessionId, request.SourceName, request.ClockId, request.LineNumber));
        Assert.Equal(id, Clock(seq, "song").ClockId); Assert.Null(Clock(seq, "song").Position);
        seq.PublishClockPosition(request.SourceName, 0, request.SessionId);
        Assert.Equal(0, Clock(seq, "song").Position);
        Assert.Equal("third", seq.CurrentPayload!.Content);
    }

    [Fact]
    public void FreshSampleAfterResetPreservesRawValueWithoutRebasing()
    {
        var seq = Create("=> Declare\n: first\n=> Declare\n#.resetClock(name=\"song\")\n: after .at(value=39, clock=\"song\")\n=== Declare ===\n  #.clock(name=\"song\", source=\"music.position\")\n  -> return");
        seq.Start();
        seq.PublishClockPosition("music.position", 40, seq.CurrentSessionId);
        long id = Clock(seq, "song").ClockId;
        var request = Assert.Single(seq.Step().ClockResetRequests);
        Assert.Null(Assert.Single(seq.GetPendingClockGates()).ClockPosition);
        seq.PublishClockPosition(request.SourceName, 40, request.SessionId);
        Assert.Equal("after", seq.CurrentPayload!.Content); Assert.Equal(id, Clock(seq, "song").ClockId);
        Assert.Equal(40, Clock(seq, "song").Position);
    }

    [Fact]
    public void DistinctExternalSourcesDoNotResetEachOther()
    {
        var seq = Create("#.clock(name=\"first\", source=\"first\")\n: before\n#.clock(name=\"second\", source=\"second\").resetClock(name=\"second\")\n: after");
        Assert.Empty(seq.Start().ClockResetRequests);
        seq.UpdateClocks(0, new Dictionary<string, double> { ["first"] = 40, ["second"] = 17 }, seq.CurrentSessionId);
        var request = Assert.Single(seq.Step().ClockResetRequests);
        Assert.Equal("second", request.SourceName);
        Assert.Equal(40, Clock(seq, "first").Position);
        Assert.Null(Clock(seq, "second").Position);
        seq.PublishClockPosition(request.SourceName, 0, request.SessionId);
        Assert.Equal(0, Clock(seq, "second").Position);
    }

    [Fact]
    public void SourceResetInvalidatesAllClocksSharingTheSourceBeforeLaterGatesRelease()
    {
        var seq = Create("""
            #.clock(name="timer").clock(name="a", source="view").clock(name="b", source="view")
            #.track(source="Reset", name="reset").track(source="Wait", name="wait")
            : main
            === Reset ===
              #.at(value=1, clock="timer").resetClock(name="a")
            === Wait ===
              : visible .at(value=20, clock="b")
            """);
        seq.Start(); Assert.Equal(2, seq.GetPendingClockGates().Count);
        var turn = seq.UpdateClocks(1, new Dictionary<string, double> { ["view"] = 40 }, seq.CurrentSessionId);
        var request = Assert.Single(turn.ClockResetRequests);
        Assert.Equal("view", request.SourceName);
        var pending = Assert.Single(seq.GetPendingClockGates());
        Assert.Equal("wait", pending.LaneName); Assert.Null(pending.ClockPosition);
        seq.PublishClockPosition(request.SourceName, 0, request.SessionId);
        Assert.Equal(0, Assert.Single(seq.GetPendingClockGates()).ClockPosition);
    }

    [Fact]
    public void ExplicitResetRequestsAreScopedToTheNewSession()
    {
        var seq = Create("#.clock(name=\"song\", source=\"music.position\")\n: before\n#.resetClock(name=\"song\")\n: after");
        string? previous = null;
        for (int session = 0; session < 2; session++)
        {
            Assert.Empty(seq.Start().ClockResetRequests);
            var reset = Assert.Single(seq.Step().ClockResetRequests);
            Assert.Equal(seq.CurrentSessionId, reset.SessionId);
            Assert.NotEqual(previous, reset.SessionId);
            previous = reset.SessionId;
        }
    }

    [Fact]
    public void NewPublishedValueReplacesPreviousSourceSample()
    {
        var seq = Create("#.clock(name=\"song\", source=\"music.position\")\n: before\n#.resetClock(name=\"song\")\n: after");
        seq.Start();
        seq.PublishClockPosition("music.position", 1, seq.CurrentSessionId);
        var request = Assert.Single(seq.Step().ClockResetRequests);
        seq.PublishClockPosition(request.SourceName, 40, request.SessionId);
        Assert.Empty(seq.PollClocks(seq.CurrentSessionId).ClockResetRequests);
        Assert.Equal(40, Clock(seq, "song").Position);
    }

    [Fact]
    public void ClearedSourceRemainsPushableAndWaitsForANewSampleAfterReset()
    {
        var seq = Create("#.clock(name=\"song\", source=\"music.position\")\n: before\n#.resetClock(name=\"song\")\n: after .at(value=4, clock=\"song\")");
        seq.Start();
        seq.PublishClockPosition("music.position", 4, seq.CurrentSessionId);
        seq.UpdateClocks(0, new Dictionary<string, double?> { ["music.position"] = null }, seq.CurrentSessionId);
        Assert.Null(Clock(seq, "song").Position);
        var request = Assert.Single(seq.Step().ClockResetRequests);
        Assert.Empty(seq.PollClocks(seq.CurrentSessionId).Outputs);
        seq.PublishClockPosition(request.SourceName, 4, request.SessionId);
        Assert.Equal("after", seq.CurrentPayload!.Content); Assert.Equal(4, Clock(seq, "song").Position);
    }

    [Theory]
    [InlineData(null)]
    [InlineData(0.0)]
    public void ResetDoesNotRequireHostAcknowledgementToDeliverAnUngatedBeat(double? position)
    {
        var seq = Create("#.clock(name=\"song\", source=\"music.position\")\n: before\n#.resetClock(name=\"song\")\n: after");
        seq.Start();
        long id = Clock(seq, "song").ClockId;
        var request = Assert.Single(seq.Step().ClockResetRequests);
        Assert.Equal(3, request.LineNumber);
        seq.UpdateClocks(0, new Dictionary<string, double?> { [request.SourceName] = position }, request.SessionId);
        Assert.Equal("after", seq.CurrentPayload!.Content); Assert.Equal(id, Clock(seq, "song").ClockId);
        Assert.Equal(position, Clock(seq, "song").Position);
        Assert.Equal(ExecutionStatus.SuspendedAtBeat, seq.Status);
    }

    [Fact]
    public void AnonymousReplacementAndSelectingNamedDefaultReclaimsOnlyAnonymousInstances()
    {
        var seq = Create("#.clock()\n: first\n#.clock()\n: second\n#.clock(name=\"song\").defaultClock(name=\"song\")\n: third");
        seq.Start(); var first = Assert.Single(seq.GetClocks()); Assert.Null(first.Name);
        seq.UpdateClocks(4, seq.CurrentSessionId); seq.Step();
        var second = Assert.Single(seq.GetClocks()); Assert.Null(second.Name);
        Assert.NotEqual(first.ClockId, second.ClockId); Assert.Equal(0, second.Position);
        seq.Step(); Assert.Equal("song", Assert.Single(seq.GetClocks()).Name);
    }

    [Fact]
    public void AnonymousResetKeepsIdAndDefaultDoesNotRestoreOnCallReturn()
    {
        var seq = Create("#.clock()\n: first\n#.resetClock()\n: second\n=> Switch\n: after .at(2)\n=== Switch ===\n  #.clock(name=\"selected\").defaultClock(\"selected\")\n  -> return");
        seq.Start(); long id = Assert.Single(seq.GetClocks()).ClockId; seq.UpdateClocks(3, seq.CurrentSessionId); seq.Step();
        Assert.Equal(id, Assert.Single(seq.GetClocks()).ClockId); Assert.Equal(0, Assert.Single(seq.GetClocks()).Position);
        seq.Step(); Assert.Equal("selected", Assert.Single(seq.GetPendingClockGates()).ClockName);
        Assert.Single(seq.GetClocks()); seq.UpdateClocks(2, seq.CurrentSessionId);
        Assert.Equal("after", seq.CurrentPayload!.Content);
    }

    [Fact]
    public void NamedDeclarationDoesNotChangeCurrentDefault()
    {
        var seq = Create("#.clock().clock(name=\"named\")\n: waiting .at(value=1)"); seq.Start();
        Assert.Null(Assert.Single(seq.GetPendingClockGates()).ClockName);
        Assert.Equal(2, seq.GetClocks().Count);
    }

    [Fact]
    public void NewAuxiliaryDoesNotInheritMainDefault()
    {
        var seq = Create("#.clock().track(source=\"Aux\")\n: main\n=== Aux ===\n  : waiting .at(value=1)");
        var error = Assert.Throws<KtoryException>(() => seq.Start());
        Assert.Contains("no default clock", error.Message);
    }

    [Fact]
    public void AnonymousDefaultsAreIndependentPerPlayheadAndReclaimedWhenAuxiliaryStops()
    {
        var seq = Create("#.clock().track(source=\"Aux\", name=\"aux\")\n: main\n#.stopTrack(name=\"aux\")\n: after\n=== Aux ===\n  #.clock()\n  : waiting .at(value=10)");
        seq.Start(); Assert.Equal(2, seq.GetClocks().Count);
        Assert.Equal(2, seq.GetClocks().Select(x => x.OwnerLaneId).Distinct().Count());
        seq.Step(); Assert.Single(seq.GetClocks()); Assert.Empty(seq.GetPendingClockGates());
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void ExplicitSourceCanDriveEitherAnonymousOrNamedClockWithoutCoreInterpretingUnits(bool named)
    {
        var seq = Create(named
            ? "#.clock(name=\"host\", source=\"resource\").defaultClock(name=\"host\")\n: waiting .at(value=.5)\n#.resetClock()\n: after"
            : "#.clock(source=\"resource\")\n: waiting .at(value=.5)\n#.resetClock()\n: after");
        seq.Start(); var clock = Assert.Single(seq.GetClocks()); long id = clock.ClockId;
        Assert.Equal(named ? "host" : null, clock.Name); Assert.Equal("root", clock.OwnerLaneId);
        Assert.True(clock.IsExternal); Assert.Null(clock.Position);
        seq.UpdateClocks(100, seq.CurrentSessionId); Assert.Single(seq.GetPendingClockGates());
        seq.PublishClockPosition("resource", .5, seq.CurrentSessionId); Assert.Equal("waiting", seq.CurrentPayload!.Content);
        Assert.Equal(id, Assert.Single(seq.Step().ClockResetRequests).ClockId);
        Assert.Equal(id, Assert.Single(seq.GetClocks()).ClockId);
    }

    [Fact]
    public void SourceLessClockUsesDelta_ExplicitMissingSourceDoesNotFallbackOrTerminate()
    {
        var builtin = Create("#.clock(source=\"\")\n: waiting .at(value=1)");
        builtin.Start(); builtin.UpdateClocks(1, builtin.CurrentSessionId); Assert.Equal("waiting", builtin.CurrentPayload!.Content);
        var unavailable = Create("#.clock(source=\"host\")\n: waiting .at(value=1)");
        unavailable.Start(); unavailable.UpdateClocks(100, unavailable.CurrentSessionId);
        Assert.Single(unavailable.GetPendingClockGates()); Assert.Null(Assert.Single(unavailable.GetClocks()).Position);
    }

    private static KtorySequencer Create(string script) => new(KtoryParser.Parse(script));
    private static ClockSnapshot Clock(KtorySequencer seq, string name) => Assert.Single(seq.GetClocks(), clock => clock.Name == name);
}
