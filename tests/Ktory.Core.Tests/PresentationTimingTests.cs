using Ktory.Core.Parser;
using Ktory.Core.Runtime;

namespace Ktory.Core.Tests;

public class PresentationTimingTests
{
    private static (KtorySequencer Player, PresentationController Controller) Start(string tags, bool directive = false, bool auto = false)
    {
        var script = (auto ? "#AUTO\n" : "") + (directive ? "#pause " : ": First ") + tags + "\n" +
                     (auto ? "#AUTO_END\n" : "") + ": Second\n: Third";
        var player = new KtorySequencer(KtoryParser.Parse(script));
        var controller = new PresentationController(player);
        player.Start();
        controller.SetupForCurrentBeat();
        return (player, controller);
    }

    [Theory]
    [InlineData(".wait(seconds=2)", 2)]
    [InlineData(".wait", 1)]
    [InlineData(".wait(seconds=0)", 0)]
    public void Wait_DiscardsEarlyInput_RequiresFreshClick(string tags, double duration)
    {
        var (player, controller) = Start(tags);
        controller.NotifyPrintingFinished();
        Assert.False(controller.AutoAdvanceOnHoldEnd);
        if (duration > 0)
        {
            controller.HandleUserClick();
            controller.HandleUserClick();
            controller.RequestAdvance();
            Assert.False(controller.QueuedAdvance);
            Assert.Equal("First", player.CurrentPayload!.Content);
        }
        controller.Update(duration + 10);
        Assert.Equal("First", player.CurrentPayload!.Content);
        Assert.True(controller.AllowClickInterruptHold);
        controller.HandleUserClick();
        Assert.Equal("Second", player.CurrentPayload!.Content);
    }

    [Theory]
    [InlineData(".wait(seconds=2).next(seconds=2)", 2)]
    [InlineData(".wait(2).next(1)", 2)]
    [InlineData(".next(seconds=2).wait(seconds=2)", 2)]
    [InlineData(".wait(seconds=2).next(seconds=5)", 5)]
    [InlineData(".next(seconds=5).wait(seconds=2)", 5)]
    [InlineData(".wait(seconds=5).next(seconds=2)", 5)]
    [InlineData(".next(seconds=2).wait(seconds=5)", 5)]
    [InlineData(".wait(seconds=2).next", 2)]
    [InlineData(".next.wait", 1)]
    [InlineData(".wait.next", 1)]
    public void WaitAndNext_UseConcurrentTimers_RegardlessOfOrder(string tags, double duration)
    {
        var (player, controller) = Start(tags);
        controller.NotifyPrintingFinished();
        controller.HandleUserClick();
        Assert.False(controller.QueuedAdvance);
        Assert.Equal("First", player.CurrentPayload!.Content);
        controller.Update(duration - 0.25);
        Assert.Equal("First", player.CurrentPayload!.Content);
        controller.Update(0.25);
        Assert.Equal("Second", player.CurrentPayload!.Content);
        controller.Update(10);
        Assert.Equal("Second", player.CurrentPayload!.Content);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void WaitEndsBeforeNext_FreshClickCanAdvance(bool hostManaged)
    {
        var (player, controller) = Start(".next(seconds=5).wait(seconds=2)");
        controller.AutoStepSequencer = !hostManaged;
        Assert.Empty(controller.NotifyPrintingFinished().Deliveries);
        Assert.Empty(controller.Update(1).Deliveries);
        Assert.Empty(controller.HandleUserClick().Deliveries);
        Assert.Empty(controller.Update(1).Deliveries);
        Assert.True(controller.AllowClickInterruptHold);
        var click = controller.HandleUserClick();
        var request = Assert.Single(click.Deliveries, delivery => delivery.Kind == PresentationDeliveryKind.AdvanceRequested);
        if (hostManaged)
        {
            Assert.Equal("First", player.CurrentPayload!.Content);
            player.Step(request.Token!.Value);
            controller.SetupForCurrentBeat();
        }
        Assert.Equal("Second", player.CurrentPayload!.Content);
    }

    [Theory]
    [InlineData(".skippable(enabled=false)")]
    [InlineData(".skippable(enabled=false, seconds=2)")]
    public void SkippableLock_DoesNotRememberInput(string tags)
    {
        var (player, controller) = Start(tags);
        var click = controller.HandleUserClick();
        var request = controller.RequestAdvance();
        var tick = controller.Update(2);
        Assert.DoesNotContain(click.Deliveries.Concat(request.Deliveries).Concat(tick.Deliveries),
            delivery => delivery.Kind == PresentationDeliveryKind.FastForwardRequested);
        Assert.Equal("First", player.CurrentPayload!.Content);
        controller.NotifyPrintingFinished();
        controller.Update(10);
        Assert.Equal("First", player.CurrentPayload!.Content);
        controller.HandleUserClick();
        Assert.Equal("Second", player.CurrentPayload!.Content);
    }

    [Theory]
    [InlineData("false", double.PositiveInfinity)]
    [InlineData("enabled=false", double.PositiveInfinity)]
    [InlineData("false, 2", 2)]
    [InlineData("false, seconds=2", 2)]
    [InlineData("enabled=false, seconds=2", 2)]
    [InlineData("true, 2", 0)]
    [InlineData("enabled=true, seconds=2", 0)]
    public void SkippableLock_TracksRemainingPrintingTime(string args, double expected)
    {
        var (_, controller) = Start($".skippable({args})");
        Assert.Equal(expected, controller.FastForwardLockRemaining);
        controller.Update(1);
        Assert.Equal(Math.Max(0, expected - 1), controller.FastForwardLockRemaining);
        controller.Update(1);
        Assert.Equal(double.IsFinite(expected), controller.CanFastForward);
    }

    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public void DirectiveWait_DefaultAutomaticStillRespectsMinimumHold(bool next, bool auto)
    {
        var (player, controller) = Start(".wait(seconds=2)" + (next ? ".next" : ""), directive: true, auto: auto);
        long first = player.CurrentPresentationId;
        controller.HandleUserClick();
        controller.Update(1);
        Assert.Equal(first, player.CurrentPresentationId);
        controller.Update(1);
        Assert.Equal("Second", player.CurrentPayload!.Content);
    }

    [Fact]
    public void EstimatedWait_LanguageRefreshPreservesNextClock_AndDoesNotRelock()
    {
        var player = new KtorySequencer(KtoryParser.Parse("@defaultLang: zh\n:\n  @zh: 一二三四五六七\n  @en: one two three four five six seven\n  .wait.next(seconds=3)\n: Second"));
        var controller = new PresentationController(player);
        player.Start();
        controller.SetupForCurrentBeat();
        controller.NotifyPrintingFinished();
        controller.Update(0.5);
        player.SetLanguage("en");
        controller.RefreshLanguage();
        Assert.Equal(1, controller.ElapsedInPhase); // Half of the new two-second wait.
        controller.Update(1);
        Assert.True(controller.AllowClickInterruptHold);
        player.SetLanguage("zh");
        controller.RefreshLanguage();
        Assert.True(controller.AllowClickInterruptHold);
        controller.Update(1.25); // 2.75 actual seconds since printing finished.
        Assert.NotEqual("Second", player.CurrentPayload!.Content);
        controller.Update(0.25);
        Assert.Equal("Second", player.CurrentPayload!.Content);
    }
}
