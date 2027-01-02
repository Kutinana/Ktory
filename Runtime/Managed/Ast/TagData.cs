using System;
using System.Collections.Generic;

namespace Ktory.Core.Ast
{
    /// <summary>A named tag argument value, e.g. fade(from=0.5). Its own arguments are scalars.</summary>
    public sealed class ParameterizedValue
    {
        public string Name { get; }
        public List<object> PositionalArgs { get; }
        public Dictionary<string, object> NamedArgs { get; } = new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase);

        public ParameterizedValue(string name, params object[] positionalArgs)
        {
            Name = name;
            PositionalArgs = new List<object>(positionalArgs);
        }

        public T? GetNamed<T>(string key, T? defaultValue = default) =>
            NamedArgs.TryGetValue(key, out var value) ? TagData.ConvertValue<T>(value) : defaultValue;

        public T? GetPositional<T>(int index, T? defaultValue = default) =>
            index >= 0 && index < PositionalArgs.Count ? TagData.ConvertValue<T>(PositionalArgs[index]) : defaultValue;

        public override string ToString() => $"{Name}({TagData.FormatArguments(PositionalArgs, NamedArgs)})";
    }

    public class TagData
    {
        public string Name { get; set; } = string.Empty;
        public List<object> PositionalArgs { get; set; } = new List<object>();
        public Dictionary<string, object> NamedArgs { get; set; } = new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase);
        internal List<string> DuplicateNamedArgs { get; set; } = new List<string>();
        internal (int Line, int Column, int EndLine, int EndColumn) SourceRange { get; set; }

        public TagData() { }

        public TagData(string name)
        {
            Name = name;
        }

        public TagData(string name, params object[] positionalArgs)
        {
            Name = name;
            PositionalArgs = new List<object>(positionalArgs);
        }

        public bool HasArg(string key) => NamedArgs.ContainsKey(key);

        public T? GetNamed<T>(string key, T? defaultValue = default)
        {
            if (NamedArgs.TryGetValue(key, out var val))
            {
                return ConvertValue<T>(val);
            }
            return defaultValue;
        }

        public T? GetPositional<T>(int index, T? defaultValue = default)
        {
            if (index >= 0 && index < PositionalArgs.Count)
            {
                return ConvertValue<T>(PositionalArgs[index]);
            }
            return defaultValue;
        }

        internal static T? ConvertValue<T>(object? val)
        {
            if (val == null) return default;
            if (val is T typed) return typed;
            try
            {
                return (T)Convert.ChangeType(val, typeof(T));
            }
            catch
            {
                return default;
            }
        }

        internal static string FormatArguments(List<object> positional, Dictionary<string, object> named)
        {
            var parts = new List<string>();
            foreach (var pos in positional)
            {
                parts.Add(pos is string s ? $"\"{s}\"" : pos?.ToString() ?? "null");
            }
            foreach (var kvp in named)
            {
                var v = kvp.Value is string s ? $"\"{s}\"" : kvp.Value?.ToString() ?? "null";
                parts.Add($"{kvp.Key}={v}");
            }
            return string.Join(", ", parts);
        }

        public override string ToString() => PositionalArgs.Count > 0 || NamedArgs.Count > 0
            ? $".{Name}({FormatArguments(PositionalArgs, NamedArgs)})" : $".{Name}";
    }
}
