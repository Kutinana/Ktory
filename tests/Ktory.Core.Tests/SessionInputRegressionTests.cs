using Ktory.Core.Parser;
using Ktory.Core.Runtime;
using Ktory.Core.Common;

namespace Ktory.Core.Tests;

public class SessionInputRegressionTests
{
    [Fact]
    public void StaleNumericChoice_IsDiscardedWithoutThrowingOrDispatchingTags()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(
            ": first\n#choice\n  + [pick]\n    : branch .effect"));
        var trace = new List<ExecutionTrace>();
        int effects = 0;
        void Record(TurnResult result)
        {
            trace.AddRange(result.Diagnostics);
            effects += result.TagDispatches.Count;
        }
        Record(sequencer.Start());
        long first = sequencer.CurrentPresentationId;
        Record(sequencer.Step());

        var error = Xunit.Record.Exception(() => Record(sequencer.SubmitChoice("pick", first)));

        Assert.Null(error);
        Assert.Equal(ExecutionStatus.AwaitingChoice, sequencer.Status);
        Assert.Equal(0, effects);
        Assert.Single(trace, IsIgnoredInput);
        Assert.DoesNotContain(trace, entry => entry.Kind == ExecutionTraceKind.Error);
    }

    [Fact]
    public void ControllerBoundToOldSession_CannotFinishPrintingAfterRestart()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first .next\n: second .effect"));
        var controller = new PresentationController(sequencer);
        var trace = new List<ExecutionTrace>();
        trace.AddRange(sequencer.Start().Diagnostics);
        trace.AddRange(PolicyDiagnostics(controller.SetupForCurrentBeat()));
        trace.AddRange(sequencer.Start().Diagnostics);

        trace.AddRange(PolicyDiagnostics(controller.NotifyPrintingFinished()));

        Assert.Equal("first", sequencer.CurrentPayload!.Content);
        Assert.Equal(PresentationPhase.Printing, controller.Phase);
        Assert.Single(trace, IsIgnoredInput);
        Assert.DoesNotContain(trace, entry => entry.Kind == ExecutionTraceKind.Tag && entry.Message == ".effect");
    }

    [Fact]
    public void HostManagedController_DoesNotEmitDuplicatePendingAdvance()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first\n: second"));
        var controller = new PresentationController(sequencer) { AutoStepSequencer = false };
        sequencer.Start();
        Assert.Empty(controller.SetupForCurrentBeat().Deliveries);
        Assert.Empty(controller.NotifyPrintingFinished().Deliveries);

        var first = controller.RequestAdvance();
        var duplicate = controller.RequestAdvance();

        Assert.Single(first.Deliveries, delivery => delivery.Kind == PresentationDeliveryKind.AdvanceRequested);
        Assert.DoesNotContain(duplicate.Deliveries, delivery => delivery.Kind == PresentationDeliveryKind.AdvanceRequested);
        Assert.Equal("first", sequencer.CurrentPayload!.Content);
        Assert.Equal(PresentationPhase.Completed, controller.Phase);
    }

    [Fact]
    public void AdvanceRequestDeliveredBeforeRestart_DoesNotAdvanceTheNewSession()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first\n: second .effect"));
        var controller = new PresentationController(sequencer) { AutoStepSequencer = false };
        sequencer.Start();
        controller.SetupForCurrentBeat();
        controller.NotifyPrintingFinished();

        var request = Assert.Single(controller.HandleUserClick().Deliveries);
        Assert.Equal(PresentationDeliveryKind.AdvanceRequested, request.Kind);
        sequencer.Start();
        controller.SetupForCurrentBeat();
        var ignored = sequencer.Step(request.Token!.Value);

        Assert.Equal("first", sequencer.CurrentPayload!.Content);
        Assert.Empty(ignored.TagDispatches);
        Assert.Single(ignored.Diagnostics, IsIgnoredInput);
        Assert.Equal(PresentationPhase.Printing, controller.Phase);
    }

    [Fact]
    public void FastForwardDeliveredBeforeRestart_DoesNotFinishPrintingTheNewSession()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first .next\n: second .effect"));
        var controller = new PresentationController(sequencer);
        sequencer.Start();
        controller.SetupForCurrentBeat();
        var reveal = Assert.Single(controller.HandleUserClick().Deliveries,
            delivery => delivery.Kind == PresentationDeliveryKind.FastForwardRequested);

        sequencer.Start();
        controller.SetupForCurrentBeat();
        var ignored = Assert.Single(controller.NotifyPrintingFinished(reveal.Token!.Value).Deliveries).Turn!;

        Assert.Single(ignored.Diagnostics, IsIgnoredInput);
        Assert.Equal("first", sequencer.CurrentPayload!.Content);
        Assert.Equal(PresentationPhase.Printing, controller.Phase);
    }

    [Fact]
    public void Restart_ReusesNumericIdButRejectsTheOldSessionToken()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first\n: second .effect"));
        var trace = new List<ExecutionTrace>();
        int effects = 0;
        void Record(TurnResult result)
        {
            trace.AddRange(result.Diagnostics);
            effects += result.TagDispatches.Count;
        }
        Record(sequencer.Start());
        var old = sequencer.CurrentPresentationToken;
        Record(sequencer.Start());
        var current = sequencer.CurrentPresentationToken;
        Assert.Equal(old.PresentationId, current.PresentationId);
        Assert.NotEqual(old.SessionId, current.SessionId);

        Record(sequencer.Step(old));
        Record(sequencer.SetLanguage("en", old));
        Record(sequencer.Break(old));

        Assert.Equal("first", sequencer.CurrentPayload!.Content);
        Assert.Equal("zh", sequencer.RequestedLanguage);
        Assert.Equal(current, sequencer.CurrentPresentationToken);
        Assert.Equal(0, effects);
        Assert.Equal(3, trace.Count(IsIgnoredInput));
        Assert.DoesNotContain(trace, entry => entry.Kind == ExecutionTraceKind.Error);
        Record(sequencer.Step(current));
        Assert.Equal("second", sequencer.CurrentPayload!.Content);
        Assert.Equal(1, effects);
    }

    [Fact]
    public void ReplacementSequencer_RejectsOldMenuInputEvenWhenAstAndNumericIdMatch()
    {
        var file = KtoryParser.Parse("#choice\n  + [pick]\n    : branch .effect");
        var previous = new KtorySequencer(file);
        previous.Start();
        var token = previous.CurrentPresentationToken;
        string choice = previous.CurrentChoice!.Options[0].Id;
        var current = new KtorySequencer(file);
        var trace = new List<ExecutionTrace>();
        void Record(TurnResult result)
        {
            trace.AddRange(result.Diagnostics);
        }
        Record(current.Start());
        Assert.Equal(token.PresentationId, current.CurrentPresentationId);
        Assert.Equal(choice, current.CurrentChoice!.Options[0].Id);

        Record(current.SubmitChoice(choice, token));
        Record(current.Step(token));

        Assert.Equal(ExecutionStatus.AwaitingChoice, current.Status);
        Assert.Equal(2, trace.Count(IsIgnoredInput));
        Assert.DoesNotContain(trace, entry => entry.Kind == ExecutionTraceKind.Tag);
        Record(current.SubmitChoice(choice, current.CurrentPresentationToken));
        Assert.Equal("branch", current.CurrentPayload!.Content);
    }

    [Fact]
    public void DuplicateChoice_DoesNotReplayTags_ButInvalidCurrentChoiceStillFails()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(
            "#choice\n  + [pick] .picked\n    : branch\n#choice\n  + [next]\n    : final"));
        var trace = new List<ExecutionTrace>();
        int tags = 0;
        void Record(TurnResult result)
        {
            trace.AddRange(result.Diagnostics);
            tags += result.TagDispatches.Count;
        }
        Record(sequencer.Start());
        var menu = sequencer.CurrentPresentationToken;
        string choice = sequencer.CurrentChoice!.Options[0].Id;
        Record(sequencer.SubmitChoice(choice, menu));

        Record(sequencer.SubmitChoice(choice, menu));
        Assert.Equal("branch", sequencer.CurrentPayload!.Content);
        Assert.Equal(1, tags);
        Record(sequencer.Step(sequencer.CurrentPresentationToken));
        Record(sequencer.SubmitChoice(choice, menu));
        Assert.Equal(ExecutionStatus.AwaitingChoice, sequencer.Status);
        Assert.Equal(2, trace.Count(IsIgnoredInput));
        Assert.Equal(1, tags);

        Assert.Throws<KtoryException>(() => sequencer.SubmitChoice("invalid", sequencer.CurrentPresentationToken));
        Assert.Equal(ExecutionStatus.AwaitingChoice, sequencer.Status);
    }

    [Fact]
    public void DelayedPresentationCallbacks_DoNotChangeTheNextBeatOrItsTimers()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first .next(seconds=1)\n: second .next(seconds=1)\n: third .effect"));
        var controller = new PresentationController(sequencer);
        var trace = new List<ExecutionTrace>();
        trace.AddRange(sequencer.Start().Diagnostics);
        trace.AddRange(PolicyDiagnostics(controller.SetupForCurrentBeat()));
        var first = controller.CurrentPresentationToken;
        trace.AddRange(PolicyDiagnostics(controller.NotifyPrintingFinished(first)));
        trace.AddRange(PolicyDiagnostics(controller.Update(1, first)));
        var second = controller.CurrentPresentationToken;
        Assert.NotEqual(first, second);

        trace.AddRange(PolicyDiagnostics(controller.NotifyPrintingFinished(first)));
        trace.AddRange(PolicyDiagnostics(controller.Update(100, first)));
        trace.AddRange(PolicyDiagnostics(controller.HandleUserClick(first)));
        trace.AddRange(PolicyDiagnostics(controller.RequestAdvance(first)));

        Assert.Equal("second", sequencer.CurrentPayload!.Content);
        Assert.Equal(PresentationPhase.Printing, controller.Phase);
        Assert.Equal(0, controller.ElapsedInPhase);
        Assert.Equal(4, trace.Count(IsIgnoredInput));
        Assert.DoesNotContain(trace, entry => entry.Kind == ExecutionTraceKind.Tag && entry.Message == ".effect");
        trace.AddRange(PolicyDiagnostics(controller.NotifyPrintingFinished(second)));
        trace.AddRange(PolicyDiagnostics(controller.Update(1, second)));
        Assert.Equal("third", sequencer.CurrentPayload!.Content);
    }

    [Fact]
    public void RestartAndSetup_RejectCapturedOldPrintingAndTimerCallbacks()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first .next(seconds=1)\n: second"));
        var controller = new PresentationController(sequencer);
        sequencer.Start();
        controller.SetupForCurrentBeat();
        var old = controller.CurrentPresentationToken;
        controller.NotifyPrintingFinished(old);
        sequencer.Start();
        controller.SetupForCurrentBeat();

        controller.NotifyPrintingFinished(old);
        controller.Update(100, old);

        Assert.Equal("first", sequencer.CurrentPayload!.Content);
        Assert.Equal(PresentationPhase.Printing, controller.Phase);
        Assert.Equal(0, controller.ElapsedInPhase);
    }

    [Fact]
    public void HostManagedAdvanceResult_CarriesTheCapturedToken_ForDelayedExecution()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first\n: second .effect"));
        var controller = new PresentationController(sequencer) { AutoStepSequencer = false };
        sequencer.Start();
        controller.SetupForCurrentBeat();
        var first = controller.CurrentPresentationToken;
        controller.NotifyPrintingFinished(first);
        var request = Assert.Single(controller.RequestAdvance(first).Deliveries);
        var duplicate = controller.RequestAdvance(first);
        Assert.Equal(PresentationDeliveryKind.AdvanceRequested, request.Kind);
        Assert.Equal(first, request.Token);
        Assert.DoesNotContain(duplicate.Deliveries, delivery => delivery.Kind == PresentationDeliveryKind.AdvanceRequested);

        sequencer.Start();
        controller.SetupForCurrentBeat();
        sequencer.Step(request.Token!.Value);

        Assert.Equal("first", sequencer.CurrentPayload!.Content);
        Assert.Equal(PresentationPhase.Printing, controller.Phase);
    }

    [Fact]
    public void InvalidatingSession_IsIdempotent_AndPreventsOldObjectCallbacks()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first .next\n: second .effect"));
        var controller = new PresentationController(sequencer);
        var trace = new List<ExecutionTrace>();
        trace.AddRange(sequencer.Start().Diagnostics);
        trace.AddRange(PolicyDiagnostics(controller.SetupForCurrentBeat()));
        var token = controller.CurrentPresentationToken;
        int events = trace.Count;

        sequencer.InvalidateSession();
        sequencer.InvalidateSession();
        Assert.Equal(events, trace.Count);
        Assert.Null(sequencer.CurrentPayload);
        Assert.Null(sequencer.CurrentChoice);
        Assert.Equal(ExecutionStatus.Completed, sequencer.Status);
        Assert.Empty(sequencer.CallStack);
        Assert.Equal(0, sequencer.ActiveLoopCount);
        trace.AddRange(PolicyDiagnostics(controller.NotifyPrintingFinished(token)));
        trace.AddRange(PolicyDiagnostics(controller.Update(100, token)));
        trace.AddRange(PolicyDiagnostics(controller.RequestAdvance(token)));
        trace.AddRange(sequencer.Step(token).Diagnostics);
        Assert.Equal(4, trace.Count(IsIgnoredInput));
        Assert.Equal(ExecutionStatus.Completed, sequencer.Status);
        Assert.DoesNotContain(trace, entry => entry.Kind == ExecutionTraceKind.Tag && entry.Message == ".effect");

        trace.AddRange(sequencer.Start().Diagnostics);
        Assert.NotEqual(token.SessionId, sequencer.CurrentSessionId);
        trace.AddRange(sequencer.Step(token).Diagnostics);
        Assert.Equal("first", sequencer.CurrentPayload!.Content);
    }

    [Fact]
    public void DuplicatePrintingCompletion_DoesNotResetAnActiveHoldTimer()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first .next(seconds=2)\n: second"));
        var controller = new PresentationController(sequencer);
        var trace = new List<ExecutionTrace>();
        trace.AddRange(sequencer.Start().Diagnostics);
        trace.AddRange(PolicyDiagnostics(controller.SetupForCurrentBeat()));
        var token = controller.CurrentPresentationToken;
        trace.AddRange(PolicyDiagnostics(controller.NotifyPrintingFinished(token)));
        trace.AddRange(PolicyDiagnostics(controller.Update(1, token)));

        trace.AddRange(PolicyDiagnostics(controller.NotifyPrintingFinished(token)));

        Assert.Equal(1, controller.ElapsedInPhase);
        Assert.Single(trace, IsIgnoredInput);
        trace.AddRange(PolicyDiagnostics(controller.Update(1, token)));
        Assert.Equal("second", sequencer.CurrentPayload!.Content);
    }

    [Fact]
    public void IgnoredInputDiagnostic_IsReturnedWithoutInterruptingPlayback()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first\n: second"));
        var trace = new List<ExecutionTrace>();
        void Record(TurnResult result)
        {
            trace.AddRange(result.Diagnostics);
        }
        Record(sequencer.Start());
        var token = sequencer.CurrentPresentationToken;

        Record(sequencer.Step(default(PresentationToken)));

        Assert.Equal("first", sequencer.CurrentPayload!.Content);
        Assert.Single(trace, IsIgnoredInput);
        Record(sequencer.Step(token));
        Assert.Equal("second", sequencer.CurrentPayload!.Content);
    }

    [Fact]
    public void DeferredAutoBatch_FromOldSession_DoesNotRunAgainstRestartedSession()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse("#pause.loop.next"));
        var controller = new PresentationController(sequencer) { MaxAutoAdvancesPerBatch = 1 };
        sequencer.Start();
        controller.SetupForCurrentBeat();
        Assert.True(controller.HasDeferredAdvance);
        var old = controller.CurrentPresentationToken;
        sequencer.Start();
        var current = sequencer.CurrentPresentationToken;

        controller.Update(1, old);

        Assert.Equal(current, sequencer.CurrentPresentationToken);
        Assert.Equal(1, Assert.Single(sequencer.GetActiveLoopsSnapshot()).Iteration);
    }

    [Fact]
    public void FailedStart_InvalidatesCoreSession_AndCannotResumePriorStory()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first\n: second .effect"));
        int effects = 0;
        void Record(TurnResult result)
        {
            effects += result.TagDispatches.Count;
        }
        Record(sequencer.Start());
        var token = sequencer.CurrentPresentationToken;

        var error = Assert.Throws<KtoryException>(() => sequencer.Start("Missing"));
        Record(Assert.IsType<TurnResult>(TurnResult.FromException(error)));
        Record(sequencer.Step());
        Record(sequencer.Step(token));

        Assert.Equal(ExecutionStatus.Error, sequencer.Status);
        Assert.Null(sequencer.CurrentPayload);
        Assert.Equal(string.Empty, sequencer.CurrentSessionId);
        Assert.Equal(0, effects);
        Record(sequencer.Start());
        Assert.Equal("first", sequencer.CurrentPayload!.Content);
    }

    [Fact]
    public void LanguageChange_IsSessionScoped_IncludingAfterNaturalCompletion()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(": first\n: second"));
        sequencer.Start();
        var first = sequencer.CurrentPresentationToken;
        sequencer.Step(first);

        sequencer.SetLanguage("en", first);
        Assert.Equal("en", sequencer.RequestedLanguage);
        sequencer.Step(sequencer.CurrentPresentationToken);
        Assert.Equal(ExecutionStatus.Completed, sequencer.Status);
        sequencer.SetLanguage("ja", sequencer.CurrentPresentationToken);
        Assert.Equal("ja", sequencer.RequestedLanguage);

        sequencer.InvalidateSession();
        sequencer.SetLanguage("fr", first);
        Assert.Equal("ja", sequencer.RequestedLanguage);
    }

    [Fact]
    public void OldAdvanceRequest_DoesNotRunAnAutoBatchInTheNewSession()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse(
            ": first\n=== Again ===\n  #pause.next\n  : after .effect"));
        var controller = new PresentationController(sequencer) { AutoStepSequencer = false };
        sequencer.Start();
        controller.SetupForCurrentBeat();
        controller.NotifyPrintingFinished();
        var request = Assert.Single(controller.HandleUserClick().Deliveries);
        Assert.Equal(PresentationDeliveryKind.AdvanceRequested, request.Kind);

        sequencer.Start("Again");
        var ignored = sequencer.Step(request.Token!.Value);

        Assert.Equal(StepType.Directive, sequencer.CurrentPayload!.StepType);
        Assert.Equal("pause", sequencer.CurrentPayload.Content);
        Assert.Empty(ignored.TagDispatches);
        Assert.Single(ignored.Diagnostics, IsIgnoredInput);
        controller.AutoStepSequencer = true;
        var batch = controller.SetupForCurrentBeat();
        Assert.Equal("after", sequencer.CurrentPayload!.Content);
        Assert.Single(batch.Deliveries.Where(delivery => delivery.Turn != null)
            .SelectMany(delivery => delivery.Turn!.TagDispatches).SelectMany(tags => tags), tag => tag.Name == "effect");
    }

    [Fact]
    public void DeferredAutoBatches_ContinueAcrossTicks_InTheSameSession()
    {
        var sequencer = new KtorySequencer(KtoryParser.Parse("#pause.loop(count=5).next\n: after"));
        var controller = new PresentationController(sequencer) { MaxAutoAdvancesPerBatch = 1 };
        sequencer.Start();
        controller.SetupForCurrentBeat();
        string session = sequencer.CurrentSessionId;
        Assert.True(controller.HasDeferredAdvance);

        for (int tick = 0; tick < 5 && controller.HasDeferredAdvance; tick++)
            controller.Update(0, controller.CurrentPresentationToken);

        Assert.Equal("after", sequencer.CurrentPayload!.Content);
        Assert.Equal(session, sequencer.CurrentSessionId);
        Assert.False(controller.HasDeferredAdvance);
        Assert.Equal(PresentationPhase.Printing, controller.Phase);
    }

    private static IEnumerable<ExecutionTrace> PolicyDiagnostics(PresentationResult result) =>
        result.Deliveries.SelectMany(delivery => delivery.Turn?.Diagnostics ?? Array.Empty<ExecutionTrace>());

    private static bool IsIgnoredInput(ExecutionTrace entry) => entry.Kind == ExecutionTraceKind.InputIgnored;
}
