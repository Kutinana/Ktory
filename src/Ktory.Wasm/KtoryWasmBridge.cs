using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Microsoft.JSInterop;
using Ktory.Core.Ast;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;

namespace Ktory.Wasm;

public class KtoryWasmBridge
{
    private KtorySequencer? _sequencer;
    private readonly List<TagData> _recentTags = new();
    private readonly List<LaneTagDispatch> _recentLaneTags = new();
    private readonly List<ExecutionTrace> _diagnostics = new();
    private readonly List<StoryOutput> _outputs = new();
    private readonly List<ClockResetRequest> _clockResets = new List<ClockResetRequest>();

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase
    };

    [JSInvokable]
    public string Start(string script, string? requestedLocale, string? entryBlock)
        => StartWithLanguages(script, requestedLocale, entryBlock, null);

    [JSInvokable]
    public string StartWithLanguages(string script, string? requestedLocale, string? entryBlock, string? secondaryLocale)
        => StartWithConditionMode(script, requestedLocale, entryBlock, secondaryLocale, UnknownConditionMode.TreatUnknownAsTrue);

    [JSInvokable]
    public string StartWithConditionMode(string script, string? requestedLocale, string? entryBlock,
        string? secondaryLocale, UnknownConditionMode conditionMode)
    {
        // A failed reload must not leave the previous story available to later input.
        _sequencer?.InvalidateSession();
        _sequencer = null;
        _recentTags.Clear();
        _recentLaneTags.Clear();
        _diagnostics.Clear();
        _outputs.Clear();
        _clockResets.Clear();
        var file = KtoryParser.Parse(script);
        var sequencer = new KtorySequencer(file)
        {
            ConditionMode = conditionMode
        };
        Consume(sequencer.Start(entryBlock, requestedLocale, secondaryLocale));
        _sequencer = sequencer;
        return SerializeState();
    }

    [JSInvokable]
    public string Step(long? expectedPresentationId = null, string? expectedSessionId = null)
    {
        if (_sequencer == null) return "{}";
        RunTurn(() => _sequencer.Step(new PresentationToken(expectedSessionId ?? "", expectedPresentationId ?? 0)));
        return SerializeState();
    }

    [JSInvokable]
    public string StepWithClock(long expectedPresentationId, string expectedSessionId, double deltaTime, Dictionary<string, double?>? sourcePositions = null)
    {
        AdvanceForPresentationInput(expectedPresentationId, expectedSessionId, deltaTime, sourcePositions);
        return Step(expectedPresentationId, expectedSessionId);
    }

    [JSInvokable]
    public string Choice(string choiceId, long? expectedPresentationId = null, string? expectedSessionId = null)
    {
        if (_sequencer == null) return "{}";
        RunTurn(() => _sequencer.SubmitChoice(choiceId, new PresentationToken(expectedSessionId ?? "", expectedPresentationId ?? 0)));
        return SerializeState();
    }

    [JSInvokable]
    public string ChoiceWithClock(string choiceId, long expectedPresentationId, string expectedSessionId, double deltaTime, Dictionary<string, double?>? sourcePositions = null)
    {
        AdvanceForPresentationInput(expectedPresentationId, expectedSessionId, deltaTime, sourcePositions);
        return Choice(choiceId, expectedPresentationId, expectedSessionId);
    }

    [JSInvokable]
    public string Break(long? expectedPresentationId = null, string? expectedSessionId = null)
    {
        if (_sequencer == null) return "{}";
        RunTurn(() => _sequencer.Break(new PresentationToken(expectedSessionId ?? "", expectedPresentationId ?? 0)));
        return SerializeState();
    }

    [JSInvokable]
    public string BreakWithClock(long expectedPresentationId, string expectedSessionId, double deltaTime, Dictionary<string, double?>? sourcePositions = null)
    {
        AdvanceForPresentationInput(expectedPresentationId, expectedSessionId, deltaTime, sourcePositions);
        return Break(expectedPresentationId, expectedSessionId);
    }

    [JSInvokable]
    public string SetLanguage(string? locale, long? expectedPresentationId = null, string? expectedSessionId = null)
    {
        if (_sequencer == null) return "{}";
        RunTurn(() => _sequencer.SetLanguage(locale, new PresentationToken(expectedSessionId ?? "", expectedPresentationId ?? 0)));
        return SerializeState();
    }

    [JSInvokable]
    public string SetSecondaryLanguage(string? locale, long? expectedPresentationId = null, string? expectedSessionId = null)
    {
        if (_sequencer == null) return "{}";
        RunTurn(() => _sequencer.SetSecondaryLanguage(locale, new PresentationToken(expectedSessionId ?? "", expectedPresentationId ?? 0)));
        return SerializeState();
    }

    [JSInvokable]
    public string GetSamples()
    {
        return JsonSerializer.Serialize(EmbeddedSamples.Catalog);
    }

    [JSInvokable]
    public string ReportClockPosition(string sourceName, double position, string expectedSessionId)
    {
        if (_sequencer == null) return "{}";
        RunTurn(() => _sequencer.PublishClockPosition(sourceName, position, expectedSessionId));
        return SerializeState();
    }

    [JSInvokable]
    public string ReportClockPositionWithClock(string sourceName, double position, string expectedSessionId, double deltaTime, Dictionary<string, double?>? sourcePositions = null)
    {
        var batch = sourcePositions == null ? new Dictionary<string, double?>() : new Dictionary<string, double?>(sourcePositions);
        batch[sourceName] = position;
        if (_sequencer == null) return "{}";
        RunTurn(() => _sequencer.UpdateClocks(deltaTime, batch, expectedSessionId));
        return SerializeState();
    }

    [JSInvokable]
    public string AdvanceClocks(double deltaTime, string expectedSessionId)
    {
        if (_sequencer == null) return "{}";
        RunTurn(() => _sequencer.UpdateClocks(deltaTime, expectedSessionId));
        return SerializeState();
    }

    [JSInvokable]
    public string AdvanceClocksWithSources(double deltaTime, string expectedSessionId, Dictionary<string, double?> sourcePositions)
    {
        if (_sequencer == null) return "{}";
        RunTurn(() => _sequencer.UpdateClocks(deltaTime, sourcePositions, expectedSessionId));
        return SerializeState();
    }

    private void AdvanceForPresentationInput(long presentationId, string sessionId, double deltaTime, Dictionary<string, double?>? sourcePositions)
    {
        if (_sequencer?.GetPresentation(new PresentationToken(sessionId, presentationId)) != null)
            RunTurn(() => _sequencer.UpdateClocks(deltaTime, sourcePositions ?? new Dictionary<string, double?>(), sessionId));
    }

    [JSInvokable]
    public string Lint(string script)
    {
        var diagnostics = KtoryLinter.Analyze(script);
        return JsonSerializer.Serialize(diagnostics, JsonOptions);
    }

    [JSInvokable]
    public string LintSample(string script) =>
        JsonSerializer.Serialize(KtoryLinter.Analyze(script, EmbeddedSamples.TagDeclarations),
            LinterJsonContext.Default.ListKtoryDiagnostic);

    [JSInvokable]
    public string ExportSnapshot()
        => SerializeState(snapshot: RequireSession().ExportSnapshot());

    [JSInvokable]
    public string RestoreSnapshot(string snapshot)
    {
        var result = RequireSession().RestoreSnapshot(snapshot);
        Consume(result.Turn);
        return SerializeState(scriptChanged: result.ScriptChanged);
    }

    [JSInvokable]
    public string ProvideEvaluations(string expectedSessionId, Dictionary<long, bool>? answers)
    {
        RunTurn(() => RequireSession().ProvideEvaluations(expectedSessionId, answers));
        return SerializeState();
    }

    private KtorySequencer RequireSession() => _sequencer ?? throw new InvalidOperationException("No active session.");

    private void RunTurn(Func<TurnResult> operation)
    {
        try { Consume(operation()); }
        catch (Exception error)
        {
            if (TurnResult.FromException(error) is TurnResult partial) Consume(partial);
            throw;
        }
    }

    private void Consume(TurnResult turn)
    {
        _outputs.AddRange(turn.Outputs);
        _clockResets.AddRange(turn.ClockResetRequests);
        _recentTags.AddRange(turn.TagDispatches.SelectMany(tags => tags));
        _recentLaneTags.AddRange(turn.LaneTagDispatches);
        _diagnostics.AddRange(turn.Diagnostics.Where(trace =>
            trace.Kind == ExecutionTraceKind.Warning || trace.Kind == ExecutionTraceKind.InputIgnored));
        KeepRecent(_recentTags);
        KeepRecent(_recentLaneTags);
        KeepRecent(_diagnostics);
    }

    private static void KeepRecent<T>(List<T> entries)
    {
        if (entries.Count > 50) entries.RemoveRange(0, entries.Count - 50);
    }

    private static T[] Drain<T>(List<T> entries)
    {
        var batch = entries.ToArray();
        entries.Clear();
        return batch;
    }

    private string SerializeState(string? snapshot = null, bool? scriptChanged = null)
    {
        if (_sequencer == null)
        {
            return JsonSerializer.Serialize(new { status = "NotStarted", presentationId = 0L }, JsonOptions);
        }

        var state = new
        {
            status = _sequencer.Status.ToString(),
            sessionId = _sequencer.CurrentSessionId,
            presentationId = _sequencer.CurrentPresentationId,
            payload = _sequencer.CurrentPayload,
            choice = _sequencer.CurrentChoice,
            activePresentations = _sequencer.GetActivePresentations(),
            retainedPresentations = _sequencer.GetRetainedPresentations(),
            outputEvents = Drain(_outputs),
            clockResetRequests = Drain(_clockResets),
            evaluationRequests = _sequencer.GetPendingEvaluations(),
            snapshot,
            scriptChanged,
            pendingClockGates = _sequencer.GetPendingClockGates(),
            clocks = _sequencer.GetClocks(),
            requestedLanguage = _sequencer.RequestedLanguage,
            secondaryLanguage = _sequencer.SecondaryLanguage,
            defaultLanguage = _sequencer.DefaultLanguage,
            visitedItems = new List<string>(_sequencer.VisitedItemIds),
            callStackDepth = _sequencer.CallStack.Count,
            recentTags = new List<TagData>(_recentTags),
            recentLaneTags = new List<LaneTagDispatch>(_recentLaneTags),
            diagnostics = new List<ExecutionTrace>(_diagnostics),
            autoPolicy = _sequencer.ActiveAutoPolicy?.ToData()
        };
        return JsonSerializer.Serialize(state, JsonOptions);
    }
}
