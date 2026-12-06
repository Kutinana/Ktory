using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
using Ktory.Core.Tests;

internal static class RuntimeWalk
{
    internal static void Write(string id, string source, JsonElement plan, Utf8JsonWriter writer)
    {
        var fixture = new JsonObject
        {
            ["script"] = source,
            ["config"] = JsonNode.Parse(plan.GetProperty("config").GetRawText())
        };
        var replay = new ConformanceReplay(".", fixture);
        var snapshots = new WalkSnapshots(replay);
        JsonElement previousState = default;
        writer.WriteStartArray();
        foreach (var step in plan.GetProperty("steps").EnumerateArray())
        {
            var operation = Resolve(step, previousState, snapshots);
            var op = (string)operation["op"]!;
            Assert.Failure = null;
            var observation = replay.Run(operation, id);
            var succeeded = observation.GetProperty("error").ValueKind == JsonValueKind.Null;
            snapshots.AlignPayloadIds(op == "start" || (op == "restoreSnapshot" && succeeded));
            writer.WriteStartObject();
            foreach (var field in observation.EnumerateObject())
                if (field.Name != "state")
                    field.WriteTo(writer);
            if (op == "exportSnapshot" && snapshots.Saved.TryGetValue((string)operation["name"]!, out var raw))
                writer.WriteString("rawSnapshot", raw);
            if (op is "exportSnapshot" or "restoreSnapshot" && observation.GetProperty("error").ValueKind == JsonValueKind.Object)
            {
                var category = observation.GetProperty("error").GetProperty("category").GetString();
                var prefix = $"{id}: $.expect.error.category expected no error, got {category}: ";
                if (Assert.Failure == null || !Assert.Failure.StartsWith(prefix, StringComparison.Ordinal))
                    throw new InvalidDataException("Missing snapshot exception message.");
                writer.WriteString("snapshotError", Assert.Failure[prefix.Length..]);
            }
            var state = observation.GetProperty("state");
            writer.WritePropertyName("state");
            // Repeat states are recoverable from the most recent full state in this walk.
            if (previousState.ValueKind != JsonValueKind.Undefined && JsonElement.DeepEquals(previousState, state))
                writer.WriteStringValue("unchanged");
            else
            {
                state.WriteTo(writer);
                previousState = state;
            }
            writer.WriteEndObject();
        }
        writer.WriteEndArray();
    }

    private static JsonObject Resolve(JsonElement step, JsonElement state, WalkSnapshots snapshots)
    {
        var op = step.GetProperty("op").GetString();
        // For showDisplay with no active Main payload, execute updateDisplay(0).
        if (op == "showDisplay" && !state.GetProperty("active").EnumerateArray().Any(lane =>
                lane.GetProperty("isMain").GetBoolean() && lane.GetProperty("payload").ValueKind != JsonValueKind.Null))
            return new JsonObject { ["op"] = "updateDisplay", ["delta"] = 0d };
        if (op != "advance")
        {
            var operation = JsonNode.Parse(step.GetRawText())!.AsObject();
            if (op == "restoreSnapshot" && operation["snapshotJson"] == null &&
                !snapshots.Saved.ContainsKey((string)operation["name"]!))
            {
                if ((string?)operation["fallback"] is not { } fallback || !snapshots.Saved.ContainsKey(fallback))
                    return new JsonObject { ["op"] = "updateDisplay", ["delta"] = 0d };
                operation["name"] = fallback;
            }
            if (step.TryGetProperty("choiceIndex", out var index))
            {
                var choice = state.GetProperty("choice");
                var options = choice.ValueKind == JsonValueKind.Object
                    ? choice.GetProperty("options").EnumerateArray().ToArray() : [];
                operation["choice"] = options.Length == 0 ? "" :
                    options[(int)(index.GetUInt64() % (ulong)options.Length)].GetProperty("id").GetString();
            }
            if (step.TryGetProperty("answerCase", out var answerCase))
            {
                var requests = RequestIds(state);
                var answers = new JsonObject();
                switch (answerCase.GetString())
                {
                    case "extra":
                        foreach (var request in requests)
                            answers.Add(RequestKey(request), false);
                        answers.Add("0", false);
                        break;
                    case "old":
                        answers.Add(RequestKey(requests.DefaultIfEmpty(1).Min() - 1), false);
                        break;
                    default:
                        throw new InvalidDataException("Unknown answerCase.");
                }
                operation["answers"] = answers;
            }
            return operation;
        }

        // At a choice, submit selectable option r % count (step if none). At an evaluation,
        // answer requests in requestId order with bit i of r (zero beyond 64 bits).
        // At a clock or track wait, 7/8 of advances target the first gate by publishing its threshold
        // or advancing by the distance to it (rounded up if needed). Otherwise step.
        var r = step.GetProperty("r").GetUInt64();
        var status = state.GetProperty("status").GetString();
        if (status == "awaitingChoice" && state.GetProperty("choice").ValueKind == JsonValueKind.Object)
        {
            var options = state.GetProperty("choice").GetProperty("options").EnumerateArray()
                .Where(option => option.GetProperty("canSelect").GetBoolean()).ToArray();
            if (options.Length != 0)
                return new JsonObject { ["op"] = "choice", ["choice"] = options[(int)(r % (ulong)options.Length)].GetProperty("id").GetString() };
        }
        if (status == "waitingForEvaluation")
        {
            var answers = new JsonObject();
            var requests = RequestIds(state).Order().ToArray();
            for (var i = 0; i < requests.Length; i++)
                answers.Add(RequestKey(requests[i]), i < 64 && ((r >> i) & 1) != 0);
            return new JsonObject { ["op"] = "provideEvaluations", ["answers"] = answers };
        }
        if (status is "waitingForClock" or "waitingForTrack" && r % 8 != 0 &&
            state.GetProperty("clockGates").EnumerateArray().FirstOrDefault() is { ValueKind: JsonValueKind.Object } gate)
        {
            var position = gate.GetProperty("position").GetDouble();
            if (gate.GetProperty("sourceName").GetString() is { } source)
                return new JsonObject { ["op"] = "publishClockPosition", ["source"] = source, ["position"] = position };
            var clockPosition = gate.GetProperty("clockPosition");
            var current = clockPosition.ValueKind == JsonValueKind.Null ? 0 : clockPosition.GetDouble();
            var delta = Math.Max(0, position - current);
            if (current + delta < position)
                delta = Math.BitIncrement(delta);
            return new JsonObject { ["op"] = "updateClocks", ["delta"] = delta };
        }
        return new JsonObject { ["op"] = "step" };
    }

    private static IEnumerable<long> RequestIds(JsonElement state) =>
        state.GetProperty("evaluationRequests").EnumerateArray().Select(request => request.GetProperty("requestId").GetInt64());

    private static string RequestKey(long id) => id.ToString(CultureInfo.InvariantCulture);
}
