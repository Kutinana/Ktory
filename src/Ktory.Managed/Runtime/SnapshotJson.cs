using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using Ktory.Core.Common;
using Ktory.Core.Parser;
using Json = Ktory.Core.Parser.TagDeclarationJsonReader;

namespace Ktory.Core.Runtime
{
    // Use the Core JSON tokenizer and convert numbers only when the schema asks for them.
    internal sealed class SnapshotJson
    {
        private readonly Json.Value _value;
        private Dictionary<string, Json.Value>? _fields;
        internal string Path { get; }
        internal bool IsNull => _value.Data == null && _value.NumberText == null;
        internal bool IsTrue => _value.Data is bool flag && flag;
        internal bool IsObject => _value.Data is List<(string Name, Json.Position Position, Json.Value Value)>;

        private SnapshotJson(Json.Value value, string path) { _value = value; Path = path; }

        internal static SnapshotJson Read(string snapshot)
        {
            if (string.IsNullOrWhiteSpace(snapshot))
                throw new KtorySnapshotException("The session snapshot is empty.");
            try { return new SnapshotJson(new TagDeclarationJsonReader(snapshot).Read(), "snapshot"); }
            catch (Json.SyntaxException error)
            {
                throw new KtorySnapshotException(
                    $"Invalid session snapshot JSON at {error.Position.Line}:{error.Position.Column}. {error.Message}");
            }
        }

        internal SnapshotJson Field(string key) => FindField(key) ?? throw Error($"missing field '{key}'");

        internal SnapshotJson? FindField(string key)
        {
            if (_fields == null)
            {
                if (!(_value.Data is List<(string Name, Json.Position Position, Json.Value Value)> fields))
                    throw Error("expected an object");
                _fields = new Dictionary<string, Json.Value>(StringComparer.Ordinal);
                foreach (var field in fields)
                    if (!_fields.TryAdd(field.Name, field.Value)) throw Error($"duplicate field '{field.Name}'");
            }
            return _fields.TryGetValue(key, out var value) ? new SnapshotJson(value, Path + "." + key) : null;
        }

        internal SnapshotJson[] Elements() => _value.Data is List<Json.Value> values
            ? values.Select((value, index) => new SnapshotJson(value, $"{Path}[{index}]")).ToArray()
            : throw Error("expected an array");

        internal IEnumerable<KeyValuePair<string, SnapshotJson>> Fields()
        {
            if (!(_value.Data is List<(string Name, Json.Position Position, Json.Value Value)> fields))
                throw Error("expected an object");
            foreach (var field in fields)
                yield return new KeyValuePair<string, SnapshotJson>(field.Name, new SnapshotJson(field.Value, field.Name));
        }

        internal object Scalar(bool ast = false)
        {
            if (_value.NumberText != null)
            {
                if (ast && long.TryParse(_value.NumberText, NumberStyles.Integer, CultureInfo.InvariantCulture, out long l)) return l;
                if (!ast && int.TryParse(_value.NumberText, NumberStyles.Integer, CultureInfo.InvariantCulture, out int n)) return n;
                return Double();
            }
            if (ast && IsObject)
                return Field("number").String() switch
                {
                    "Infinity" => double.PositiveInfinity,
                    "-Infinity" => double.NegativeInfinity,
                    "NaN" => double.NaN,
                    _ => throw Error("expected a non-finite tag number")
                };
            return _value.Data is string or bool ? _value.Data : throw Error("expected a scalar tag argument");
        }

        internal string String() => _value.Data as string ?? throw Error("expected a string");
        internal string? OptionalString() => IsNull ? null : String();
        internal bool Bool() => _value.Data is bool value ? value : throw Error("expected a boolean");
        internal long Long(long minimum = 0, long maximum = long.MaxValue - 1) =>
            long.TryParse(_value.NumberText, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out var value)
            && value >= minimum && value <= maximum
                ? value : throw Error($"expected an integer in the range {minimum}–{maximum}");
        internal int Int(int minimum = 0, int maximum = int.MaxValue) => (int)Long(minimum, maximum);
        internal double Double() =>
            double.TryParse(_value.NumberText, NumberStyles.Float, CultureInfo.InvariantCulture, out var value)
            && !double.IsNaN(value) && !double.IsInfinity(value)
                ? value : throw Error("expected a finite number");
        internal double? OptionalDouble() => IsNull ? (double?)null : Double();

        internal KtorySnapshotException Error(string reason) =>
            new KtorySnapshotException($"Cannot restore session snapshot at {Path}. {reason}.");

        internal static Dictionary<string, object?> Object(params (string Name, object? Value)[] fields) =>
            fields.ToDictionary(field => field.Name, field => field.Value, StringComparer.Ordinal);

        internal static string Write(object? value)
        {
            var json = new StringBuilder();
            Append(json, value);
            return json.ToString();
        }

        private static void Append(StringBuilder json, object? value)
        {
            switch (value)
            {
                case null: json.Append("null"); break;
                case string text: AppendString(json, text); break;
                case bool flag: json.Append(flag ? "true" : "false"); break;
                case double number:
                    var formatted = number.ToString("R", CultureInfo.InvariantCulture);
                    json.Append(formatted);
                    if (!formatted.Contains(".") && !formatted.Contains("e") && !formatted.Contains("E")) json.Append(".0");
                    break;
                case int number: json.Append(number.ToString(CultureInfo.InvariantCulture)); break;
                case long number: json.Append(number.ToString(CultureInfo.InvariantCulture)); break;
                case IReadOnlyDictionary<string, object?> fields:
                    json.Append('{');
                    bool comma = false;
                    foreach (var field in fields)
                    {
                        if (comma) json.Append(',');
                        AppendString(json, field.Key);
                        json.Append(':');
                        Append(json, field.Value);
                        comma = true;
                    }
                    json.Append('}');
                    break;
                case IEnumerable items:
                    json.Append('[');
                    bool separator = false;
                    foreach (var item in items)
                    {
                        if (separator) json.Append(',');
                        Append(json, item);
                        separator = true;
                    }
                    json.Append(']');
                    break;
                default: throw new InvalidOperationException("Unsupported snapshot JSON value.");
            }
        }

        private static void AppendString(StringBuilder json, string value)
        {
            json.Append('"');
            foreach (char c in value)
            {
                if (c == '"' || c == '\\') json.Append('\\').Append(c);
                else if (c < ' ' || char.IsSurrogate(c))
                    json.Append("\\u").Append(((int)c).ToString("x4", CultureInfo.InvariantCulture));
                else json.Append(c);
            }
            json.Append('"');
        }
    }
}
