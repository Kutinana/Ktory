using System.Globalization;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;
using Ktory.Core.Ast;
using Ktory.Core.Common;
using Ktory.Core.Runtime;

namespace Ktory.Core.Tests;

internal sealed class ConformanceFormat
{
    private static readonly JsonSerializerOptions SemanticJson = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals,
        Converters = { new JsonStringEnumConverter(JsonNamingPolicy.CamelCase, allowIntegerValues: false) }
    };
    internal static readonly JsonSerializerOptions IndentedJson = new()
    {
        WriteIndented = true,
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping
    };

    private readonly Dictionary<string, string> _sessions = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> _steps = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> _fingerprints = new(StringComparer.OrdinalIgnoreCase);

    public JsonElement Normalize(object value) => JsonSerializer.SerializeToElement(
        Canonicalize(JsonSerializer.SerializeToElement(value, SemanticJson), NormalizeField));

    public static JsonElement Snapshot(string json) => JsonSerializer.Deserialize<JsonElement>(json);

    public static JsonNode Canonicalize(JsonElement value) => Canonicalize(value, null)!;

    private static JsonNode? Canonicalize(JsonElement value, Func<JsonElement, string, string, string>? normalize)
    {
        switch (value.ValueKind)
        {
            case JsonValueKind.Object:
                var result = new JsonObject();
                foreach (var field in value.EnumerateObject().OrderBy(field => field.Name, StringComparer.Ordinal))
                {
                    result.Add(field.Name, normalize != null && field.Value.ValueKind == JsonValueKind.String
                        ? JsonValue.Create(normalize(value, field.Name, field.Value.GetString()!))
                        : Canonicalize(field.Value, field.Name == "namedArgs" ? null : normalize));
                }
                return result;
            case JsonValueKind.Array:
                return new JsonArray(value.EnumerateArray().Select(element => Canonicalize(element, normalize)).ToArray());
            case JsonValueKind.Number:
                if (value.TryGetInt64(out long integer)) return JsonValue.Create(integer);
                var number = value.GetDouble();
                return JsonValue.Create(number == 0 ? 0d : number);
            default:
                return JsonNode.Parse(value.GetRawText());
        }
    }

    private string NormalizeField(JsonElement parent, string field, string value)
    {
        return field switch
        {
            "sessionId" => Placeholder(_sessions, "session", value),
            "stepId" => Placeholder(_steps, "step", value),
            "scriptFingerprint" => Placeholder(_fingerprints, "fingerprint", value),
            "message" when parent.TryGetProperty("kind", out var kind) && kind.GetString() == "inputIgnored" =>
                Regex.Replace(value, @"\b[\da-f]{32}(?=:\d+\b)", match => Placeholder(_sessions, "session", match.Value)),
            // V1 snapshot stores node kinds and enum values as strings.
            "kind" or "previous" or "next" => NodeKind(value),
            "status" or "type" => JsonNamingPolicy.CamelCase.ConvertName(value),
            _ => value
        };
    }

    private static string Placeholder(Dictionary<string, string> ids, string prefix, string value)
    {
        if (value.Length == 0) return value;
        if (!ids.TryGetValue(value, out var name))
        {
            name = $"${prefix}{ids.Count + 1}";
            ids.Add(value, name);
        }
        return name;
    }

    private static string NodeKind(string value) => value switch
    {
        "None" => "none",
        "TextStep" => "text",
        "DirectiveStep" => "directive",
        "ContainerStep" => "container",
        "ControlFlowStep" => "controlFlow",
        "step list" => "stepList",
        _ when value.StartsWith("option ", StringComparison.Ordinal) => "option:" + value[7..],
        _ when value.StartsWith("flow ", StringComparison.Ordinal) => "flow:" + JsonNamingPolicy.CamelCase.ConvertName(value[5..]),
        _ => value
    };

    public static object Error(Exception exception, string category, KtorySequencer? session)
    {
        var ktory = exception as KtoryException;
        var line = ktory?.Line > 0 ? ktory.Line : (int?)null;
        var column = ktory?.Column > 0 ? ktory.Column : (int?)null;
        string? snapshotPath = null;
        if (exception is KtorySnapshotException)
        {
            var path = Regex.Match(exception.Message, @"^Cannot restore session snapshot at (snapshot[\w.\[\]]*?)\. (?:missing field '([^']+)')?");
            if (path.Success)
                snapshotPath = path.Groups[1].Value + (path.Groups[2].Success ? "." + path.Groups[2].Value : "");
            var location = Regex.Match(exception.Message, @"^Invalid session snapshot JSON at (\d+):(\d+)\.");
            if (location.Success)
            {
                line = int.Parse(location.Groups[1].Value, CultureInfo.InvariantCulture);
                column = int.Parse(location.Groups[2].Value, CultureInfo.InvariantCulture);
            }
        }
        else if (exception is not ArgumentException && category != "syntax" && session?.CurrentLineNumber > 0)
        {
            line ??= session.CurrentLineNumber;
        }
        return new { category, lineNumber = line, columnNumber = column, argument = ArgumentName(exception as ArgumentException), snapshotPath };
    }

    private static string? ArgumentName(ArgumentException? exception) => exception?.ParamName switch
    {
        "deltaTime" => "delta",
        "sourceName" => "source",
        "primaryLocale" => "primaryLanguage",
        var name => name
    };

    private static object? Payload(TextPayload? value) => value == null ? null : new
    {
        value.StepId, value.PresentationId, value.StepType, value.LineNumber, value.Text, value.SpeakerName,
        value.SpeakerId, value.Tags, value.IsNarration, value.AutoPolicy, value.IsAuto
    };

    private static object? Choice(ChoicePayload? value) => value == null ? null : new
    {
        value.PresentationId, value.LineNumber, value.ContainerName, value.IsLoop, value.Tags, value.SelectableCount,
        options = value.Options.Select(option => new
        {
            option.Id, option.LineNumber, option.Text, option.Marker, option.IsConsumed, option.CanSelect, option.Tags
        })
    };

    private static object Lane(LanePresentation lane) => new
    {
        lane.LaneId, lane.LaneName, lane.IsMain, lane.Token, lane.Status,
        payload = Payload(lane.Payload), choice = Choice(lane.Choice), lane.AutoPolicy, lane.RequiresInput
    };

    public static object? Turn(TurnResult? turn, ArgumentException? argumentError = null) => turn == null ? null : new
    {
        outputs = turn.Outputs.Select(output => new
        {
            output.Kind, output.Sequence, output.SessionId, output.TrackId, output.TrackName, output.IsMain, output.Token,
            payload = Payload(output.Payload), choice = Choice(output.Choice), output.LanguageChange
        }),
        turn.TagDispatches,
        laneTagDispatches = turn.LaneTagDispatches.Select(dispatch => new
        {
            dispatch.SessionId, dispatch.LaneId, dispatch.LaneName, dispatch.IsMain, dispatch.LineNumber, dispatch.Tags,
            currentPayload = Payload(dispatch.CurrentPayload)
        }),
        diagnostics = turn.Diagnostics.Select(trace => new
        {
            trace.Kind, trace.Block, trace.LineNumber, trace.LaneId, trace.LaneName,
            message = trace.Kind switch
            {
                ExecutionTraceKind.Node => NodeKind(trace.Message),
                ExecutionTraceKind.Error when argumentError != null => $"argument:{ArgumentName(argumentError)}",
                _ => trace.Message
            }
        }),
        turn.ClockResetRequests,
        turn.Deliveries,
        turn.EvaluationRequests
    };

    public static object? Presentation(PresentationResult? result) => result == null ? null : new
    {
        deliveries = result.Deliveries.Select(delivery => new
        {
            delivery.Kind, delivery.Token, turn = Turn(delivery.Turn), delivery.Status,
            presentations = delivery.Presentations?.Select(Lane), delivery.AdvanceCount
        })
    };

    public static object State(KtorySequencer session, PresentationController? single, MultiTrackPresentationController? multi) => new
    {
        session.Status, token = session.CurrentPresentationToken,
        session.RequestedLanguage, session.DefaultLanguage, session.SecondaryLanguage,
        block = session.CurrentBlockLabel, lineNumber = session.CurrentLineNumber, node = NodeKind(session.CurrentNodeType),
        payload = Payload(session.CurrentPayload), choice = Choice(session.CurrentChoice),
        autoPolicy = session.ActiveAutoPolicy?.ToData(),
        visitedItemIds = session.VisitedItemIds.Order(StringComparer.Ordinal),
        calls = session.GetCallStackSnapshot(), loops = session.GetActiveLoopsSnapshot(),
        active = session.GetActivePresentations().Select(Lane),
        retained = session.GetRetainedPresentations().Select(Lane),
        session.ElapsedSeconds, clocks = session.GetClocks(), clockGates = session.GetPendingClockGates(),
        evaluationRequests = session.GetPendingEvaluations(),
        presentation = Policy(single ?? multi?.GetController("root")),
        multiHasDeferredAdvance = multi?.HasDeferredAdvance
    };

    private static object? Policy(PresentationController? controller) => controller == null ? null : new
    {
        token = controller.CurrentPresentationToken,
        controller.Phase, controller.ElapsedInPhase, controller.QueuedAdvance, controller.CanFastForward,
        fastForwardLockDuration = controller.FastForwardLockDuration == double.MaxValue
            ? double.PositiveInfinity : controller.FastForwardLockDuration,
        controller.FastForwardLockRemaining, controller.HoldDuration,
        controller.AutoAdvanceOnHoldEnd, controller.AllowClickInterruptHold, controller.MinimumHoldDuration,
        controller.AutoAdvanceDuration, controller.MinimumHoldRemaining, controller.AutoAdvanceRemaining,
        controller.UsesEstimatedWait, controller.UsesEstimatedAuto, controller.AutoAdvanceSource,
        controller.CanHandleUserClick, controller.HasDeferredAdvance
    };
}
