using System.Collections;
using System.Globalization;
using System.Reflection;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using Ktory.Core.Common;
using Ktory.Core.Parser;

if (args.Length is < 1 or > 2)
{
    Console.Error.WriteLine("Usage: Ktory.Differential <corpus.json> [results.json]");
    return 2;
}
CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;
using var input = JsonDocument.Parse(File.ReadAllText(args[0]));
var corpus = input.RootElement;
var declarationInputs = corpus.GetProperty("declarations").EnumerateArray().ToArray();
var declarations = declarationInputs.ToDictionary(
    d => d.GetProperty("id").GetString()!,
    d => KtoryTagDeclarations.Parse(d.GetProperty("json").GetString()!),
    StringComparer.Ordinal);
using var output = args.Length == 2 ? File.Create(args[1]) : Console.OpenStandardOutput();
using var writer = new Utf8JsonWriter(output, new JsonWriterOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping });
writer.WriteStartObject();
writer.WritePropertyName("declarations");
writer.WriteStartArray();
foreach (var d in declarationInputs)
{
    var id = d.GetProperty("id").GetString()!;
    writer.WriteStartObject();
    writer.WriteString("id", id);
    writer.WritePropertyName("result");
    ReflectionDump.Dump(declarations[id]).WriteTo(writer);
    writer.WriteEndObject();
}
writer.WriteEndArray();
writer.WritePropertyName("merge");
ReflectionDump.Dump(KtoryTagDeclarations.Merge(declarationInputs
    .Where(d => d.GetProperty("file").GetBoolean())
    .ToDictionary(d => d.GetProperty("id").GetString()!, d => d.GetProperty("json").GetString()!, StringComparer.Ordinal))).WriteTo(writer);
writer.WritePropertyName("scripts");
writer.WriteStartArray();
foreach (var script in corpus.GetProperty("scripts").EnumerateArray())
{
    var id = script.GetProperty("id").GetString()!;
    var source = script.GetProperty("source").GetString()!;
    writer.WriteStartObject();
    writer.WriteString("id", id);
    writer.WritePropertyName("parse");
    Ktory.Core.Ast.KtoryFile? parsedScript = null;
    try
    {
        parsedScript = KtoryParser.Parse(source);
        writer.WriteStartObject();
        writer.WritePropertyName("ast");
        ReflectionDump.Dump(parsedScript, "$.ast").WriteTo(writer);
        writer.WriteNull("error");
        writer.WriteEndObject();
    }
    catch (KtoryException ex)
    {
        var suffix = $" (Line: {ex.Line}, Column: {ex.Column})";
        var message = ex.Message.EndsWith(suffix, StringComparison.Ordinal) ? ex.Message[..^suffix.Length] : ex.Message;
        writer.WriteStartObject();
        writer.WriteNull("ast");
        writer.WritePropertyName("error");
        ReflectionDump.Dump(new { message, line = ex.Line, column = ex.Column }).WriteTo(writer);
        writer.WriteEndObject();
    }
    writer.WritePropertyName("lint");
    ReflectionDump.Dump(KtoryLinter.Analyze(source)).WriteTo(writer);
    writer.WritePropertyName("withDeclarations");
    writer.WriteStartArray();
    foreach (var d in script.GetProperty("declarations").EnumerateArray())
    {
        var declarationId = d.GetString()!;
        var parsed = declarations[declarationId];
        if (parsed.Declarations == null) continue;
        writer.WriteStartObject();
        writer.WriteString("id", declarationId);
        writer.WritePropertyName("diagnostics");
        ReflectionDump.Dump(KtoryLinter.Analyze(source, parsed.Declarations)).WriteTo(writer);
        writer.WriteEndObject();
    }
    writer.WriteEndArray();
    writer.WritePropertyName("walks");
    writer.WriteStartArray();
    if (parsedScript != null)
    {
        foreach (var plan in script.GetProperty("walks").EnumerateArray())
            new RuntimeWalk(parsedScript, plan.GetProperty("config")).Write(plan.GetProperty("steps"), writer);
    }
    writer.WriteEndArray();
    writer.WriteEndObject();
}
writer.WriteEndArray();
writer.WriteEndObject();
writer.Flush();
return 0;

internal sealed class ReflectionDump
{
    private readonly Dictionary<object, string> _seen = new(ReferenceEqualityComparer.Instance);

    public static JsonNode Dump(object value, string path = "$") => new ReflectionDump().Visit(value, path)!;

    private JsonNode? Visit(object? value, string path)
    {
        if (value == null) return null;
        var type = value.GetType();
        if (value is string text) return JsonValue.Create(text);
        if (value is char ch) return JsonValue.Create(ch.ToString());
        // Diagnostics are compared in their WASM bridge representation (numeric severity).
        if (value is KtoryDiagnosticSeverity severity) return JsonValue.Create((int)severity);
        if (value is Enum) return JsonValue.Create(value.ToString());
        if (value is double d && !double.IsFinite(d)) return JsonValue.Create(d.ToString(CultureInfo.InvariantCulture));
        if (type.IsPrimitive || value is decimal) return JsonSerializer.SerializeToNode(value);

        // Dictionaries and lists are structural values, not AST nodes. In particular,
        // shared runtime empty collection singletons are not meaningful identity.
        if (value is IDictionary dictionary)
        {
            var pairs = new JsonArray();
            var keys = dictionary.Keys.Cast<string>().Order(StringComparer.Ordinal);
            foreach (var key in keys)
            {
                var index = pairs.Count;
                pairs.Add(new JsonArray(JsonValue.Create(key), Visit(dictionary[key], $"{path}[{index}][1]")));
            }
            return pairs;
        }
        if (value is IEnumerable list)
        {
            var result = new JsonArray();
            foreach (var item in list) result.Add(Visit(item, $"{path}[{result.Count}]"));
            return result;
        }

        if (!type.IsValueType)
        {
            if (_seen.TryGetValue(value, out var first)) return JsonValue.Create(first);
            _seen.Add(value, path);
        }

        // SourceRange is a ValueTuple, whose values are fields rather than properties.
        // Include these (and future tuple fields) to preserve all source coordinates.
        if (type.IsValueType && type.FullName!.StartsWith("System.ValueTuple", StringComparison.Ordinal))
        {
            var tuple = new JsonObject();
            foreach (var field in type.GetFields(BindingFlags.Public | BindingFlags.Instance).OrderBy(f => f.Name, StringComparer.Ordinal))
            {
                var name = JsonNamingPolicy.CamelCase.ConvertName(field.Name);
                tuple.Add(name, Visit(field.GetValue(value), $"{path}.{name}"));
            }
            return tuple;
        }

        var obj = new JsonObject();
        foreach (var property in type.GetProperties(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)
            .Where(p => p.GetMethod is { } get && (get.IsPublic || get.IsAssembly || get.IsFamilyOrAssembly)
                && p.GetIndexParameters().Length == 0)
            .OrderBy(p => JsonNamingPolicy.CamelCase.ConvertName(p.Name), StringComparer.Ordinal))
        {
            // Snapshot fingerprint is intentionally deferred; it is the only AST exclusion.
            if (type == typeof(Ktory.Core.Ast.KtoryFile) && property.Name == "SourceFingerprint") continue;
            var name = JsonNamingPolicy.CamelCase.ConvertName(property.Name);
            obj.Add(name, Visit(property.GetValue(value), $"{path}.{name}"));
        }
        return obj;
    }
}
