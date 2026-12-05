using System.Text.Json;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;

namespace Ktory.Core.Tests;

public class PresentationResultTests
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void AdvanceRequestAndTurnFollowTheSelectedSteppingMode(bool autoStep)
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": First\n: Second .effect"));
        var policy = new PresentationController(sequencer) { AutoStepSequencer = autoStep };
        sequencer.Start();
        policy.SetupForCurrentBeat();
        var first = policy.CurrentPresentationToken;
        policy.NotifyPrintingFinished(first);

        var deliveries = policy.HandleUserClick(first).Deliveries;
        Assert.Equal(PresentationDeliveryKind.AdvanceRequested, deliveries[0].Kind);
        Assert.Equal(first, deliveries[0].Token);
        if (autoStep)
        {
            Assert.Collection(deliveries,
                request => Assert.Null(request.Turn),
                completed =>
                {
                    Assert.Equal(PresentationDeliveryKind.TurnCompleted, completed.Kind);
                    Assert.Equal(first, completed.Token);
                    Assert.Equal("effect", Assert.Single(Assert.Single(completed.Turn!.LaneTagDispatches).Tags).Name);
                },
                changed =>
                {
                    Assert.Equal(PresentationDeliveryKind.BeatChanged, changed.Kind);
                    Assert.Equal(sequencer.CurrentPresentationToken, changed.Token);
                    Assert.Equal("Second", Assert.Single(changed.Presentations!).Payload!.Content);
                });
        }
        else
        {
            Assert.Null(Assert.Single(deliveries).Turn);
            Assert.Equal(first, sequencer.CurrentPresentationToken);
            sequencer.Step(deliveries[0].Token!.Value);
            policy.SetupForCurrentBeat();
        }
        Assert.Equal("Second", sequencer.CurrentPayload!.Content);
        Assert.Equal(sequencer.CurrentPresentationToken, policy.CurrentPresentationToken);
    }

    [Fact]
    public void FastForwardCanExpireTheOldDisplayBeforeDeliveringTheNextBeat()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": First .next.duration(0)\n: Second"));
        var policy = new MultiTrackPresentationController(sequencer);
        var lifetime = new DisplayLifetimeController();
        sequencer.Start();
        policy.Synchronize();
        var first = sequencer.CurrentPresentationToken;
        Assert.Empty(lifetime.Show(sequencer.CurrentPayload!, first).Deliveries);

        var click = policy.HandleUserClick(first);
        Assert.Collection(click.Deliveries,
            reveal =>
            {
                Assert.Equal(PresentationDeliveryKind.FastForwardRequested, reveal.Kind);
                Assert.Equal(first, reveal.Token);
                var hide = Assert.Single(lifetime.NotifyPrintingFinished(reveal.Token!.Value).Deliveries);
                Assert.Equal(PresentationDeliveryKind.HideRequested, hide.Kind);
                Assert.Equal(first, hide.Token);
            },
            request => Assert.Equal(PresentationDeliveryKind.AdvanceRequested, request.Kind),
            completed =>
            {
                Assert.Equal(PresentationDeliveryKind.TurnCompleted, completed.Kind);
                Assert.True(lifetime.IsHidden);
                var next = Assert.Single(completed.Turn!.Outputs);
                Assert.Equal("Second", next.Payload!.Content);
                Assert.Empty(lifetime.Show(next.Payload, next.Token).Deliveries);
            },
            changed => Assert.Equal(PresentationDeliveryKind.PresentationsChanged, changed.Kind));
        Assert.False(lifetime.IsHidden);
        Assert.Empty(lifetime.NotifyPrintingFinished(first).Deliveries);
    }

    [Fact]
    public void OneUpdateReturnsClockTurnAndSeveralAdvancesInExecutionOrder()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": First .next(1)\n#pause.next\n: Second"));
        var policy = new MultiTrackPresentationController(sequencer);
        sequencer.Start();
        policy.Synchronize();
        var first = sequencer.CurrentPresentationToken;
        policy.NotifyPrintingFinished(first);

        var tick = policy.Update(1);
        Assert.Equal(new[]
        {
            PresentationDeliveryKind.TurnCompleted,
            PresentationDeliveryKind.AdvanceRequested,
            PresentationDeliveryKind.TurnCompleted,
            PresentationDeliveryKind.AdvanceRequested,
            PresentationDeliveryKind.PresentationsChanged,
            PresentationDeliveryKind.TurnCompleted,
            PresentationDeliveryKind.PresentationsChanged
        }, tick.Deliveries.Select(delivery => delivery.Kind));
        Assert.Empty(tick.Deliveries[0].Turn!.Outputs);
        Assert.Equal(first, tick.Deliveries[1].Token);
        Assert.Equal("pause", Assert.Single(tick.Deliveries[2].Turn!.Outputs).Payload!.Content);
        var intermediate = Assert.Single(tick.Deliveries[4].Presentations!);
        Assert.Equal("pause", intermediate.Payload!.Content);
        Assert.Equal(intermediate.Token, tick.Deliveries[3].Token);
        Assert.Equal(intermediate.Token, tick.Deliveries[5].Token);
        Assert.Equal("Second", Assert.Single(tick.Deliveries[5].Turn!.Outputs).Payload!.Content);
        Assert.Equal("Second", Assert.Single(tick.Deliveries[6].Presentations!).Payload!.Content);

        using var json = JsonDocument.Parse(JsonSerializer.Serialize(tick));
        var deliveries = json.RootElement.GetProperty("Deliveries");
        Assert.Equal(tick.Deliveries.Count, deliveries.GetArrayLength());
        Assert.Equal(first.SessionId, deliveries[1].GetProperty("Token").GetProperty("SessionId").GetString());
        Assert.Single(deliveries[5].GetProperty("Turn").GetProperty("Outputs").EnumerateArray());
    }

    [Fact]
    public void ShowReturnsImmediateHideForAnUnprintedZeroDurationBeat()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse("#pause.duration(0)"));
        sequencer.Start();
        var lifetime = new DisplayLifetimeController();
        var token = sequencer.CurrentPresentationToken;

        var hide = Assert.Single(lifetime.Show(sequencer.CurrentPayload!, token).Deliveries);
        Assert.Equal(PresentationDeliveryKind.HideRequested, hide.Kind);
        Assert.Equal(token, hide.Token);
        Assert.Empty(lifetime.Clear().Deliveries);
        Assert.Empty(lifetime.Update(1).Deliveries);
    }

    [Fact]
    public void StalePresentationTickDoesNotDrainTheCurrentSessionsWork()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse("#pause.next\n: After"));
        var policy = new MultiTrackPresentationController(sequencer);
        sequencer.Start();
        var stale = sequencer.CurrentPresentationToken;
        sequencer.Start();
        var current = sequencer.CurrentPresentationToken;
        policy.PrepareCurrentPresentation();

        var ignored = Assert.Single(policy.UpdatePresentation(1, stale).Deliveries);
        Assert.Equal(PresentationDeliveryKind.TurnCompleted, ignored.Kind);
        Assert.Equal(ExecutionTraceKind.InputIgnored, Assert.Single(ignored.Turn!.Diagnostics).Kind);
        Assert.Equal(current, sequencer.CurrentPresentationToken);
        Assert.True(policy.HasDeferredAdvance);

        var tick = policy.UpdatePresentation(0, current);
        Assert.Single(tick.Deliveries, delivery => delivery.Turn?.Outputs.Count > 0);
        Assert.Equal("After", sequencer.CurrentPayload!.Content);
    }
}
