using Ktory.Core.Parser;
using Ktory.Core.Runtime;
using Ktory.Core.Common;

namespace Ktory.Core.Tests;

public class ClockExecutionTests
{
    private static KtorySequencer Create(string source) => new(KtoryParser.Parse(source));

    [Fact]
    public void NullSourceSampleClearsPreviousPositionWithoutAdvancingGate()
    {
        var seq = Create("#.clock(name=\"song\", source=\"music.position\")\n: first .at(value=1, clock=\"song\")\n: second .at(value=2, clock=\"song\")");
        seq.Start();
        var session = seq.CurrentSessionId;
        seq.UpdateClocks(0, new Dictionary<string, double?> { ["music.position"] = 30 }, session);
        Assert.Equal("first", seq.CurrentPayload!.Content);
        seq.UpdateClocks(0, new Dictionary<string, double?> { ["music.position"] = null }, session);
        Assert.Null(Assert.Single(seq.GetClocks()).Position);
        seq.Step();
        Assert.Equal(ExecutionStatus.WaitingForClock, seq.Status);
        seq.UpdateClocks(100, new Dictionary<string, double?> { ["music.position"] = null }, session);
        Assert.Single(seq.GetPendingClockGates());
        seq.UpdateClocks(0, new Dictionary<string, double?> { ["music.position"] = 2 }, session);
        Assert.Equal("second", seq.CurrentPayload!.Content);
        seq.Start();
        seq.UpdateClocks(0, new Dictionary<string, double?> { ["music.position"] = 1 }, seq.CurrentSessionId);
        seq.UpdateClocks(0, new Dictionary<string, double?> { ["music.position"] = null }, session);
        Assert.Equal(1, Assert.Single(seq.GetClocks()).Position);
    }

    [Fact]
    public void InvalidNullableSourceBatchCannotPartiallyClearValuesOrAdvanceTime()
    {
        var seq = Create("#.clock(name=\"song\", source=\"music.position\")\n: first");
        seq.Start();
        seq.UpdateClocks(0, new Dictionary<string, double?> { ["music.position"] = 9 }, seq.CurrentSessionId);
        Assert.Throws<ArgumentException>(() => seq.UpdateClocks(2,
            new Dictionary<string, double?> { ["music.position"] = null, ["bad"] = double.NaN }, seq.CurrentSessionId));
        Assert.Equal(0, seq.ElapsedSeconds);
        Assert.Equal(9, Assert.Single(seq.GetClocks()).Position);
    }

    [Fact]
    public void WhitespaceSourceIsAnOpaqueKeyAndIsNotTheEmptySourceSentinel()
    {
        var seq = Create("#.clock(source=\"  \")\n: held .at(value=2)");
        seq.Start();
        Assert.Null(Assert.Single(seq.GetClocks()).Position);
        Assert.True(Assert.Single(seq.GetClocks()).IsExternal);
        Assert.Equal("  ", Assert.Single(seq.GetClocks()).SourceName);
        seq.UpdateClocks(1, new Dictionary<string, double> { ["  "] = 1 }, seq.CurrentSessionId);
        Assert.Single(seq.GetPendingClockGates());
        seq.PublishClockPosition("  ", 2, seq.CurrentSessionId);
        Assert.Equal("held", seq.CurrentPayload!.Content);
    }

    [Fact]
    public void BuiltInClockGatesEntryAndDoesNotDispatchEarly()
    {
        var seq = Create("#.clock()\n: hello .at(value=2).effect");
        int effects = 0;
        void Record(TurnResult result)
        {
            effects += result.TagDispatches.Count;
        }
        Record(seq.Start());
        var gate = Assert.Single(seq.GetPendingClockGates());
        Assert.Null(gate.ClockName);
        Assert.Equal(0, effects); Assert.Empty(seq.GetActivePresentations());
        Record(seq.Step(gate.Token));
        Record(seq.UpdateClocks(1.9, seq.CurrentSessionId)); Assert.Single(seq.GetPendingClockGates());
        Record(seq.UpdateClocks(.1, seq.CurrentSessionId));
        Assert.Empty(seq.GetPendingClockGates()); Assert.Equal("hello", seq.CurrentPayload!.Content);
        Assert.Equal(1, effects); Assert.NotEqual(gate.Token, seq.CurrentPresentationToken);
        Record(seq.PollClocks(seq.CurrentSessionId)); Assert.Equal(1, effects);
    }

    [Fact]
    public void PushedFloatingPointSourceUsesItsOwnUnitsAndDoesNotRewindStory()
    {
        var seq = Create("#.clock(source=\"progress\")\n: one .at(value=.25)\n: two .at(value=.75)");
        seq.Start();
        Assert.Null(Assert.Single(seq.GetClocks()).Position);
        seq.UpdateClocks(500, new Dictionary<string, double> { ["progress"] = .1 }, seq.CurrentSessionId);
        Assert.Single(seq.GetPendingClockGates());
        seq.PublishClockPosition("progress", .3, seq.CurrentSessionId);
        Assert.Equal("one", seq.CurrentPayload!.Content);
        seq.Step();
        seq.PublishClockPosition("progress", -.1, seq.CurrentSessionId);
        Assert.Single(seq.GetPendingClockGates());
        seq.PublishClockPosition("progress", .8, seq.CurrentSessionId);
        Assert.Equal("two", seq.CurrentPayload!.Content);
        var token = seq.CurrentPresentationToken;
        seq.PublishClockPosition("progress", 0, seq.CurrentSessionId);
        Assert.Equal(token, seq.CurrentPresentationToken);
    }

    [Fact]
    public void GatesReleaseInCreationOrderAndOldSessionsCannotReleaseThem()
    {
        var seq = Create("""
            #.clock(name="song", source="song").track(source="First", name="a").track(source="Second", name="b")
            : main
            === First ===
              : first .at(value=2, clock="song").effect
            === Second ===
              : second .at(value=2, clock="song").effect
            """);
        var order = new List<string>();
        void Record(TurnResult result)
        {
            foreach (var t in result.LaneTagDispatches) order.Add(t.LaneName);
        }
        Record(seq.Start()); string old = seq.CurrentSessionId; Record(seq.Start());
        Record(seq.PublishClockPosition("song", 20, old));
        Assert.Equal(2, seq.GetPendingClockGates().Count);
        Record(seq.PublishClockPosition("song", 2, seq.CurrentSessionId));
        Assert.Equal(new[] { "a", "b" }, order); Assert.Empty(seq.GetPendingClockGates());
        Assert.Single(seq.GetActivePresentations());
    }

    [Fact]
    public void SessionTimeAndSamplesReset_AndNewSessionAcceptsTheSameSource()
    {
        var seq = Create("#.clock(name=\"custom\", source=\"custom\")\n: waiting .at(value=3, clock=\"custom\")");
        seq.Start();
        seq.UpdateClocks(10, new Dictionary<string, double> { ["custom"] = 1 }, seq.CurrentSessionId);
        Assert.Equal(10, seq.ElapsedSeconds);
        seq.Start();
        Assert.Equal(0, seq.ElapsedSeconds);
        Assert.Null(Assert.Single(seq.GetPendingClockGates()).ClockPosition);
        seq.PublishClockPosition("custom", 3, seq.CurrentSessionId);
        Assert.Equal("waiting", seq.CurrentPayload!.Content);
    }

    [Fact]
    public void ControllerTicksBuiltInClockButNewBeatDoesNotReceiveOldDelta()
    {
        var seq = Create("#.clock()\n: hello .at(value=2).next(seconds=1)"); seq.Start();
        var host = new MultiTrackPresentationController(seq); host.Synchronize();
        var tick = host.Update(2);
        Assert.Single(tick.Deliveries, delivery => delivery.Kind == PresentationDeliveryKind.PresentationsChanged);
        var output = Assert.Single(seq.GetActivePresentations()); var controller = host.GetController(output.LaneId)!;
        Assert.Equal(PresentationPhase.Printing, controller.Phase); Assert.Equal(0, controller.ElapsedInPhase);
        host.NotifyPrintingFinished(output.Token); host.Update(.9); Assert.Single(seq.GetActivePresentations());
        host.Update(.1); Assert.Equal(ExecutionStatus.Completed, seq.Status);
    }

    [Theory]
    [InlineData(": x .at()")]
    [InlineData("#.clock()\n: x .at(1, 2)")]
    [InlineData(": x .at(value=\"2\")")]
    [InlineData(": x .at(value=1, clock=2)")]
    [InlineData(": x .at(value=1, missing=\"clock\")")]
    [InlineData(": x .at(value=1).at(value=2)")]
    [InlineData("#AUTO.at(value=2)\n: x")]
    [InlineData("#choice.at(value=1)\n  + [x]\n    : x")]
    [InlineData("#choice\n  + [x].at(value=1)\n    : x")]
    public void InvalidClockAnchorsFailAtLoad(string source) =>
        Assert.Throws<KtoryException>(() => KtoryParser.Parse(source));

    [Fact]
    public void NonFiniteSampleIsRejectedWithoutReleasingGates()
    {
        var seq = Create("#.clock(name=\"progress\", source=\"progress\")\n: hello .at(value=1, clock=\"progress\")");
        seq.Start();
        var error = Assert.Throws<ArgumentOutOfRangeException>(() => seq.PublishClockPosition("progress", double.NaN, seq.CurrentSessionId));
        Assert.Equal("position", error.ParamName);
        var gate = Assert.Single(seq.GetPendingClockGates());
        Assert.Equal("progress", gate.SourceName);
        Assert.Null(gate.ClockPosition);
        Assert.Empty(seq.GetActivePresentations());
        Assert.Equal(ExecutionStatus.WaitingForClock, seq.Status);
    }

    [Fact]
    public void TemporarilyMissingSamplesDoNotReuseStaleValues_AndOtherHeadsStillRun()
    {
        var seq = Create("""
            #.clock(name="external", source="host").clock(name="internal")
            #.track(source="Unavailable", name="blocked").track(source="Available", name="ready")
            : main
            === Unavailable ===
              : held .at(value=2, clock="external")
            === Available ===
              : released .at(value=1, clock="internal")
            """);
        seq.Start();
        seq.PublishClockPosition("host", 1, seq.CurrentSessionId);
        seq.UpdateClocks(1, new Dictionary<string, double?> { ["host"] = null }, seq.CurrentSessionId);
        var gate = Assert.Single(seq.GetPendingClockGates()); Assert.Equal("blocked", gate.LaneName); Assert.Null(gate.ClockPosition);
        seq.PublishClockPosition("host", 2, seq.CurrentSessionId); Assert.Empty(seq.GetPendingClockGates());
        Assert.Equal("main", seq.CurrentPayload!.Content);
    }

    [Fact]
    public void AnUnavailableHostSourceCannotAdvanceTheStoryOrFabricateAClockValue()
    {
        var seq = Create("#.clock(source=\"host\")\n: held .at(value=1)");
        seq.Start();
        var unavailable = seq.UpdateClocks(10, new Dictionary<string, double?> { ["host"] = null }, seq.CurrentSessionId);
        Assert.Empty(unavailable.Outputs);
        Assert.Single(seq.GetPendingClockGates());
        Assert.Null(Assert.Single(seq.GetClocks()).Position);
        Assert.Equal("held", Assert.Single(seq.PublishClockPosition("host", 1, seq.CurrentSessionId).Outputs).Payload!.Content);
    }

    [Fact]
    public void AuxiliaryAdvancesToNextGateImmediatelyWithoutWaitingForDurationOrPrinting()
    {
        var seq = Create("""
            #.clock(name="song").track(source="Lyrics", name="lyrics")
            : main
            === Lyrics ===
              : first .at(value=3.5, clock="song").duration(seconds=3)
              : second .at(value=6, clock="song")
            """);
        seq.Start(); seq.UpdateClocks(3.5, seq.CurrentSessionId);
        var pending = Assert.Single(seq.GetPendingClockGates()); Assert.Equal(6, pending.Position);
        Assert.Equal("main", seq.CurrentPayload!.Content);
        seq.UpdateClocks(2.5, seq.CurrentSessionId); Assert.Empty(seq.GetPendingClockGates());
    }
}
