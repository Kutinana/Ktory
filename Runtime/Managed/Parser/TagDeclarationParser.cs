using System;
using System.Collections.Generic;
using Ktory.Core.Ast;
using Position = Ktory.Core.Parser.TagDeclarationJsonReader.Position;
using Value = Ktory.Core.Parser.TagDeclarationJsonReader.Value;

namespace Ktory.Core.Parser
{
    internal sealed class TagDeclarationParser
    {
        private readonly List<KtoryDiagnostic> _errors = new List<KtoryDiagnostic>();

        internal static KtoryTagDeclarationParseResult Parse(string json)
        {
            var parser = new TagDeclarationParser();
            try
            {
                var root = new TagDeclarationJsonReader(json ?? string.Empty).Read();
                var tags = parser.ReadDeclarations(root);
                var declarations = parser._errors.Count == 0 ? new KtoryTagDeclarations(tags) : null;
                return new KtoryTagDeclarationParseResult(declarations, parser._errors);
            }
            catch (TagDeclarationJsonReader.SyntaxException ex)
            {
                parser._errors.Add(ex.Position.Error("KTR_D001", ex.Message));
                return new KtoryTagDeclarationParseResult(null, parser._errors);
            }
        }

        private List<KtoryTagDeclaration> ReadDeclarations(Value root)
        {
            var declarations = new List<KtoryTagDeclaration>();
            var fields = ReadFields(root, "the declaration", "tags");
            if (fields == null) return declarations;
            if (!fields.TryGetValue("tags", out var tags))
            {
                Report(root.Position, "Add a 'tags' object to the declaration.");
                return declarations;
            }

            var entries = ReadObject(tags, "'tags'");
            if (entries == null) return declarations;

            var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (var entry in entries)
            {
                int previousErrors = _errors.Count;
                if (string.IsNullOrWhiteSpace(entry.Name))
                    Report(entry.Position, "Provide a non-empty tag name.");
                else if (BuiltinTags.Contains(entry.Name))
                    Report(entry.Position, KtoryTagDeclarations.ReservedNameMessage(entry.Name));
                if (!names.Add(entry.Name))
                    Report(entry.Position, KtoryTagDeclarations.DuplicateTagMessage(entry.Name));

                var definition = ReadFields(entry.Value, $"tag '{entry.Name}'", "summary", "params", "openArgs");
                if (definition == null) continue;
                var summary = ReadString(definition, "summary");
                var openArgs = ReadBoolean(definition, "openArgs");
                var parameters = definition.TryGetValue("params", out var parameterList)
                    ? ReadParameters(parameterList)
                    : null;
                if (_errors.Count == previousErrors)
                    declarations.Add(new KtoryTagDeclaration(entry.Name, parameters, openArgs, summary));
            }
            return declarations;
        }

        private List<KtoryTagParameter> ReadParameters(Value value)
        {
            var parameters = new List<KtoryTagParameter>();
            if (!(value.Data is List<Value> entries))
            {
                Report(value.Position, "Write 'params' as a JSON array.");
                return parameters;
            }

            var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            bool seenNamedOnly = false;
            foreach (var entry in entries)
            {
                var fields = ReadFields(entry, "a parameter", "name", "type", "required", "positional", "summary");
                if (fields == null) continue;

                var position = fields.TryGetValue("name", out var nameValue) ? nameValue.Position : entry.Position;
                var name = nameValue?.Data as string;
                var type = ReadType(fields);
                var required = ReadBoolean(fields, "required");
                var positional = ReadBoolean(fields, "positional");
                var summary = ReadString(fields, "summary");

                if (string.IsNullOrWhiteSpace(name))
                {
                    Report(position, "Provide a non-empty JSON string for the parameter's 'name'.");
                }
                else
                {
                    if (!names.Add(name!)) Report(position, KtoryTagDeclarations.DuplicateParameterMessage(name!));
                    if (positional && seenNamedOnly) Report(position, KtoryTagDeclarations.PositionalOrderMessage(name!));
                    parameters.Add(new KtoryTagParameter(name!, type, required, positional, summary));
                }
                seenNamedOnly |= !positional;
            }
            return parameters;
        }

        private KtoryTagParameterType ReadType(Dictionary<string, Value> fields)
        {
            if (!fields.TryGetValue("type", out var value)) return KtoryTagParameterType.Any;
            switch (value.Data)
            {
                case "any": return KtoryTagParameterType.Any;
                case "string": return KtoryTagParameterType.String;
                case "number": return KtoryTagParameterType.Number;
                case "boolean": return KtoryTagParameterType.Boolean;
                case "parameterized": return KtoryTagParameterType.Parameterized;
                default:
                    Report(value.Position, "Use 'string', 'number', 'boolean', 'parameterized', or 'any' for a parameter type.");
                    return KtoryTagParameterType.Any;
            }
        }

        private Dictionary<string, Value>? ReadFields(Value value, string context, params string[] allowed)
        {
            var entries = ReadObject(value, context);
            if (entries == null) return null;
            var fields = new Dictionary<string, Value>(StringComparer.Ordinal);
            foreach (var entry in entries)
            {
                if (Array.IndexOf(allowed, entry.Name) < 0)
                    Report(entry.Position, $"Unknown property '{entry.Name}' in {context}. Use {string.Join(", ", allowed)}.");
                else if (!fields.TryAdd(entry.Name, entry.Value))
                    Report(entry.Position, $"Property '{entry.Name}' is repeated in {context}. Keep one value.");
            }
            return fields;
        }

        private List<(string Name, Position Position, Value Value)>? ReadObject(Value value, string context)
        {
            if (value.Data is List<(string, Position, Value)> entries) return entries;
            Report(value.Position, $"Use a JSON object for {context}.");
            return null;
        }

        private string? ReadString(Dictionary<string, Value> fields, string name)
        {
            if (!fields.TryGetValue(name, out var value)) return null;
            if (value.Data is string text) return text;
            Report(value.Position, $"Write '{name}' as a JSON string.");
            return null;
        }

        private bool ReadBoolean(Dictionary<string, Value> fields, string name)
        {
            if (!fields.TryGetValue(name, out var value)) return false;
            if (value.Data is bool flag) return flag;
            Report(value.Position, $"Use true or false for '{name}'.");
            return false;
        }

        private void Report(Position position, string message) => _errors.Add(position.Error("KTR_D002", message));
    }
}
