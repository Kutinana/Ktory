using System.Globalization;
using System.Text.Json;
using Ktory.Core.Ast;
using Ktory.Core.Common;
using Ktory.Core.Runtime;
using Ktory.Core.Tests;

internal sealed class RuntimeWalk
{
    private readonly KtorySequencer _session;
    private readonly JsonElement _config;
    private readonly ConformanceFormat _format = new();
    private readonly Dictionary<string, PresentationToken> _tokens = new(StringComparer.Ordinal);

    public RuntimeWalk(KtoryFile script, JsonElement config)
    {
        _config = config;
        _session = new KtorySequencer(script)
        {
            ConditionMode = ReadString(config, "conditionMode") switch
            {
                "askHost" => UnknownConditionMode.AskHost,
                "treatUnknownAsFalse" => UnknownConditionMode.TreatUnknownAsFalse,
                "treatUnknownAsTrue" => UnknownConditionMode.TreatUnknownAsTrue,
                var mode => throw new InvalidDataException($"Unknown conditionMode '{mode}'.")
            },
            MaxInstructionBudgetPerAdvance = config.GetProperty("instructionBudget").GetInt32(),
            MaxInstructionBudgetPerBatch = config.GetProperty("batchBudget").GetInt32(),
        };
        foreach (var variable in config.GetProperty("variables").EnumerateObject().OrderBy(v => v.Name, StringComparer.Ordinal))
            _session.SetVariable(variable.Name, variable.Value.GetBoolean());
        _session.SetLanguageOutput(ReadString(config, "primaryLanguage"), ReadString(config, "secondaryLanguage"));
    }

    public void Write(JsonElement steps, Utf8JsonWriter writer)
    {
        writer.WriteStartArray();
        JsonElement previousState = default;
        foreach (var step in steps.EnumerateArray())
        {
            object? error = null;
            TurnResult? turn;
            ArgumentException? argument = null;
            try
            {
                turn = Execute(step);
            }
            catch (Exception exception) when (exception is KtoryException or ArgumentException)
            {
                var category = exception switch
                {
                    KtorySnapshotException => "snapshot",
                    KtoryInstructionBudgetExceededException => "instructionBudget",
                    KtoryControlFlowException => "controlFlow",
                    ArgumentException => "argument",
                    _ => "execution",
                };
                turn = TurnResult.FromException(exception);
                argument = exception as ArgumentException;
                error = ConformanceFormat.Error(exception, category, _session);
            }
            if (ReadString(step, "saveToken") is { } name)
                _tokens.Add(name, _session.CurrentPresentationToken);
            var observation = _format.Normalize(new
            {
                error,
                turn = ConformanceFormat.Turn(turn, argument),
                state = ConformanceFormat.State(_session, null, null),
            });
            writer.WriteStartObject();
            writer.WritePropertyName("error");
            observation.GetProperty("error").WriteTo(writer);
            writer.WritePropertyName("state");
            var state = observation.GetProperty("state");
            // Repeat states are recoverable from the most recent full state in this walk.
            if (previousState.ValueKind != JsonValueKind.Undefined && JsonElement.DeepEquals(previousState, state))
                writer.WriteStringValue("unchanged");
            else
            {
                state.WriteTo(writer);
                previousState = state;
            }
            writer.WritePropertyName("turn");
            observation.GetProperty("turn").WriteTo(writer);
            writer.WriteEndObject();
        }
        writer.WriteEndArray();
    }

    private TurnResult Execute(JsonElement step)
    {
        var tokenName = ReadString(step, "token");
        var token = tokenName is null or "current" ? _session.CurrentPresentationToken : _tokens[tokenName];
        var primary = ReadString(step, "primaryLanguage");
        var secondary = ReadString(step, "secondaryLanguage");
        var presentationId = step.TryGetProperty("presentationId", out var id) ? id.GetInt64() : (long?)null;
        return ReadString(step, "op") switch
        {
            "advance" => Advance(step.GetProperty("r").GetUInt64()),
            "start" => _session.Start(StartValue(step, "entry"), StartValue(step, "primaryLanguage"), StartValue(step, "secondaryLanguage")),
            "step" => tokenName == null ? _session.Step(presentationId) : _session.Step(token),
            "choice" => tokenName == null ? _session.SubmitChoice(ChoiceId(step), presentationId) : _session.SubmitChoice(ChoiceId(step), token),
            "break" => tokenName == null ? _session.Break() : _session.Break(token),
            "setLanguage" => tokenName == null ? _session.SetLanguage(primary) : _session.SetLanguage(primary, token),
            "setSecondaryLanguage" => tokenName == null ? _session.SetSecondaryLanguage(secondary) : _session.SetSecondaryLanguage(secondary, token),
            "setLanguages" => tokenName == null ? _session.SetLanguageOutput(primary, secondary) : _session.SetLanguageOutput(primary, secondary, token),
            "setSectionLanguages" => tokenName == null
                ? _session.SetSectionLanguageOutput(RequiredString(step, "section"), RequiredString(step, "primaryLanguage"), secondary)
                : _session.SetSectionLanguageOutput(RequiredString(step, "section"), RequiredString(step, "primaryLanguage"), secondary, token),
            "clearSectionLanguages" => tokenName == null
                ? _session.ClearSectionLanguageOutput(RequiredString(step, "section"))
                : _session.ClearSectionLanguageOutput(RequiredString(step, "section"), token),
            "setVariable" => _session.SetVariable(RequiredString(step, "name"), step.GetProperty("value").GetBoolean()),
            "updateClocks" => UpdateClocks(step, token.SessionId),
            "publishClockPosition" => _session.PublishClockPosition(RequiredString(step, "source"), step.GetProperty("position").GetDouble(), token.SessionId),
            "provideEvaluations" => _session.ProvideEvaluations(token.SessionId, Answers(step)),
            "releaseOutput" => _session.ReleaseOutput(token),
            "invalidateSession" => _session.InvalidateSession(),
            var op => throw new InvalidDataException($"Unknown walk operation '{op}'."),
        };
    }

    private TurnResult UpdateClocks(JsonElement step, string sessionId)
    {
        var delta = step.GetProperty("delta").GetDouble();
        if (!step.TryGetProperty("sourcePositions", out var positions))
            return _session.UpdateClocks(delta, sessionId);
        var samples = positions.EnumerateObject().ToDictionary(
            sample => sample.Name,
            sample => sample.Value.ValueKind == JsonValueKind.Null ? (double?)null : sample.Value.GetDouble(),
            StringComparer.Ordinal);
        return _session.UpdateClocks(delta, samples, sessionId);
    }

    private TurnResult Advance(ulong r)
    {
        // At a choice, submit selectable option r % count (step if none). At an evaluation,
        // answer requests in requestId order with bit i of r (zero beyond 64 bits).
        // At a clock or track wait, 7/8 of advances target the first gate by publishing its threshold
        // or advancing by the distance to it (rounded up if needed). Otherwise step.
        if (_session.Status == ExecutionStatus.AwaitingChoice && _session.CurrentChoice is { } choice)
        {
            var options = choice.Options.Where(option => option.CanSelect).ToArray();
            if (options.Length != 0)
            {
                var id = options[(int)(r % (ulong)options.Length)].Id;
                return _session.SubmitChoice(id);
            }
        }
        if (_session.Status == ExecutionStatus.WaitingForEvaluation)
        {
            var sessionId = _session.CurrentSessionId;
            var requests = _session.GetPendingEvaluations().OrderBy(request => request.RequestId).ToArray();
            var answers = new Dictionary<long, bool>(requests.Length);
            for (var i = 0; i < requests.Length; i++)
            {
                answers.Add(requests[i].RequestId, i < 64 && ((r >> i) & 1) != 0);
            }
            return _session.ProvideEvaluations(sessionId, answers);
        }
        if ((_session.Status is ExecutionStatus.WaitingForClock or ExecutionStatus.WaitingForTrack)
            && r % 8 != 0 && _session.GetPendingClockGates().FirstOrDefault() is { } gate)
        {
            if (gate.SourceName is { } source)
                return _session.PublishClockPosition(source, gate.Position, _session.CurrentSessionId);

            var current = gate.ClockPosition ?? 0;
            var delta = Math.Max(0, gate.Position - current);
            if (current + delta < gate.Position)
                delta = Math.BitIncrement(delta);
            return _session.UpdateClocks(delta, _session.CurrentSessionId);
        }
        return _session.Step();
    }

    private string ChoiceId(JsonElement step)
    {
        if (!step.TryGetProperty("choiceIndex", out var index))
            return RequiredString(step, "choice");
        var options = _session.CurrentChoice?.Options;
        return options is { Count: > 0 } ? options[(int)(index.GetUInt64() % (ulong)options.Count)].Id : "";
    }

    private IReadOnlyDictionary<long, bool>? Answers(JsonElement step)
    {
        switch (ReadString(step, "answerCase"))
        {
            case "extra":
                var extra = _session.GetPendingEvaluations().ToDictionary(request => request.RequestId, _ => false);
                extra.Add(0, false);
                return extra;
            case "old":
                var oldest = _session.GetPendingEvaluations().Select(request => request.RequestId).DefaultIfEmpty(1).Min();
                return new Dictionary<long, bool> { [oldest - 1] = false };
            case null:
                if (!step.TryGetProperty("answers", out var answers) || answers.ValueKind == JsonValueKind.Null)
                    return null;
                return answers.EnumerateObject().ToDictionary(
                    answer => long.Parse(answer.Name, CultureInfo.InvariantCulture), answer => answer.Value.GetBoolean());
            default:
                throw new InvalidDataException("Unknown answerCase.");
        }
    }

    private string? StartValue(JsonElement step, string key) =>
        step.TryGetProperty(key, out var value) ? value.GetString() : ReadString(_config, key);

    private static string? ReadString(JsonElement step, string key) =>
        step.TryGetProperty(key, out var value) ? value.GetString() : null;

    private static string RequiredString(JsonElement step, string key) =>
        ReadString(step, key) ?? throw new InvalidDataException($"Missing walk input '{key}'.");
}
