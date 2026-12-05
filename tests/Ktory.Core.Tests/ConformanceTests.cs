using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Ktory.Core.Tests;

public class ConformanceTests
{
    private static readonly string Root = FindRepositoryRoot();
    private static readonly string CasesDirectory = Path.Combine(Root, "tests", "conformance", "cases");

    public static IEnumerable<object[]> Cases() => Directory.EnumerateFiles(CasesDirectory, "*.json", SearchOption.AllDirectories)
        .Select(path => Path.GetRelativePath(CasesDirectory, path).Replace('\\', '/'))
        .Order(StringComparer.Ordinal)
        .Select(path => new object[] { path });

    [Theory]
    [MemberData(nameof(Cases))]
    public void Replay(string sample)
    {
        // Core trace prose includes formatted tag arguments and timer numbers.
        var culture = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
            ReplayCase(sample);
        }
        finally { CultureInfo.CurrentCulture = culture; }
    }

    private static void ReplayCase(string sample)
    {
        var target = Environment.GetEnvironmentVariable("KTORY_RECORD_CONFORMANCE");
        bool recording = target == "1" || target == sample;
        var path = Path.Combine(CasesDirectory, sample);
        var original = File.ReadAllText(path);
        var fixture = JsonNode.Parse(original)!.AsObject();
        Assert.Equal(1, (int?)fixture["version"]);
        var replay = new ConformanceReplay(Root, fixture);
        var steps = fixture["steps"]!.AsArray();
        Assert.NotEmpty(steps);

        for (int index = 0; index < steps.Count; index++)
        {
            var step = steps[index]!.AsObject();
            var context = $"{sample}, step {index + 1} ({step["op"]})";
            var actual = replay.Run(step, context);
            if (recording)
            {
                step["expect"] = JsonNode.Parse(actual.GetRawText());
                continue;
            }

            Assert.True(step["expect"] is JsonObject, $"{context}: missing expect. Record the fixture first.");
            var expected = JsonSerializer.SerializeToElement(step["expect"]);
            var difference = FirstDifference(expected, actual, "$.expect");
            Assert.True(difference == null, $"{context}: {difference}");
        }

        if (recording)
        {
            var recorded = ConformanceFormat.Canonicalize(JsonSerializer.SerializeToElement(fixture)).AsObject();
            foreach (var item in recorded["steps"]!.AsArray())
            {
                var step = item!.AsObject();
                MoveField(step, "op", 0);
                MoveField(step, "expect", step.Count - 1);
            }
            MoveField(recorded, "version", 0);
            var formatted = recorded.ToJsonString(ConformanceFormat.IndentedJson) + "\n";
            if (formatted != original)
            {
                // Publish only after every step in this case has run, and replace atomically.
                var temporary = Path.Combine(Path.GetDirectoryName(path)!, $".{Guid.NewGuid():N}.recording");
                try
                {
                    File.WriteAllText(temporary, formatted);
                    File.Move(temporary, path, overwrite: true);
                }
                finally { File.Delete(temporary); }
            }
        }
    }

    private static void MoveField(JsonObject value, string name, int index)
    {
        var field = value[name];
        value.Remove(name);
        value.Insert(index, name, field);
    }

    [Fact]
    public void CorpusIncludesEveryBundledScript()
    {
        var cases = Cases().Select(row => (string)row[0]).ToArray();
        Assert.True(cases.Length >= 150, $"Found {cases.Length} conformance cases, expected at least 150.");
        var bundled = cases.Where(path => path.StartsWith("bundled/", StringComparison.Ordinal))
            .Select(path => JsonNode.Parse(File.ReadAllText(Path.Combine(CasesDirectory, path)))!).ToArray();
        foreach (var script in Directory.EnumerateFiles(Path.Combine(Root, "samples"), "*.ktr"))
        {
            var relativePath = Path.GetRelativePath(Root, script).Replace('\\', '/');
            var runs = bundled.Where(item => (string?)item["scriptFile"] == relativePath).ToArray();
            Assert.Contains(runs, run => run["steps"]!.AsArray().Any(step => (string?)step!["op"] == "lint"));
            Assert.Contains(runs, run => (string?)run["config"]?["entry"] == null &&
                run["steps"]!.AsArray().Any(step => (string?)step!["op"] == "start") &&
                (string?)run["steps"]!.AsArray().Last()!["expect"]?["state"]?["status"] == "completed");
        }
    }

    private static string? FirstDifference(JsonElement expected, JsonElement actual, string path)
    {
        if (expected.ValueKind == JsonValueKind.Object && actual.ValueKind == JsonValueKind.Object)
        {
            var fields = expected.EnumerateObject().Select(field => field.Name)
                .Union(actual.EnumerateObject().Select(field => field.Name), StringComparer.Ordinal)
                .Order(StringComparer.Ordinal);
            foreach (var name in fields)
            {
                var childPath = $"{path}.{name}";
                if (!expected.TryGetProperty(name, out var e)) return $"{childPath}: unexpected field {actual.GetProperty(name)}";
                if (!actual.TryGetProperty(name, out var a)) return $"{childPath}: missing field (expected {e})";
                if (FirstDifference(e, a, childPath) is { } difference) return difference;
            }
            return null;
        }
        if (expected.ValueKind == JsonValueKind.Array && actual.ValueKind == JsonValueKind.Array)
        {
            var count = Math.Min(expected.GetArrayLength(), actual.GetArrayLength());
            for (int index = 0; index < count; index++)
            {
                if (FirstDifference(expected[index], actual[index], $"{path}[{index}]") is { } difference)
                    return difference;
            }
            return expected.GetArrayLength() == actual.GetArrayLength() ? null :
                $"{path}.length: expected {expected.GetArrayLength()}, got {actual.GetArrayLength()}";
        }
        return JsonElement.DeepEquals(expected, actual) ? null :
            $"{path}: expected {expected.GetRawText()}, got {actual.GetRawText()}";
    }

    private static string FindRepositoryRoot()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir != null; dir = dir.Parent)
            if (File.Exists(Path.Combine(dir.FullName, "Ktory.sln"))) return dir.FullName;
        throw new DirectoryNotFoundException("Ktory.sln was not found above the test output directory.");
    }
}
