using System.Text.Json;
using Ktory.Core.Common;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;

namespace Ktory.Core.Tests;

public class ConditionPolicyTests
{
    private const string Menu = "#choice\n  + ? {has_key} [Unknown]\n    : unknown branch\n  + ? {false} [False]\n    : false branch\n  + [Open]\n    : open branch";

    [Fact]
    public void StrictMode_RejectsUnknownWithSourceWarningAndKeepsKnownFalseQuiet()
    {
        var seq = new KtorySequencer(KtoryParser.Parse(Menu)) { ConditionMode = UnknownConditionMode.TreatUnknownAsFalse };
        var start = seq.Start();
        Assert.False(seq.CurrentChoice!.Options[0].CanSelect);
        Assert.False(seq.CurrentChoice.Options[1].CanSelect);
        Assert.True(seq.CurrentChoice.Options[2].CanSelect);
        var warning = Assert.Single(start.Diagnostics, t => t.Kind == ExecutionTraceKind.Warning);
        Assert.Equal(2, warning.LineNumber);
        Assert.Contains("has_key", warning.Message);
        Assert.Empty(seq.SetLanguage("en").Diagnostics);
        Assert.Empty(seq.SetLanguage("ja").Diagnostics);
        seq.SubmitChoice(seq.CurrentChoice.Options[2].Id);
        Assert.Equal("open branch", seq.CurrentPayload!.Content);
    }

    [Fact]
    public void ExplicitPreview_IgnoresOnlyUnknownConditions()
    {
        var seq = new KtorySequencer(KtoryParser.Parse(Menu)) { ConditionMode = UnknownConditionMode.TreatUnknownAsTrue };
        var turn = seq.Start();
        Assert.True(seq.CurrentChoice!.Options[0].CanSelect);
        Assert.False(seq.CurrentChoice.Options[1].CanSelect);
        Assert.True(seq.CurrentChoice.Options[2].CanSelect);
        Assert.Empty(turn.EvaluationRequests);
        Assert.DoesNotContain(turn.Diagnostics, t => t.Kind == ExecutionTraceKind.Warning);
    }

    [Fact]
    public void HostAnswerFalse_IsAuthoritativeAndDoesNotMeanUnknown()
    {
        var seq = new KtorySequencer(KtoryParser.Parse(Menu));
        var request = Assert.Single(seq.Start().EvaluationRequests);
        var answer = seq.ProvideEvaluations(seq.CurrentSessionId, new Dictionary<long, bool> { [request.RequestId] = false });
        Assert.False(seq.CurrentChoice!.Options[0].CanSelect);
        Assert.DoesNotContain(answer.Diagnostics, t => t.Kind == ExecutionTraceKind.Warning);
    }

    [Fact]
    public void UnknownGuardOnNode_IsSkippedWithWarningInStrictMode()
    {
        var seq = new KtorySequencer(KtoryParser.Parse("? {not external} : guarded\n: after"))
            { ConditionMode = UnknownConditionMode.TreatUnknownAsFalse };
        var turn = seq.Start();
        Assert.Equal("after", seq.CurrentPayload!.Content);
        Assert.Equal(1, Assert.Single(turn.Diagnostics, t => t.Kind == ExecutionTraceKind.Warning).LineNumber);
    }

    [Fact]
    public void AskHostCollectsTheMenuAndResumesWithoutRepeatingDeliveries()
    {
        const string script = """
            #.track(source=Intro, name=intro).await
            #choice.beforeMenu
              + ? {  first } [First] .pick
                : branch
              + ? {second} [Second]
              + ? {0} [Closed]
              + ? {not unlocked} [Known]
            === Intro ===
              : opening .intro
            """;
        var seq = new KtorySequencer(KtoryParser.Parse(script));
        seq.SetVariable("Unlocked", true);
        var paused = seq.Start();
        Assert.Equal(ExecutionStatus.WaitingForEvaluation, seq.Status);
        Assert.Equal(new[] { ("  first ", 3, 8), ("second", 5, 8) }, paused.EvaluationRequests
            .Select(request => (request.Expression, request.LineNumber, request.ColumnNumber)));
        Assert.Equal(new[] { "intro", "beforeMenu" }, Tags(paused));
        Assert.Equal(new[] { StoryOutputKind.Content, StoryOutputKind.TrackEnded }, paused.Outputs.Select(output => output.Kind));
        Assert.Equal("opening", paused.Outputs[0].Payload!.Content);

        var answers = paused.EvaluationRequests.ToDictionary(request => request.RequestId, request => request.Expression.Trim() == "first");
        Assert.All(paused.EvaluationRequests, request => Assert.Equal(seq.CurrentSessionId, request.SessionId));
        var resumed = seq.ProvideEvaluations(paused.EvaluationRequests[0].SessionId, answers);
        Assert.Equal(ExecutionStatus.AwaitingChoice, seq.Status);
        Assert.Equal(new[] { true, false, false, false }, seq.CurrentChoice!.Options.Select(option => option.CanSelect));
        Assert.Empty(resumed.TagDispatches);
        Assert.Empty(resumed.EvaluationRequests);
        var choice = Assert.Single(resumed.Outputs);
        Assert.NotNull(choice.Choice);
        Assert.Equal(paused.Outputs[^1].Sequence + 1, choice.Sequence);

        var baseline = new KtorySequencer(KtoryParser.Parse(script));
        baseline.SetVariable("unlocked", true);
        baseline.SetVariable("first", true);
        baseline.SetVariable("second", false);
        var synchronous = baseline.Start();
        Assert.Equal(DeliveryKeys(synchronous), DeliveryKeys(paused).Concat(DeliveryKeys(resumed)));

        var json = JsonSerializer.SerializeToElement(paused);
        Assert.Equal(2, json.GetProperty(nameof(TurnResult.EvaluationRequests)).GetArrayLength());
        Assert.Equal("opening", json.GetProperty(nameof(TurnResult.Outputs))[0].GetProperty("Payload").GetProperty("Content").GetString());
        Assert.Equal("branch", Assert.Single(seq.SubmitChoice("First").Outputs).Payload!.Content);
    }

    [Fact]
    public void InvalidAnswersAndInputsCannotChangeThePendingDecisionOrExportIt()
    {
        var seq = new KtorySequencer(KtoryParser.Parse("#choice\n  + ? {a} [A]\n  + ? {b} [B]"));
        var old = seq.Start();
        var expiredSession = seq.CurrentSessionId;
        var turn = seq.Start();
        var requests = turn.EvaluationRequests;
        var all = requests.ToDictionary(request => request.RequestId, _ => true);
        Assert.Equal(old.EvaluationRequests.Select(request => request.RequestId), all.Keys);
        var incomplete = new Dictionary<long, bool> { [requests[0].RequestId] = true };
        var wrong = new Dictionary<long, bool>(incomplete) { [long.MaxValue] = false };
        var session = seq.CurrentSessionId;
        var token = seq.CurrentPresentationToken;

        foreach (var rejected in new[]
        {
            seq.ProvideEvaluations(session, incomplete),
            seq.ProvideEvaluations(session, wrong),
            seq.ProvideEvaluations(expiredSession, all),
            seq.Step(), seq.Step(token), seq.SubmitChoice("A"), seq.SubmitChoice("A", token), seq.Break(), seq.Break(token)
        })
        {
            Assert.Equal(ExecutionTraceKind.InputIgnored, Assert.Single(rejected.Diagnostics).Kind);
            Assert.Empty(rejected.Outputs);
            Assert.Empty(rejected.TagDispatches);
        }

        Assert.Equal(ExecutionStatus.WaitingForEvaluation, seq.Status);
        Assert.Equal(requests, seq.GetPendingEvaluations());
        Assert.Throws<KtoryControlFlowException>(() => seq.ExportSnapshot());
        seq.ProvideEvaluations(session, all);
        Assert.Equal(ExecutionStatus.AwaitingChoice, seq.Status);
        Assert.NotEmpty(seq.ExportSnapshot());
    }

    [Fact]
    public void NodeGuardResumeKeepsTheBudgetAndRejectsAnswersForAPreviousDecision()
    {
        var seq = new KtorySequencer(KtoryParser.Parse("? {a} : first .first\n? {b} : second .second"));
        var first = Assert.Single(seq.Start().EvaluationRequests);
        var session = seq.CurrentSessionId;
        var answer = new Dictionary<long, bool> { [first.RequestId] = false };
        var pausedAgain = seq.ProvideEvaluations(session, answer);
        var second = Assert.Single(pausedAgain.EvaluationRequests);
        Assert.NotEqual(first.RequestId, second.RequestId);
        Assert.Empty(pausedAgain.TagDispatches);
        Assert.Equal(ExecutionTraceKind.InputIgnored, Assert.Single(seq.ProvideEvaluations(session, answer).Diagnostics).Kind);
        Assert.Equal("second", Assert.Single(seq.ProvideEvaluations(session,
            new Dictionary<long, bool> { [second.RequestId] = true }).Outputs).Payload!.Content);

        seq.MaxInstructionBudgetPerAdvance = 1;
        var start = Assert.Single(seq.Start().EvaluationRequests);
        Assert.Throws<KtoryInstructionBudgetExceededException>(() =>
            seq.ProvideEvaluations(seq.CurrentSessionId, new Dictionary<long, bool> { [start.RequestId] = false }));
        Assert.Equal(ExecutionStatus.Error, seq.Status);
        Assert.Empty(seq.CurrentSessionId);
    }

    [Fact]
    public void PausedAuxiliaryGuardResumesBeforeTheNextReadyPlayhead()
    {
        const string script = """
            #.track(source=First, name=first).track(source=Second, name=second)
            : main
            === First ===
              ? {allow} : first .first
            === Second ===
              : second .second
            """;
        var seq = new KtorySequencer(KtoryParser.Parse(script));
        var paused = seq.Start();
        Assert.Equal("main", Assert.Single(paused.Outputs).Payload!.Content);
        Assert.Equal(ExecutionStatus.WaitingForEvaluation, seq.Status);
        Assert.Empty(paused.TagDispatches);
        var request = Assert.Single(paused.EvaluationRequests);
        var resumed = seq.ProvideEvaluations(seq.CurrentSessionId, new Dictionary<long, bool> { [request.RequestId] = true });
        Assert.Equal(new[] { "first", "second" }, Tags(resumed));
        Assert.Equal(new[] { "first", "second" }, resumed.Outputs.Where(output => output.Payload != null).Select(output => output.Payload!.Content));
        Assert.Equal(ExecutionStatus.SuspendedAtBeat, seq.Status);
    }

    private static IEnumerable<string> Tags(TurnResult result) => result.TagDispatches.SelectMany(tags => tags.Select(tag => tag.Name));
    private static IEnumerable<object> DeliveryKeys(TurnResult turn) => turn.Deliveries.Select<TurnDelivery, object>(delivery =>
    {
        switch (delivery.Kind)
        {
            case TurnDeliveryKind.Diagnostic:
                var trace = turn.Diagnostics[delivery.Index];
                return (trace.Kind, trace.Block, trace.LineNumber, trace.Message, trace.LaneId);
            case TurnDeliveryKind.LaneTags:
                var dispatch = turn.LaneTagDispatches[delivery.Index];
                return (dispatch.LaneId, dispatch.LineNumber, string.Join(" ", dispatch.Tags));
            case TurnDeliveryKind.Output:
                var output = turn.Outputs[delivery.Index];
                var availability = string.Join(",", output.Choice?.Options.Select(option => option.CanSelect) ?? []);
                return (output.Kind, output.Sequence, output.TrackId, output.Payload?.Content, availability);
            default:
                return delivery.Kind;
        }
    });
}
