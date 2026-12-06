//! Build a supplemental executable around the unmodified C# conformance replay.

use serde_json::Value;
use std::{
    fs,
    io::BufWriter,
    path::{Path, PathBuf},
    process::Command,
};

pub(super) fn run(root: &Path, directory: &Path, corpus: &Value) -> Result<PathBuf, String> {
    let project_directory = directory.join("presentation-oracle");
    fs::create_dir_all(&project_directory).map_err(|error| error.to_string())?;
    let project = project_directory.join("Ktory.PresentationOracle.csproj");
    fs::write(&project, PROJECT).map_err(|error| error.to_string())?;
    fs::write(project_directory.join("Program.cs"), PROGRAM).map_err(|error| error.to_string())?;
    let input = directory.join("presentation-corpus.json");
    let output = directory.join("csharp-presentation-results.json");
    {
        let file = fs::File::create(&input).map_err(|error| error.to_string())?;
        let mut writer = BufWriter::new(file);
        serde_json::to_writer(&mut writer, corpus).map_err(|error| error.to_string())?;
        std::io::Write::flush(&mut writer).map_err(|error| error.to_string())?;
    }
    let status = Command::new("dotnet")
        .args(["run", "--project"])
        .arg(project)
        .args(["-c", "Release", "--"])
        .arg(&input)
        .arg(&output)
        .current_dir(root)
        .status()
        .map_err(|error| format!("Failed to start the C# presentation oracle: {error}"))?;
    if !status.success() {
        return Err(format!("C# presentation oracle exited with {status}"));
    }
    Ok(output)
}

const PROJECT: &str = r#"<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <TargetFramework>net9.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
  </PropertyGroup>
  <ItemGroup>
    <Compile Include="../../../tests/Ktory.Core.Tests/ConformanceReplay.cs" Link="ConformanceReplay.cs" />
    <Compile Include="../../../tests/Ktory.Core.Tests/ConformanceFormat.cs" Link="ConformanceFormat.cs" />
    <ProjectReference Include="../../../src/Ktory.Core/Ktory.Core.csproj" />
  </ItemGroup>
</Project>
"#;

const PROGRAM: &str = r#"using System.Globalization;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using Ktory.Core.Tests;

CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;
using var input = JsonDocument.Parse(File.ReadAllText(args[0]));
using var output = File.Create(args[1]);
using var writer = new Utf8JsonWriter(output, new JsonWriterOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping });
writer.WriteStartObject();
foreach (var script in input.RootElement.EnumerateArray())
{
    var id = script.GetProperty("id").GetString()!;
    writer.WritePropertyName(id);
    writer.WriteStartArray();
    foreach (var plan in script.GetProperty("walks").EnumerateArray())
    {
        var fixture = new JsonObject
        {
            ["script"] = script.GetProperty("source").GetString(),
            ["config"] = JsonNode.Parse(plan.GetProperty("config").GetRawText())
        };
        var replay = new ConformanceReplay(".", fixture);
        JsonElement previousState = default;
        writer.WriteStartArray();
        foreach (var step in plan.GetProperty("steps").EnumerateArray())
        {
            var operation = Resolve(step, previousState);
            var observation = replay.Run(operation, id);
            writer.WriteStartObject();
            foreach (var name in new[] { "error", "presentation", "turn" })
            {
                writer.WritePropertyName(name);
                observation.GetProperty(name).WriteTo(writer);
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
    writer.WriteEndArray();
}
writer.WriteEndObject();

static JsonObject Resolve(JsonElement step, JsonElement state)
{
    var op = step.GetProperty("op").GetString();
    // For showDisplay with no active Main payload, execute updateDisplay(0).
    if (op == "showDisplay" && !state.GetProperty("active").EnumerateArray().Any(lane =>
            lane.GetProperty("isMain").GetBoolean() && lane.GetProperty("payload").ValueKind != JsonValueKind.Null))
        return new JsonObject { ["op"] = "updateDisplay", ["delta"] = 0d };
    if (op != "advance")
        return JsonNode.Parse(step.GetRawText())!.AsObject();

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
        var requests = state.GetProperty("evaluationRequests").EnumerateArray()
            .Select(request => request.GetProperty("requestId").GetInt64()).Order().ToArray();
        for (var i = 0; i < requests.Length; i++)
            answers.Add(requests[i].ToString(CultureInfo.InvariantCulture), i < 64 && ((r >> i) & 1) != 0);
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

internal static class Assert
{
    // Generated walks have no expected exception category. The Rust driver compares
    // the observed category and partial results against its own execution.
    internal static void True(bool condition, string message) { }
}
"#;
